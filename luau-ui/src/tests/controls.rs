use anyhow::Result;
use futures_lite::future::block_on;
use gpui::{
    Modifiers, MouseButton, Overflow, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
    point, px,
};
use lightforest_runtime::mlua::Table;
use lightforest_ui::components::MediaStatus;
use lightforest_ui::gestures::drag::DragPhase;
use lightforest_ui::icons::{Icon, Lightforest, Tabler};
use lightforest_ui::theme::Theme;

use super::support::*;
use crate::tree::{Flex, Node, NodeIndex, Visual};
use crate::{Action, Input};

#[test]
fn text_primitives_build_without_ids_and_dispatch_keyed_clicks() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                local detail = "24 FPS"
                return {build = function()
                    return ui.column {
                        ui.title("Session"),
                        ui.label("Rate", {id = "rate", onClick = function(id)
                            assert(id == "rate")
                            detail = "48 FPS"
                            ui.notify()
                        end}),
                        ui.caption(detail),
                    }
                end}
            end}
        "#,
        )?;
        let mut view = Mount::new(1, &mut instance).await?;
        view.rendered(&mut instance).await?;
        let tree = view.trees.try_recv()?;
        assert_eq!(tree.interactions.len(), 1);
        assert!(matches!(&tree.nodes[0], Node::Leaf(Visual::Title(text)) if text == "Session"));
        assert!(matches!(&tree.nodes[1], Node::Leaf(Visual::Label(text)) if text == "Rate"));
        assert!(matches!(&tree.nodes[2], Node::Leaf(Visual::Caption(text)) if text == "24 FPS"));
        instance.dispatch(view.click(&tree, NodeIndex(1))).await?;
        let updated = view.trees.try_recv()?;
        assert!(matches!(&updated.nodes[2], Node::Leaf(Visual::Caption(text)) if text == "48 FPS"));
        Ok(())
    })
}

#[test]
fn charts_snapshot_dense_samples_and_preserve_gaps() -> Result<()> {
    let tree = build_once(
        r#"
        local plots = require("@test/ui/plots")
        assert(not pcall(plots.sparkline, {[2] = 1}))
        assert(not pcall(plots.sparkbars, {1, "0"}))
        local samples = {0, 0/0, 1}
        local line = plots.sparkline(samples)
        samples[2] = 0.25
        local bars = plots.sparkbars(samples)
        table.clear(samples)
        return ui.column {line, bars, plots.sparkline(samples)}
    "#,
    )?;
    assert!(
        matches!(&tree.nodes[0], Node::Leaf(Visual::Sparkline(samples)) if samples[1].is_nan())
    );
    assert!(
        matches!(&tree.nodes[1], Node::Leaf(Visual::Sparkbars(samples)) if **samples == [0., 0.25, 1.])
    );
    assert!(matches!(&tree.nodes[2], Node::Leaf(Visual::Sparkline(samples)) if samples.is_empty()));
    Ok(())
}

#[test]
fn clipping_and_wheel_input_do_not_allocate_scroll_state() -> Result<()> {
    let tree = build_once(
        r#"
        local controls = require("@test/ui/controls")
        return ui.grid {
            columns = 2, overflowY = "clip",
            children = {
                ui.stack({}, {overflowX = "hidden"}),
                controls.dial { id = "gain", value = 0, onWheel = function() end },
                ui.row({}, {id = "strip", overflowX = "scroll"}),
                ui.column({}, {id = "log", overflowY = "scroll"}),
            },
        }
    "#,
    )?;
    assert_eq!(tree.layouts[&tree.root].overflow_y, Some(Overflow::Clip));
    assert_eq!(
        tree.layouts[&NodeIndex(0)].overflow_x,
        Some(Overflow::Hidden)
    );
    assert_eq!(tree.layouts[&NodeIndex(0)].overflow_y, None);
    assert!(!tree.interactions.contains_key(&tree.root));
    assert!(!tree.interactions.contains_key(&NodeIndex(0)));
    assert!(tree.interactions[&NodeIndex(1)].wheel.is_some());
    assert!(tree.interactions[&NodeIndex(1)].scroll.is_none());
    assert!(tree.interactions[&NodeIndex(2)].scroll.is_some());
    assert!(tree.interactions[&NodeIndex(3)].scroll.is_some());
    Ok(())
}

