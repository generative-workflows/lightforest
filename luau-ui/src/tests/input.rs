use futures_lite::future::block_on;
use gpui::{
    Modifiers, MouseButton, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext, TouchPhase,
    VisualTestContext, point, px,
};
use lightforest_runtime::mlua::Table;
use lightforest_ui::gestures::drag::DragPhase;

use super::support::*;
use crate::{Action, Event, Input};

#[gpui::test]
fn clicks_and_wheel_events_stop_at_different_ancestors(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local log = {}
        local targets = {}
        local function click(id, currentTarget)
            targets[currentTarget] = id
            table.insert(log, "click " .. id)
        end
        local function wheel(e)
            assert(targets[e.currentTarget] == e.id and e.target == nil)
            table.insert(log, "wheel " .. e.id)
        end
        return {log = log, createView = function()
            return {build = function()
                local child = ui.button { id = "play", text = "Play", onClick = click, onWheel = wheel }
                local card = ui.column({child}, {
                    id = "card", onClick = click, onWheel = ui.stopEvent(wheel),
                })
                local list = ui.column({card}, {
                    id = "list", onClick = ui.stopEvent(click), onWheel = error,
                })
                return ui.column({list}, { id = "root", onClick = error })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    cx.simulate_click(center, Modifiers::default());
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    });
    while let Ok(event) = rx.try_recv() {
        block_on(instance.dispatch(event)).unwrap();
    }
    let log: Vec<String> = instance.exports().get("log").unwrap();
    assert_eq!(
        log,
        [
            "click play",
            "click card",
            "click list",
            "wheel play",
            "wheel card"
        ]
    );
}

