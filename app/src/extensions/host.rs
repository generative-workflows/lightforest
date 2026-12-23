use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use lightforest_app_host::{AppHost, AppInstance, library as app_library};
use lightforest_compute::jobs::{self, Registration, Registry};
use lightforest_extension::Extension;
use lightforest_runtime::{
    Capabilities, FilesystemAccess, FilesystemContext, InstanceConfig, Runtime,
};

use crate::Directories;

/// One pair of runtimes and one operation namespace per window.
#[derive(Clone)]
pub struct Host {
    apps: AppHost,
    compute: Runtime,
    jobs: Registry,
    models: Vec<(&'static str, PathBuf)>,
}

impl Host {
    pub fn new(project: Option<&Directories>, global: Option<&Directories>) -> Result<Self> {
        let jobs = Registry::default();
        let apps = Runtime::builder()
            .library("app", app_library())
            .library("media", lightforest_media_luau::library())
            .library("compute", jobs::library(jobs.clone()))
            .build()?;
        let compute = Runtime::builder()
            .library("media", lightforest_media_luau::library())
            .library("compute", lightforest_compute::library())
            .build()?;
        let models = [("project-models", project), ("global-models", global)]
            .into_iter()
            .filter_map(|(name, dirs)| Some((name, dirs?.models.clone())))
            .collect();
        Ok(Self {
            apps: AppHost::new(apps),
            compute,
            jobs,
            models,
        })
    }

    fn app_config(&self) -> Result<InstanceConfig> {
        let mut fs = FilesystemContext::new();
        for (name, path) in &self.models {
            if path.try_exists()? {
                fs = fs.mount(name, path, FilesystemAccess::ReadOnly)?;
            }
        }
        Ok(InstanceConfig::new().capabilities(Capabilities::new().filesystem(fs)))
    }

    pub async fn start(&self, path: &Path, previous: Option<&Registration>) -> Result<Started> {
        let extension = Extension::open(path)?;
        let compute = if let Some(worker) = extension.compute {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .context("expected a UTF-8 extension directory name")?;
            let module = self.compute.load_module(worker.path)?;
            let registration = self
                .jobs
                .register_scoped(name, module, InstanceConfig::new(), previous)
                .await?;
            Some(registration)
        } else {
            None
        };
        let app = match extension.app {
            Some(app) => Some(self.apps.start(&app.path, self.app_config()?).await?),
            None if compute.is_some() => None,
            None => anyhow::bail!("No app or compute module declared"),
        };
        Ok(Started {
            name: extension.name,
            app,
            compute,
        })
    }
}

pub struct Started {
    pub name: String,
    pub app: Option<AppInstance>,
    pub compute: Option<Registration>,
}
