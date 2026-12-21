use futures_lite::future::block_on;
use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px};
use lightforest_ui::theme::Theme;
use tokio::sync::mpsc;

use super::support::*;
use crate::{Action, Input, View};

#[gpui::test]
fn size_changes_reach_the_latest_listener_without_replaying_on_rebuild(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local widths = {}
        return {widths = widths, createView = function()
            local width, target = 100, nil
            return {build = function()
                local expected = width
                return ui.button {
                    id = "button", text = "resize", width = width, height = 40,
                    onSize = function(event)
                        assert(event.id == "button" and event.currentTarget ~= nil)
                        target = target or event.currentTarget
                        assert(event.currentTarget == target)
                        assert(event.size.width == expected and event.size.height == 40)
                        assert(event.size.x == nil and table.isfrozen(event.size))
                        table.insert(widths, expected)
                        ui.notify()
                    end,
                    onClick = function(_, clicked)
                        assert(clicked == target)
                        width = 120
                        ui.notify()
                    end,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    assert!(rx.is_empty());
    cx.simulate_click(center, Modifiers::default());
    flush_events(cx, &mut instance, &mut rx);
    assert!(rx.is_empty());
    let widths: Vec<u32> = instance.exports().get("widths").unwrap();
    assert_eq!(widths, [100, 120]);
}

#[gpui::test]
fn reattaching_on_size_between_frames_reports_the_size_again(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local sizes = {}
        return {sizes = sizes, createView = function()
            local enabled = true
            local function record(event) table.insert(sizes, event.size.width) end
            return {build = function()
                return ui.button {
                    id = "item", text = "toggle", width = 100,
                    onSize = if enabled then record else nil,
                    onClick = function() enabled = not enabled; ui.notify() end,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (view, connection) = cx.update(|cx| {
        View::new(Default::default(), cx, move |event| {
            let _ = tx.send(event);
        })
    });
    let mut mount = block_on(Mount::new(connection.id.as_u64(), &mut instance)).unwrap();
    let first = mount.trees.try_recv().unwrap();
    let click = mount.click(&first, first.root);
    connection.trees.send(first).unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Host(view));
    cx.run_until_parked();
    block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    let initial = rx.try_recv().unwrap();
    block_on(instance.dispatch(initial.clone())).unwrap();

    // The second click arrives before GPUI consumes the tree without a listener.
    block_on(instance.dispatch(click.clone())).unwrap();
    block_on(instance.dispatch(click)).unwrap();
    for _ in 0..2 {
        connection
            .trees
            .send(mount.trees.try_recv().unwrap())
            .unwrap();
        cx.run_until_parked();
        block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    }

    // A queued event from the earlier listener must not reach the new one.
    block_on(instance.dispatch(initial)).unwrap();
    block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    assert!(rx.is_empty());
    let sizes: Vec<u32> = instance.exports().get("sizes").unwrap();
    assert_eq!(sizes, [100, 100]);
}

#[gpui::test]
fn measured_scroll_receives_its_bounds_before_dragging(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local log = {}
        return {log = log, createView = function()
            local frame, target
            return {build = function()
                return ui.column({ui.rule {height = 240}}, {
                    overflowY = "scroll",
                    id = "list", width = 100, height = 60,
                    onBounds = function(event)
                        assert(event.id == "list" and event.currentTarget ~= nil)
                        frame, target = event.bounds, event.currentTarget
                        assert(frame.width == 100 and frame.height == 60 and table.isfrozen(frame))
                        table.insert(log, "bounds")
                    end,
                    dragStart = "immediate",
                    onDrag = function(event)
                        assert(event.bounds == nil and event.currentTarget == target)
                        assert(event.origin.x - frame.x == 50)
                        assert(event.origin.y - frame.y == 30)
                        table.insert(log, event.phase)
                    end,
                })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Pixels(point(px(0.), px(-60.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(center, MouseButton::Left, Modifiers::default());
    while let Ok(event) = rx.try_recv() {
        block_on(instance.dispatch(event)).unwrap();
    }
    let log: Vec<String> = instance.exports().get("log").unwrap();
    assert_eq!(log, ["bounds", "start", "end"]);
}

#[gpui::test]
fn clipping_an_unkeyed_stack_limits_child_hit_testing(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        return {createView = function()
            return {build = function()
                local button = ui.button {
                    id = "button", text = "Click", width = 100, height = 40, onClick = function() end,
                }
                return ui.stack({ui.positioned(button, {left = 50})}, {
                    width = 100, height = 40, overflowX = "clip",
                })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    cx.simulate_click(center + point(px(25.), px(0.)), Modifiers::default());
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Action::Input(_, Input::Click)
    ));
    cx.simulate_click(center + point(px(75.), px(0.)), Modifiers::default());
    assert!(rx.is_empty());
}

#[gpui::test]
fn overflow_selects_native_axes_independently_of_wheel_events(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local positions = {}
        return {positions = positions, createView = function()
            local x = {"hidden", "scroll", "hidden", "scroll", "hidden"}
            local y = {"hidden", "hidden", "scroll", "scroll", "hidden"}
            local handle = ui.scrollHandle()
            local step = 1
            local function advance(event)
                assert(event.delta.unit == "pixels")
                step += 1
                ui.notify()
            end
            return {build = function()
                local item = ui.column({}, {
                    id = "item", width = 300, height = 300, flex = "none",
                    onBounds = function(event)
                        table.insert(positions, {event.bounds.x, event.bounds.y})
                    end,
                })
                return ui.row({item}, {
                    id = "list", width = 100, height = 100,
                    overflowX = x[step], overflowY = y[step],
                    scrollHandle = if step >= 3 then handle else nil,
                    onWheel = ui.stopEvent(advance),
                })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    for (dx, dy) in [(0., -20.), (0., -20.), (-15., 0.), (-10., 0.), (0., -20.)] {
        cx.simulate_event(ScrollEvent {
            position: center,
            delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
            ..Default::default()
        });
        flush_events(cx, &mut instance, &mut rx);
    }
    let positions: Vec<[f32; 2]> = instance.exports().get("positions").unwrap();
    let [x, y] = positions[0];
    assert_eq!(
        positions,
        [[x, y], [x - 20., y], [x - 20., y - 15.], [x - 30., y - 15.]]
    );
}

#[gpui::test]
fn scroll_requests_move_once_and_leave_the_wheel_to_luau(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local positions = {}
        return {positions = positions, createView = function()
            local scroll = ui.scrollHandle()
            local height = 200
            local step = 0
            local function advance()
                step += 1
                if step == 1 then
                    local p = {x = 15, y = 40}
                    scroll:scrollTo(p)
                    p.y = 0
                elseif step == 2 then
                    height = 240
                    scroll:scrollToBottom()
                elseif step == 3 then
                    height = 300
                else
                    scroll:scrollTo({x = 500, y = 500})
                end
                ui.notify()
            end
            return {build = function()
                local item = ui.column({}, {
                    id = "item", width = 180, height = height, flex = "none",
                    onBounds = function(event)
                        table.insert(positions, {event.bounds.x, event.bounds.y})
                    end,
                })
                return ui.column({item}, {
                    id = "list", width = 100, height = 60,
                    overflowX = "hidden", overflowY = "hidden",
                    scrollHandle = scroll, onWheel = ui.stopEvent(advance),
                })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    for _ in 0..4 {
        cx.simulate_event(ScrollEvent {
            position: center,
            delta: ScrollDelta::Pixels(point(px(0.), px(-20.))),
            ..Default::default()
        });
        flush_events(cx, &mut instance, &mut rx);
    }
    let positions: Vec<[f32; 2]> = instance.exports().get("positions").unwrap();
    let [x, y] = positions[0];
    assert_eq!(
        positions,
        [
            [x, y],
            [x - 15., y - 40.],
            [x - 15., y - 180.],
            [x - 15., y - 180.],
            [x - 80., y - 240.],
        ]
    );
}

#[gpui::test]
fn pending_scroll_requests_follow_the_mount_across_undrawn_trees(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local offsets = {}
        return {offsets = offsets, createView = function()
            local step = 0
            local handles = {ui.scrollHandle(), ui.scrollHandle(), ui.scrollHandle()}
            for _, handle in handles do handle:scrollToBottom() end
            local function list(i)
                local item = ui.column({}, {
                    id = `item{i}`, height = 200, flex = "none",
                    onBounds = function(e) offsets[i] = e.bounds.y end,
                })
                return ui.column({item}, {
                    id = `list{i}`, height = 60, width = 80,
                    overflowY = "scroll", scrollHandle = handles[i],
                })
            end
            local function advance()
                step += 1
                if step == 1 then handles[2]:scrollTo({x = 0, y = 25}) end
                ui.notify()
            end
            return {build = function()
                local children = {list(1), list(2)}
                if step ~= 1 then table.insert(children, list(3)) end
                return ui.row(children, {id = "root", onClick = advance})
            end}
        end}
    "#,
    )
    .unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (view, connection) = cx.update(|cx| {
        View::new(Default::default(), cx, move |event| {
            let _ = tx.send(event);
        })
    });
    let mut mount = block_on(Mount::new(connection.id.as_u64(), &mut instance)).unwrap();
    let first = mount.trees.try_recv().unwrap();
    let click = mount.click(&first, first.root);
    connection.trees.send(first).unwrap();
    for _ in 0..2 {
        block_on(mount.rendered(&mut instance)).unwrap();
        block_on(instance.dispatch(click.clone())).unwrap();
        connection
            .trees
            .send(mount.trees.try_recv().unwrap())
            .unwrap();
    }
    // Process all three trees before attaching the view to a window.
    cx.run_until_parked();
    let (_, cx) = cx.add_window_view(|_, _| Host(view));
    flush_events(cx, &mut instance, &mut rx);
    let offsets: Vec<f32> = instance.exports().get("offsets").unwrap();
    let top = cx.update(|window, _| f32::from(window.viewport_size().height) / 2. - 30.);
    assert_eq!(offsets, [top - 140., top - 25., top]);
}

#[gpui::test]
fn a_luau_scrollbar_can_seek_using_measured_bounds(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local positions = {}
        return {positions = positions, createView = function()
            local scroll = ui.scrollHandle()
            local frame, content, initial
            local function measure(e)
                if e.id == "frame" then
                    frame = e.bounds
                else
                    content = e.bounds
                    table.insert(positions, content.y)
                end
                ui.notify()
            end
            local function drag(e)
                if e.phase == "start" then initial = frame.y - content.y end
                local dy = e.position.y - e.origin.y
                local offset = initial + dy * content.height / frame.height
                scroll:scrollTo({x = 0, y = offset})
                ui.notify()
            end
            return {build = function()
                local rows = ui.column({ui.text("First"), ui.text("Second")}, {
                    id = "rows", height = 500, flex = "none", onBounds = measure,
                })
                local layers = {ui.column({rows}, {
                    id = "frame", width = "full", height = "full", overflowY = "scroll",
                    scrollHandle = scroll, onBounds = measure,
                })}
                if frame and content then
                    local scale = frame.height / content.height
                    local thumb = ui.button {
                        id = "thumb", text = "Drag", width = 80, height = frame.height * scale,
                        dragStart = "immediate", onDrag = drag,
                    }
                    layers[2] = ui.positioned(thumb, {right = 0, top = (frame.y - content.y) * scale})
                end
                return ui.stack(layers, {width = 240, height = 200})
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    let thumb = center + point(px(80.), px(-60.));
    let keys = Modifiers::default();
    cx.simulate_mouse_down(thumb, MouseButton::Left, keys);
    flush_events(cx, &mut instance, &mut rx);
    for dy in [40., 120.] {
        cx.simulate_mouse_move(thumb + point(px(0.), px(dy)), MouseButton::Left, keys);
        flush_events(cx, &mut instance, &mut rx);
    }
    cx.simulate_mouse_up(thumb + point(px(0.), px(120.)), MouseButton::Left, keys);
    flush_events(cx, &mut instance, &mut rx);
    let positions: Vec<f32> = instance.exports().get("positions").unwrap();
    let top = f32::from(center.y) - 100.;
    assert_eq!(positions, [top, top - 100., top - 300.]);
}

#[gpui::test]
fn scroll_keeps_its_offset_and_child_drags_after_rebuild(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local log = {}
        local function click(id) table.insert(log, id) end
        local function wheel(event)
            assert(event.id == "list")
            assert(event.bounds == nil)
            table.insert(log, "wheel")
            ui.notify()
        end
        return {log = log, createView = function()
            return {build = function()
                local rows = {}
                for i = 1, 4 do
                    rows[i] = ui.rule {
                        id = tostring(i), height = 60, onClick = click,
                        onDrag = function(event)
                            assert(event.bounds == nil)
                            table.insert(log, event.phase .. event.id)
                        end,
                    }
                end
                return ui.column(rows, {
                    overflowY = "scroll",
                    id = "list", width = 120, height = 60, onWheel = wheel,
                })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    for _ in 0..2 {
        cx.simulate_event(ScrollEvent {
            position: center,
            delta: ScrollDelta::Pixels(point(px(0.), px(-60.))),
            ..Default::default()
        });
        block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_click(center, Modifiers::default());
        block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    }
    let moved = center + point(px(5.), px(0.));
    let left = MouseButton::Left;
    cx.simulate_mouse_down(center, left, Modifiers::default());
    cx.simulate_mouse_move(moved, left, Modifiers::default());
    cx.simulate_mouse_up(moved, left, Modifiers::default());
    while let Ok(event) = rx.try_recv() {
        block_on(instance.dispatch(event)).unwrap();
    }
    let log: Vec<String> = instance.exports().get("log").unwrap();
    assert_eq!(
        log,
        ["wheel", "2", "wheel", "3", "start3", "update3", "end3"]
    );
}

#[gpui::test]
fn stack_places_overlays_relative_to_the_grid_inside_a_row(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local log = {}
        local function click(id) table.insert(log, id) end
        return {log = log, createView = function()
            return {build = function()
                local function cell(id)
                    return ui.text(id, { id = id, onClick = click, width = "full", height = "full" })
                end
                local grid = ui.grid {
                    columns = ui.autoFit(120),
                    children = {cell("a"), cell("b"), cell("c"), cell("d")},
                }
                local badge = ui.rule({ id = "badge", width = 20, height = 20, onClick = ui.stopEvent(click) })
                local bar = ui.rule({ id = "bar", height = 10, onClick = ui.stopEvent(click) })
                return ui.row({
                    ui.rule({ width = 60 }),
                    ui.stack({
                        grid,
                        ui.positioned(badge, { top = 8, right = 8 }),
                        ui.positioned(bar, { bottom = 0, left = 10, right = 10 }),
                    }, { width = 240, height = 100 }),
                })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let origin = center - point(px(90.), px(50.));
    for (x, y) in [
        (30., 20.),
        (150., 20.),
        (30., 80.),
        (220., 15.),
        (12., 95.),
        (235., 95.),
    ] {
        cx.simulate_click(origin + point(px(x), px(y)), Modifiers::default());
        while let Ok(event) = rx.try_recv() {
            block_on(instance.dispatch(event)).unwrap();
        }
    }
    let log: Vec<String> = instance.exports().get("log").unwrap();
    assert_eq!(log, ["a", "b", "c", "badge", "bar", "d"]);
}

#[gpui::test]
fn row_splits_remaining_width_between_leaves(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        return {createView = function()
            return {build = function()
                return ui.row({
                    ui.rule({ width = 60, height = "full", flex = "none" }),
                    ui.progress { value = 0, height = "full", flex = 2 },
                    ui.progress { value = 0, height = "full", flex = 1 },
                }, { width = 360, height = 80 })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, _, _) = interactive_view(cx, &mut instance);
    let theme = Theme::default();
    let (quads, scale) = cx.update(|window, _| (window.painted_quads(), window.scale_factor()));
    let sizes: Vec<_> = quads
        .iter()
        .filter(|q| q.background == theme.border.into() || q.background == theme.control.into())
        .map(|q| {
            (
                q.bounds.size.width.as_f32() / scale,
                q.bounds.size.height.as_f32() / scale,
            )
        })
        .collect();
    assert_eq!(sizes, [(60., 80.), (200., 80.), (100., 80.)]);
}
