use std::fs;

use anyhow::Result;
use futures_lite::future::block_on;
use gpui::{
    Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px,
};
use lightforest_runtime::mlua::{Function, Table};
use lightforest_runtime::{InstanceConfig, Runtime};
use lightforest_ui::graphics::ImageSource;
use lightforest_ui::theme::Theme;
use tempfile::tempdir;

use super::support::*;
use crate::tree::{ElementTree, Node, Visual};
use crate::{Action, Event, Instance, library};

#[gpui::test]
fn playhead_uses_unchanged_bounds_after_replacing_a_range(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local timeline = require("@test/ui/timeline")
        local plots = require("@test/ui/plots")
        local log = {}
        return {log = log, createView = function()
            local first = true
            return {build = function()
                if first then
                    first = false
                    return timeline.playbackRange {
                        id = "time", frames = 100, range = {start = 0, finish = 100},
                        height = 32, width = 200, onRangeChange = error,
                    }
                end
                return plots.mediaPlayhead {
                    id = "time", value = 0, height = 32, width = 200,
                    onValueChange = function(e) table.insert(log, e.value) end,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    let measurement = rx.try_recv().unwrap();
    let id = measurement.0;
    block_on(instance.dispatch(measurement)).unwrap();

    // The mount and its bounds stay the same, so GPUI need not measure again.
    block_on(instance.notify(id)).unwrap();
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    flush_events(cx, &mut instance, &mut rx);
    let values: Vec<f32> = instance.exports().get("log").unwrap();
    assert_eq!(values, [0.5]);
}

#[gpui::test]
fn timeline_wheel_axes_and_clipped_edges_keep_separate_roles(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local timeline = require("@test/ui/timeline")
        local log = {pans = {}, edits = {}, positions = {}}
        return {log = log, createView = function()
            local view = {start = 0.25, span = 0.5}
            local c = {start = 10, length = 20}
            local function navigate(e)
                view = e.interval
                table.insert(log.pans, view.start)
                ui.notify()
            end
            return {build = function()
                local lane = timeline.trackLane {
                    id = "lane", height = 100, frames = 100, value = 0.5,
                    interval = view, onIntervalChange = navigate,
                    clips = {{id = "a", clip = c, color = 0xabcdef, text = "A", peaks = {0.5, 1}}},
                    onClipChange = function(e)
                        c = e.clip
                        table.insert(log.edits, {e.edit, e.phase, c.start})
                        ui.notify()
                    end,
                }
                return ui.column({
                    timeline.ruler {id = "ruler", frames = 100, value = 0.5, height = 40,
                        interval = view, onIntervalChange = navigate, onValueChange = error},
                    ui.column({
                        ui.column({lane}, {id = "body", height = 400, flex = "none",
                            onBounds = function(e) table.insert(log.positions, e.bounds.y) end}),
                    }, {id = "scroll", overflowX = "scroll", overflowY = "scroll", height = 100}),
                }, {width = 200, height = 140})
            end}
        end}
    "#,
    )
    .unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    // Five of the fifty visible frames remain. The lane rule and the two-pixel
    // inset sit above the caption, and the right edge occupies its last pixel.
    let caption = cx.update(|window, _| {
        let scale = window.scale_factor();
        let quad = window
            .painted_quads()
            .into_iter()
            .find(|q| q.background == gpui::rgb(0xabcdef).into())
            .expect("the visible part of the clip has a caption");
        let b = quad.bounds;
        [b.left(), b.top(), b.size.width, b.size.height].map(|p| p.as_f32() / scale)
    });
    assert_eq!(
        caption,
        [
            f32::from(center.x) - 100.,
            f32::from(center.y) - 27.,
            19.,
            18.
        ]
    );
    let start = center - point(px(99.), px(0.));
    let keys = Modifiers::default();
    cx.simulate_mouse_down(start, MouseButton::Left, keys);
    cx.simulate_mouse_move(start + point(px(300.), px(0.)), MouseButton::Left, keys);
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut instance, &mut rx);
    for (y, dx, dy) in [(0., -50., 0.), (-50., 50., 0.), (0., 0., -20.)] {
        cx.simulate_event(ScrollEvent {
            position: center + point(px(0.), px(y)),
            delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
            ..Default::default()
        });
        flush_events(cx, &mut instance, &mut rx);
    }
    let log: Table = instance.exports().get("log").unwrap();
    let pans: Vec<f32> = log.get("pans").unwrap();
    let edits: Vec<Vec<String>> = log.get("edits").unwrap();
    let positions: Vec<f32> = log.get("positions").unwrap();
    assert_eq!(edits[0], ["move", "start", "10"]);
    assert_eq!(edits[1], ["move", "update", "80"]);
    assert_eq!(edits[2], ["move", "cancel", "10"]);
    assert_eq!(pans, [0.375, 0.25]);
    assert_eq!(positions, [positions[0], positions[0] - 20.]);
}

#[gpui::test]
fn timeline_clip_gestures_use_the_press_snapshot(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local timeline = require("@test/ui/timeline")
        local log = {}
        return {log = log, createView = function()
            local clip = {start = 30, length = 40, offset = 10, sourceLength = 60, fadeIn = 8, fadeOut = 12}
            return {build = function()
                return timeline.trackLane {
                    id = "lane", width = 200, height = 60, frames = 100, snap = 5,
                    clips = {{id = "a", clip = clip, color = 0xabcdef, text = "A"}},
                    onClipChange = function(e)
                        clip = e.clip
                        table.insert(log, {e.edit, e.phase, clip.start, clip.length, clip.offset, clip.fadeIn, clip.fadeOut})
                        ui.notify()
                    end,
                }
            end}
        end}
    "#).unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    let left = MouseButton::Left;
    let keys = Modifiers::default();
    for (x, dx, alt) in [
        (0., 13., false),
        (-39., -30., false),
        (39., -70., false),
        (0., 60., true),
    ] {
        let start = center + point(px(x), px(0.));
        cx.simulate_mouse_down(start, left, Modifiers { alt, ..keys });
        cx.simulate_mouse_move(start + point(px(dx), px(0.)), left, keys);
        flush_events(cx, &mut instance, &mut rx);
        cx.simulate_keystrokes("escape");
        flush_events(cx, &mut instance, &mut rx);
    }
    cx.simulate_mouse_down(center, left, keys);
    let shifted = center + point(px(12.), px(0.));
    cx.simulate_mouse_move(
        shifted,
        left,
        Modifiers {
            shift: true,
            ..keys
        },
    );
    flush_events(cx, &mut instance, &mut rx);
    cx.simulate_mouse_up(
        shifted,
        left,
        Modifiers {
            shift: true,
            ..keys
        },
    );
    flush_events(cx, &mut instance, &mut rx);
    let log: Vec<Vec<String>> = instance.exports().get("log").unwrap();
    assert_eq!(log.len(), 15, "{log:?}");
    assert_eq!(log[1], ["move", "update", "35", "40", "10", "8", "12"]);
    assert_eq!(log[4], ["trimStart", "update", "20", "50", "0", "8", "12"]);
    assert_eq!(log[7], ["trimEnd", "update", "30", "5", "10", "2", "3"]);
    assert_eq!(log[10], ["slip", "update", "30", "40", "20", "8", "12"]);
    for i in [2, 5, 8, 11] {
        assert_eq!(log[i][1..], ["cancel", "30", "40", "10", "8", "12"]);
    }
    assert_eq!(log[14], ["move", "end", "36", "40", "10", "8", "12"]);
}

#[gpui::test]
fn timeline_keys_ranges_and_timecode_drag_independently(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local timeline = require("@test/ui/timeline")
        local log = {}
        return {log = log, createView = function()
            local keys = {{frame = 20, value = 0}, {frame = 50, value = 0.5}, {frame = 65, value = 1}}
            local range = {start = 25, finish = 75}
            local position = 0.3
            return {build = function()
                return ui.column({
                    timeline.keyLane {
                        id = "keys", width = 200, height = 80, keys = keys, color = 1, frames = 100,
                        onKeyChange = function(e)
                            keys[e.index] = e.key
                            table.insert(log, {e.key.frame, e.key.value})
                            ui.notify()
                        end,
                    },
                    timeline.playbackRange {
                        id = "range", range = range, height = 20, frames = 100,
                        onRangeChange = function(e)
                            range = e.range
                            table.insert(log, {range.start, range.finish})
                            ui.notify()
                        end,
                    },
                    timeline.timecode {id = "clock", height = 40, frames = 100, value = position,
                        onValueChange = function(e) position = e.value; table.insert(log, {position, 0}); ui.notify() end},
                }, {width = 200, height = 140})
            end}
        end}
    "#).unwrap();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    let left = MouseButton::Left;
    let keys = Modifiers::default();
    for (x, y, dx, dy) in [
        (0., -30., 60., -20.),
        (-50., 20., 150., 0.),
        (50., 20., -150., 0.),
        (0., 50., 20., 0.),
    ] {
        let start = center + point(px(x), px(y));
        cx.simulate_mouse_down(start, left, keys);
        cx.simulate_mouse_move(start + point(px(dx), px(dy)), left, keys);
        flush_events(cx, &mut instance, &mut rx);
        cx.simulate_keystrokes("escape");
        flush_events(cx, &mut instance, &mut rx);
    }
    let log: Vec<[f32; 2]> = instance.exports().get("log").unwrap();
    assert_eq!(
        log,
        [
            [50., 0.5],
            [64., 0.75],
            [50., 0.5],
            [25., 75.],
            [74., 75.],
            [25., 75.],
            [25., 75.],
            [25., 26.],
            [25., 75.],
            [0.3, 0.],
            [0.5, 0.],
            [0.3, 0.],
        ]
    );
}

#[test]
fn timeline_visuals_accept_display_data_without_interactions() -> Result<()> {
    let tree = build_once(
        r#"
        local timeline = require("@test/ui/timeline")
        local points = {{x = 0, y = 0.2}, {x = 0.75, y = 1}}
        local curve = timeline.keyCurve {points = points, color = 0x112233}
        points[1].x = 1
        return ui.stack({
            curve,
            timeline.timeScale {labels = {"0", "1"}},
            timeline.trackGrid {divisions = 2},
            timeline.playheadLine {value = 0.25, cap = true},
            timeline.trackHeading {text = "A", color = 1},
            timeline.clipFace {
                text = "B", color = 1, selected = true, fadeOut = 0.25,
                preview = timeline.peakEnvelope {peaks = {0, 0.5, 1}, color = 1},
            },
            timeline.rangeTrack {start = 0.1, finish = 0.5},
            timeline.timeReadout("01:23"),
        })
    "#,
    )?;
    assert!(tree.interactions.is_empty());
    assert!(
        matches!(&tree.nodes[0], Node::Leaf(Visual::KeyCurve { points, .. }) if points[0].x == 0.)
    );
    assert!(tree.nodes.iter().any(|node| matches!(
        node,
        Node::ClipFace {
            selected: true,
            fades: [0., 0.25],
            preview: Some(index),
            ..
        } if matches!(tree.nodes[index.0], Node::Leaf(Visual::PeakEnvelope { .. }))
    )));
    Ok(())
}

#[test]
fn a_clip_preview_cannot_also_appear_outside_the_track() {
    let error = build_once(
        r#"
        local timeline = require("@test/ui/timeline")
        local child = ui.text("frame")
        local face = timeline.clipFace {text = "B", color = 1, preview = child}
        return ui.row({child, timeline.trackGrid {divisions = 2, content = face}})
    "#,
    )
    .err()
    .unwrap();
    assert!(error.to_string().contains("only appear once"));
}

#[test]
fn timeline_projects_frames_and_crops_source_peaks() -> Result<()> {
    let tree = build_once(
        r#"
        local timeline = require("@test/ui/timeline")
        local view = {start = 0.25, span = 0.5}
        local keys = {{frame = 0, value = 0.2}, {frame = 20, value = 0.8}}
        assert(timeline.keyValueAt({}, 0) == nil)
        assert(timeline.keyValueAt(keys, 10) == 0.5 and timeline.keyValueAt(keys, 10, true) == 0.2)
        assert(timeline.keyValueAt(keys, -1) == 0.2 and timeline.keyValueAt(keys, 25) == 0.8)
        assert(not pcall(timeline.trackGrid, {divisions = -1}))
        assert(not pcall(timeline.timeScale, {labels = {[2] = "1"}}))
        assert(not pcall(timeline.rangeTrack, {start = 0.75, finish = 0.25}))
        assert(not pcall(timeline.keyCurve, {color = 1, points = {{x = 1, y = 0/0}}}))
        assert(not pcall(timeline.clipWaveform, {clip = {start = 0, length = 2, sourceLength = 1}, peaks = {}, color = 0}))
        return ui.column({
            timeline.ruler {
                id = "ruler", frames = 120, frameRate = 24, divisions = 2, interval = view,
                value = 0.375, onValueChange = error,
            },
            timeline.playhead {value = 0.8, interval = view},
            timeline.timecode {id = "clock", frames = 120, frameRate = 24, value = 0.375, onValueChange = error},
            timeline.clipWaveform {
                clip = {start = 32, length = 2, offset = 3, sourceLength = 8},
                peaks = {0, 0.5, 1, 0.75}, color = 1,
            },
            timeline.clipWaveform {
                clip = {start = 0, length = 1, offset = 98, sourceLength = 100},
                peaks = {0.5, 0.75}, color = 2,
            },
        })
    "#,
    )?;
    let mut lines = Vec::new();
    let mut slices = Vec::new();
    for node in &tree.nodes {
        match node {
            Node::Leaf(Visual::Playhead { value, .. }) => lines.push(*value),
            Node::Leaf(Visual::PeakEnvelope { peaks, .. }) => slices.push(peaks),
            _ => {}
        }
    }
    assert!(tree.nodes.iter().any(
        |n| matches!(n, Node::Leaf(Visual::TimeScale(labels)) if labels == &["1:06", "2:12"])
    ));
    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, Node::Leaf(Visual::TimeReadout(text)) if text == "00:00:01:21"))
    );
    assert_eq!(lines, [0.25]);
    assert_eq!((slices[0].first, slices[0].total), (1, 4));
    assert_eq!(slices[0].values.as_ref(), [0.5, 1.]);
    assert_eq!(slices[1].values.as_ref(), [0.75]);
    Ok(())
}

