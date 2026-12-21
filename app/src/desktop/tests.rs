use std::time::Duration;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use lightforest_ui::theme::Theme;

use super::Desktop;

fn desktop(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let (_, cx) = cx.add_window_view(|window, cx| Desktop::new(None, None, window, cx));
    draw(cx);
    cx
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.run_until_parked();
}

// The drawer and rail have their own chrome. Read only the region surfaces.
fn frames(cx: &mut VisualTestContext) -> Vec<(f32, f32, f32, f32)> {
    cx.executor().advance_clock(Duration::from_millis(150));
    draw(cx);
    cx.update(|w, _| {
        let scale = w.scale_factor();
        let mut frames: Vec<_> = w
            .painted_quads()
            .into_iter()
            .filter(|q| q.background == Theme::default().surface.into())
            .filter(|q| q.bounds.size.width.as_f32() / scale > 80.)
            .map(|q| {
                (
                    q.bounds.left().as_f32() / scale,
                    q.bounds.top().as_f32() / scale,
                    q.bounds.size.width.as_f32() / scale,
                    q.bounds.size.height.as_f32() / scale,
                )
            })
            .collect();
        frames.dedup();
        frames
    })
}

#[gpui::test]
fn undo_after_a_transfer_restores_both_workspaces_in_one_step(cx: &mut TestAppContext) {
    let cx = desktop(cx);
    let initial = frames(cx);
    assert_eq!(initial.len(), 2, "{initial:?}");
    cx.simulate_keystrokes("alt-shift-2");
    assert_eq!(frames(cx).len(), 1);
    cx.simulate_keystrokes("alt-1");
    assert_eq!(frames(cx).len(), 1);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    assert_eq!(frames(cx), initial);
    cx.simulate_keystrokes("alt-2");
    assert!(frames(cx).is_empty());
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-z"
    } else {
        "ctrl-shift-z"
    });
    assert_eq!(frames(cx).len(), 1);
}

#[gpui::test]
fn region_commands_and_divider_drag_each_undo_once(cx: &mut TestAppContext) {
    let cx = desktop(cx);
    let initial = frames(cx);
    cx.simulate_keystrokes("alt-j");
    let rotated = frames(cx);
    assert!(rotated[0].2 > initial[0].2);
    let middle = point(px(400.), px(rotated[1].1 - 2.));
    let end = middle + point(px(0.), px(56.));
    let keys = Modifiers::default();
    let button = MouseButton::Left;
    cx.simulate_mouse_down(middle, button, keys);
    for step in 1..=4 {
        cx.simulate_mouse_move(middle + point(px(0.), px(step as f32 * 14.)), button, keys);
        draw(cx);
    }
    cx.simulate_mouse_up(end, button, keys);
    assert_eq!(frames(cx)[0].3, rotated[0].3 + 56.);
    let undo = if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    };
    cx.simulate_keystrokes("alt-up");
    cx.simulate_keystrokes(undo);
    assert_eq!(frames(cx), rotated);
    cx.simulate_keystrokes(undo);
    assert_eq!(frames(cx), initial);
}

#[gpui::test]
fn dropping_on_a_number_follows_the_region_and_shift_click_can_bring_it_back(
    cx: &mut TestAppContext,
) {
    let cx = desktop(cx);
    let initial = frames(cx);
    let (x, y, width, _) = initial[0];
    let grip = point(px(x + width * 0.5), px(y + 6.));
    let number = |n| point(px(27.), px(112. + 36. * (n as f32 - 1.)));
    let button = MouseButton::Left;
    let keys = Modifiers::default();
    cx.simulate_mouse_down(grip, button, keys);
    cx.simulate_mouse_move(number(2), button, keys);
    cx.simulate_mouse_up(number(2), button, keys);
    let moved = frames(cx);
    assert_eq!(moved.len(), 1);
    cx.simulate_click(number(1), keys);
    let other = frames(cx);
    assert_eq!(other.len(), 1);
    assert_ne!(other, moved);
    cx.simulate_click(
        number(2),
        Modifiers {
            shift: true,
            ..keys
        },
    );
    assert_eq!(frames(cx).len(), 2);
    cx.simulate_click(number(1), keys);
    assert!(frames(cx).is_empty());
}

