use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::Result;
use gpui::{App, AppContext, Context, Entity, KeyBinding, Task, WeakEntity, actions};
use lightforest_extension::{Extension, ExtensionHost};
use lightforest_ui::theme::Theme;

use crate::region::Region;

actions!(lightforest, [ReloadExtension]);

/// The app decides which module owns each mounted region. For now the demo
/// uses its source directory as identity and mounts a view in each region.
pub struct Extensions {
    host: Rc<ExtensionHost>,
    theme: Theme,
    running: BTreeMap<PathBuf, Extension>,
    pending: Option<Task<()>>,
}

impl Extensions {
    pub fn install(
        path: PathBuf,
        theme: Theme,
        regions: Vec<WeakEntity<Region>>,
        cx: &mut App,
    ) -> Result<Entity<Self>> {
        let host = Rc::new(ExtensionHost::new()?);
        let extensions = cx.new(|cx| {
            let mut extensions = Self {
                host,
                theme,
                running: BTreeMap::new(),
                pending: None,
            };
            extensions.load(path.clone(), regions.clone(), cx);
            extensions
        });
        let weak = extensions.downgrade();
        cx.bind_keys([KeyBinding::new("ctrl-r", ReloadExtension, None)]);
        cx.on_action(move |_: &ReloadExtension, cx| {
            let _ = weak.update(cx, |extensions, cx| {
                extensions.load(path.clone(), regions.clone(), cx)
            });
        });
        Ok(extensions)
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.running.keys().map(PathBuf::as_path)
    }

    fn load(&mut self, path: PathBuf, regions: Vec<WeakEntity<Region>>, cx: &mut Context<Self>) {
        let host = self.host.clone();
        self.pending = Some(cx.spawn(async move |extensions, cx| {
            let result = host.start(&path).await.and_then(|extension| {
                extensions.update(cx, |extensions, cx| {
                    mount_views(&extension, extensions.theme, &regions, cx)?;
                    extensions.running.insert(path.clone(), extension);
                    cx.notify();
                    Ok(())
                })?
            });
            if let Err(error) = result {
                eprintln!("Could not load extension {}. {error:#}", path.display());
            }
        }));
    }
}

fn mount_views(
    extension: &Extension,
    theme: Theme,
    regions: &[WeakEntity<Region>],
    cx: &mut App,
) -> Result<()> {
    // Queue every request before replacing any mounted view.
    let mut mounts = Vec::new();
    for region in regions.iter().filter_map(WeakEntity::upgrade) {
        mounts.push((region, extension.create_view(theme, cx)?));
    }
    for (region, view) in mounts {
        region.update(cx, |region, cx| region.mount(view, cx));
    }
    Ok(())
}
