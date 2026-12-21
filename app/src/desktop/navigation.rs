use std::rc::Rc;

use gpui::{
    App, Bounds, Div, Entity, InteractiveElement, MouseButton, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, rgb,
};
use lightforest_ui::components::caption;
use lightforest_ui::icons::{Lightforest, Tabler, icon};
use lightforest_ui::layout::{column, observe_layout, row};
use lightforest_ui::theme::Theme;
use lightforest_workspace::sidebar::{Sidebar, rail_item};

use super::shortcuts::Command;
use super::workspaces::Workspaces;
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

pub fn workspace_rail(
    theme: &Theme,
    spaces: &Workspaces,
    select: impl Fn(&Command, &mut Window, &mut App) + 'static,
    measured: impl Fn(&(usize, Bounds<Pixels>), &mut Window, &mut App) + 'static,
) -> Div {
    let select = Rc::new(select);
    let measured = Rc::new(measured);
    let numbers = spaces.layouts().iter().enumerate().map(|(i, layout)| {
        let current = i == spaces.active();
        let occupied = layout.focused().is_some();
        let ink = if current {
            theme.accent
        } else if occupied {
            theme.foreground
        } else {
            theme.muted
        };
        let number = caption(theme, (i + 1).to_string())
            .text_size(px(12.))
            .text_color(ink);
        let choose = select.clone();
        let cell = rail_item(theme, ("workspace", i), current, number)
            .flex_1()
            .max_h(px(36.))
            .min_h_0()
            .overflow_hidden()
            .when(occupied, |cell| {
                cell.child(
                    div()
                        .absolute()
                        .right(px(6.))
                        .size(px(3.))
                        .rounded_full()
                        .bg(ink),
                )
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let command = if event.modifiers.shift {
                    Command::Send(i)
                } else {
                    Command::Switch(i)
                };
                choose(&command, window, cx)
            });
        // Use the painted cells for drop targets even at fractional scale.
        let measured = measured.clone();
        observe_layout(
            cell,
            move |b| (i, b),
            move |value, w, cx| measured(value, w, cx),
        )
    });
    let action = |id: &'static str, glyph: gpui::Svg, command: Command, enabled: bool| {
        let choose = select.clone();
        rail_item(theme, id, false, glyph.text_color(theme.foreground))
            .h(px(36.))
            .when(!enabled, |el| el.opacity(0.35).cursor_default())
            .when(enabled, |el| {
                el.on_click(move |_, w, cx| choose(&command, w, cx))
            })
    };
    column()
        .flex_1()
        .min_h_0()
        .child(div().h(px(1.)).flex_none().bg(rgb(0x323232)).my(theme.gap))
        .child(column().flex_1().min_h_0().children(numbers))
        .child(action(
            "undo-layout",
            icon(Lightforest::Undo),
            Command::Undo,
            spaces.can_undo(),
        ))
        .child(action(
            "workspace-overview",
            icon(Tabler::Grid),
            Command::Overview,
            true,
        ))
        .child(action(
            "workspace-help",
            icon(Tabler::Info),
            Command::Help,
            true,
        ))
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