#[gpui::test]
fn wheel_preserves_gpui_samples_in_window_coordinates(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local controls = require("@test/ui/controls")
        local samples = {}
        return {samples = samples, createView = function()
            return {build = function()
                local sample = #samples + 1
                return controls.dial {
                    id = "gain", value = 0.5, diameter = 60,
                    onWheel = function(e)
                        assert(e.id == "gain")
                        assert(e.bounds == nil)
                        assert(e.modifiers.control and not e.modifiers.shift)
                        assert(e.modifiers["function"])
                        if sample == 1 then
                            assert(e.delta.unit == "lines")
                            assert(e.delta.x == 1 and e.delta.y == -2)
                            assert(e.source == "pointer" and e.touchPhase == "moved")
                        else
                            assert(e.delta.unit == "pixels")
                            assert(e.delta.x == -2.5 and e.delta.y == 0.25)
                            assert(e.source == "touch" and e.touchPhase == "started")
                        end
                        table.insert(samples, e.position)
                        ui.notify()
                    end,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let position = center + point(px(5.), px(-3.));
    let wheel = ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(1., -2.)),
        modifiers: Modifiers {
            control: true,
            function: true,
            ..Default::default()
        },
        source: ScrollSource::Pointer,
        touch_phase: TouchPhase::Moved,
    };
    cx.simulate_event(wheel.clone());
    cx.simulate_event(ScrollEvent {
        delta: ScrollDelta::Pixels(point(px(-2.5), px(0.25))),
        source: ScrollSource::Touch,
        touch_phase: TouchPhase::Started,
        ..wheel
    });
    for _ in 0..2 {
        block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    }
    let samples: Vec<Table> = instance.exports().get("samples").unwrap();
    assert_eq!(samples.len(), 2);
    for sample in samples {
        assert_eq!(sample.get::<f32>("x").unwrap(), f32::from(position.x));
        assert_eq!(sample.get::<f32>("y").unwrap(), f32::from(position.y));
    }
}

#[gpui::test]
fn stopping_a_click_still_allows_dragging_the_parent(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        return {createView = function()
            return {build = function()
                return ui.column({
                    ui.button {
                        id = "delete", text = "Delete",
                        onClick = ui.stopEvent(function(id) assert(id == "delete") end),
                    },
                }, { id = "card", onClick = error, onDrag = function() end })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    cx.simulate_click(center, Modifiers::default());
    block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    assert!(rx.is_empty());

    let moved = center + point(px(5.), px(0.));
    let left = MouseButton::Left;
    cx.simulate_mouse_down(center, left, Modifiers::default());
    cx.simulate_mouse_move(moved, Some(left), Modifiers::default());
    cx.simulate_mouse_up(moved, left, Modifiers::default());
    for phase in [DragPhase::Start, DragPhase::Update, DragPhase::End] {
        let Action::Input(target, Input::Drag(event)) = rx.try_recv().unwrap().1 else {
            panic!("expected a drag on the card");
        };
        assert_eq!(target.key, "card");
        assert_eq!(event.phase, phase);
    }
    assert!(rx.is_empty());
}

#[gpui::test]
fn gestures_survive_rebuilds_and_clicks_respect_propagation(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        return {createView = function()
            local step = 0
            local lastGesture, clicked
            return {build = function()
                local snapshot = step
                if step == 6 then
                    return ui.button { id = "done", text = "Done", onClick = function() end }
                end
                local button = ui.button {
                    id = "gain",
                    text = "Drag",
                    onClick = ui.stopEvent(function(id, target)
                        assert(id == "gain")
                        clicked = target
                    end),
                    onDrag = function(event)
                        assert(event.id == "gain" and event.bounds == nil)
                        assert(clicked and event.currentTarget == clicked)
                        assert(event.gesture ~= event.currentTarget)
                        assert(type(event.gesture) == "userdata")
                        if event.phase == "start" then
                            assert(event.gesture ~= lastGesture)
                            lastGesture = event.gesture
                        else
                            assert(event.gesture == lastGesture)
                        end
                        if event.phase == "update" then
                            assert(event.position.x - event.origin.x == 200)
                            assert(event.position.y == event.origin.y)
                        end
                        assert(snapshot == step)
                        local phases = {"start", "update", "end", "start", "update", "cancel"}
                        assert(event.phase == phases[step + 1])
                        step += 1
                        ui.notify()
                    end,
                }
                return ui.column({button}, { id = "parent", onClick = error })
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let outside = center + point(px(200.), px(0.));
    let left = MouseButton::Left;
    let keys = Modifiers::default();

    // Cancelling before the threshold produces neither a drag nor a click.
    cx.simulate_mouse_down(center, left, keys);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(center, left, keys);
    assert!(rx.is_empty());

    // At the threshold the press is still eligible for a click.
    let nearby = center + point(px(2.), px(0.));
    cx.simulate_mouse_down(center, left, keys);
    cx.simulate_mouse_move(nearby, left, keys);
    cx.simulate_mouse_up(nearby, left, keys);
    let click = rx.try_recv().unwrap();
    assert!(matches!(&click.1, Action::Input(target, Input::Click) if target.key == "gain"));
    block_on(instance.dispatch(click)).unwrap();
    assert!(rx.is_empty());

    let mut drag = |phase, cx: &mut VisualTestContext| {
        let event = rx.try_recv().unwrap();
        assert!(matches!(&event.1, Action::Input(_, Input::Drag(data)) if data.phase == phase));
        block_on(instance.dispatch(event)).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        // Start and update are emitted together on crossing the threshold.
        if phase != DragPhase::Start {
            flush_events(cx, &mut instance, &mut rx);
        }
    };
    cx.simulate_mouse_down(center, left, keys);
    cx.simulate_mouse_move(outside, left, keys);
    drag(DragPhase::Start, cx);
    drag(DragPhase::Update, cx);
    cx.simulate_mouse_up(center, left, keys);
    drag(DragPhase::End, cx);
    cx.simulate_mouse_down(center, left, keys);
    cx.simulate_mouse_move(outside, left, keys);
    drag(DragPhase::Start, cx);
    drag(DragPhase::Update, cx);
    cx.simulate_keystrokes("escape");
    drag(DragPhase::Cancel, cx);
    cx.simulate_mouse_up(center, left, keys);
    flush_events(cx, &mut instance, &mut rx);
    assert!(rx.is_empty());
    cx.simulate_click(center, keys);
    assert!(
        matches!(rx.try_recv().unwrap().1, Action::Input(target, Input::Click) if target.key == "done")
    );
}

#[gpui::test]
fn removing_a_drag_target_silently_consumes_the_press(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local keys = setmetatable({}, { __mode = "k" })
        return {keys = keys, createView = function()
            local visible = true
            return {build = function()
                -- The parent stays mounted and would receive the release as a click.
                local parent = { id = "parent", onClick = error }
                if not visible then
                    return ui.column({ui.button {
                        id = "restore", text = "Restore",
                        onClick = ui.stopEvent(function()
                            visible = true
                            ui.notify()
                        end),
                    }}, parent)
                end
                return ui.column({ui.button {
                    id = "viewer", text = "Orbit", dragStart = "immediate",
                    onDrag = function(e)
                        assert(e.phase == "start", "old gesture delivered to a new mount")
                        keys[e.gesture] = true
                        visible = false
                        ui.notify()
                    end,
                }}, parent)
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let keys = Modifiers::default();
    cx.simulate_mouse_down(center, MouseButton::Left, keys);
    cx.simulate_mouse_move(center + point(px(10.), px(0.)), MouseButton::Left, keys);
    let start = rx.try_recv().unwrap();
    let update = rx.try_recv().unwrap();
    assert!(matches!(&start.1, Action::Input(_, Input::Drag(e)) if e.phase == DragPhase::Start));
    assert!(matches!(&update.1, Action::Input(_, Input::Drag(e)) if e.phase == DragPhase::Update));
    block_on(instance.dispatch(start)).unwrap();
    assert_eq!(weak_key_count(&instance), 0);
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
    flush_events(cx, &mut instance, &mut rx);
    assert!(rx.is_empty());
    cx.simulate_mouse_up(center, MouseButton::Left, keys);
    assert!(rx.is_empty());
    cx.simulate_click(center, keys);
    block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    block_on(instance.dispatch(update)).unwrap();
    assert!(rx.is_empty());
}

#[gpui::test]
fn removing_only_the_drag_listener_releases_the_gesture(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local keys = setmetatable({}, { __mode = "k" })
        return {keys = keys, createView = function()
            local function drag(event)
                keys[event.gesture] = true
                drag = nil
                ui.notify()
            end
            return {build = function()
                return ui.button {
                    id = "same", text = "Drag once", dragStart = "immediate",
                    onDrag = drag, onClick = error,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
    assert_eq!(weak_key_count(&instance), 0);
}

#[gpui::test]
fn weak_gesture_keys_live_until_release_cancellation_or_view_close(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local controls = require("@test/ui/controls")
        local keys = setmetatable({}, { __mode = "k" })
        return {keys = keys, createView = function()
            return {build = function()
                return controls.dial {
                    id = "raw", value = 0.5, dragStart = "immediate",
                    onDrag = function(event)
                        if event.phase == "start" then
                            keys[event.gesture] = true
                        else
                            assert(keys[event.gesture])
                        end
                        ui.notify()
                    end,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let keys = Modifiers::default();
    let left = MouseButton::Left;
    for cancel in [false, true] {
        cx.simulate_mouse_down(center, left, keys);
        block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        flush_events(cx, &mut instance, &mut rx);
        assert_eq!(weak_key_count(&instance), 1);
        if cancel {
            cx.simulate_keystrokes("escape");
        }
        cx.simulate_mouse_up(center, left, keys);
        let finish = rx.try_recv().unwrap();
        let expected = if cancel {
            DragPhase::Cancel
        } else {
            DragPhase::End
        };
        assert!(matches!(&finish.1, Action::Input(_, Input::Drag(e)) if e.phase == expected));
        block_on(instance.dispatch(finish)).unwrap();
        assert_eq!(weak_key_count(&instance), 0);
    }

    cx.simulate_mouse_down(center, left, keys);
    let start = rx.try_recv().unwrap();
    let id = start.0;
    block_on(instance.dispatch(start)).unwrap();
    assert_eq!(weak_key_count(&instance), 1);
    block_on(instance.dispatch(Event(id, Action::Close))).unwrap();
    assert_eq!(weak_key_count(&instance), 0);
}
