use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use lightforest_luau_ui::{Event, ViewConnection, Views};
use lightforest_runtime::mlua::{Function, InterruptHandle};
use lightforest_runtime::{Instance, InstanceConfig, Runtime};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

pub enum Message {
    CreateView(ViewConnection, oneshot::Sender<Result<()>>),
    Ui(Event),
}

struct Worker {
    instance: Instance,
    create_view: Function,
    views: Views,
}

impl Worker {
    async fn initialize(runtime: Runtime, path: &Path) -> Result<Self> {
        let module = runtime.load_module(path)?;
        let mut instance = module.instantiate(InstanceConfig::new())?;
        let exports = instance.exports();
        let init = exports
            .raw_get("init")
            .context("expected an init function")?;
        instance
            .call::<()>(init, ())
            .await
            .context("calling init")?;
        let create_view = exports
            .raw_get("createView")
            .context("expected a createView function")?;
        Ok(Self {
            instance,
            create_view,
            views: Views::new(),
        })
    }

    async fn attach(&mut self, connection: ViewConnection) -> Result<()> {
        let view = self
            .instance
            .call(self.create_view.clone(), ())
            .await
            .context("calling createView")?;
        self.views
            .attach(&mut self.instance, view, connection)
            .await
            .context("building initial view")
    }
}

pub async fn run(
    runtime: Runtime,
    path: PathBuf,
    mut inbox: UnboundedReceiver<Message>,
    ready: oneshot::Sender<Result<InterruptHandle>>,
) {
    let mut worker = match Worker::initialize(runtime, &path).await {
        Ok(worker) => worker,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(worker.instance.interrupt_handle())).is_err() {
        return;
    }
    while let Some(message) = worker.instance.run_until(inbox.recv()).await {
        match message {
            Message::CreateView(connection, ready) => {
                let _ = ready.send(worker.attach(connection).await);
            }
            Message::Ui(event) => {
                if let Err(error) = worker.views.dispatch(&mut worker.instance, event).await {
                    eprintln!("App view error in {}. {error:#}", path.display());
                }
            }
        }
    }
}