// Supply a manual clock so the example can be exercised at exact timestamps.
fn playback_example(source: &'static str) -> Instance {
    let app = tempdir().unwrap();
    fs::write(
        app.path().join("init.luau"),
        r#"
            require("@app/example").init()
            local create = require("@app/runtime").create
            local time = require("@app/time")
            local dirty = false
            return {
                createView = function()
                    return create({notify = function() dirty = true end})
                end,
                tick = function(now)
                    dirty = false
                    if time.callback then time.callback(now) end
                    return dirty, time.callback ~= nil
                end,
            }
        "#,
    )
    .unwrap();
    Runtime::builder()
        .library("media", lightforest_media_luau::library())
        .library(
            "app",
            library()
                .source(
                    "time",
                    r#"
                    local time = {}
                    function time.now() return 10 end
                    function time.onFrame(callback)
                        time.callback = callback
                        return function() time.callback = nil end
                    end
                    return time
                "#,
                )
                .source(
                    "runtime",
                    r#"
                    local app = {}
                    function app.registerView(spec) app.create = spec.create end
                    return app
                "#,
                )
                .source("example", source),
        )
        .build()
        .unwrap()
        .load_module(app.path())
        .unwrap()
        .instantiate(InstanceConfig::new())
        .map(Instance::new)
        .unwrap()
}

