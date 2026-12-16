use gpui::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div,
};
use gpui_kit::component::dock::{DockArea, DockLayout, DockSkin, PanelStyle, panel_handle};

use crate::regions::{Placeholder, Sidebar};

pub struct Workspace {
    sidebar: Entity<Sidebar>,
    dock: Entity<DockArea>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sidebar = cx.new(|_| Sidebar);
        let (dock, skin) = DockSkin::dock_area("workspace", None, window, cx);
        skin.set_panel_style(PanelStyle::TabBar, cx);
        let layout = default_layout(cx);
        dock.update(cx, |dock, cx| dock.set_center(layout, window, cx));

        Self { sidebar, dock }
    }
}

fn default_layout(cx: &mut App) -> DockLayout {
    let mut layout = DockLayout::h_split();
    for title in ["Placeholder A", "Placeholder B"] {
        let panel = cx.new(|cx| Placeholder::new(title, cx));
        let tabs = DockLayout::tabs().panel_view(panel_handle(panel), cx);
        layout = layout.child(tabs, None);
    }
    layout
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
