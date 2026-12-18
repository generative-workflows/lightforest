use std::path::PathBuf;
use std::thread;

use anyhow::{Context, Result};
use futures_lite::future::block_on;
use lightforest_runtime::Runtime;
use lightforest_runtime::mlua::InterruptHandle;
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::sync::oneshot;

use crate::worker::{self, Message};

pub struct Executor;

impl Executor {
    pub async fn start(&self, runtime: Runtime, path: PathBuf) -> Result<WorkerHandle> {
        let (sender, inbox) = mpsc::unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        let (ready, startup) = oneshot::channel();
        thread::Builder::new()
            .name("lightforest-extension".into())
            .spawn(move || {
                block_on(async move {
                    tokio::select! {
                        biased;
                        _ = stopped => {}
                        _ = worker::run(runtime, path, inbox, ready) => {}
                    }
                });
            })?;
        let interrupt = startup
            .await
            .context("extension worker exited during startup")??;
        Ok(WorkerHandle {
            sender,
            interrupt,
            _stop: stop,
        })
    }
}

pub struct WorkerHandle {
    sender: UnboundedSender<Message>,
    interrupt: InterruptHandle,
    _stop: oneshot::Sender<()>,
}

impl WorkerHandle {
    pub fn sender(&self) -> UnboundedSender<Message> {
        self.sender.clone()
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        // Interrupt running Luau. Dropping _stop also wakes suspended calls.
        self.interrupt.arm();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use anyhow::Result;
    use tokio::time::timeout;

    use crate::ExtensionHost;

    #[tokio::test]
    async fn view_senders_do_not_keep_the_worker_alive() -> Result<()> {
        let host = ExtensionHost::new()?;
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/01-counter");
        let extension = host.start(&path).await?;
        let events = extension.worker.sender();
        assert!(!events.is_closed());
        drop(extension);
        timeout(Duration::from_secs(3), events.closed()).await?;
        Ok(())
    }
}
