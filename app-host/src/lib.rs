//! Run independent application scripts and build views on their workers.

mod executor;
mod worker;

use std::path::Path;

use anyhow::{Context, Result};
use gpui::{App, Entity};
use lightforest_runtime::Runtime;
use lightforest_ui::theme::Theme;
use tokio::sync::oneshot;

use crate::executor::WorkerHandle;
use crate::worker::Message;

pub use lightforest_luau_ui::View;

#[derive(Clone)]
pub struct AppHost {
    runtime: Runtime,
}

impl AppHost {
    pub fn new() -> Result<Self> {
        let runtime = Runtime::builder()
            .library("app", lightforest_luau_ui::library())
            .build()?;
        Ok(Self { runtime })
    }

    /// Load a fresh snapshot on its worker and wait for init() to succeed.
    pub async fn start(&self, path: &Path) -> Result<AppInstance> {
        let worker = WorkerHandle::start(self.runtime.clone(), path.to_owned()).await?;
        Ok(AppInstance { worker })
    }
}

/// Dropping the sole owner stops its worker, even when mounted views remain.
pub struct AppInstance {
    worker: WorkerHandle,
}

impl AppInstance {
    /// Only return a view once createView() and its first build have succeeded.
    pub fn create_view(
        &self,
        theme: Theme,
        cx: &mut App,
    ) -> impl Future<Output = Result<Entity<View>>> + use<> {
        let sender = self.worker.sender();
        let (view, connection) = View::new(theme, cx, move |event| {
            // Events from a view can outlive its instance.
            let _ = sender.send(Message::Ui(event));
        });
        let (ready, result) = oneshot::channel();
        let _ = self
            .worker
            .sender()
            .send(Message::CreateView(connection, ready));
        async move {
            result
                .await
                .context("app worker stopped while creating a view")??;
            Ok(view)
        }
    }
}