fn timeline_example() -> Instance {
    playback_example(include_str!(
        "../../../.lightforest/extensions/04-timeline/app/init.luau"
    ))
}

#[test]
fn video_player_advances_the_surface_between_control_updates() -> Result<()> {
    block_on(async {
        let mut instance = playback_example(include_str!(
            "../../../.lightforest/extensions/05-video-player/app/init.luau"
        ));
        let mut mount = Mount::new(1, &mut instance).await?;
        let tree = mount.trees.try_recv()?;
        mount.rendered(&mut instance).await?;
        let picture = tree
            .interactions
            .iter()
            .find(|(_, props)| props.target.key == "picture")
            .unwrap()
            .0;
        let Node::Leaf(Visual::Image(ImageSource::Surface(surface))) = &tree.nodes[picture.0]
        else {
            panic!("expected a video surface");
        };
        let first = surface.current().unwrap();
        instance.dispatch(mount.click(&tree, *picture)).await?;
        mount.trees.try_recv()?;
        mount.rendered(&mut instance).await?;
        let tick: Function = instance.exports().get("tick")?;
        assert_eq!(
            instance.call::<(bool, bool)>(tick.clone(), 10.06).await?,
            (false, true)
        );
        assert!(first != surface.current().unwrap());
        assert_eq!(
            instance.call::<(bool, bool)>(tick.clone(), 10.15).await?,
            (true, true)
        );
        instance.dispatch(Event(mount.id, Action::Close)).await?;
        assert_eq!(
            instance.call::<(bool, bool)>(tick, 10.2).await?,
            (false, false)
        );
        Ok(())
    })
}

