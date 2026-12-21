use std::path::PathBuf;
use std::thread;

use anyhow::{Context, Result};
use futures_lite::future::block_on;
use lightforest_runtime::Runtime;
use lightforest_runtime::mlua::InterruptHandle;
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::sync::oneshot;

use crate::worker::{self, Message};

pub struct WorkerHandle {
    sender: UnboundedSender<Message>,
    interrupt: InterruptHandle,
    _stop: oneshot::Sender<()>,
}

impl WorkerHandle {
    pub async fn start(runtime: Runtime, path: PathBuf) -> Result<Self> {
        let (sender, inbox) = mpsc::unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        let (ready, startup) = oneshot::channel();
        thread::Builder::new()
            .name("lightforest-app".into())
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
            .context("app worker exited during startup")??;
        Ok(Self {
            sender,
            interrupt,
            _stop: stop,
        })
    }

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
    use std::fs;
    use std::time::Duration;

    use anyhow::Result;
    use tempfile::tempdir;
    use tokio::time::timeout;

    use crate::AppHost;

    #[tokio::test]
    async fn view_senders_do_not_keep_the_worker_alive() -> Result<()> {
        let host = AppHost::new()?;
        let dir = tempdir()?;
        fs::write(
            dir.path().join("init.luau"),
            "return {init = function() end, createView = function() end}",
        )?;
        let instance = host.start(dir.path()).await?;
        let events = instance.worker.sender();
        assert!(!events.is_closed());
        drop(instance);
        timeout(Duration::from_secs(3), events.closed()).await?;
        Ok(())
    }
}
