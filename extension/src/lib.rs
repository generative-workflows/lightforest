//! The app owns an Extension for as long as its VM should run.

mod bindings;
mod executor;
mod worker;

use std::path::Path;

use anyhow::{Result, anyhow};
use gpui::{App, Entity};
use lightforest_runtime::Runtime;
use lightforest_ui::theme::Theme;

use crate::executor::{Executor, WorkerHandle};
use crate::worker::Message;

pub use lightforest_luau_ui::View;

/// Shared libraries and I/O resources for independent extension instances.
pub struct ExtensionHost {
    runtime: Runtime,
    executor: Executor,
}

impl ExtensionHost {
    pub fn new() -> Result<Self> {
        let runtime = Runtime::builder()
            .library("extension", bindings::library())
            .build()?;
        Ok(Self {
            runtime,
            executor: Executor,
        })
    }

    /// Load a fresh snapshot on its worker and wait for init() to succeed.
    pub async fn start(&self, path: &Path) -> Result<Extension> {
        let worker = self
            .executor
            .start(self.runtime.clone(), path.to_owned())
            .await?;
        Ok(Extension { worker })
    }
}

/// Dropping the sole owner stops its worker, even when mounted views remain.
pub struct Extension {
    worker: WorkerHandle,
}

impl Extension {
    /// Mount immediately. The worker supplies the first tree asynchronously.
    pub fn create_view(&self, theme: Theme, cx: &mut App) -> Result<Entity<View>> {
        let sender = self.worker.sender();
        let (view, connection) = View::new(theme, cx, move |event| {
            // Events from a view can outlive its extension.
            let _ = sender.send(Message::Ui(event));
        });
        self.worker
            .sender()
            .send(Message::CreateView(connection))
            .map_err(|_| anyhow!("extension worker stopped"))?;
        Ok(view)
    }
}
