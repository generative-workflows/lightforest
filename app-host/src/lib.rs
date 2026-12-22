//! Run independent application scripts and build views on their workers.

mod executor;
#[cfg(test)]
mod integration;
mod registry;
mod time;
mod worker;

use std::path::Path;

use anyhow::{Context, Result};
use gpui::{App, AsyncWindowContext, Entity, Task};
use lightforest_runtime::{Library, Runtime};
use lightforest_ui::theme::Theme;
use tokio::sync::oneshot;

use crate::executor::WorkerHandle;
use crate::worker::Message;

pub use lightforest_luau_ui::View;
pub use registry::ViewInfo;

fn library() -> Library {
    lightforest_luau_ui::library()
        .source("runtime", include_str!("../../luau-ui/luau/runtime.luau"))
        .native("runtime", registry::bindings)
        .source("time", include_str!("../../luau-ui/luau/time.luau"))
        .native("time", time::bindings)
        .initialize(time::initialize)
}

#[derive(Clone)]
pub struct AppHost {
    runtime: Runtime,
}

impl AppHost {
    pub fn new() -> Result<Self> {
        let runtime = Runtime::builder()
            .library("app", library())
            .library("media", lightforest_media_luau::library())
            .build()?;
        Ok(Self { runtime })
    }

    /// Load a fresh snapshot on its worker and wait for init() to succeed.
    pub async fn start(&self, path: &Path) -> Result<AppInstance> {
        let (worker, views, frames) =
            WorkerHandle::start(self.runtime.clone(), path.to_owned()).await?;
        Ok(AppInstance {
            worker,
            views,
            frames,
        })
    }
}

/// Dropping the sole owner stops its worker, even when mounted views remain.
pub struct AppInstance {
    worker: WorkerHandle,
    views: Vec<ViewInfo>,
    frames: time::Frames,
}

impl AppInstance {
    /// Registrations in the order in which init declared them.
    pub fn views(&self) -> &[ViewInfo] {
        &self.views
    }

    /// Supply display timestamps while this app has active subscriptions.
    /// Keep the task alive for the lifetime of the window attachment.
    pub fn drive_frames(&self, window: &AsyncWindowContext) -> Task<()> {
        self.frames.drive(window)
    }

    /// Only return a mount once its factory and first build have succeeded.
    pub fn open_view(
        &self,
        id: &str,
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
            .send(Message::Open(id.to_owned(), connection, ready));
        async move {
            result
                .await
                .context("app worker stopped while creating a view")??;
            Ok(view)
        }
    }
}
