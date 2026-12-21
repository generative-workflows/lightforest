use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use lightforest_luau_ui::{Event, ViewConnection, Views};
use lightforest_runtime::mlua::{Function, InterruptHandle, Lua};
use lightforest_runtime::{Instance, InstanceConfig, Runtime};
use tokio::sync::{mpsc, oneshot, watch};

use crate::registry::{Notifications, Registrations, ViewHandle};
use crate::{ViewInfo, time};

pub enum Message {
    Open(String, ViewConnection, oneshot::Sender<Result<()>>),
    Ui(Event),
}

struct Worker {
    instance: Instance,
    lua: Lua,
    factories: HashMap<String, Function>,
    views: Views,
    changes: mpsc::Receiver<()>,
    frames: watch::Receiver<Instant>,
}

impl Worker {
    async fn initialize(
        runtime: Runtime,
        path: &Path,
    ) -> Result<(Self, Vec<ViewInfo>, time::Frames)> {
        let module = runtime.load_module(path)?;
        let mut instance = module.instantiate(InstanceConfig::new())?;
        let exports = instance.exports();
        let lua = exports
            .weak_lua()
            .try_upgrade()
            .context("app VM was dropped")?;
        let (wake, changes) = mpsc::channel(1);
        let (source, frames) = time::install(&lua, wake.clone());
        lua.set_app_data(Notifications::new(wake));
        lua.set_app_data(Registrations::default());
        let init = exports
            .raw_get("init")
            .context("expected an init function")?;
        instance
            .call::<()>(init, ())
            .await
            .context("calling init")?;
        let registrations = lua
            .remove_app_data::<Registrations>()
            .context("registration closed")?;
        Ok((
            Self {
                instance,
                lua,
                factories: registrations.factories,
                views: Views::new(),
                changes,
                frames,
            },
            registrations.views,
            source,
        ))
    }

    async fn attach(&mut self, id: &str, connection: ViewConnection) -> Result<()> {
        let create = self
            .factories
            .get(id)
            .with_context(|| format!("unknown view: {id}"))?;
        let mount = connection.id();
        let view = self
            .instance
            .call(create.clone(), ViewHandle(mount))
            .await
            .with_context(|| format!("creating view {id}"))?;
        self.views
            .attach(&mut self.instance, view, connection)
            .await
            .context("building initial view")?;
        Notifications::attach(&self.lua, id, mount);
        Ok(())
    }
}

pub async fn run(
    runtime: Runtime,
    path: PathBuf,
    mut inbox: mpsc::UnboundedReceiver<Message>,
    ready: oneshot::Sender<Result<(InterruptHandle, Vec<ViewInfo>, time::Frames)>>,
) {
    let (mut worker, views, frames) = match Worker::initialize(runtime, &path).await {
        Ok(worker) => worker,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready
        .send(Ok((worker.instance.interrupt_handle(), views, frames)))
        .is_err()
    {
        return;
    }
    enum Wake {
        Message(Option<Message>),
        Changed,
        Frame(Instant),
        Timer,
    }
    loop {
        let message = worker.instance.run_until(async {
            tokio::select! {
                message = inbox.recv() => Wake::Message(message),
                _ = worker.changes.recv() => Wake::Changed,
                Ok(()) = worker.frames.changed() => Wake::Frame(*worker.frames.borrow_and_update()),
                _ = time::deadline(&worker.lua) => Wake::Timer,
            }
        }).await;
        match message {
            Wake::Message(Some(Message::Open(id, connection, ready))) => {
                let _ = ready.send(worker.attach(&id, connection).await);
            }
            Wake::Message(Some(Message::Ui(event))) => {
                if let Some(id) = event.closed_view() {
                    Notifications::close(&worker.lua, id);
                }
                if let Err(error) = worker.views.dispatch(&mut worker.instance, event).await {
                    eprintln!("App view error in {}. {error:#}", path.display());
                }
            }
            Wake::Message(None) => return,
            Wake::Frame(now) => time::frame(&worker.lua, &mut worker.instance, now).await,
            Wake::Timer => {
                if let Some(callback) = time::take_due(&worker.lua)
                    && let Err(error) = worker.instance.call::<()>(callback, ()).await
                {
                    eprintln!("App timer error in {}. {error:#}", path.display());
                }
            }
            Wake::Changed => {
                for id in Notifications::take(&worker.lua) {
                    if let Err(error) = worker.views.notify(&mut worker.instance, id).await {
                        eprintln!("App view error in {}. {error:#}", path.display());
                    }
                }
            }
        }
    }
}
