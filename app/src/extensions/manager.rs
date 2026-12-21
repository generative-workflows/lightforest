use std::collections::HashMap;
use std::env;
use std::path::PathBuf;

use anyhow::{Context as _, Result};
use gpui::{AsyncApp, Context, Entity, EntityId, Task};
use lightforest_app_host::{AppHost, AppInstance, View};
use lightforest_extension::Extension;
use lightforest_ui::theme::Theme;

use super::registry::{ExtensionEntry, ExtensionId, Registry};
use crate::region::Region;

struct Loaded {
    name: String,
    region: Entity<Region>,
    _instance: AppInstance,
}

struct Pending {
    target: EntityId,
    _task: Task<()>,
}

pub struct Extensions {
    theme: Theme,
    host: Result<AppHost>,
    registries: Vec<(&'static str, Registry)>,
    loaded: HashMap<ExtensionId, Loaded>,
    pending: HashMap<ExtensionId, Pending>,
    errors: HashMap<ExtensionId, String>,
    scan_errors: Vec<String>,
}

impl Extensions {
    pub fn discover(theme: Theme) -> Self {
        let workspace = env::current_dir()
            .ok()
            .map(|path| ("Workspace", path.join(".lightforest/extensions")));
        let global = dirs::data_dir().map(|path| ("Global", path.join("lightforest/extensions")));
        Self::new(theme, workspace.into_iter().chain(global))
    }

