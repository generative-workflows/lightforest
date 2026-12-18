use std::env;
use std::path::PathBuf;

use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div};
use gpui_kit::component::dock::{DockArea, DockLayout, DockSkin, PanelStyle, panel_handle};

use crate::extensions::Extensions;
use crate::regions::{Region, Sidebar};

pub struct Workspace {
    sidebar: Entity<Sidebar>,
    dock: Entity<DockArea>,
    _extensions: Option<Entity<Extensions>>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sidebar = cx.new(|_| Sidebar);
        let (dock, skin) = DockSkin::dock_area("workspace", None, window, cx);
        skin.set_panel_style(PanelStyle::TabBar, cx);
        let source = env::var_os("LIGHTFOREST_EXTENSION").map(PathBuf::from);
        let titles = if source.is_some() {
            ["Extension A", "Extension B"]
        } else {
            ["Placeholder A", "Placeholder B"]
        };
        let mut layout = DockLayout::h_split();
        let mut regions = Vec::new();
        for title in titles {
            let panel = cx.new(|cx| Region::new(title, cx));
            regions.push(panel.downgrade());
            layout = layout.child(DockLayout::tabs().panel_view(panel_handle(panel), cx), None);
        }
        dock.update(cx, |dock, cx| dock.set_center(layout, window, cx));
        let extensions = source.and_then(|path| {
            Extensions::install(path, regions, cx)
                .inspect_err(|error| {
                    eprintln!("Could not start extension host. {error:#}");
                })
                .ok()
        });
        Self {
            sidebar,
            dock,
            _extensions: extensions,
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .size_full()
            .child(self.sidebar.clone())
            .child(div().flex_1().min_w_0().h_full().child(self.dock.clone()))
    }
}
