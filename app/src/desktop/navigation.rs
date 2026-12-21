use gpui::{App, Div, Entity, ParentElement, StatefulInteractiveElement, Styled, Window, px, rgb};
use lightforest_ui::icons::{Lightforest, icon};
use lightforest_ui::layout::{column, row};
use lightforest_ui::theme::Theme;
use lightforest_workspace::sidebar::{Sidebar, rail_item};

use crate::extensions::{self, Extensions};
use crate::region::Region;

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

    pub fn drawer(
        &self,
        theme: &Theme,
        extensions: &Entity<Extensions>,
        target: Option<&Entity<Region>>,
        cx: &App,
    ) -> Div {
        match self.tool {
            Tool::Extensions => extensions::drawer(theme, extensions, target, cx),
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