    pub fn new(theme: Theme, roots: impl IntoIterator<Item = (&'static str, PathBuf)>) -> Self {
        let mut extensions = Self {
            theme,
            host: AppHost::new(),
            registries: roots
                .into_iter()
                .map(|(scope, root)| (scope, Registry::new(root)))
                .collect(),
            loaded: HashMap::new(),
            pending: HashMap::new(),
            errors: HashMap::new(),
            scan_errors: Vec::new(),
        };
        extensions.scan();
        extensions
    }

    pub fn scan(&mut self) {
        self.scan_errors.clear();
        for (_, registry) in &mut self.registries {
            match registry.scan() {
                Ok(removed) => {
                    // A running app can outlive its directory during a rebuild.
                    for id in removed {
                        self.pending.remove(&id);
                        self.errors.remove(&id);
                    }
                }
                Err(error) => self
                    .scan_errors
                    .push(format!("{} — {error}", registry.root().display())),
            }
        }
    }

    pub fn scan_errors(&self) -> &[String] {
        &self.scan_errors
    }

    pub fn entries(&self) -> impl Iterator<Item = (&'static str, ExtensionId, &ExtensionEntry)> {
        self.registries.iter().flat_map(|(scope, registry)| {
            registry
                .entries()
                .map(move |(id, entry)| (*scope, id, entry))
        })
    }

    fn entry(&self, id: ExtensionId) -> Option<&ExtensionEntry> {
        self.registries
            .iter()
            .find_map(|(_, registry)| registry.get(id))
    }

    pub fn missing(&self) -> impl Iterator<Item = (ExtensionId, &str)> {
        self.loaded
            .iter()
            .filter(|(id, _)| self.entry(**id).is_none())
            .map(|(id, loaded)| (*id, loaded.name.as_str()))
    }

    pub fn error(&self, id: ExtensionId) -> Option<&str> {
        self.errors.get(&id).map(String::as_str)
    }

    pub fn is_loaded(&self, id: ExtensionId) -> bool {
        self.loaded.contains_key(&id)
    }

    pub fn is_loading(&self, id: ExtensionId) -> bool {
        self.pending.contains_key(&id)
    }

    pub fn load(&mut self, id: ExtensionId, target: Entity<Region>, cx: &mut Context<Self>) {
        if !self.is_loaded(id) {
            self.start(id, target, cx);
        }
    }

    pub fn reload(&mut self, id: ExtensionId, cx: &mut Context<Self>) {
        if let Some(loaded) = self.loaded.get(&id) {
            self.start(id, loaded.region.clone(), cx);
        }
    }

    pub fn reload_region(&mut self, region: &Entity<Region>, cx: &mut Context<Self>) {
        // The desktop currently has two region slots.
        if let Some((&id, _)) = self.loaded.iter().find(|(_, app)| app.region == *region) {
            self.reload(id, cx);
        }
    }

    pub fn unload(&mut self, id: ExtensionId, cx: &mut Context<Self>) {
        self.pending.remove(&id);
        self.errors.remove(&id);
        if let Some(loaded) = self.loaded.remove(&id) {
            loaded
                .region
                .update(cx, |region, cx| region.mount(None, cx));
        }
        cx.notify();
    }

    fn start(&mut self, id: ExtensionId, region: Entity<Region>, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(id) else { return };
        let path = entry.path.clone();
        let host = match &self.host {
            Ok(host) => host.clone(),
            Err(error) => {
                self.errors.insert(id, format!("{error:#}"));
                cx.notify();
                return;
            }
        };
        let theme = self.theme;
        let target = region.entity_id();
        // Dropping a task cancels its replacement. Only requests for the same
        // extension or the same destination supersede each other.
        self.pending.retain(|_, pending| pending.target != target);
        self.errors.remove(&id);
        let task = cx.spawn(async move |this, cx| {
            let result = prepare(host, path, theme, cx).await;
            let _ = this.update(cx, |extensions, cx| {
                extensions.pending.remove(&id);
                match result {
                    Ok((name, instance, view)) => {
                        for (_, registry) in &mut extensions.registries {
                            registry.refresh_app(id, &name);
                        }
                        region.update(cx, |region, cx| region.mount(Some(view), cx));
                        extensions.loaded.retain(|_, app| app.region != region);
                        extensions.loaded.insert(
                            id,
                            Loaded {
                                name,
                                region,
                                _instance: instance,
                            },
                        );
                    }
                    Err(error) => {
                        extensions.errors.insert(id, format!("{error:#}"));
                    }
                }
                cx.notify();
            });
        });
        self.pending.insert(
            id,
            Pending {
                target,
                _task: task,
            },
        );
        cx.notify();
    }
}

async fn prepare(
    host: AppHost,
    path: PathBuf,
    theme: Theme,
    cx: &mut AsyncApp,
) -> Result<(String, AppInstance, Entity<View>)> {
    let package = cx
        .background_executor()
        .spawn(async move { Extension::open(&path) })
        .await?;
    let app = package.app.context("No application module declared")?;
    let instance = host.start(&app.path).await?;
    let view = cx.update(|cx| instance.create_view(theme, cx)).await?;
    Ok((package.name, instance, view))
}

#[cfg(test)]
mod integration {
    use std::fs;
    use std::path::Path;

    use gpui::{AppContext, TestAppContext};
    use tempfile::tempdir;

    use super::*;

    const SCRIPT: &str = r#"
        local ui = require("@app/ui")
        return {
            init = function() end,
            createView = function()
                return { build = function() return ui.text("Ready") end }
            end,
        }
    "#;

    fn write_app(root: &Path, folder: &str) -> PathBuf {
        let path = root.join(folder);
        fs::create_dir_all(path.join("app")).unwrap();
        fs::write(
            path.join("extension.toml"),
            "name = 'Example'\n[app]\npath = 'app'",
        )
        .unwrap();
        fs::write(path.join("app/init.luau"), SCRIPT).unwrap();
        path
    }

    async fn settle(cx: &mut TestAppContext, extensions: &Entity<Extensions>) {
        cx.condition(extensions, |state, _| state.pending.is_empty())
            .await;
    }