#[test]
fn icons_and_composed_controls_keep_their_layout() -> Result<()> {
    let tree = build_once(
        r#"
        local controls = require("@test/ui/controls")
        local icons = require("@test/icons")
        local function change() end
        return ui.row {
            ui.icon(icons.tabler.play, nil, { width = 24, height = 24, overflowX = "visible" }),
            controls.knob { id = "a", value = 0, onValueChange = change, flex = "none", overflowX = "clip" },
            controls.labeledKnob {
                id = "b", label = "Gain", readout = "0", value = 0, onValueChange = change,
                width = 80, flex = "auto", overflowY = "hidden",
            },
            controls.slider { id = "c", value = 0, onValueChange = change, height = 32, flex = 2, overflowY = "clip" },
        }
    "#,
    )?;
    assert_eq!(tree.layouts[&NodeIndex(0)].width, Some(px(24.).into()));
    assert_eq!(tree.layouts[&NodeIndex(0)].height, Some(px(24.).into()));
    assert!(matches!(tree.layouts[&NodeIndex(1)].flex, Some(Flex::None)));
    assert_eq!(tree.layouts[&NodeIndex(2)].width, Some(px(80.).into()));
    assert!(matches!(tree.layouts[&NodeIndex(2)].flex, Some(Flex::Auto)));
    assert_eq!(tree.layouts[&NodeIndex(3)].height, Some(px(32.).into()));
    assert!(matches!(
        tree.layouts[&NodeIndex(3)].flex,
        Some(Flex::Weight(2.))
    ));
    assert_eq!(
        tree.layouts[&NodeIndex(0)].overflow_x,
        Some(Overflow::Visible)
    );
    assert_eq!(tree.layouts[&NodeIndex(1)].overflow_x, Some(Overflow::Clip));
    assert_eq!(
        tree.layouts[&NodeIndex(2)].overflow_y,
        Some(Overflow::Hidden)
    );
    assert_eq!(tree.layouts[&NodeIndex(3)].overflow_y, Some(Overflow::Clip));
    Ok(())
}

#[test]
fn icon_sets_are_frozen_and_reusable() -> Result<()> {
    build_once(
        r#"
        local icons = require("@test/icons")
        assert(table.isfrozen(icons))
        assert(table.isfrozen(icons.tabler))
        assert(table.isfrozen(icons.lightforest))
        local play = icons.tabler.play
        assert(type(play) == "userdata")
        assert(play == require("@test/icons").tabler.play)
        assert(not pcall(ui.icon, "play"))
        assert(not pcall(ui.icon, {}))
        assert(not pcall(ui.icon, newproxy()))
        assert(not pcall(ui.icon, icons.tabler.missing))
        assert(not pcall(ui.icon, play, -1))
        assert(not pcall(ui.icon, play, 0/0))
        assert(not pcall(ui.icon, play, nil, {id = "play", onClick = function() end}))
        assert(not pcall(ui.icon, play, nil, {overflowX = "scroll"}))
        assert(not pcall(ui.row, {}, {id = "x", scrollHandle = play}))
        return ui.column { ui.icon(play), ui.icon(play, 20) }
    "#,
    )?;
    Ok(())
}

#[test]
fn each_icon_set_supplies_its_own_artwork() -> Result<()> {
    let tree = build_once(
        r#"
        local icons = require("@test/icons")
        return ui.column {
            ui.icon(icons.tabler.chevronDown),
            ui.icon(icons.lightforest.settings, 20),
            ui.icon(icons.tabler.settings, 24),
        }
    "#,
    )?;
    let expected = [
        (Tabler::ChevronDown.svg(), None),
        (Lightforest::Settings.svg(), Some(20.)),
        (Tabler::Settings.svg(), Some(24.)),
    ];
    for (index, (svg, size)) in expected.into_iter().enumerate() {
        let Node::Leaf(Visual::Icon {
            glyph,
            size: actual,
        }) = tree.nodes[index]
        else {
            panic!("expected an icon at {index}");
        };
        assert_eq!(glyph.svg(), svg);
        assert_eq!(actual, size);
    }
    Ok(())
}

