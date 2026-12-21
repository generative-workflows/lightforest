use std::rc::Rc;

use gpui::{
    App, Div, InteractiveElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px, relative, rgba,
};
use lightforest_ui::components::{caption, label, title};
use lightforest_ui::icons::{Tabler, icon};
use lightforest_ui::layout::{column, row};
use lightforest_ui::theme::Theme;
use lightforest_workspace::layout::Surface;

use super::shortcuts::Command;
use super::workspaces::{COUNT, Workspaces};

#[derive(Clone, Copy)]
pub enum Palette {
    Actions(usize),
    Overview(usize),
    Help,
}

type Choose = Rc<dyn Fn(&Command, &mut Window, &mut App)>;

const ACTIONS: &[(Command, &str, &str)] = &[
    (Command::Float, "Toggle floating", "V"),
    (Command::Fullscreen, "Toggle fullscreen", "F"),
    (Command::Split, "Rotate split", "J"),
    (Command::SwapSplit, "Swap split sides", "Shift J"),
    (Command::Balance, "Balance splits", "B"),
    (Command::TileAll, "Tile all regions", "T"),
    (Command::FloatAll, "Float all regions", "Shift T"),
    (Command::Center, "Center floating region", "Ctrl C"),
    (Command::Pseudo, "Toggle pseudotiling", "P"),
    (Command::Overview, "Workspace overview", "O"),
    (Command::Help, "Shortcuts", "/"),
];

const MODIFIER: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};

impl Palette {
    pub fn key(&mut self, key: &str) -> Option<Command> {
        if key == "escape" {
            return Some(Command::Dismiss);
        }
        let (selected, count, columns) = match self {
            Self::Help => return (key == "enter").then_some(Command::Dismiss),
            Self::Actions(i) if key == "enter" => return Some(ACTIONS[*i].0),
            Self::Actions(i) => (i, ACTIONS.len(), 1),
            Self::Overview(i) => {
                if let Ok(n @ 1..=COUNT) = key.parse::<usize>() {
                    return Some(Command::Switch(n - 1));
                }
                if key == "enter" {
                    return Some(Command::Switch(*i));
                }
                (i, COUNT, 3)
            }
        };
        let step = match key {
            "up" => count - columns,
            "down" => columns,
            "left" => count - 1,
            "right" => 1,
            _ => return None,
        };
        *selected = (*selected + step) % count;
        None
    }

    pub fn render(
        self,
        ui: Theme,
        spaces: &Workspaces,
        surface: Surface,
        choose: impl Fn(&Command, &mut Window, &mut App) + 'static,
    ) -> Div {
        let choose: Choose = Rc::new(choose);
        let (heading, width, body) = match self {
            Self::Actions(i) => ("Region actions", 328., actions(ui, i, &choose)),
            Self::Overview(i) => (
                "Workspaces",
                672.,
                overview(ui, spaces, surface, i, &choose),
            ),
            Self::Help => ("Shortcuts", 672., help(ui)),
        };
        let close = choose.clone();
        let header = row()
            .flex_none()
            .pl(ui.gap * 3.)
            .h(px(36.))
            .border_b_1()
            .border_color(ui.fill)
            .child(title(&ui, heading).flex_1())
            .child(
                row()
                    .id("dismiss")
                    .size(ui.control_height)
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(ui.fill))
                    .child(icon(Tabler::Close).text_color(ui.foreground))
                    .on_click(move |_, w, cx| close(&Command::Dismiss, w, cx)),
            );
        let panel = column()
            .occlude()
            .w(px(width))
            .max_w_full()
            .max_h_full()
            .rounded(ui.radius * 2.)
            .bg(ui.surface)
            .border_1()
            .border_color(ui.border)
            .overflow_hidden()
            .shadow_lg()
            .child(header)
            .child(
                column()
                    .id(heading)
                    .overflow_y_scroll()
                    .child(body.flex_none()),
            );
        column()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .p(ui.gap * 2.)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(rgba(0x0a0a0ab0))
                    .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                        cx.stop_propagation();
                        choose(&Command::Dismiss, w, cx);
                    }),
            )
            .child(panel)
    }
}

fn actions(ui: Theme, selected: usize, choose: &Choose) -> Div {
    column()
        .py(ui.gap)
        .children(ACTIONS.iter().enumerate().map(|(i, &(cmd, name, key))| {
            let choose = choose.clone();
            row()
                .id(("region-action", i))
                .h(ui.control_height)
                .px(ui.gap * 3.)
                .cursor_pointer()
                .when(i == selected, |r| {
                    r.bg(ui.selected).border_l_2().border_color(ui.accent)
                })
                .hover(|s| s.bg(ui.control.blend(ui.hover)))
                .child(label(&ui, name).flex_1().truncate())
                .child(caption(&ui, format!("{MODIFIER} {key}")))
                .on_click(move |_, w, cx| choose(&cmd, w, cx))
        }))
}

