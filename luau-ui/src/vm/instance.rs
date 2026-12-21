//! One runtime drives all its views serially on the worker.
use std::collections::HashMap;
use std::mem;

use anyhow::{Context, Result, ensure};
use gpui::EntityId;
use lightforest_runtime::Instance as RuntimeInstance;
use lightforest_runtime::mlua::{
    self, Error, FromLuaMulti, Function, InterruptHandle, IntoLuaMulti, Lua, Table, Thread,
};

use super::build::Build;
use super::mounts::Mounts;
use crate::tree::BuildId;
use crate::{Action, Event, ViewConnection};

#[derive(Default)]
struct Callback {
    notified: bool,
}

// Instance::call may drive other coroutines while awaiting an async guest.
// Only the coroutine that entered the UI call may use its temporary state.
struct Active<T> {
    thread: Thread,
    state: T,
}

struct Invoke(Function);

pub fn initialize(lua: &Lua) -> mlua::Result<()> {
    let invoke = lua
        .load("local enter, fn = ...; enter(); return fn(select(3, ...))")
        .set_name("ui/invoke")
        .into_function()?;
    lua.set_app_data(Invoke(invoke));
    Ok(())
}

async fn invoke<T: 'static, R: FromLuaMulti>(
    instance: &mut RuntimeInstance,
    function: Function,
    state: T,
    args: impl IntoLuaMulti,
) -> Result<(T, R)> {
    let lua = function
        .weak_lua()
        .try_upgrade()
        .context("view VM was dropped")?;
    let invoke = lua
        .app_data_ref::<Invoke>()
        .context("UI library missing")?
        .0
        .clone();
    let mut state = Some(state);
    let enter = lua.create_function_mut(move |lua, ()| {
        let state = state
            .take()
            .ok_or_else(|| Error::runtime("UI call already entered"))?;
        lua.set_app_data(Active {
            thread: lua.current_thread(),
            state,
        });
        Ok(())
    })?;
    let result = instance.call(invoke, (enter, function, args)).await;
    let active = lua.remove_app_data::<Active<T>>();
    let value = result?;
    Ok((active.context("UI call did not enter")?.state, value))
}

#[inline]
pub fn with_active<T: 'static, R>(lua: &Lua, f: impl FnOnce(&mut T) -> R) -> Option<R> {
    let mut active = lua.app_data_mut::<Active<T>>()?;
    (active.thread == lua.current_thread()).then(|| f(&mut active.state))
}

pub fn notify(lua: &Lua, (): ()) -> mlua::Result<()> {
    with_active(lua, |callback: &mut Callback| callback.notified = true);
    Ok(())
}

enum RenderState {
    Idle,
    InFlight,
    InFlightDirty,
}

struct LiveView {
    render: RenderState,
    dispose: Option<Function>,
    view: Table,
    connection: ViewConnection,
    mounts: Mounts,
}

impl LiveView {
    async fn dispose(self, instance: &mut RuntimeInstance) -> Result<()> {
        if let Some(dispose) = self.dispose {
            instance
                .call::<()>(dispose, ())
                .await
                .context("disposing view")?;
        }
        Ok(())
    }
}

/// A Luau runtime and the views whose callbacks belong to it.
pub struct Instance {
    runtime: RuntimeInstance,
    views: HashMap<EntityId, LiveView>,
    build_id: BuildId,
}

impl Instance {
    /// Take ownership of a runtime instance configured with [`crate::library`].
    pub fn new(runtime: RuntimeInstance) -> Self {
        Self {
            runtime,
            views: HashMap::new(),
            build_id: BuildId::default(),
        }
    }

    /// The table returned by the application's entry module.
    pub fn exports(&self) -> Table {
        self.runtime.exports()
    }

    /// Request a terminal interrupt from another thread. Discard the instance afterwards.
    pub fn interrupt_handle(&self) -> InterruptHandle {
        self.runtime.interrupt_handle()
    }

    /// Call a function from this instance through the runtime's coroutine scheduler.
    pub async fn call<R: FromLuaMulti>(
        &mut self,
        function: Function,
        args: impl IntoLuaMulti,
    ) -> Result<R> {
        self.runtime.call(function, args).await
    }

    /// Drive scheduled Luau work while waiting for the host future to complete.
    pub async fn run_until<F: Future>(&mut self, future: F) -> F::Output {
        self.runtime.run_until(future).await
    }

    /// Publish the first build of a view created by this instance.
    pub async fn attach(&mut self, view: Table, connection: ViewConnection) -> Result<()> {
        // Check ownership before looking up build or registering a disposer.
        ensure!(
            view.weak_lua() == self.runtime.exports().weak_lua(),
            "view belongs to a different instance"
        );
        let mut live = LiveView {
            render: RenderState::Idle,
            dispose: view.raw_get("dispose")?,
            view,
            connection,
            mounts: Mounts::default(),
        };
        if let Err(error) = rebuild(&mut self.runtime, &mut live, &mut self.build_id).await {
            if let Err(cleanup) = live.dispose(&mut self.runtime).await {
                return Err(error.context(format!("cleanup also failed: {cleanup:#}")));
            }
            return Err(error);
        }
        self.views.insert(live.connection.id, live);
        Ok(())
    }

    /// Request a rebuild of one mount. Closed mounts ignore late notifications.
    pub async fn notify(&mut self, id: EntityId) -> Result<()> {
        if let Some(live) = self.views.get_mut(&id) {
            rebuild(&mut self.runtime, live, &mut self.build_id).await?;
        }
        Ok(())
    }

    /// Deliver events in emission order on the originating worker.
    pub async fn dispatch(&mut self, Event(id, action): Event) -> Result<()> {
        let Some(view) = self.views.get_mut(&id) else {
            return Ok(());
        };
        match action {
            Action::Close => {
                if let Some(view) = self.views.remove(&id) {
                    view.dispose(&mut self.runtime).await?;
                }
                return Ok(());
            }
            Action::Rendered => {
                let previous = mem::replace(&mut view.render, RenderState::Idle);
                if !matches!(previous, RenderState::InFlightDirty) {
                    return Ok(());
                }
            }
            Action::Input(target, input) => {
                let Some((handler, args)) = view.mounts.resolve(target, input)? else {
                    return Ok(());
                };
                let (callback, ()) =
                    invoke(&mut self.runtime, handler, Callback::default(), args).await?;
                if !callback.notified {
                    return Ok(());
                }
            }
        }
        rebuild(&mut self.runtime, view, &mut self.build_id).await
    }
}

async fn rebuild(
    instance: &mut RuntimeInstance,
    live: &mut LiveView,
    id: &mut BuildId,
) -> Result<()> {
    // Only an idle view may publish. All changes during a pending render
    // collapse into one build of the latest state when GPUI consumes it.
    if !matches!(live.render, RenderState::Idle) {
        live.render = RenderState::InFlightDirty;
        return Ok(());
    }
    id.0 = id.0.checked_add(1).context("UI build IDs exhausted")?;
    let build = Build::new(*id);
    let (build, handle) = invoke(instance, live.view.raw_get("build")?, build, ()).await?;
    let lua = live
        .view
        .weak_lua()
        .try_upgrade()
        .context("view VM was dropped")?;
    if let Some(mounts) = build.publish(&lua, handle, &live.connection, &live.mounts)? {
        live.mounts = mounts;
        live.render = RenderState::InFlight;
    }
    Ok(())
}
