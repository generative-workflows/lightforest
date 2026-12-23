use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context as _, Result};
use gpui::{AsyncApp, AsyncWindowContext, Context, Entity, EntityId, Task};
use lightforest_app_host::{AppInstance, View, ViewInfo};
use lightforest_compute::jobs::Registration;
use lightforest_ui::theme::Theme;

use super::host::{Host, Started};
use super::registry::{ExtensionEntry, ExtensionId, Registry};
use crate::Directories;
use crate::region::Region;

struct Loaded {
    name: String,
    app: Option<RunningApp>,
    compute: Option<Registration>,
}

struct RunningApp {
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
    host: Result<Host>,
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
    pub fn new(
        theme: Theme,
        window: AsyncWindowContext,
        project: Option<&Directories>,
        global: Option<&Directories>,
    ) -> Self {
        let mut extensions = Self {
            theme,
            host: Host::new(project, global),
            registries: [("Project", project), ("Global", global)]
                .into_iter()
                .filter_map(|(scope, dirs)| Some((scope, Registry::new(dirs?.extensions.clone()))))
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
        self.loaded
            .get(&id)
            .and_then(|loaded| loaded.app.as_ref())
            .map_or(&[], |app| app.instance.views())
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
        let Some(app) = self.loaded.get(&id).and_then(|loaded| loaded.app.as_ref()) else {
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
        let previous = self
            .loaded
            .get(&id)
            .and_then(|loaded| loaded.compute.clone());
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
            let result = prepare(host, path, previous, mounts, theme, cx).await;
            let _ = this.update(cx, |extensions, cx| {
                extensions.pending.remove(&id);
                match result {
                    Ok(Prepared {
                        started: Started { name, app, compute },
                        views,
                    }) => {
                        for (_, registry) in &mut extensions.registries {
                            registry.refresh(id, &name);
                        }
                        for (region, view) in views {
                            region.update(cx, |region, cx| region.mount(Some(view), cx));
                        }
                        let app = app.map(|instance| RunningApp {
                            _frames: instance.drive_frames(&extensions.window),
                            instance,
                        });
                        extensions.loaded.insert(id, Loaded { name, app, compute });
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
    started: Started,
    views: Vec<(Entity<Region>, Entity<View>)>,
}

// Keep all previous mounts interactive until every replacement has built.
async fn prepare(
    host: Host,
    path: PathBuf,
    previous: Option<Registration>,
    mounts: Vec<(Entity<Region>, String)>,
    theme: Theme,
    cx: &mut AsyncApp,
) -> Result<Prepared> {
    let started = cx
        .background_executor()
        .spawn(async move { host.start(&path, previous.as_ref()).await })
        .await?;
    let mut views = Vec::with_capacity(mounts.len());
    for (region, id) in mounts {
        let instance = started
            .app
            .as_ref()
            .context("The replacement has no app module")?;
        let view = cx.update(|cx| instance.open_view(&id, theme, cx)).await?;
        views.push((region, view));
    }
    Ok(Prepared { started, views })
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
    async fn combined_extension_can_choose_a_model_for_a_job(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let root = tempdir().unwrap();
        let project = Directories::new(root.path().join("project"));
        let global = Directories::new(root.path().join("global"));
        for (dirs, content) in [(&project, "local"), (&global, "shared")] {
            fs::create_dir_all(&dirs.models).unwrap();
            fs::write(dirs.models.join("weights"), content).unwrap();
        }
        let path = write_app(&project.extensions, "measure");
        fs::write(
            path.join("extension.toml"),
            "[app]\npath = 'app'\n[compute]\npath = 'worker'",
        )
        .unwrap();
        fs::create_dir(path.join("worker")).unwrap();
        fs::write(
            path.join("worker/init.luau"),
            r#"
            local fs = require("@std/fs")
            local tensor = require("@compute/tensor")
            return { init = function(config)
                assert(#fs.list("/") == 0)
                assert(buffer.tostring(config.weights:read()) == "shared")
                return function(input)
                    local x = tensor.fromTable({input.value}, "f32", "cpu")
                    return { result = buffer.readf32(x:toBuffer(), 0) }
                end
            end }
        "#,
        )
        .unwrap();
        fs::write(
            path.join("app/init.luau"),
            r#"
            local fs = require("@std/fs")
            local jobs = require("@compute/jobs")
            return { init = function()
                assert(jobs.discover().measure)
                local roots = fs.list("/")
                table.sort(roots)
                assert(table.concat(roots, ",") == "global-models,project-models")
                assert(buffer.tostring(fs.open("/project-models/weights"):read()) == "local")
                assert(not pcall(fs.open, "/global-models/weights", "w"))
                local job = jobs.submit("measure", {
                    config = {weights = fs.open("/global-models/weights")},
                    input = {value = 42},
                })
                assert(job:await().result == 42)
            end }
        "#,
        )
        .unwrap();
        let window = window(cx);
        let extensions =
            cx.new(|_| Extensions::new(Theme::default(), window, Some(&project), Some(&global)));
        let id = cx.read(|cx| extensions.read(cx).entries().next().unwrap().1);
        extensions.update(cx, |state, cx| state.load(id, cx));
        settle(cx, &extensions).await;
        cx.read(|cx| {
            let state = extensions.read(cx);
            assert!(state.is_loaded(id), "{:?}", state.error(id));
        });
    }

    #[gpui::test]
    async fn compute_only_extensions_follow_load_reload_and_unload(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let root = tempdir().unwrap();
        let project = Directories::new(root.path().join("project"));
        let global = Directories::new(root.path().join("global"));
        for dirs in [&project, &global] {
            let worker = dirs.extensions.join("scale");
            fs::create_dir_all(&worker).unwrap();
            fs::write(worker.join("extension.toml"), "[compute]\npath = '.'").unwrap();
            fs::write(
                worker.join("init.luau"),
                "return {name = 'First', run = function() return {} end}",
            )
            .unwrap();
        }
        let observer = write_app(&project.extensions, "observer");
        let window = window(cx);
        let extensions =
            cx.new(|_| Extensions::new(Theme::default(), window, Some(&project), Some(&global)));
        let [app, worker, duplicate] = cx.read(|cx| {
            let mut entries = extensions.read(cx).entries();
            std::array::from_fn(|_| entries.next().unwrap().1)
        });
        let check = |expected: &str| {
            fs::write(
                observer.join("app/init.luau"),
                format!(
                    r#"
                local jobs = require("@compute/jobs")
                return {{ init = function()
                    local op = jobs.discover().scale
                    assert((op and op.name) == {expected})
                end }}
            "#
                ),
            )
            .unwrap();
        };
        check("nil");
        extensions.update(cx, |state, cx| state.load(app, cx));
        settle(cx, &extensions).await;
        extensions.update(cx, |state, cx| {
            assert!(state.is_loaded(app), "{:?}", state.error(app));
            state.load(worker, cx);
        });
        settle(cx, &extensions).await;
        extensions.update(cx, |state, cx| {
            assert!(state.is_loaded(worker) && state.views(worker).is_empty());
            state.load(duplicate, cx);
        });
        settle(cx, &extensions).await;
        extensions.update(cx, |state, cx| {
            assert!(state.error(duplicate).is_some());
            check("'First'");
            state.reload(app, cx);
        });
        settle(cx, &extensions).await;
        let path = project.extensions.join("scale");
        fs::write(
            path.join("init.luau"),
            "return {name = 'Second', run = function() return {} end}",
        )
        .unwrap();
        fs::write(
            path.join("extension.toml"),
            "[compute]\npath = '.'\n[app]\npath = '.'",
        )
        .unwrap();
        extensions.update(cx, |state, cx| {
            assert!(state.error(app).is_none(), "{:?}", state.error(app));
            state.reload(worker, cx);
        });
        settle(cx, &extensions).await;
        extensions.update(cx, |state, cx| {
            assert!(state.error(worker).is_some());
            state.reload(app, cx);
        });
        settle(cx, &extensions).await;
        fs::write(path.join("extension.toml"), "[compute]\npath = '.'").unwrap();
        extensions.update(cx, |state, cx| {
            assert!(state.error(app).is_none(), "{:?}", state.error(app));
            state.reload(worker, cx);
        });
        settle(cx, &extensions).await;
        check("'Second'");
        extensions.update(cx, |state, cx| state.reload(app, cx));
        settle(cx, &extensions).await;
        check("nil");
        extensions.update(cx, |state, cx| {
            assert!(state.error(app).is_none(), "{:?}", state.error(app));
            state.unload(worker, cx);
            state.reload(app, cx);
        });
        settle(cx, &extensions).await;
        cx.read(|cx| assert!(extensions.read(cx).error(app).is_none()));
    }

    #[gpui::test]
    async fn reload_commits_only_after_the_first_build(cx: &mut TestAppContext) {
        // Luau workers wake GPUI from their own OS threads.
        cx.executor().allow_parking();
        let dir = tempdir().unwrap();
        let path = write_app(dir.path(), "one");
        let window = window(cx);
        let extensions = cx.new(|_| {
            Extensions::new(
                Theme::default(),
                window,
                Some(&Directories {
                    extensions: dir.path().into(),
                    models: dir.path().join("models"),
                }),
                None,
            )
        });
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
        let extensions = cx.new(|_| {
            Extensions::new(
                Theme::default(),
                window,
                None,
                Some(&Directories {
                    extensions: dir.path().into(),
                    models: dir.path().join("models"),
                }),
            )
        });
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