#[test]
fn timeline_playback_uses_elapsed_time_and_stops_on_close() -> Result<()> {
    block_on(async {
        let mut instance = timeline_example();
        let mut mount = Mount::new(1, &mut instance).await?;
        let tree = mount.trees.try_recv()?;
        mount.rendered(&mut instance).await?;
        let play = tree
            .interactions
            .iter()
            .find(|(_, item)| item.target.key == "transport/toggle")
            .unwrap()
            .0;
        instance.dispatch(mount.click(&tree, *play)).await?;
        mount.trees.try_recv()?;
        mount.rendered(&mut instance).await?;
        let tick = instance.exports().get::<Function>("tick")?;
        assert_eq!(
            instance.call::<(bool, bool)>(tick.clone(), 10.01).await?,
            (false, true)
        );
        assert_eq!(
            instance.call::<(bool, bool)>(tick.clone(), 10.5).await?,
            (true, true)
        );
        instance.notify(mount.id).await?;
        let updated = mount.trees.try_recv()?;
        assert!(updated.nodes.iter().any(
            |node| matches!(node, Node::Leaf(Visual::TimeReadout(text)) if text == "00:00:06:12")
        ));
        instance.dispatch(Event(mount.id, Action::Close)).await?;
        assert_eq!(
            instance.call::<(bool, bool)>(tick, 11.0).await?,
            (false, false)
        );
        Ok(())
    })
}