    #[gpui::test]
    async fn reload_commits_only_after_the_first_build(cx: &mut TestAppContext) {
        // Luau workers wake GPUI from their own OS threads.
        cx.executor().allow_parking();
        let dir = tempdir().unwrap();
        let path = write_app(dir.path(), "one");
        let extensions =
            cx.new(|_| Extensions::new(Theme::default(), [("Workspace", dir.path().into())]));
        let region = cx.new(|_| Region::default());
        let id = cx.read(|cx| extensions.read(cx).entries().next().unwrap().1);
        extensions.update(cx, |state, cx| {
            assert!(!state.is_loaded(id));
            state.load(id, region.clone(), cx);
        });
        settle(cx, &extensions).await;
        let original = cx.read(|cx| region.read(cx).view_id().unwrap());
        let source = path.join("app/init.luau");
        for broken in [
            "this is invalid Luau".to_string(),
            SCRIPT.replace(
                "init = function() end",
                "init = function() error('init') end",
            ),
            SCRIPT.replace("return { build", "error('createView') return { build"),
            SCRIPT.replace("return ui.text(\"Ready\")", "error('first build')"),
        ] {
            fs::write(&source, broken).unwrap();
            extensions.update(cx, |state, cx| state.reload_region(&region, cx));
            settle(cx, &extensions).await;
            cx.read(|cx| {
                assert!(extensions.read(cx).error(id).is_some());
                assert_eq!(region.read(cx).view_id(), Some(original));
            });
        }
        fs::write(path.join("extension.toml"), "[").unwrap();
        extensions.update(cx, |state, cx| {
            state.scan();
            state.reload(id, cx);
        });
        settle(cx, &extensions).await;
        assert_eq!(cx.read(|cx| region.read(cx).view_id()), Some(original));

        // Repair the manifest and select a different module without a scan.
        fs::create_dir(path.join("new")).unwrap();
        fs::write(path.join("new/init.luau"), SCRIPT).unwrap();
        fs::write(
            path.join("extension.toml"),
            "name = 'Fixed'\n[app]\npath = 'new'",
        )
        .unwrap();
        extensions.update(cx, |state, cx| state.reload(id, cx));
        settle(cx, &extensions).await;
        cx.read(|cx| {
            let state = extensions.read(cx);
            assert!(state.error(id).is_none());
            assert_eq!(state.entry(id).unwrap().name, "Fixed");
            assert_ne!(region.read(cx).view_id().unwrap(), original);
        });
        extensions.update(cx, |state, cx| state.unload(id, cx));
        cx.read(|cx| {
            assert!(region.read(cx).view_id().is_none());
            assert!(extensions.read(cx).entry(id).is_some());
        });
    }

    #[gpui::test]
    async fn loads_are_independent_and_scanning_preserves_running_apps(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempdir().unwrap();
        let first = write_app(dir.path(), "one");
        write_app(dir.path(), "two");
        let extensions =
            cx.new(|_| Extensions::new(Theme::default(), [("Global", dir.path().into())]));
        let left = cx.new(|_| Region::default());
        let right = cx.new(|_| Region::default());
        let ids = cx.read(|cx| {
            extensions
                .read(cx)
                .entries()
                .map(|(_, id, _)| id)
                .collect::<Vec<_>>()
        });
        let [a, b] = ids[..] else {
            panic!("expected two apps")
        };
        extensions.update(cx, |state, cx| {
            state.load(a, left.clone(), cx);
            state.load(b, right.clone(), cx);
        });
        settle(cx, &extensions).await;
        let original = cx.read(|cx| right.read(cx).view_id().unwrap());
        fs::remove_file(first.join("extension.toml")).unwrap();
        extensions.update(cx, |state, cx| {
            state.scan();
            assert_eq!(state.missing().next().unwrap().0, a);
            assert!(state.is_loaded(a));
            state.unload(a, cx);
            assert_eq!(right.read(cx).view_id(), Some(original));
            state.reload(b, cx);
            state.unload(b, cx);
        });
        settle(cx, &extensions).await;
        cx.read(|cx| {
            assert!(left.read(cx).view_id().is_none());
            assert!(right.read(cx).view_id().is_none());
            assert!(!extensions.read(cx).is_loaded(b));
        });
    }
}
