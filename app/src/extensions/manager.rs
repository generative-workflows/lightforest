use std::collections::HashMap;
use std::env;
use std::path::PathBuf;

use anyhow::{Context as _, Result};
use gpui::{AsyncApp, AsyncWindowContext, Context, Entity, EntityId, Task};
use lightforest_app_host::{AppHost, AppInstance, View, ViewInfo};
use lightforest_extension::Extension;
use lightforest_ui::theme::Theme;

use super::registry::{ExtensionEntry, ExtensionId, Registry};
use crate::region::Region;

struct Loaded {
    name: String,
    instance: AppInstance,
    _frames: Task<()>,
}

struct Mount {
    owner: ExtensionId,
    view: String,
    region: Entity<Region>,
}

struct Opening {
    owner: ExtensionId,
    _task: Task<()>,
}

pub struct Extensions {
    theme: Theme,
    host: Result<AppHost>,
    registries: Vec<(&'static str, Registry)>,
    loaded: HashMap<ExtensionId, Loaded>,
    pending: HashMap<ExtensionId, Task<()>>,
    window: AsyncWindowContext,
    mounted: HashMap<EntityId, Mount>,
    opening: HashMap<EntityId, Opening>,
    errors: HashMap<ExtensionId, String>,
    scan_errors: Vec<String>,
}

impl Extensions {
    pub fn discover(theme: Theme, window: AsyncWindowContext) -> Self {
        let workspace = env::current_dir()
            .ok()
            .map(|path| ("Workspace", path.join(".lightforest/extensions")));
        let global = dirs::data_dir().map(|path| ("Global", path.join("lightforest/extensions")));
        Self::new(theme, window, workspace.into_iter().chain(global))
    }

