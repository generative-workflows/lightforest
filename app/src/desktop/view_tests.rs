use std::fs;

use gpui::TestAppContext;
use tempfile::tempdir;

use super::Desktop;
use crate::{Directories, Project};

#[gpui::test]
fn windows_discover_global_extensions_with_or_without_a_project(cx: &mut TestAppContext) {
    let folder = tempdir().unwrap();
    let data = tempdir().unwrap();
    for extension in [
        folder.path().join(".lightforest/extensions/example"),
        data.path().join("extensions/example"),
    ] {
        fs::create_dir_all(&extension).unwrap();
        fs::write(extension.join("extension.toml"), "").unwrap();
    }
    let mut scopes = |project| {
        let global = Directories::new(data.path());
        let (desktop, cx) =
            cx.add_window_view(|window, cx| Desktop::new(project, Some(global), window, cx));
        cx.read(|cx| {
            desktop
                .read(cx)
                .extensions
                .read(cx)
                .entries()
                .map(|(scope, _, _)| scope)
                .collect::<Vec<_>>()
        })
    };
    let project = Project::open(folder.path()).unwrap();
    assert_eq!(scopes(Some(project)), ["Project", "Global"]);
    assert_eq!(scopes(None), ["Global"]);
}

#[cfg(debug_assertions)]
#[gpui::test]
async fn drawer_loads_into_focus_and_ctrl_r_replaces_only_that_view(cx: &mut TestAppContext) {
    use gpui::{Modifiers, VisualTestContext};

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = cx.debug_bounds(selector).expect("expected visible control");
        cx.simulate_click(bounds.center(), Modifiers::default());
    }

    cx.executor().allow_parking();
    let root = tempdir().unwrap();
    let project = Project::open(root.path()).unwrap();
    let (desktop, cx) =
        cx.add_window_view(|window, cx| Desktop::new(Some(project), None, window, cx));
    let (focused, other) = desktop.update(cx, |desktop, cx| {
        desktop.navigation.sidebar.open();
        cx.notify();
        let focused = desktop.focused_region(cx).unwrap();
        let other = desktop
            .regions
            .iter()
            .find(|(_, region)| region != focused)
            .unwrap();
        (focused.clone(), other.1.clone())
    });
    let path = root.path().join(".lightforest/extensions/counter");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("extension.toml"), "[app]\npath = '.'").unwrap();
    fs::write(
        path.join("init.luau"),
        include_str!("../../../.lightforest/extensions/01-counter/app/init.luau"),
    )
    .unwrap();
    click(cx, "scan-extensions");
    click(cx, "load-counter");
    let extensions = cx.read(|cx| desktop.read(cx).extensions.clone());
    cx.condition(&extensions, |state, _| {
        state.entries().any(|(_, id, _)| state.is_loaded(id))
    })
    .await;
    assert!(cx.read(|cx| focused.read(cx).view_id().is_none()));
    click(cx, "open-counter");
    cx.condition(&focused, |region, _| region.view_id().is_some())
        .await;
    let original = cx.read(|cx| focused.read(cx).view_id().unwrap());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("ctrl-r");
    cx.condition(&focused, |region, _| {
        region.view_id().is_some_and(|id| id != original)
    })
    .await;
    assert!(cx.read(|cx| other.read(cx).view_id().is_none()));
    click(cx, "unload-extension");
    assert!(cx.read(|cx| focused.read(cx).view_id().is_none()));
}