fn help(ui: Theme) -> Div {
    let other = [
        ("Focus neighbor", "Arrows"),
        ("Move region", "Shift Arrows"),
        ("Resize region", "Ctrl Arrows"),
        ("Cycle regions", "Backtick"),
        ("Switch workspace", "1–9"),
        ("Move and follow", "Shift 1–9"),
        ("Move without following", "Ctrl 1–9"),
        ("Cycle workspaces", "[  ]"),
        ("Send and follow", "Shift Wheel"),
        ("Move region", "Drag"),
        ("Float and resize", "Shift Drag"),
    ];
    let line = |name: &'static str, key: &'static str| {
        row()
            .h(px(25.))
            .gap(ui.gap)
            .child(label(&ui, name).truncate().flex_1())
            .child(caption(&ui, key))
    };
    let intro = if cfg!(target_os = "macos") {
        "Hold Option for these shortcuts"
    } else {
        "Hold Alt or Super for these shortcuts"
    };
    let undo = if cfg!(target_os = "macos") {
        "⌘ Z"
    } else {
        "Ctrl Z"
    };
    column()
        .p(ui.gap * 3.)
        .gap(ui.gap * 2.)
        .child(label(&ui, intro).text_color(ui.accent))
        .child(
            row()
                .flex_wrap()
                .gap_x(ui.gap * 6.)
                .child(
                    column()
                        .flex_1()
                        .min_w(px(240.))
                        .children(ACTIONS.iter().map(|&(_, name, key)| line(name, key))),
                )
                .child(
                    column()
                        .flex_1()
                        .min_w(px(240.))
                        .children(other.map(|(name, key)| line(name, key))),
                ),
        )
        .child(
            caption(
                &ui,
                "Drag the dotted grip to move. Drag an edge or corner to resize. Double-click the grip to maximize.",
            )
            .whitespace_normal(),
        )
        .child(
            caption(
                &ui,
                "While moving, hold Shift to stay floating. Ctrl skips alignment and fitting. Esc cancels.",
            )
            .whitespace_normal(),
        )
        .child(
            caption(
                &ui,
                "Drag a region onto a number or Shift-click a number to move and follow.",
            )
            .whitespace_normal(),
        )
        .child(
            caption(
                &ui,
                format!("{undo} to undo layout · Add Shift to redo"),
            )
            .whitespace_normal(),
        )
}

fn overview(
    ui: Theme,
    spaces: &Workspaces,
    surface: Surface,
    selected: usize,
    choose: &Choose,
) -> Div {
    let gap = ui.gap * 2.;
    let tile = |i: usize| {
        let choose = choose.clone();
        let current = i == spaces.active();
        let area = surface.bounds;
        // Miniatures share solved rectangles with the workspace. No duplicate views.
        let regions = spaces.layouts()[i]
            .frames(surface)
            .into_iter()
            .map(|(id, r)| {
                let width = area.w.max(1.);
                let height = area.h.max(1.);
                row()
                    .absolute()
                    .left(relative(r.x / width))
                    .top(relative(r.y / height))
                    .w(relative(r.w / width))
                    .h(relative(r.h / height))
                    .bg(ui.control)
                    .border_1()
                    .border_color(ui.border)
                    .rounded(ui.radius)
                    .justify_center()
                    .overflow_hidden()
                    .child(caption(&ui, format!("Region {}", id.0)))
            });
        column()
            .id(("workspace-preview", i))
            .flex_1()
            .h(px(120.))
            .rounded(ui.radius)
            .bg(ui.control)
            .border_1()
            .overflow_hidden()
            .border_color(if i == selected { ui.accent } else { ui.fill })
            .cursor_pointer()
            .hover(|s| s.border_color(ui.foreground))
            .child(
                row()
                    .h(px(24.))
                    .px(ui.gap * 1.5)
                    .child(
                        caption(&ui, (i + 1).to_string())
                            .text_color(ui.foreground)
                            .flex_1(),
                    )
                    .when(current, |r| {
                        r.child(caption(&ui, "Current").text_color(ui.accent))
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .overflow_hidden()
                    .bg(ui.canvas)
                    .children(regions),
            )
            .on_click(move |_, w, cx| choose(&Command::Switch(i), w, cx))
    };
    column()
        .gap(gap)
        .p(gap)
        .children((0..3).map(|j| row().gap(gap).children((3 * j..3 * j + 3).map(tile))))
}