    pub fn new(
        theme: Theme,
        window: AsyncWindowContext,
        roots: impl IntoIterator<Item = (&'static str, PathBuf)>,
    ) -> Self {
        let mut extensions = Self {
            theme,
            host: AppHost::new(),
            registries: roots
                .into_iter()
                .map(|(scope, root)| (scope, Registry::new(root)))
                .collect(),
            loaded: HashMap::new(),
            pending: HashMap::new(),
            window,
            mounted: HashMap::new(),
            opening: HashMap::new(),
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

    pub fn views(&self, id: ExtensionId) -> &[ViewInfo] {
        self.loaded.get(&id).map_or(&[], |app| app.instance.views())
    }

    pub fn current(&self, region: &Entity<Region>) -> Option<(ExtensionId, &str)> {
        self.mounted
            .get(&region.entity_id())
            .map(|mount| (mount.owner, mount.view.as_str()))
    }

    pub fn load(&mut self, id: ExtensionId, cx: &mut Context<Self>) {
        if !self.is_loaded(id) {
            self.start(id, cx);
        }
    }

    pub fn open(
        &mut self,
        id: ExtensionId,
        view: &str,
        region: Entity<Region>,
        cx: &mut Context<Self>,
    ) {
        if self.is_loading(id) {
            return;
        }
        let Some(app) = self.loaded.get(&id) else {
            return;
        };
        let target = region.entity_id();
        let ready = app.instance.open_view(view, self.theme, cx);
        let view = view.to_owned();
        self.errors.remove(&id);
        let task = cx.spawn(async move |this, cx| {
            let result = ready.await;
            let _ = this.update(cx, |extensions, cx| {
                extensions.opening.remove(&target);
                match result {
                    Ok(entity) => {
                        if let Some(old) = extensions.mounted.insert(
                            target,
                            Mount {
                                owner: id,
                                view,
                                region: region.clone(),
                            },
                        ) {
                            // A pending reload must not reclaim a replaced mount.
                            extensions.pending.remove(&old.owner);
                        }
                        region.update(cx, |region, cx| region.mount(Some(entity), cx));
                    }
                    Err(error) => {
                        extensions.errors.insert(id, format!("{error:#}"));
                    }
                }
                cx.notify();
            });
        });
        // Another request for this region cancels the previous task.
        self.opening.insert(
            target,
            Opening {
                owner: id,
                _task: task,
            },
        );
        cx.notify();
    }

    pub fn close(&mut self, region: &Entity<Region>, cx: &mut Context<Self>) {
        self.opening.remove(&region.entity_id());
        if let Some(mount) = self.mounted.remove(&region.entity_id()) {
            self.pending.remove(&mount.owner);
            region.update(cx, |region, cx| region.mount(None, cx));
            cx.notify();
        }
    }

    pub fn reload(&mut self, id: ExtensionId, cx: &mut Context<Self>) {
        if self.is_loaded(id) {
            self.start(id, cx);
        }
    }

    pub fn reload_region(&mut self, region: &Entity<Region>, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.current(region) {
            self.reload(id, cx);
        }
    }

    pub fn unload(&mut self, id: ExtensionId, cx: &mut Context<Self>) {
        self.pending.remove(&id);
        self.errors.remove(&id);
        self.opening.retain(|_, opening| opening.owner != id);
        self.mounted.retain(|_, mount| {
            if mount.owner != id {
                return true;
            }
            mount.region.update(cx, |region, cx| region.mount(None, cx));
            false
        });
        self.loaded.remove(&id);
        cx.notify();
    }

    fn start(&mut self, id: ExtensionId, cx: &mut Context<Self>) {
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
        let mounts = self
            .mounted
            .values()
            .filter(|mount| mount.owner == id)
            .map(|mount| (mount.region.clone(), mount.view.clone()))
            .collect();
        self.opening.retain(|target, opening| {
            opening.owner != id
                && self
                    .mounted
                    .get(target)
                    .is_none_or(|mount| mount.owner != id)
        });
        self.errors.remove(&id);
        let task = cx.spawn(async move |this, cx| {
            let result = prepare(host, path, mounts, theme, cx).await;
            let _ = this.update(cx, |extensions, cx| {
                extensions.pending.remove(&id);
                match result {
                    Ok(Prepared {
                        name,
                        instance,
                        views,
                    }) => {
                        for (_, registry) in &mut extensions.registries {
                            registry.refresh_app(id, &name);
                        }
                        for (region, view) in views {
                            region.update(cx, |region, cx| region.mount(Some(view), cx));
                        }
                        let frames = instance.drive_frames(&extensions.window);
                        extensions.loaded.insert(
                            id,
                            Loaded {
                                name,
                                instance,
                                _frames: frames,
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
        self.pending.insert(id, task);
        cx.notify();
    }
}

struct Prepared {
    name: String,
    instance: AppInstance,
    views: Vec<(Entity<Region>, Entity<View>)>,
}

// Keep all previous mounts interactive until every replacement has built.
async fn prepare(
    host: AppHost,
    path: PathBuf,
    mounts: Vec<(Entity<Region>, String)>,
    theme: Theme,
    cx: &mut AsyncApp,
) -> Result<Prepared> {
    let package = cx
        .background_executor()
        .spawn(async move { Extension::open(&path) })
        .await?;
    let app = package.app.context("No application module declared")?;
    let instance = host.start(&app.path).await?;
    let mut views = Vec::with_capacity(mounts.len());
    for (region, id) in mounts {
        let view = cx.update(|cx| instance.open_view(&id, theme, cx)).await?;
        views.push((region, view));
    }
    Ok(Prepared {
        name: package.name,
        instance,
        views,
    })
}

#[cfg(test)]
mod integration {
    use std::fs;
    use std::path::Path;

    use gpui::{AppContext, TestAppContext};
    use tempfile::tempdir;

    use super::*;

    fn window(cx: &mut TestAppContext) -> AsyncWindowContext {
        cx.add_window(|_, _| Region::default())
            .update(cx, |_, window, cx| window.to_async(cx))
            .unwrap()
    }

    const SCRIPT: &str = r#"
        local ui = require("@app/ui")
        local app = require("@app/runtime")
        local function create()
            return { build = function() return ui.text("Ready") end }
        end
        local function init()
            app.registerView { id = "first", name = "First", create = create }
            app.registerView { id = "second", name = "Second", create = create }
        end
        return { init = init }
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
        cx.condition(extensions, |state, _| {
            state.pending.is_empty() && state.opening.is_empty()
        })
        .await;
    }

    #[gpui::test]
    async fn reload_commits_only_after_the_first_build(cx: &mut TestAppContext) {
        // Luau workers wake GPUI from their own OS threads.
        cx.executor().allow_parking();
        let dir = tempdir().unwrap();
        let path = write_app(dir.path(), "one");
        let window = window(cx);
        let extensions = cx
            .new(|_| Extensions::new(Theme::default(), window, [("Workspace", dir.path().into())]));
        let region = cx.new(|_| Region::default());
        let id = cx.read(|cx| extensions.read(cx).entries().next().unwrap().1);
        extensions.update(cx, |state, cx| {
            assert!(!state.is_loaded(id));
            state.load(id, cx);
        });
        settle(cx, &extensions).await;
        assert!(cx.read(|cx| region.read(cx).view_id().is_none()));
        let other = cx.new(|_| Region::default());
        extensions.update(cx, |state, cx| {
            state.open(id, "first", region.clone(), cx);
            state.open(id, "second", other.clone(), cx);
        });
        settle(cx, &extensions).await;
        let original = cx.read(|cx| region.read(cx).view_id().unwrap());
        let second = cx.read(|cx| other.read(cx).view_id().unwrap());
        let source = path.join("app/init.luau");
        for broken in [
            "this is invalid Luau".to_string(),
            SCRIPT.replace("function init()", "function init() error('init')"),
            SCRIPT.replace("id = \"second\"", "id = \"removed\""),
            SCRIPT.replace("return { build", "error('factory') return { build"),
            SCRIPT.replace("return ui.text(\"Ready\")", "error('first build')"),
        ] {
            fs::write(&source, broken).unwrap();
            extensions.update(cx, |state, cx| state.reload_region(&region, cx));
            settle(cx, &extensions).await;
            cx.read(|cx| {
                assert!(extensions.read(cx).error(id).is_some());
                assert_eq!(region.read(cx).view_id(), Some(original));
                assert_eq!(other.read(cx).view_id(), Some(second));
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
            assert_ne!(other.read(cx).view_id().unwrap(), second);
        });
        extensions.update(cx, |state, cx| state.close(&region, cx));
        cx.read(|cx| {
            assert!(extensions.read(cx).is_loaded(id));
            assert!(region.read(cx).view_id().is_none());
            assert!(other.read(cx).view_id().is_some());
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
        let window = window(cx);
        let extensions =
            cx.new(|_| Extensions::new(Theme::default(), window, [("Global", dir.path().into())]));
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
            state.load(a, cx);
            state.load(b, cx);
        });
        settle(cx, &extensions).await;
        extensions.update(cx, |state, cx| {
            state.open(a, "first", left.clone(), cx);
            state.open(b, "first", right.clone(), cx);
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