#[gpui::test]
fn timeline_example_keeps_the_ruler_and_tracks_aligned_and_views_independent(
    cx: &mut TestAppContext,
) {
    let mut instance = timeline_example();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance);
    flush_events(cx, &mut instance, &mut rx);
    let check_lines = |cx: &mut VisualTestContext, fraction: f32| {
        let positions: Vec<f32> = cx.update(|w, _| {
            w.painted_quads()
                .iter()
                .filter(|q| {
                    q.background == Theme::default().foreground.into()
                        && q.bounds.size.width.as_f32() == w.scale_factor()
                        && q.bounds.size.height.as_f32() >= 32. * w.scale_factor()
                })
                .map(|q| q.bounds.left().as_f32() / w.scale_factor())
                .collect()
        });
        let expected = 120. + fraction * (f32::from(center.x) * 2. - 120.);
        assert_eq!(positions.len(), 6, "{positions:?}");
        assert!(
            positions.iter().all(|&x| (x - expected).abs() <= 1.),
            "{positions:?} expected {expected}"
        );
    };
    check_lines(cx, 0.3);
    // A 2x zoom at the center moves 30% of the timeline to 10% of the visible range.
    cx.simulate_event(ScrollEvent {
        position: point(center.x + px(60.), px(68.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(240.))),
        ..Default::default()
    });
    flush_events(cx, &mut instance, &mut rx);
    check_lines(cx, 0.1);
    let mut second = block_on(Mount::new(999, &mut instance)).unwrap();
    let tree = second.trees.try_recv().unwrap();
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|n| matches!(
                n,
                Node::TrackGrid {
                    content: Some(_),
                    ..
                }
            ))
            .count(),
        5
    );
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|n| matches!(n, Node::Leaf(Visual::Playhead { value: 0.3, .. })))
            .count(),
        6
    );
    let mut click = |tree: &ElementTree, key: &str| {
        let index = tree
            .interactions
            .iter()
            .find(|(_, i)| i.target.key == key)
            .unwrap()
            .0;
        block_on(second.rendered(&mut instance)).unwrap();
        block_on(instance.dispatch(second.click(tree, *index))).unwrap();
        second.trees.try_recv().unwrap()
    };
    let changed = click(&tree, "transport/next");
    assert!(
        changed
            .nodes
            .iter()
            .any(|n| matches!(n, Node::Leaf(Visual::TimeReadout(text)) if text == "00:00:06:01"))
    );
    assert!(changed.nodes.iter().any(
        |n| matches!(n, Node::Leaf(Visual::InOutReadout(a, b)) if a == "1:00" && b == "19:00")
    ));
    let frames = click(&changed, "units/tab/frames");
    assert!(
        frames.nodes.iter().any(
            |n| matches!(n, Node::Leaf(Visual::ChoiceSegment(text, true)) if text == "Frames")
        )
    );
    assert!(
        frames.nodes.iter().any(
            |n| matches!(n, Node::Leaf(Visual::InOutReadout(a, b)) if a == "24" && b == "456")
        )
    );
    assert!(
        frames
            .nodes
            .iter()
            .any(|n| matches!(n, Node::Leaf(Visual::TimeReadout(text)) if text == "145"))
    );
}
