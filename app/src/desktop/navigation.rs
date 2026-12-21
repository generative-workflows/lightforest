use gpui::{
    App, Div, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px, rgb,
};
use lightforest_ui::components::label;
use lightforest_ui::icons::{Lightforest, icon};
use lightforest_ui::layout::{column, row};
use lightforest_ui::theme::Theme;
use lightforest_workspace::sidebar::{Sidebar, rail_item};

use crate::extensions::Extensions;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Extensions,
}

#[derive(Default)]
pub struct Navigation {
    pub sidebar: Sidebar,
    pub tool: Tool,
}

impl Navigation {
    pub fn select(&mut self, tool: Tool) {
        if self.tool == tool {
            self.sidebar.toggle();
        } else {
            self.tool = tool;
            self.sidebar.open();
        }
    }

    fn active(&self) -> Option<Tool> {
        self.sidebar.is_open().then_some(self.tool)
    }

    pub fn rail(
        &self,
        theme: &Theme,
        select: impl Fn(&Tool, &mut Window, &mut App) + 'static,
    ) -> Div {
        let active = self.active() == Some(Tool::Extensions);
        let scale = theme.control_height / px(32.);
        let extensions = icon(Lightforest::Extensions)
            .size(px(20. * scale))
            .text_color(if active {
                theme.foreground
            } else {
                theme.muted
            });
        column()
            .size_full()
            .child(
                heading(theme).justify_center().child(
                    // The visible mark spans 18 of the SVG’s 24 units.
                    icon(Lightforest::Sigil)
                        .size(px(20. * scale * 24. / 18.))
                        .text_color(theme.accent),
                ),
            )
            .child(
                rail_item(theme, "extensions", active, extensions)
                    .h(px(36. * scale))
                    .on_click(move |_, window, cx| select(&Tool::Extensions, window, cx)),
            )
    }

    pub fn drawer(&self, theme: &Theme, extensions: Option<&Extensions>) -> Div {
        match self.tool {
            Tool::Extensions => extension_list(theme, extensions),
        }
    }
}

fn heading(theme: &Theme) -> Div {
    row()
        .h(theme.control_height * 1.5)
        .flex_none()
        .border_b_1()
        .border_color(rgb(0x323232))
}

fn extension_list(theme: &Theme, extensions: Option<&Extensions>) -> Div {
    let mut paths = extensions
        .into_iter()
        .flat_map(Extensions::paths)
        .peekable();
    let empty = paths.peek().is_none();
    let items = paths.map(|path| {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        row()
            .flex_none()
            .h(theme.control_height)
            .gap(theme.gap * 2.)
            .child(div().size(theme.gap * 1.5).rounded_full().bg(theme.accent))
            .child(label(theme, name).truncate())
    });
    column()
        .size_full()
        .child(
            heading(theme)
                .px(theme.gap * 4.)
                .child(label(theme, "Extensions").font_weight(FontWeight::SEMIBOLD)),
        )
        .child(
            column()
                .id("extension-list")
                .size_full()
                .overflow_scroll()
                .px(theme.gap * 4.)
                .py(theme.gap * 2.)
                .when(empty, |list| {
                    list.child(
                        label(theme, "No extensions loaded")
                            .text_color(theme.muted)
                            .py(theme.gap * 2.),
                    )
                })
                .children(items),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_the_drawer_clears_the_highlight_but_keeps_the_tool() {
        let mut nav = Navigation::default();
        assert!(nav.active().is_none());
        nav.select(Tool::Extensions);
        assert_eq!(nav.active(), Some(Tool::Extensions));
        nav.select(Tool::Extensions);
        assert!(nav.active().is_none());
        nav.sidebar.open();
        assert_eq!(nav.active(), Some(Tool::Extensions));
    }
}
