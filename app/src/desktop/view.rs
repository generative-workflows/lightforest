use gpui::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Render, Styled, Window, actions, div,
};
use lightforest_ui::gestures::drag::DragHandle;
use lightforest_ui::layout::row;
use lightforest_ui::theme::Theme;
use lightforest_workspace::layout::{Direction, Layout, RegionId};
use lightforest_workspace::sidebar::sidebar;
use lightforest_workspace::space::{Space, space};

use super::navigation::Navigation;
use crate::extensions::Extensions;
use crate::region::Region;

actions!(lightforest, [ReloadExtension]);

pub struct Desktop {
    theme: Theme,
    navigation: Navigation,
    drags: DragHandle,
    space: Entity<Space>,
    regions: [(RegionId, Entity<Region>); 2],
    extensions: Entity<Extensions>,
    focus: FocusHandle,
}

impl Desktop {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = Theme::default();
        let [left, right] = [RegionId(1), RegionId(2)];
        let layout = Layout::split(left, Direction::Right, right);
        let regions = [left, right].map(|id| (id, cx.new(|_| Region::default())));
        let extensions = cx.new(|_| Extensions::discover(theme));
        cx.observe(&extensions, |_, _, cx| cx.notify()).detach();
        cx.bind_keys([KeyBinding::new("ctrl-r", ReloadExtension, None)]);
        let space = Space::new(layout, window, cx);
        cx.observe(&space, |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            theme,
            navigation: Navigation::default(),
            drags: DragHandle::new(cx),
            space,
            focus,
            regions,
            extensions,
        }
    }

    fn focused_region(&self, cx: &Context<Self>) -> Option<&Entity<Region>> {
        let focused = self.space.read(cx).layout().focused()?;
        self.regions
            .iter()
            .find(|(id, _)| *id == focused)
            .map(|(_, region)| region)
    }

    fn render_navigation(&self, cx: &Context<Self>) -> impl IntoElement {
        let rail = self.navigation.rail(
            &self.theme,
            cx.listener(|desktop, tool, _, cx| {
                desktop.navigation.select(*tool);
                cx.notify();
            }),
        );
        sidebar(
            &self.theme,
            self.navigation.sidebar,
            &self.drags,
            rail,
            || {
                self.navigation
                    .drawer(&self.theme, &self.extensions, self.focused_region(cx), cx)
            },
            cx.listener(|desktop, state, _, cx| {
                desktop.navigation.sidebar = *state;
                cx.notify();
            }),
        )
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        row()
            .track_focus(&self.focus)
            .on_action(cx.listener(|desktop, _: &ReloadExtension, _, cx| {
                if let Some(region) = desktop.focused_region(cx) {
                    desktop
                        .extensions
                        .update(cx, |ext, cx| ext.reload_region(region, cx));
                }
            }))
            .size_full()
            .bg(self.theme.canvas)
            .child(self.drags.tracker())
            .child(self.render_navigation(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(space(&self.space, &self.theme).regions(self.regions.clone())),
            )
    }
}

#[cfg(all(test, debug_assertions))]
#[gpui::test]
async fn drawer_loads_into_focus_and_ctrl_r_replaces_only_that_view(cx: &mut gpui::TestAppContext) {
    use std::fs;

    use gpui::{Modifiers, VisualTestContext};
    use tempfile::tempdir;

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = cx.debug_bounds(selector).expect("expected visible control");
        cx.simulate_click(bounds.center(), Modifiers::default());
    }

    cx.executor().allow_parking();
    let (desktop, cx) = cx.add_window_view(Desktop::new);
    let root = tempdir().unwrap();
    let (focused, other) = desktop.update(cx, |desktop, cx| {
        desktop.navigation.sidebar.open();
        desktop.extensions.update(cx, |ext, cx| {
            *ext = Extensions::new(desktop.theme, [("Workspace", root.path().into())]);
            cx.notify();
        });
        let focused = desktop.focused_region(cx).unwrap();
        let other = desktop
            .regions
            .iter()
            .find(|(_, region)| region != focused)
            .unwrap();
        (focused.clone(), other.1.clone())
    });
    let path = root.path().join("counter");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("extension.toml"), "[app]\npath = '.'").unwrap();
    fs::write(
        path.join("init.luau"),
        include_str!("../../../.lightforest/extensions/01-counter/app/init.luau"),
    )
    .unwrap();
    click(cx, "scan-extensions");
    click(cx, "load-counter");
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
