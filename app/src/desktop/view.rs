use std::env;
use std::path::PathBuf;

use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div};
use lightforest_ui::gestures::drag::DragHandle;
use lightforest_ui::layout::row;
use lightforest_ui::theme::Theme;
use lightforest_workspace::layout::{Direction, Layout, RegionId};
use lightforest_workspace::sidebar::sidebar;
use lightforest_workspace::space::{Space, space};

use super::navigation::Navigation;
use crate::extensions::Extensions;
use crate::region::Region;

pub struct Desktop {
    theme: Theme,
    navigation: Navigation,
    drags: DragHandle,
    space: Entity<Space>,
    regions: [(RegionId, Entity<Region>); 2],
    extensions: Option<Entity<Extensions>>,
}

impl Desktop {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = Theme::default();
        let [left, right] = [RegionId(1), RegionId(2)];
        let layout = Layout::split(left, Direction::Right, right);
        let regions = [left, right].map(|id| (id, cx.new(|_| Region::default())));
        let extensions = env::var_os("LIGHTFOREST_EXTENSION").and_then(|path| {
            let targets = regions
                .iter()
                .map(|(_, region)| region.downgrade())
                .collect();
            Extensions::install(PathBuf::from(path), theme, targets, cx)
                .inspect_err(|error| {
                    eprintln!("Could not start extension host. {error:#}");
                })
                .ok()
        });
        if let Some(extensions) = &extensions {
            cx.observe(extensions, |_, _, cx| cx.notify()).detach();
        }
        Self {
            theme,
            navigation: Navigation::default(),
            drags: DragHandle::new(cx),
            space: Space::new(layout, window, cx),
            regions,
            extensions,
        }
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
                self.navigation.drawer(
                    &self.theme,
                    self.extensions.as_ref().map(|ext| ext.read(cx)),
                )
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
