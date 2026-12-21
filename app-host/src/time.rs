use std::collections::BTreeMap;
use std::future::pending;
use std::time::{Duration, Instant};

use gpui::{AsyncWindowContext, Task};
use lightforest_luau_ui::Instance;
use lightforest_runtime::mlua::{self, Error, Function, Lua, Table};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::sleep_until;

struct Epoch(Instant);

type Key = (Instant, u64);

struct Schedule {
    sequence: u64,
    timers: BTreeMap<Key, Function>,
    frames: BTreeMap<Key, Function>,
    requested: watch::Sender<bool>,
    wake: mpsc::Sender<()>,
}

impl Schedule {
    fn key(&mut self, at: Instant) -> mlua::Result<Key> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| Error::runtime("callback IDs exhausted"))?;
        Ok((at, self.sequence))
    }

    fn cancel_frame(&mut self, key: Key) {
        if self.frames.remove(&key).is_some() && self.frames.is_empty() {
            self.requested.send_replace(false);
        }
    }
}

/// One source per application, independent of its number of mounted views.
pub struct Frames {
    requested: watch::Receiver<bool>,
    timestamps: watch::Sender<Instant>,
}

impl Frames {
    pub fn drive(&self, window: &AsyncWindowContext) -> Task<()> {
        let mut requested = self.requested.clone();
        let timestamps = self.timestamps.clone();
        window.spawn(async move |cx| {
            while requested.wait_for(|active| *active).await.is_ok() {
                let (send, next) = oneshot::channel();
                cx.on_next_frame(move |_, _| {
                    let _ = send.send(Instant::now());
                });
                let Ok(now) = next.await else { return };
                if timestamps.send(now).is_err() {
                    return;
                }
            }
        })
    }
}

pub fn initialize(lua: &Lua) -> mlua::Result<()> {
    lua.set_app_data(Epoch(Instant::now()));
    Ok(())
}

pub fn install(lua: &Lua, wake: mpsc::Sender<()>) -> (Frames, watch::Receiver<Instant>) {
    let (demand, requested) = watch::channel(false);
    let (timestamps, incoming) = watch::channel(Instant::now());
    lua.set_app_data(Schedule {
        sequence: 0,
        timers: BTreeMap::new(),
        frames: BTreeMap::new(),
        requested: demand,
        wake,
    });
    (
        Frames {
            requested,
            timestamps,
        },
        incoming,
    )
}

fn seconds(lua: &Lua, now: Instant) -> f64 {
    now.duration_since(
        lua.app_data_ref::<Epoch>()
            .expect("clock installed before imports")
            .0,
    )
    .as_secs_f64()
}

fn after(lua: &Lua, (seconds, callback): (f64, Function)) -> mlua::Result<Function> {
    let deadline = Duration::try_from_secs_f64(seconds)
        .ok()
        .and_then(|delay| Instant::now().checked_add(delay))
        .ok_or_else(|| {
            Error::runtime("expected a finite, non-negative delay within clock range")
        })?;
    let mut schedule = lua
        .app_data_mut::<Schedule>()
        .ok_or_else(|| Error::runtime("timers unavailable before init"))?;
    let key = schedule.key(deadline)?;
    schedule.timers.insert(key, callback);
    // A background coroutine can change the next deadline during run_until.
    let _ = schedule.wake.try_send(());
    drop(schedule);
    lua.create_function(move |lua, ()| {
        let mut schedule = lua
            .app_data_mut::<Schedule>()
            .expect("installed before scheduling");
        if schedule.timers.remove(&key).is_some() {
            let _ = schedule.wake.try_send(());
        }
        Ok(())
    })
}

fn on_frame(lua: &Lua, callback: Function) -> mlua::Result<Function> {
    let mut schedule = lua
        .app_data_mut::<Schedule>()
        .ok_or_else(|| Error::runtime("frame subscriptions unavailable before init"))?;
    let key = schedule.key(Instant::now())?;
    schedule.frames.insert(key, callback);
    if schedule.frames.len() == 1 {
        schedule.requested.send_replace(true);
    }
    drop(schedule);
    lua.create_function(move |lua, ()| {
        lua.app_data_mut::<Schedule>()
            .expect("installed before scheduling")
            .cancel_frame(key);
        Ok(())
    })
}

pub fn bindings(lua: &Lua) -> mlua::Result<Table> {
    let native = lua.create_table()?;
    native.set(
        "now",
        lua.create_function(|lua, ()| Ok(seconds(lua, Instant::now())))?,
    )?;
    native.set("after", lua.create_function(after)?)?;
    native.set("onFrame", lua.create_function(on_frame)?)?;
    Ok(native)
}

pub async fn deadline(lua: &Lua) {
    let next = lua
        .app_data_ref::<Schedule>()
        .expect("installed before dispatch")
        .timers
        .first_key_value()
        .map(|(&(at, _), _)| at);
    match next {
        Some(at) => sleep_until(at.into()).await,
        None => pending().await,
    }
}

pub fn take_due(lua: &Lua) -> Option<Function> {
    let mut schedule = lua
        .app_data_mut::<Schedule>()
        .expect("installed before dispatch");
    let timer = schedule.timers.first_entry()?;
    (timer.key().0 <= Instant::now()).then(|| timer.remove())
}

pub async fn frame(lua: &Lua, instance: &mut Instance, now: Instant) {
    // Snapshot keys, not callbacks. Cancellation takes effect even within a
    // frame, and subscriptions created during dispatch start on the next one.
    let keys: Vec<_> = lua
        .app_data_ref::<Schedule>()
        .expect("installed before dispatch")
        .frames
        .range(..=(now, u64::MAX))
        .map(|(&key, _)| key)
        .collect();
    let stamp = seconds(lua, now);
    for key in keys {
        let callback = lua
            .app_data_ref::<Schedule>()
            .expect("installed before dispatch")
            .frames
            .get(&key)
            .cloned();
        if let Some(callback) = callback
            && let Err(error) = instance.call::<()>(callback, stamp).await
        {
            lua.app_data_mut::<Schedule>()
                .expect("installed before dispatch")
                .cancel_frame(key);
            eprintln!("Frame subscription stopped: {error:#}");
        }
    }
}