#[test]
fn navigation_primitives_keep_their_sizes_and_text() -> Result<()> {
    let tree = build_once(
        r#"
        local navigation = require("@test/ui/navigation")
        assert(not pcall(ui.sigil, 0))
        assert(not pcall(ui.sigil, math.huge))
        return ui.column {
            ui.sigil(20),
            navigation.message("No matches"),
            navigation.status("0 of 60"),
        }
    "#,
    )?;
    assert!(matches!(tree.nodes[0], Node::Leaf(Visual::Sigil(20.))));
    assert!(
        matches!(&tree.nodes[1], Node::Leaf(Visual::NavigationMessage(text)) if text == "No matches")
    );
    assert!(
        matches!(&tree.nodes[2], Node::Leaf(Visual::NavigationStatus(text)) if text == "0 of 60")
    );
    Ok(())
}

#[test]
fn media_placeholders_require_a_known_status_and_message() -> Result<()> {
    let tree = build_once(
        r#"
        assert(not pcall(ui.mediaPlaceholder, { status = "ready", text = "Ready" }))
        assert(not pcall(ui.mediaPlaceholder, { status = "error" }))
        return ui.column {
            ui.mediaPlaceholder { status = "empty", text = "Choose a file" },
            ui.mediaPlaceholder { status = "loading", text = "Loading" },
            ui.mediaPlaceholder { status = "error", text = "Missing file" },
        }
    "#,
    )?;
    for (index, (expected, message)) in [
        (MediaStatus::Empty, "Choose a file"),
        (MediaStatus::Loading, "Loading"),
        (MediaStatus::Error, "Missing file"),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            matches!(&tree.nodes[index], Node::Leaf(Visual::MediaPlaceholder {status, text})
            if *status == expected && text == message)
        );
    }
    Ok(())
}

#[test]
fn playback_readouts_clamp_levels_and_reject_nonfinite_inputs() -> Result<()> {
    let tree = build_once(
        r#"
        assert(not pcall(ui.elapsedTime, math.huge))
        assert(not pcall(ui.progress, {value = 0/0}))
        assert(not pcall(ui.levelMeter, {value = 0, peak = math.huge, readout = ""}))
        assert(not pcall(ui.levelMeter, {value = 0.25, readout = "", onClick = error}))
        return ui.column {
            ui.elapsedTime(65.75),
            ui.rule(),
            ui.progress {value = -0.1},
            ui.levelMeter {value = 0.5, peak = 1.2, readout = "-6 dB"},
            ui.levelMeter {value = 2, readout = "0 dB"},
        }
    "#,
    )?;
    assert!(tree.interactions.is_empty());
    assert!(matches!(
        tree.nodes[0],
        Node::Leaf(Visual::ElapsedTime(65.75))
    ));
    assert!(matches!(tree.nodes[1], Node::Leaf(Visual::Rule)));
    assert!(matches!(tree.nodes[2], Node::Leaf(Visual::Progress(0.))));
    assert!(matches!(&tree.nodes[3],
        Node::Leaf(Visual::LevelMeter { value: 0.5, peak: Some(1.), readout }) if readout == "-6 dB"));
    assert!(matches!(
        tree.nodes[4],
        Node::Leaf(Visual::LevelMeter {
            value: 1.,
            peak: None,
            ..
        })
    ));
    Ok(())
}

#[test]
fn bare_visuals_do_not_need_ids_and_controls_validate_their_range() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            local controls = require("@test/ui/controls")
            return {createView = function()
                return {build = function()
                    assert(not pcall(controls.dial, {value = 0, diameter = 0}))
                    assert(not pcall(controls.sliderTrack, {value = 0/0}))
                    assert(not pcall(controls.knob, {value = 1, onValueChange = error}))
                    assert(not pcall(controls.slider, {id = "a", value = 1, min = 2, max = 2, onValueChange = error}))
                    return ui.column {
                        controls.dial { value = 0.25, diameter = 48 },
                        controls.sliderTrack { value = 0.75 },
                    }
                end}
            end}
        "#,
        )?;
        let mut view = Mount::new(1, &mut instance).await?;
        let tree = view.trees.try_recv()?;
        assert!(tree.interactions.is_empty());
        assert!(matches!(
            tree.nodes[0],
            Node::Leaf(Visual::Dial {
                value: 0.25,
                diameter: Some(48.)
            })
        ));
        assert!(matches!(
            tree.nodes[1],
            Node::Leaf(Visual::SliderTrack {
                value: 0.75,
                readout: None
            })
        ));
        Ok(())
    })
}