#[gpui::test]
fn right_click_targets_the_clicked_region_and_overview_navigates_by_keyboard(
    cx: &mut TestAppContext,
) {
    let cx = desktop(cx);
    let initial = frames(cx);
    let click = point(px(160.), px(240.));
    cx.simulate_mouse_down(click, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(click, MouseButton::Right, Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes("enter");
    let after = frames(cx);
    assert!(
        after.contains(&initial[1]) && !after.contains(&initial[0]),
        "{initial:?} -> {after:?}"
    );
    cx.simulate_keystrokes("alt-o right enter");
    assert!(frames(cx).is_empty());
    cx.simulate_keystrokes("alt-o 1");
    assert_eq!(frames(cx), after);
    cx.simulate_keystrokes("alt-/ escape");
    assert_eq!(frames(cx), after);
}

#[gpui::test]
fn the_overview_owns_clicks_above_the_underlying_divider(cx: &mut TestAppContext) {
    let cx = desktop(cx);
    let initial = frames(cx);
    cx.simulate_keystrokes("alt-o");
    draw(cx);
    // In the default window the middle preview lies over the vertical divider.
    let divider = initial[1].0 - 2.;
    cx.simulate_click(point(px(divider), px(540.)), Modifiers::default());
    assert!(frames(cx).is_empty());
    cx.simulate_keystrokes("alt-1");
    assert_eq!(frames(cx), initial);
}

#[gpui::test]
fn modified_wheel_follows_a_region_once_per_scroll_burst(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent};

    let cx = desktop(cx);
    let wheel = ScrollEvent {
        position: point(px(500.), px(200.)),
        modifiers: Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        },
        delta: ScrollDelta::Pixels(point(px(0.), px(-20.))),
        ..Default::default()
    };
    cx.simulate_event(wheel.clone());
    cx.simulate_event(wheel);
    cx.simulate_keystrokes("alt-2");
    assert_eq!(frames(cx).len(), 1);
}

#[gpui::test]
fn rail_undo_is_available_immediately_after_a_drag(cx: &mut TestAppContext) {
    let cx = desktop(cx);
    let initial = frames(cx);
    let middle = point(px(initial[1].0 - 2.), px(240.));
    let end = middle - point(px(35.), px(0.));
    let button = MouseButton::Left;
    let keys = Modifiers::default();
    cx.simulate_mouse_down(middle, button, keys);
    cx.simulate_mouse_move(end, button, keys);
    cx.simulate_mouse_up(end, button, keys);
    assert_ne!(frames(cx), initial);
    let bottom = cx.update(|window, _| window.viewport_size().height);
    cx.simulate_click(point(px(28.), bottom - px(95.)), keys);
    assert_eq!(frames(cx), initial);
}

#[test]
fn history_keeps_the_last_64_edits_and_discards_redo_on_a_new_edit() {
    use lightforest_workspace::layout::{Direction, Layout, RegionId};

    use super::workspaces::Workspaces;

    let mut layout = Layout::split(RegionId(1), Direction::Right, RegionId(2));
    let mut spaces = Workspaces::new(layout.clone());
    for _ in 0..65 {
        layout.toggle_maximized();
        spaces.commit(&layout);
    }
    for _ in 0..64 {
        assert!(spaces.can_undo());
        spaces.undo();
    }
    assert!(!spaces.can_undo());
    assert!(spaces.layout().maximized());

    layout.focus(RegionId(1));
    spaces.commit(&layout);
    spaces.redo();
    assert!(!spaces.layout().maximized());
    let mut changed = spaces.layout().clone();
    changed.toggle_split();
    spaces.commit(&changed);
    spaces.redo();
    assert_eq!(spaces.layout(), &changed);
}

#[gpui::test]
fn a_missed_drop_stays_home_and_send_without_following_keeps_the_workspace(
    cx: &mut TestAppContext,
) {
    let cx = desktop(cx);
    let initial = frames(cx);
    let (x, y, width, _) = initial[0];
    let grip = point(px(x + width * 0.5), px(y + 6.));
    let logo = point(px(28.), px(26.));
    let button = MouseButton::Left;
    let keys = Modifiers::default();
    cx.simulate_mouse_down(grip, button, keys);
    cx.simulate_mouse_move(logo, button, keys);
    cx.simulate_mouse_up(logo, button, keys);
    assert_eq!(frames(cx), initial);

    cx.simulate_keystrokes("alt-ctrl-9");
    let remaining = frames(cx);
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].2 > initial[0].2);
    cx.simulate_keystrokes("alt-[");
    let sent = frames(cx);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].2 < initial[0].2);
}

#[gpui::test]
fn a_rail_drop_transfers_the_original_float_in_one_undo_step(cx: &mut TestAppContext) {
    let cx = desktop(cx);
    cx.simulate_keystrokes("alt-v");
    let before = frames(cx);
    let (x, y, w, _) = before[1];
    let grip = point(px(x + w / 2.), px(y + 5.));
    let number = point(px(27.), px(148.));
    let button = MouseButton::Left;
    let keys = Modifiers::default();
    cx.simulate_mouse_down(grip, button, keys);
    cx.simulate_mouse_move(number, button, keys);
    draw(cx);
    cx.simulate_mouse_up(number, button, keys);
    assert_eq!(frames(cx), vec![before[1]]);
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    assert_eq!(frames(cx), before);
}