#[test]
fn controls_preserve_labels_and_formatted_readouts_when_normalizing_values() -> Result<()> {
    let tree = build_once(
        r#"
        local controls = require("@test/ui/controls")
        return ui.column {
            controls.labeledKnob {
                id = "gain", label = "Gain", readout = "-6 dB",
                value = -6, min = -12, max = 0, onValueChange = error,
            },
            controls.slider {
                id = "mix", readout = "75%", value = 75, max = 100, onValueChange = error,
            },
        }
    "#,
    )?;
    assert!(matches!(&tree.nodes[0],
        Node::Leaf(Visual::LabeledDial { label, value: 0.5, readout })
        if label == "Gain" && readout == "-6 dB"));
    assert!(matches!(&tree.nodes[1],
        Node::Leaf(Visual::SliderTrack { value: 0.75, readout: Some(readout) })
        if readout == "75%"));
    Ok(())
}

#[gpui::test]
fn a_standalone_meter_draws_a_half_filled_track_beside_its_readout(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        return {createView = function()
            return {build = function()
                return ui.levelMeter {value = 0.5, readout = "-6 dB"}
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, _, _) = interactive_view(cx, &mut instance);
    let theme = Theme::default();
    let quads = cx.update(|window, _| window.painted_quads());
    let width = |color: gpui::Rgba| {
        quads
            .iter()
            .find(|quad| quad.background == color.into())
            .unwrap_or_else(|| panic!("missing meter paint for {color:?}"))
            .bounds
            .size
            .width
            .as_f32()
    };
    assert!(width(theme.control) > 0.);
    assert!((width(theme.accent) * 2. - width(theme.control)).abs() <= 1.);
}

#[gpui::test]
fn labeled_dial_shares_its_target_with_the_text(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local controls = require("@test/ui/controls")
        return {createView = function()
            return {build = function()
                return controls.labeledDial {
                    id = "gain", label = "Gain", value = 0.5, readout = "-6 dB",
                    dragStart = "immediate", onDrag = function() end,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    let Action::Input(target, Input::Drag(event)) = rx.try_recv().unwrap().1 else {
        panic!("expected the labeled dial to receive the press");
    };
    assert_eq!(target.key, "gain");
    assert_eq!(event.phase, DragPhase::Start);
}

#[gpui::test]
fn dragging_the_readout_adjusts_the_labeled_knob(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local controls = require("@test/ui/controls")
        local log = {}
        return {log = log, createView = function()
            local gain = -10
            return {build = function()
                return ui.column {
                    controls.sliderTrack {value = 0},
                    controls.labeledKnob {
                        id = "gain", label = "Gain", readout = `{gain} dB`,
                        value = gain, min = -20, max = 0,
                        onValueChange = function(event)
                            assert(event.id == "gain")
                            gain = event.value
                            table.insert(log, {event.phase, gain})
                            ui.notify()
                        end,
                    },
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let log: Table = instance.exports().get("log").unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let readout = center + point(px(0.), px(23.));
    let keys = Modifiers::default();
    let mut check = |cx: &mut VisualTestContext, index, phase: &str, expected: f64| {
        block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        flush_events(cx, &mut instance, &mut rx);
        let entry: Table = log.get(index).unwrap();
        assert_eq!(entry.get::<String>(1).unwrap(), phase);
        assert!((entry.get::<f64>(2).unwrap() - expected).abs() < 0.001);
    };
    cx.simulate_mouse_down(readout, MouseButton::Left, keys);
    check(cx, 1, "start", -10.);
    cx.simulate_mouse_move(readout - point(px(0.), px(30.)), MouseButton::Left, keys);
    check(cx, 2, "update", -6.);
    cx.simulate_keystrokes("escape");
    check(cx, 3, "cancel", -10.);
}

#[gpui::test]
fn knob_and_slider_share_a_luau_value_through_rebuilds(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local controls = require("@test/ui/controls")
        local log = {}
        return {log = log, createView = function()
            local gain = 0
            return {build = function()
                local snapshot = gain
                local function change(event)
                    assert(snapshot == gain, "expected the latest callback")
                    gain = event.value
                    table.insert(log, {event.id, event.phase, gain})
                    ui.notify()
                end
                return ui.column {
                    controls.knob { id = "knob", value = gain, min = -50, max = 50, diameter = 48, onValueChange = change },
                    controls.slider { id = "slider", value = gain, min = -50, max = 50, onValueChange = change },
                }
            end}
        end}
    "#).unwrap();
    let log: Table = instance.exports().get("log").unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let left = MouseButton::Left;
    let keys = Modifiers::default();
    let shift = Modifiers {
        shift: true,
        ..keys
    };
    let control = Modifiers {
        control: true,
        ..keys
    };
    let knob = center - point(px(34.), px(16.));
    let slider = center + point(px(0.), px(24.));
    let measured = rx.try_recv().unwrap();
    assert!(
        matches!(&measured.1, Action::Input(target, Input::Measured(..)) if target.key == "slider")
    );
    block_on(instance.dispatch(measured)).unwrap();
    assert!(rx.is_empty());
    let mut step = 0;
    let mut check = |cx: &mut VisualTestContext, id: &str, phase: &str, expected: f64| {
        block_on(instance.dispatch(rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        flush_events(cx, &mut instance, &mut rx);
        step += 1;
        let entry: Table = log.get(step).unwrap();
        assert_eq!(entry.get::<String>(1).unwrap(), id);
        assert_eq!(entry.get::<String>(2).unwrap(), phase);
        let actual: f64 = entry.get(3).unwrap();
        assert!(
            (actual - expected).abs() < 0.001,
            "step {step}: {actual} != {expected}"
        );
    };

    cx.simulate_mouse_down(knob, left, keys);
    check(cx, "knob", "start", 0.);
    let up = knob - point(px(0.), px(30.));
    cx.simulate_mouse_move(up, left, keys);
    check(cx, "knob", "update", 20.);
    let right = up + point(px(30.), px(0.));
    cx.simulate_mouse_move(right, left, shift);
    check(cx, "knob", "update", 22.);
    cx.simulate_mouse_move(right + point(px(3.), px(0.)), left, control);
    check(cx, "knob", "update", 20.);
    cx.simulate_mouse_move(right, left, keys);
    check(cx, "knob", "update", 22.);
    cx.simulate_mouse_up(right, left, keys);
    check(cx, "knob", "end", 22.);

    cx.simulate_mouse_down(slider, left, keys);
    check(cx, "slider", "start", 22.);
    cx.simulate_mouse_move(slider + point(px(116.), px(0.)), left, keys);
    check(cx, "slider", "update", 50.);
    cx.simulate_mouse_move(slider - point(px(29.), px(0.)), left, keys);
    check(cx, "slider", "update", -3.);
    cx.simulate_keystrokes("escape");
    check(cx, "slider", "cancel", 22.);
    cx.simulate_mouse_up(slider, left, keys);
    assert!(rx.is_empty());
}

#[gpui::test]
fn scrollbar_tracks_native_wheel_drags_and_escape(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local scrolling = require("@test/ui/scroll")
        local positions = {}
        return {positions = positions, createView = function()
            local scroll = ui.scrollHandle()
            return {build = function()
                local rows = ui.column({}, {
                    id = "items", height = 500, flex = "none",
                    onBounds = function(e) table.insert(positions, e.bounds.y) end,
                })
                return scrolling.bar {
                    id = "list", width = 240, height = 200, children = {rows}, scrollHandle = scroll,
                }
            end}
        end}
    "#).unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Pixels(point(px(0.), px(-50.))),
        ..Default::default()
    });
    flush_events(cx, &mut instance, &mut rx);
    let thumb = center + point(px(115.), px(-65.));
    let keys = Modifiers::default();
    cx.simulate_mouse_down(thumb, MouseButton::Left, keys);
    flush_events(cx, &mut instance, &mut rx);
    for dy in [40., 180.] {
        cx.simulate_mouse_move(thumb + point(px(0.), px(dy)), MouseButton::Left, keys);
        flush_events(cx, &mut instance, &mut rx);
    }
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut instance, &mut rx);
    let positions: Vec<f32> = instance.exports().get("positions").unwrap();
    let top = f32::from(center.y) - 100.;
    assert_eq!(
        positions,
        [top, top - 50., top - 150., top - 300., top - 50.]
    );
}

#[gpui::test]
fn horizontal_scrollbar_seeks_and_follows_a_handle_request(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local scrolling = require("@test/ui/scroll")
        local positions = {}
        return {positions = positions, createView = function()
            local scroll = ui.scrollHandle()
            return {build = function()
                local strip = ui.row({}, {
                    id = "strip", width = 400, height = 60, flex = "none",
                    onBounds = function(e) table.insert(positions, e.bounds.x) end,
                    onClick = function() scroll:scrollTo({x = 0, y = 0}); ui.notify() end,
                })
                return scrolling.bar {
                    id = "list", width = 200, height = 80, children = {strip},
                    scrollHandle = scroll, axis = "horizontal",
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_click(center + point(px(60.), px(35.)), Modifiers::default());
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_click(center, Modifiers::default());
    flush_events(cx, &mut instance, &mut rx);
    let positions: Vec<f32> = instance.exports().get("positions").unwrap();
    let left = f32::from(center.x) - 100.;
    assert_eq!(positions, [left, left - 200., left]);
}

#[gpui::test]
fn navigation_footer_resizes_to_its_limit_and_restores_the_preview(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local navigation = require("@test/ui/navigation")
        local heights = {}
        return {heights = heights, createView = function()
            local scroll = ui.scrollHandle()
            local height = 60
            return {build = function()
                local footer = ui.column({}, {
                    id = "preview", height = "full",
                    onSize = function(e) table.insert(heights, e.size.height) end,
                })
                return navigation.footer {
                    id = "library", width = 200, height = 200, scrollHandle = scroll,
                    children = {navigation.section {
                        title = "Sounds",
                        children = {navigation.item { id = "bass", text = "Bass", selected = true }},
                    }},
                    footer = footer, footerHeight = height,
                    onHeightChange = function(e) height = e.value; ui.notify() end,
                }
            end}
        end}
    "#).unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    let grip = center + point(px(0.), px(37.));
    let keys = Modifiers::default();
    cx.simulate_mouse_down(grip, MouseButton::Left, keys);
    for dy in [-20., -170., 90.] {
        cx.simulate_mouse_move(grip + point(px(0.), px(dy)), MouseButton::Left, keys);
        flush_events(cx, &mut instance, &mut rx);
    }
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut instance, &mut rx);
    let heights: Vec<f32> = instance.exports().get("heights").unwrap();
    // The preview content starts below its one-pixel top border.
    assert_eq!(heights, [59., 79., 139., 31., 59.]);
}

#[gpui::test]
fn tab_strips_scroll_with_fixed_actions_and_select_by_key(cx: &mut TestAppContext) {
    for tabs in ["controlTabs", "choiceTabs"] {
        let mut instance = instantiate(&r#"
            local ui = require("@test/ui")
            local navigation = require("@test/ui/navigation")
            local selected = {}
            return {selected = selected, createView = function()
                local items = {}
                for i = 1, 10 do items[i] = { id = tostring(i), text = "Instrument" } end
                local scroll = ui.scrollHandle()
                local key = "1"
                return {build = function()
                    return navigation.TABS {
                        id = "tabs", items = items, selected = key, width = 180, scrollHandle = scroll,
                        actions = ui.rule {id = "end", width = 30, height = 28, onClick = function()
                            scroll:scrollTo({x = 10000, y = 0})
                            ui.notify()
                        end},
                        onSelect = function(id) key = id; table.insert(selected, id); ui.notify() end,
                    }
                end}
            end}
        "#.replace("TABS",tabs)).unwrap();
        let (cx, mut rx, center) = interactive_view(cx, &mut instance);
        for x in [-85., 75., 55.] {
            cx.simulate_click(center + point(px(x), px(0.)), Modifiers::default());
            flush_events(cx, &mut instance, &mut rx);
        }
        let selected: Vec<String> = instance.exports().get("selected").unwrap();
        assert_eq!(selected, ["1", "10"], "{tabs}");
    }
}

#[gpui::test]
fn branch_actions_and_nested_groups_have_independent_hit_targets(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local navigation = require("@test/ui/navigation")
        local log = {}
        return {log = log, createView = function()
            local branch, group, selected = false, false, false
            return {build = function()
                return ui.column({ navigation.chevronBranch {
                    id = "takes", title = "Takes", expanded = branch,
                    onToggle = function(open) branch = open; table.insert(log, "branch"); ui.notify() end,
                    actions = ui.rule {id = "add", width = 32, height = 32,
                        onClick = function() table.insert(log, "add") end},
                    children = function()
                        assert(branch)
                        return {navigation.controlGroup {
                            id = "group", title = "Group", expanded = group,
                            onToggle = function(open) group = open; table.insert(log, "group"); ui.notify() end,
                            children = function()
                                assert(group)
                                return {navigation.item {
                                    id = "take", text = "Take 1", selected = selected,
                                    onClick = function()
                                        selected = not selected
                                        table.insert(log, tostring(selected))
                                        ui.notify()
                                    end,
                                }}
                            end,
                        }}
                    end,
                } }, {width = 200, height = 128})
            end}
        end}
    "#).unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    for (x, y) in [
        (85., -48.),
        (0., -48.),
        (0., -16.),
        (0., 16.),
        (0., -48.),
        (0., -48.),
        (0., 16.),
    ] {
        cx.simulate_click(center + point(px(x), px(y)), Modifiers::default());
        flush_events(cx, &mut instance, &mut rx);
    }
    let log: Vec<String> = instance.exports().get("log").unwrap();
    assert_eq!(
        log,
        [
            "add", "branch", "group", "true", "branch", "branch", "false"
        ]
    );
}

#[test]
fn signals_keep_the_original_coordinates_of_the_visible_samples() -> Result<()> {
    let tree = build_once(
        r#"
        local plots = require("@test/ui/plots")
        local range = { start = 0.25, span = 0.5 }
        local values = { 1, 0.25, 0.75, 0 }
        local function wave(id, value)
            return plots.waveform { id = id, interval = range, peaks = values, value = value, onValueChange = error }
        end
        local result = ui.column {
            plots.scope { id = "scope", samples = { -1, -0.5, 0, 0.5, 1 }, interval = range },
            plots.spectrum {
                id = "spectrum", interval = range,
                channels = { { values = values, color = 0x2dd4bf }, { values = { 0.5 }, color = 0xf472b6 } },
            },
            wave("in", 0.625),
            wave("out", 0.1),
        }
        values[2] = 1
        return result
    "#,
    )?;
    assert!(
        matches!(&tree.nodes[0], Node::Leaf(Visual::Scope(values)) if values.values.as_ref() == [-0.5, 0., 0.5])
    );
    let Node::Leaf(Visual::Spectrum(channels)) = &tree.nodes[1] else {
        panic!("expected spectrum")
    };
    assert_eq!(channels.len(), 2);
    assert_eq!(channels[0].0.values.as_ref(), [0.25, 0.75]);
    assert_eq!(channels[0].1, gpui::rgb(0x2dd4bf));
    assert_eq!(channels[1].0.values.as_ref(), [0.5]);
    assert!(
        matches!(&tree.nodes[2], Node::Leaf(Visual::Waveform { peaks, playhead: 0.625 })
        if peaks.values.as_ref() == [0.25, 0.75] && (peaks.first, peaks.total) == (1, 4)
            && (peaks.start, peaks.span) == (0.25, 0.5))
    );
    assert!(matches!(
        &tree.nodes[3],
        Node::Leaf(Visual::Waveform { playhead: 0.1, .. })
    ));
    Ok(())
}

#[gpui::test]
fn zoom_anchors_to_the_pointer_and_pan_cancels_across_rebuilds(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local plots = require("@test/ui/plots")
        local log = {}
        return {log = log, createView = function()
            local view = nil
            return {build = function()
                return plots.scope {
                    id = "scope", samples = {0, 1, -1, 0}, interval = view, width = 200, height = 100,
                    onIntervalChange = function(e)
                        view = e.interval
                        table.insert(log, {view.start, view.span})
                        ui.notify()
                    end,
                }
            end}
        end}
    "#).unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    let position = center - point(px(50.), px(0.));
    let zoom = ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(240.))),
        ..Default::default()
    };
    cx.simulate_event(ScrollEvent {
        delta: ScrollDelta::Lines(point(2., 1.)),
        ..zoom.clone()
    });
    cx.simulate_event(zoom.clone());
    cx.simulate_event(ScrollEvent {
        delta: ScrollDelta::Lines(point(0., 7.5)),
        ..zoom.clone()
    });
    flush_events(cx, &mut instance, &mut rx);
    let left = MouseButton::Left;
    let keys = Modifiers::default();
    cx.simulate_mouse_down(center, left, keys);
    cx.simulate_event(zoom.clone());
    cx.simulate_mouse_move(position, left, keys);
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_event(ScrollEvent {
        delta: ScrollDelta::Lines(point(0., -100.)),
        ..zoom
    });
    flush_events(cx, &mut instance, &mut rx);
    let intervals: Vec<[f32; 2]> = instance.exports().get("log").unwrap();
    assert_eq!(
        intervals,
        [
            [0.125, 0.5],
            [0.1875, 0.25],
            [0.1875, 0.25],
            [0.25, 0.25],
            [0.1875, 0.25],
            [0., 1.],
        ]
    );
}

#[gpui::test]
fn waveform_and_playhead_seek_absolutely_and_alt_at_press_selects_pan(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local plots = require("@test/ui/plots")
        local seeks, pans = {}, {}
        return {seeks = seeks, pans = pans, createView = function()
            local value = 0.5
            local view = {start = 0.25, span = 0.5}
            local function seek(e)
                value = e.value
                table.insert(seeks, value)
                ui.notify()
            end
            local function pan(e)
                view = e.interval
                table.insert(pans, view.start)
                ui.notify()
            end
            return {build = function()
                return ui.column({
                    plots.mediaPlayhead {id = "seek", height = 40, value = value, onValueChange = seek},
                    plots.waveform {
                        id = "wave", peaks = {0.5, 1, 0, 0.25}, value = value, height = 40,
                        interval = view, onValueChange = seek, onIntervalChange = pan,
                    },
                }, { width = 200, height = 80 })
            end}
        end}
    "#).unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    let left = MouseButton::Left;
    let keys = Modifiers::default();
    let point_on_wave = center + point(px(50.), px(20.));
    cx.simulate_click(center - point(px(50.), px(20.)), keys);
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_mouse_down(point_on_wave, left, keys);
    cx.simulate_mouse_move(point_on_wave + point(px(100.), px(0.)), left, keys);
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_mouse_down(point_on_wave, left, Modifiers { alt: true, ..keys });
    let moved = point_on_wave - point(px(50.), px(0.));
    cx.simulate_mouse_move(moved, left, keys);
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_mouse_up(moved, left, keys);
    flush_events(cx, &mut instance, &mut rx);
    let seeks: Vec<f32> = instance.exports().get("seeks").unwrap();
    let pans: Vec<f32> = instance.exports().get("pans").unwrap();
    assert_eq!(seeks, [0.25, 0.25, 0.625, 0.75, 0.25]);
    assert_eq!(pans, [0.25, 0.375, 0.375]);
}

#[test]
fn invalid_signal_data_fails_at_build_and_axes_use_the_visible_range() -> Result<()> {
    let tree = build_once(
        r#"
        local plots = require("@test/ui/plots")
        assert(not pcall(plots.scope, {id = "scope", samples = {}, interval = {start = 0.9, span = 0.5}}))
        assert(not pcall(plots.scope, {id = "scope", samples = {}, interval = {start = 0, span = 0}}))
        assert(not pcall(plots.spectrum, {id = "spectrum", channels = {{values = {}, color = -1}}}))
        assert(not pcall(plots.waveform, {id = "wave", peaks = {}, value = 0/0, onValueChange = error}))
        assert(not pcall(plots.mediaPlayhead, {id = "seek", value = 0.5}))
        local labels = {}
        local plot = plots.spectrum {
            id = "plot", channels = {}, interval = {start = 0.25, span = 0.5},
            formatFrequency = function(x)
                table.insert(labels, x)
                return tostring(x)
            end,
        }
        assert(labels[1] == 0.25 and labels[2] == 0.5 and labels[3] == 0.75)
        return plot
    "#,
    )?;
    assert!(
        tree.nodes.iter().any(
            |node| matches!(node, Node::Leaf(Visual::Spectrum(channels)) if channels.is_empty())
        )
    );
    Ok(())
}
