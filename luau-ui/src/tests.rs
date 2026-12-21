use std::fs;

use anyhow::Result;
use futures_lite::future::block_on;
use gpui::{
    Context, Entity, EntityId, IntoElement, Modifiers, MouseButton, Overflow, Pixels, Point,
    Render, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext, TouchPhase, VisualTestContext,
    Window, point, px,
};
use lightforest_runtime::mlua::{AnyUserData, Table};
use lightforest_runtime::{Instance, InstanceConfig, Runtime};
use lightforest_ui::components::MediaStatus;
use lightforest_ui::gestures::drag::DragPhase;
use lightforest_ui::icons::{Icon, Lightforest, Tabler};
use lightforest_ui::layout::Columns;
use lightforest_ui::theme::Theme;
use tempfile::tempdir;
use tokio::sync::mpsc;

use crate::tree::{ElementTree, Flex, Node, Scroll, ScrollRequest};
use crate::{Action, Event, View, ViewConnection, Views, library};

fn instantiate(source: &str) -> Result<Instance> {
    let root = tempdir()?;
    fs::write(root.path().join("init.luau"), source)?;
    Runtime::builder()
        .library("test", library())
        .build()?
        .load_module(root.path())?
        .instantiate(InstanceConfig::new())
}

struct Mount {
    id: EntityId,
    trees: mpsc::UnboundedReceiver<ElementTree>,
}

impl Mount {
    async fn new(n: u64, instance: &mut Instance, views: &mut Views) -> Result<Self> {
        let id = EntityId::from(n);
        let (tx, trees) = mpsc::unbounded_channel();
        let factory = instance.exports().get("createView")?;
        let view = instance.call(factory, ()).await?;
        views
            .attach(instance, view, ViewConnection { id, trees: tx })
            .await?;
        Ok(Self { id, trees })
    }

    async fn rendered(&self, instance: &mut Instance, views: &mut Views) -> Result<()> {
        views
            .dispatch(instance, Event(self.id, Action::Rendered))
            .await
    }
    fn button(&mut self, expected: &str) -> Event {
        let tree = self.trees.try_recv().unwrap();
        let Node::Button { text } = &tree.nodes[tree.root] else {
            panic!("expected button");
        };
        assert_eq!(text, expected);
        self.click(&tree, tree.root)
    }

    fn click(&self, tree: &ElementTree, index: usize) -> Event {
        let props = &tree.interactions[&index];
        assert!(props.click.is_some());
        Event(self.id, Action::Click(props.target.clone()))
    }
}

#[test]
fn views_share_the_vm_and_rebuild_independently() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            local total = 0
            local function createView()
                total += 1
                local id, count = total, 0
                return {build = function()
                    return ui.button {
                        id = "count", text = `{id}/{count}`,
                        onClick = function()
                            count += 1
                            ui.notify()
                            ui.notify()
                        end,
                    }
                end}
            end
            return { createView = createView }
        "#,
        )?;
        let mut views = Views::new();
        let mut left = Mount::new(1, &mut instance, &mut views).await?;
        let mut right = Mount::new(2, &mut instance, &mut views).await?;
        let click = left.button("1/0");
        let other = right.button("2/0");
        views.dispatch(&mut instance, click.clone()).await?;
        views.dispatch(&mut instance, click).await?;
        assert!(left.trees.is_empty());
        views
            .dispatch(&mut instance, Event(left.id, Action::Rendered))
            .await?;
        left.button("1/2");
        views
            .dispatch(&mut instance, Event(right.id, Action::Rendered))
            .await?;
        assert!(left.trees.is_empty() && right.trees.is_empty());
        views
            .dispatch(&mut instance, Event(left.id, Action::Close))
            .await?;
        assert!(left.trees.is_closed());
        views.dispatch(&mut instance, other).await?;
        right.button("2/1");
        Ok(())
    })
}

#[test]
fn stale_handles_are_rejected_and_failed_builds_can_recover() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                local old, count = nil, 0
                return {build = function()
                    if count == 1 then return old end
                    if count == 2 then return ui.text("recovered") end
                    old = ui.button {id = "go", text = "go", onClick = function()
                        count += 1
                        ui.notify()
                    end}
                    return old
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        view.rendered(&mut instance, &mut views).await?;
        let click = view.button("go");
        let error = views
            .dispatch(&mut instance, click.clone())
            .await
            .unwrap_err();
        assert!(error.to_string().contains("current build"));
        assert!(view.trees.is_empty());
        views.dispatch(&mut instance, click).await?;
        let tree = view.trees.try_recv()?;
        assert!(matches!(&tree.nodes[tree.root], Node::Text(text) if text == "recovered"));
        Ok(())
    })
}

#[test]
fn notify_only_applies_to_the_invoking_callback() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            local task = require("@std/task")
            ui.notify()
            assert(not pcall(ui.text, "outside build"))
            return {createView = function()
                return {build = function()
                    return ui.button {id = "idle", text = "idle", onClick = function()
                        task.spawn(function() ui.notify() end)
                    end}
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        let click = view.button("idle");
        views.dispatch(&mut instance, click).await?;
        assert!(view.trees.is_empty());
        Ok(())
    })
}

#[test]
fn nested_containers_preserve_order_and_button_callbacks() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                local selected = "none"
                local function button(name)
                    return ui.button {
                        id = name, text = name,
                        onClick = function() selected = name; ui.notify() end,
                    }
                end
                return {build = function()
                    local last = button("last")
                    return ui.grid {
                        columns = 2,
                        children = { ui.column { ui.text(selected), button("first") }, last },
                    }
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut mount = Mount::new(1, &mut instance, &mut views).await?;
        mount.rendered(&mut instance, &mut views).await?;
        let tree = mount.trees.try_recv()?;
        let Node::Grid {
            columns: Columns::Fixed(2),
            children,
        } = &tree.nodes[tree.root]
        else {
            panic!("expected two-column grid");
        };
        assert_eq!(children.len(), 2);
        assert!(matches!(&tree.nodes[children[1]], Node::Button {text, ..} if text == "last"));
        let Node::Column(column) = &tree.nodes[children[0]] else {
            panic!("expected a column in the first cell");
        };
        let click = mount.click(&tree, column[1]);
        views.dispatch(&mut instance, click).await?;
        let updated = mount.trees.try_recv()?;
        assert!(
            updated
                .nodes
                .iter()
                .any(|node| matches!(node, Node::Text(text) if text == "first"))
        );
        Ok(())
    })
}

#[test]
fn layout_rejects_invalid_dimensions_children_and_scroll_targets() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            local old
            return {createView = function()
                return {build = function()
                    local child = ui.text("child")
                    assert(not pcall(ui.grid, { columns = 0, children = {} }))
                    assert(not pcall(ui.grid, { columns = 1.5, children = {} }))
                    assert(not pcall(ui.grid, { columns = ui.autoFit(0), children = {} }))
                    assert(not pcall(ui.grid, { columns = ui.autoFit(math.huge), children = {} }))
                    assert(not pcall(ui.label, "test", { width = -1 }))
                    assert(not pcall(ui.column, {}, { height = 0/0 }))
                    assert(not pcall(ui.rule, { flex = 0 }))
                    assert(not pcall(ui.rule, { flex = "full" }))
                    assert(not pcall(ui.row, {}, { overflowX = "scroll" }))
                    assert(not pcall(ui.stack, {}, { id = "", overflowY = "scroll" }))
                    assert(not pcall(ui.column, {}, { id = "list", overflowX = "other" }))
                    assert(not pcall(ui.rule, { overflowY = true }))
                    assert(not pcall(ui.row, {}, { id = "list", scrollHandle = {} }))
                    local scroll = ui.scrollHandle()
                    assert(not pcall(ui.column, {}, { scrollHandle = scroll }))
                    assert(not pcall(function() scroll:scrollTo({x = 0, y = math.huge}) end))
                    assert(not pcall(function() scroll:scrollTo({x = 0/0, y = 5}) end))
                    assert(not pcall(ui.row, { ui.positioned(child, { top = 8 }) }))
                    assert(not pcall(ui.stack, { ui.positioned(child, { top = math.huge }) }))
                    assert(not pcall(ui.column, { [2] = child }))
                    if old then
                        return ui.column { old }
                    end
                    old = child
                    return ui.column({child}, { id = "list", overflowY = "scroll" })
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let _first = Mount::new(1, &mut instance, &mut views).await?;
        let error = Mount::new(2, &mut instance, &mut views)
            .await
            .err()
            .unwrap();
        assert!(error.to_string().contains("current build"));
        Ok(())
    })
}

#[test]
fn only_a_published_element_consumes_a_scroll_request() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                local handle = ui.scrollHandle()
                handle:scrollToBottom()
                local step = 0
                local function nextStep() step += 1; ui.notify() end
                return {build = function()
                    local list = ui.column({}, {id = "list", scrollHandle = handle, onClick = nextStep})
                    if step == 0 then
                        return ui.button {id = "show", text = "show", onClick = nextStep}
                    elseif step == 1 then
                        return ui.row {list, ui.stack({}, {id = "other", scrollHandle = handle})}
                    end
                    return list
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut mount = Mount::new(1, &mut instance, &mut views).await?;
        mount.rendered(&mut instance, &mut views).await?;
        let show = mount.button("show");
        let error = views
            .dispatch(&mut instance, show.clone())
            .await
            .unwrap_err();
        assert!(error.to_string().contains("one element"));
        views.dispatch(&mut instance, show).await?;
        mount.rendered(&mut instance, &mut views).await?;
        let tree = mount.trees.try_recv()?;
        assert!(matches!(
            tree.interactions[&tree.root].scroll,
            Some(Scroll {
                request: Some(ScrollRequest::Bottom)
            })
        ));
        views
            .dispatch(&mut instance, mount.click(&tree, tree.root))
            .await?;
        let tree = mount.trees.try_recv()?;
        assert!(matches!(
            tree.interactions[&tree.root].scroll,
            Some(Scroll { request: None })
        ));
        Ok(())
    })
}

#[test]
fn a_subtree_cannot_be_repeated() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                return {build = function()
                    local item = ui.text("child")
                    return ui.column { item, ui.stack { ui.positioned(item, { top = 0 }) } }
                end}
            end}
        "#,
        )?;
        let error = Mount::new(1, &mut instance, &mut Views::new())
            .await
            .err()
            .unwrap();
        assert!(error.to_string().contains("only appear once"));
        Ok(())
    })
}

#[test]
fn nesting_accepts_256_levels_and_rejects_257() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            local depth = 255
            return {createView = function()
                depth += 1
                return {build = function()
                    local item = ui.text("leaf")
                    for i = 2, depth do
                        item = ui.column { item }
                    end
                    return item
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut allowed = Mount::new(1, &mut instance, &mut views).await?;
        assert_eq!(allowed.trees.try_recv()?.nodes.len(), 256);
        let error = Mount::new(2, &mut instance, &mut views)
            .await
            .err()
            .unwrap();
        assert!(error.to_string().contains("exceeds 256 levels"));
        Ok(())
    })
}

#[test]
fn queued_click_uses_latest_handler_after_reordering() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                local step, first = 0, nil
                return {build = function()
                    local snapshot = step
                    local function select(id, target)
                        assert(id == "b" and type(target) == "userdata")
                        first = first or target
                        assert(first == target)
                        step = snapshot + 1
                        ui.notify()
                    end
                    local a = ui.button { id = "a", text = "other", onClick = select }
                    local b = ui.button { id = "b", text = tostring(step), onClick = select }
                    return ui.column(if step == 0 then {a, b} else {b, a})
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        view.rendered(&mut instance, &mut views).await?;
        let first = view.trees.try_recv()?;
        let click = view.click(&first, 1);
        views.dispatch(&mut instance, click.clone()).await?;
        view.rendered(&mut instance, &mut views).await?;
        views.dispatch(&mut instance, click).await?;
        let second = view.trees.try_recv()?;
        let third = view.trees.try_recv()?;
        assert_eq!(
            first.interactions[&1].target,
            second.interactions[&1].target
        );
        assert!(matches!(&third.nodes[1], Node::Button { text } if text == "2"));
        Ok(())
    })
}

#[test]
fn removing_then_reusing_a_key_never_revives_an_old_event() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                local show, previous = true, nil
                local function toggle(id, target)
                    if id == "viewer" then
                        assert(target ~= previous)
                        previous = target
                    end
                    show = not show
                    ui.notify()
                end
                return {build = function()
                    local button = ui.button { id = "viewer", text = "remove", onClick = toggle }
                    if show then return button end
                    return ui.button { id = "replace", text = "restore", onClick = toggle }
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        view.rendered(&mut instance, &mut views).await?;
        let stale = view.button("remove");
        views.dispatch(&mut instance, stale.clone()).await?;
        view.rendered(&mut instance, &mut views).await?;
        let restore = view.button("restore");
        views.dispatch(&mut instance, stale.clone()).await?;
        assert!(view.trees.is_empty());
        views.dispatch(&mut instance, restore).await?;
        view.rendered(&mut instance, &mut views).await?;
        let fresh = view.button("remove");
        views.dispatch(&mut instance, stale).await?;
        assert!(view.trees.is_empty());
        views.dispatch(&mut instance, fresh).await?;
        view.button("restore");
        Ok(())
    })
}

#[test]
fn invalid_ids_and_failed_reconciliation_leave_previous_handlers_intact() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                local n = 0
                return {build = function()
                    local function advance() n += 1; ui.notify() end
                    assert(not pcall(ui.button, { text = "missing", onClick = advance }))
                    assert(not pcall(ui.text, "empty", { id = "", onClick = advance }))
                    assert(not pcall(ui.text, "missing", { onWheel = ui.stopEvent(advance) }))
                    assert(not pcall(ui.text, "missing", { onSize = advance }))
                    assert(not pcall(ui.text, "invalid", { id = "x", onBounds = ui.stopEvent(advance) }))
                    assert(not pcall(ui.text, "both", { id = "x", onSize = advance, onBounds = advance }))
                    assert(not pcall(ui.text, "drag", { id = "x", onDrag = ui.stopEvent(advance) }))
                    assert(not pcall(ui.text, "scroll", { id = "x", onWheel = { handler = advance } }))
                    local first = ui.text("first", { id = "a", onClick = advance })
                    if n == 1 then
                        return ui.column({first}, { id = "a", onClick = error })
                    end
                    if n == 2 then return ui.text("done", { id = "a" }) end
                    return first
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        view.rendered(&mut instance, &mut views).await?;
        let tree = view.trees.try_recv()?;
        let click = view.click(&tree, tree.root);
        let error = views
            .dispatch(&mut instance, click.clone())
            .await
            .unwrap_err();
        assert!(error.to_string().contains("duplicate element id"));
        assert!(view.trees.is_empty());
        views.dispatch(&mut instance, click.clone()).await?;
        let updated = view.trees.try_recv()?;
        assert!(updated.interactions[&updated.root].click.is_none());
        views.dispatch(&mut instance, click).await?;
        assert!(view.trees.is_empty());
        Ok(())
    })
}

#[test]
fn targets_with_the_same_id_are_local_to_their_view() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            local keys = setmetatable({}, { __mode = "k" })
            return {keys = keys, createView = function()
                return {build = function()
                    return ui.button { id = "same", text = "go", onClick = function(_, target)
                        keys[target] = true
                        ui.notify()
                    end }
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut left = Mount::new(1, &mut instance, &mut views).await?;
        let mut right = Mount::new(2, &mut instance, &mut views).await?;
        views.dispatch(&mut instance, left.button("go")).await?;
        views.dispatch(&mut instance, right.button("go")).await?;
        assert_eq!(weak_key_count(&instance), 2);
        views
            .dispatch(&mut instance, Event(left.id, Action::Close))
            .await?;
        assert_eq!(weak_key_count(&instance), 1);
        Ok(())
    })
}

struct Host(Entity<View>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

fn interactive_view<'a>(
    cx: &'a mut TestAppContext,
    instance: &mut Instance,
    views: &mut Views,
) -> (
    &'a mut VisualTestContext,
    mpsc::UnboundedReceiver<Event>,
    Point<Pixels>,
) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (view, connection) = cx.update(|cx| {
        View::new(Default::default(), cx, move |event| {
            let _ = tx.send(event);
        })
    });
    let factory = instance.exports().get("createView").unwrap();
    let table = block_on(instance.call(factory, ())).unwrap();
    block_on(views.attach(instance, table, connection)).unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Host(view));
    let center = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let size = window.viewport_size();
        point(size.width * 0.5, size.height * 0.5)
    });
    let first = rx.try_recv().unwrap();
    assert!(matches!(first.1, Action::Rendered));
    block_on(views.dispatch(instance, first)).unwrap();
    (cx, rx, center)
}

fn flush_events(
    cx: &mut VisualTestContext,
    views: &mut Views,
    instance: &mut Instance,
    rx: &mut mpsc::UnboundedReceiver<Event>,
) {
    cx.run_until_parked();
    while let Ok(event) = rx.try_recv() {
        block_on(views.dispatch(instance, event)).unwrap();
        cx.run_until_parked();
    }
}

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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    assert!(rx.is_empty());
    cx.simulate_click(center, Modifiers::default());
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
    let mut views = Views::new();
    let mut mount = block_on(Mount::new(
        connection.id.as_u64(),
        &mut instance,
        &mut views,
    ))
    .unwrap();
    let first = mount.trees.try_recv().unwrap();
    let click = mount.click(&first, first.root);
    connection.trees.send(first).unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Host(view));
    cx.run_until_parked();
    block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
    let initial = rx.try_recv().unwrap();
    block_on(views.dispatch(&mut instance, initial.clone())).unwrap();

    // The second click arrives before GPUI consumes the tree without a listener.
    block_on(views.dispatch(&mut instance, click.clone())).unwrap();
    block_on(views.dispatch(&mut instance, click)).unwrap();
    for _ in 0..2 {
        connection
            .trees
            .send(mount.trees.try_recv().unwrap())
            .unwrap();
        cx.run_until_parked();
        block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
    }

    // A queued event from the earlier listener must not reach the new one.
    block_on(views.dispatch(&mut instance, initial)).unwrap();
    block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Pixels(point(px(0.), px(-60.))),
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(center, MouseButton::Left, Modifiers::default());
    while let Ok(event) = rx.try_recv() {
        block_on(views.dispatch(&mut instance, event)).unwrap();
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    cx.simulate_click(center + point(px(25.), px(0.)), Modifiers::default());
    assert!(matches!(rx.try_recv().unwrap().1, Action::Click(..)));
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    for (dx, dy) in [(0., -20.), (0., -20.), (-15., 0.), (-10., 0.), (0., -20.)] {
        cx.simulate_event(ScrollEvent {
            position: center,
            delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
            ..Default::default()
        });
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    for _ in 0..4 {
        cx.simulate_event(ScrollEvent {
            position: center,
            delta: ScrollDelta::Pixels(point(px(0.), px(-20.))),
            ..Default::default()
        });
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
    let mut views = Views::new();
    let mut mount = block_on(Mount::new(
        connection.id.as_u64(),
        &mut instance,
        &mut views,
    ))
    .unwrap();
    let first = mount.trees.try_recv().unwrap();
    let click = mount.click(&first, first.root);
    connection.trees.send(first).unwrap();
    for _ in 0..2 {
        block_on(mount.rendered(&mut instance, &mut views)).unwrap();
        block_on(views.dispatch(&mut instance, click.clone())).unwrap();
        connection
            .trees
            .send(mount.trees.try_recv().unwrap())
            .unwrap();
    }
    // Process all three trees before attaching the view to a window.
    cx.run_until_parked();
    let (_, cx) = cx.add_window_view(|_, _| Host(view));
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let thumb = center + point(px(80.), px(-60.));
    let keys = Modifiers::default();
    cx.simulate_mouse_down(thumb, MouseButton::Left, keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    for dy in [40., 120.] {
        cx.simulate_mouse_move(thumb + point(px(0.), px(dy)), MouseButton::Left, keys);
        flush_events(cx, &mut views, &mut instance, &mut rx);
    }
    cx.simulate_mouse_up(thumb + point(px(0.), px(120.)), MouseButton::Left, keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    for _ in 0..2 {
        cx.simulate_event(ScrollEvent {
            position: center,
            delta: ScrollDelta::Pixels(point(px(0.), px(-60.))),
            ..Default::default()
        });
        block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_click(center, Modifiers::default());
        block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
    }
    let moved = center + point(px(5.), px(0.));
    let left = MouseButton::Left;
    cx.simulate_mouse_down(center, left, Modifiers::default());
    cx.simulate_mouse_move(moved, left, Modifiers::default());
    cx.simulate_mouse_up(moved, left, Modifiers::default());
    while let Ok(event) = rx.try_recv() {
        block_on(views.dispatch(&mut instance, event)).unwrap();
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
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
            block_on(views.dispatch(&mut instance, event)).unwrap();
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
    let mut views = Views::new();
    let (cx, _, _) = interactive_view(cx, &mut instance, &mut views);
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    cx.simulate_click(center, Modifiers::default());
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    });
    while let Ok(event) = rx.try_recv() {
        block_on(views.dispatch(&mut instance, event)).unwrap();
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
        local samples = {}
        return {samples = samples, createView = function()
            return {build = function()
                local sample = #samples + 1
                return ui.dial {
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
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
        block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    cx.simulate_click(center, Modifiers::default());
    block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
    assert!(rx.is_empty());

    let moved = center + point(px(5.), px(0.));
    let left = MouseButton::Left;
    cx.simulate_mouse_down(center, left, Modifiers::default());
    cx.simulate_mouse_move(moved, Some(left), Modifiers::default());
    cx.simulate_mouse_up(moved, left, Modifiers::default());
    for phase in [DragPhase::Start, DragPhase::Update, DragPhase::End] {
        let Action::Drag(target, event) = rx.try_recv().unwrap().1 else {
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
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
    assert!(matches!(&click.1, Action::Click(target) if target.key == "gain"));
    block_on(views.dispatch(&mut instance, click)).unwrap();
    assert!(rx.is_empty());

    let mut drag = |phase, cx: &mut VisualTestContext| {
        let event = rx.try_recv().unwrap();
        assert!(matches!(&event.1, Action::Drag(_, data) if data.phase == phase));
        block_on(views.dispatch(&mut instance, event)).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        // Start and update are emitted together on crossing the threshold.
        if phase != DragPhase::Start {
            flush_events(cx, &mut views, &mut instance, &mut rx);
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
    flush_events(cx, &mut views, &mut instance, &mut rx);
    assert!(rx.is_empty());
    cx.simulate_click(center, keys);
    assert!(matches!(rx.try_recv().unwrap().1, Action::Click(target) if target.key == "done"));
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    let keys = Modifiers::default();
    cx.simulate_mouse_down(center, MouseButton::Left, keys);
    cx.simulate_mouse_move(center + point(px(10.), px(0.)), MouseButton::Left, keys);
    let start = rx.try_recv().unwrap();
    let update = rx.try_recv().unwrap();
    assert!(matches!(&start.1, Action::Drag(_, e) if e.phase == DragPhase::Start));
    assert!(matches!(&update.1, Action::Drag(_, e) if e.phase == DragPhase::Update));
    block_on(views.dispatch(&mut instance, start)).unwrap();
    assert_eq!(weak_key_count(&instance), 0);
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
    flush_events(cx, &mut views, &mut instance, &mut rx);
    assert!(rx.is_empty());
    cx.simulate_mouse_up(center, MouseButton::Left, keys);
    assert!(rx.is_empty());
    cx.simulate_click(center, keys);
    block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
    block_on(views.dispatch(&mut instance, update)).unwrap();
    assert!(rx.is_empty());
}

fn weak_key_count(instance: &Instance) -> usize {
    let keys: Table = instance.exports().get("keys").unwrap();
    let lua = keys.weak_lua().try_upgrade().unwrap();
    lua.gc_collect().unwrap();
    keys.pairs::<AnyUserData, bool>().count()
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
    assert_eq!(weak_key_count(&instance), 0);
}

#[gpui::test]
fn weak_gesture_keys_live_until_release_cancellation_or_view_close(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
        local keys = setmetatable({}, { __mode = "k" })
        return {keys = keys, createView = function()
            return {build = function()
                return ui.dial {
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    let keys = Modifiers::default();
    let left = MouseButton::Left;
    for cancel in [false, true] {
        cx.simulate_mouse_down(center, left, keys);
        block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
        assert!(matches!(&finish.1, Action::Drag(_, e) if e.phase == expected));
        block_on(views.dispatch(&mut instance, finish)).unwrap();
        assert_eq!(weak_key_count(&instance), 0);
    }

    cx.simulate_mouse_down(center, left, keys);
    let start = rx.try_recv().unwrap();
    let id = start.0;
    block_on(views.dispatch(&mut instance, start)).unwrap();
    assert_eq!(weak_key_count(&instance), 1);
    block_on(views.dispatch(&mut instance, Event(id, Action::Close))).unwrap();
    assert_eq!(weak_key_count(&instance), 0);
}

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
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        view.rendered(&mut instance, &mut views).await?;
        let tree = view.trees.try_recv()?;
        assert_eq!(tree.interactions.len(), 1);
        assert!(matches!(&tree.nodes[0], Node::Title(text) if text == "Session"));
        assert!(matches!(&tree.nodes[1], Node::Label(text) if text == "Rate"));
        assert!(matches!(&tree.nodes[2], Node::Caption(text) if text == "24 FPS"));
        views.dispatch(&mut instance, view.click(&tree, 1)).await?;
        let updated = view.trees.try_recv()?;
        assert!(matches!(&updated.nodes[2], Node::Caption(text) if text == "48 FPS"));
        Ok(())
    })
}

fn build_once(body: &str) -> Result<ElementTree> {
    let mut instance = instantiate(&format!(
        r#"
        local ui = require("@test/ui")
        local function build()
            {body}
        end
        return {{createView = function() return {{build = build}} end}}
    "#,
    ))?;
    let mut view = block_on(Mount::new(1, &mut instance, &mut Views::new()))?;
    Ok(view.trees.try_recv()?)
}

#[test]
fn charts_snapshot_dense_samples_and_preserve_gaps() -> Result<()> {
    let tree = build_once(
        r#"
        assert(not pcall(ui.sparkline, {[2] = 1}))
        assert(not pcall(ui.sparkbars, {1, "0"}))
        local samples = {0, 0/0, 1}
        local line = ui.sparkline(samples)
        samples[2] = 0.25
        local bars = ui.sparkbars(samples)
        table.clear(samples)
        return ui.column {line, bars, ui.sparkline(samples)}
    "#,
    )?;
    assert!(matches!(&tree.nodes[0], Node::Sparkline(samples) if samples[1].is_nan()));
    assert!(matches!(&tree.nodes[1], Node::Sparkbars(samples) if **samples == [0., 0.25, 1.]));
    assert!(matches!(&tree.nodes[2], Node::Sparkline(samples) if samples.is_empty()));
    Ok(())
}

#[test]
fn clipping_and_wheel_input_do_not_allocate_scroll_state() -> Result<()> {
    let tree = build_once(
        r#"
        return ui.grid {
            columns = 2, overflowY = "clip",
            children = {
                ui.stack({}, {overflowX = "hidden"}),
                ui.dial { id = "gain", value = 0, onWheel = function() end },
                ui.row({}, {id = "strip", overflowX = "scroll"}),
                ui.column({}, {id = "log", overflowY = "scroll"}),
            },
        }
    "#,
    )?;
    assert_eq!(tree.layouts[&tree.root].overflow_y, Some(Overflow::Clip));
    assert_eq!(tree.layouts[&0].overflow_x, Some(Overflow::Hidden));
    assert_eq!(tree.layouts[&0].overflow_y, None);
    assert!(!tree.interactions.contains_key(&tree.root));
    assert!(!tree.interactions.contains_key(&0));
    assert!(tree.interactions[&1].wheel.is_some());
    assert!(tree.interactions[&1].scroll.is_none());
    assert!(tree.interactions[&2].scroll.is_some());
    assert!(tree.interactions[&3].scroll.is_some());
    Ok(())
}

#[test]
fn icons_and_composed_controls_keep_their_layout() -> Result<()> {
    let tree = build_once(
        r#"
        local icons = require("@test/icons")
        local function change() end
        return ui.row {
            ui.icon(icons.tabler.play, nil, { width = 24, height = 24, overflowX = "visible" }),
            ui.knob { id = "a", value = 0, onValueChange = change, flex = "none", overflowX = "clip" },
            ui.labeledKnob {
                id = "b", label = "Gain", readout = "0", value = 0, onValueChange = change,
                width = 80, flex = "auto", overflowY = "hidden",
            },
            ui.slider { id = "c", value = 0, onValueChange = change, height = 32, flex = 2, overflowY = "clip" },
        }
    "#,
    )?;
    assert_eq!(tree.layouts[&0].width, Some(px(24.).into()));
    assert_eq!(tree.layouts[&0].height, Some(px(24.).into()));
    assert!(matches!(tree.layouts[&1].flex, Some(Flex::None)));
    assert_eq!(tree.layouts[&2].width, Some(px(80.).into()));
    assert!(matches!(tree.layouts[&2].flex, Some(Flex::Auto)));
    assert_eq!(tree.layouts[&3].height, Some(px(32.).into()));
    assert!(matches!(tree.layouts[&3].flex, Some(Flex::Weight(2.))));
    assert_eq!(tree.layouts[&0].overflow_x, Some(Overflow::Visible));
    assert_eq!(tree.layouts[&1].overflow_x, Some(Overflow::Clip));
    assert_eq!(tree.layouts[&2].overflow_y, Some(Overflow::Hidden));
    assert_eq!(tree.layouts[&3].overflow_y, Some(Overflow::Clip));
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
        let Node::Icon {
            glyph,
            size: actual,
        } = tree.nodes[index]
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
        assert(not pcall(ui.sigil, 0))
        assert(not pcall(ui.sigil, math.huge))
        return ui.column {
            ui.sigil(20),
            ui.navigationMessage("No matches"),
            ui.navigationStatus("0 of 60"),
        }
    "#,
    )?;
    assert!(matches!(tree.nodes[0], Node::Sigil(20.)));
    assert!(matches!(&tree.nodes[1], Node::NavigationMessage(text) if text == "No matches"));
    assert!(matches!(&tree.nodes[2], Node::NavigationStatus(text) if text == "0 of 60"));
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
            matches!(&tree.nodes[index], Node::MediaPlaceholder {status, text}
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
    assert!(matches!(tree.nodes[0], Node::ElapsedTime(65.75)));
    assert!(matches!(tree.nodes[1], Node::Rule));
    assert!(matches!(tree.nodes[2], Node::Progress(0.)));
    assert!(matches!(&tree.nodes[3],
        Node::LevelMeter { value: 0.5, peak: Some(1.), readout } if readout == "-6 dB"));
    assert!(matches!(
        tree.nodes[4],
        Node::LevelMeter {
            value: 1.,
            peak: None,
            ..
        }
    ));
    Ok(())
}

#[test]
fn bare_visuals_do_not_need_ids_and_controls_validate_their_range() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                return {build = function()
                    assert(not pcall(ui.dial, {value = 0, diameter = 0}))
                    assert(not pcall(ui.sliderTrack, {value = 0/0}))
                    assert(not pcall(ui.knob, {value = 1, onValueChange = error}))
                    assert(not pcall(ui.slider, {id = "a", value = 1, min = 2, max = 2, onValueChange = error}))
                    return ui.column {
                        ui.dial { value = 0.25, diameter = 48 },
                        ui.sliderTrack { value = 0.75 },
                    }
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        let tree = view.trees.try_recv()?;
        assert!(tree.interactions.is_empty());
        assert!(matches!(
            tree.nodes[0],
            Node::Dial {
                value: 0.25,
                diameter: Some(48.)
            }
        ));
        assert!(matches!(
            tree.nodes[1],
            Node::SliderTrack {
                value: 0.75,
                readout: None
            }
        ));
        Ok(())
    })
}

#[test]
fn controls_preserve_labels_and_formatted_readouts_when_normalizing_values() -> Result<()> {
    let tree = build_once(
        r#"
        return ui.column {
            ui.labeledKnob {
                id = "gain", label = "Gain", readout = "-6 dB",
                value = -6, min = -12, max = 0, onValueChange = error,
            },
            ui.slider {
                id = "mix", readout = "75%", value = 75, max = 100, onValueChange = error,
            },
        }
    "#,
    )?;
    assert!(matches!(&tree.nodes[0],
        Node::LabeledDial { label, value: 0.5, readout }
        if label == "Gain" && readout == "-6 dB"));
    assert!(matches!(&tree.nodes[1],
        Node::SliderTrack { value: 0.75, readout: Some(readout) }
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
    let mut views = Views::new();
    let (cx, _, _) = interactive_view(cx, &mut instance, &mut views);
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
        return {createView = function()
            return {build = function()
                return ui.labeledDial {
                    id = "gain", label = "Gain", value = 0.5, readout = "-6 dB",
                    dragStart = "immediate", onDrag = function() end,
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::default());
    let Action::Drag(target, event) = rx.try_recv().unwrap().1 else {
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
        local log = {}
        return {log = log, createView = function()
            local gain = -10
            return {build = function()
                return ui.column {
                    ui.sliderTrack {value = 0},
                    ui.labeledKnob {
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    let readout = center + point(px(0.), px(23.));
    let keys = Modifiers::default();
    let mut check = |cx: &mut VisualTestContext, index, phase: &str, expected: f64| {
        block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
                    ui.knob { id = "knob", value = gain, min = -50, max = 50, diameter = 48, onValueChange = change },
                    ui.slider { id = "slider", value = gain, min = -50, max = 50, onValueChange = change },
                }
            end}
        end}
    "#).unwrap();
    let log: Table = instance.exports().get("log").unwrap();
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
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
    assert!(matches!(&measured.1, Action::Measured(target, ..) if target.key == "slider"));
    block_on(views.dispatch(&mut instance, measured)).unwrap();
    assert!(rx.is_empty());
    let mut step = 0;
    let mut check = |cx: &mut VisualTestContext, id: &str, phase: &str, expected: f64| {
        block_on(views.dispatch(&mut instance, rx.try_recv().unwrap())).unwrap();
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
        local positions = {}
        return {positions = positions, createView = function()
            local scroll = ui.scrollHandle()
            return {build = function()
                local rows = ui.column({}, {
                    id = "items", height = 500, flex = "none",
                    onBounds = function(e) table.insert(positions, e.bounds.y) end,
                })
                return ui.scrollbar {
                    id = "list", width = 240, height = 200, children = {rows}, scrollHandle = scroll,
                }
            end}
        end}
    "#).unwrap();
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_event(ScrollEvent {
        position: center,
        delta: ScrollDelta::Pixels(point(px(0.), px(-50.))),
        ..Default::default()
    });
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let thumb = center + point(px(115.), px(-65.));
    let keys = Modifiers::default();
    cx.simulate_mouse_down(thumb, MouseButton::Left, keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    for dy in [40., 180.] {
        cx.simulate_mouse_move(thumb + point(px(0.), px(dy)), MouseButton::Left, keys);
        flush_events(cx, &mut views, &mut instance, &mut rx);
    }
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
        local positions = {}
        return {positions = positions, createView = function()
            local scroll = ui.scrollHandle()
            return {build = function()
                local strip = ui.row({}, {
                    id = "strip", width = 400, height = 60, flex = "none",
                    onBounds = function(e) table.insert(positions, e.bounds.x) end,
                    onClick = function() scroll:scrollTo({x = 0, y = 0}); ui.notify() end,
                })
                return ui.scrollbar {
                    id = "list", width = 200, height = 80, children = {strip},
                    scrollHandle = scroll, axis = "horizontal",
                }
            end}
        end}
    "#,
    )
    .unwrap();
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_click(center + point(px(60.), px(35.)), Modifiers::default());
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_click(center, Modifiers::default());
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let positions: Vec<f32> = instance.exports().get("positions").unwrap();
    let left = f32::from(center.x) - 100.;
    assert_eq!(positions, [left, left - 200., left]);
}

#[gpui::test]
fn navigation_footer_resizes_to_its_limit_and_restores_the_preview(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local heights = {}
        return {heights = heights, createView = function()
            local scroll = ui.scrollHandle()
            local height = 60
            return {build = function()
                local footer = ui.column({}, {
                    id = "preview", height = "full",
                    onSize = function(e) table.insert(heights, e.size.height) end,
                })
                return ui.navigationFooter {
                    id = "library", width = 200, height = 200, scrollHandle = scroll,
                    children = {ui.navigationSection {
                        title = "Sounds",
                        children = {ui.navigationItem { id = "bass", text = "Bass", selected = true }},
                    }},
                    footer = footer, footerHeight = height,
                    onHeightChange = function(e) height = e.value; ui.notify() end,
                }
            end}
        end}
    "#).unwrap();
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let grip = center + point(px(0.), px(37.));
    let keys = Modifiers::default();
    cx.simulate_mouse_down(grip, MouseButton::Left, keys);
    for dy in [-20., -170., 90.] {
        cx.simulate_mouse_move(grip + point(px(0.), px(dy)), MouseButton::Left, keys);
        flush_events(cx, &mut views, &mut instance, &mut rx);
    }
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let heights: Vec<f32> = instance.exports().get("heights").unwrap();
    // The preview content starts below its one-pixel top border.
    assert_eq!(heights, [59., 79., 139., 31., 59.]);
}

#[gpui::test]
fn tab_strips_scroll_with_fixed_actions_and_select_by_key(cx: &mut TestAppContext) {
    for tabs in ["controlTabs", "choiceTabs"] {
        let mut instance = instantiate(&r#"
            local ui = require("@test/ui")
            local selected = {}
            return {selected = selected, createView = function()
                local items = {}
                for i = 1, 10 do items[i] = { id = tostring(i), text = "Instrument" } end
                local scroll = ui.scrollHandle()
                local key = "1"
                return {build = function()
                    return ui.TABS {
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
        let mut views = Views::new();
        let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
        for x in [-85., 75., 55.] {
            cx.simulate_click(center + point(px(x), px(0.)), Modifiers::default());
            flush_events(cx, &mut views, &mut instance, &mut rx);
        }
        let selected: Vec<String> = instance.exports().get("selected").unwrap();
        assert_eq!(selected, ["1", "10"], "{tabs}");
    }
}

#[gpui::test]
fn branch_actions_and_nested_groups_have_independent_hit_targets(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local log = {}
        return {log = log, createView = function()
            local branch, group, selected = false, false, false
            return {build = function()
                return ui.column({ ui.chevronBranch {
                    id = "takes", title = "Takes", expanded = branch,
                    onToggle = function(open) branch = open; table.insert(log, "branch"); ui.notify() end,
                    actions = ui.rule {id = "add", width = 32, height = 32,
                        onClick = function() table.insert(log, "add") end},
                    children = function()
                        assert(branch)
                        return {ui.controlGroup {
                            id = "group", title = "Group", expanded = group,
                            onToggle = function(open) group = open; table.insert(log, "group"); ui.notify() end,
                            children = function()
                                assert(group)
                                return {ui.navigationItem {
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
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
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
        local range = { start = 0.25, span = 0.5 }
        local values = { 1, 0.25, 0.75, 0 }
        local function wave(id, value)
            return ui.waveform { id = id, interval = range, peaks = values, value = value, onValueChange = error }
        end
        local result = ui.column {
            ui.scope { id = "scope", samples = { -1, -0.5, 0, 0.5, 1 }, interval = range },
            ui.spectrum {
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
        matches!(&tree.nodes[0], Node::Scope(values) if values.values.as_ref() == [-0.5, 0., 0.5])
    );
    let Node::Spectrum(channels) = &tree.nodes[1] else {
        panic!("expected spectrum")
    };
    assert_eq!(channels.len(), 2);
    assert_eq!(channels[0].0.values.as_ref(), [0.25, 0.75]);
    assert_eq!(channels[0].1, gpui::rgb(0x2dd4bf));
    assert_eq!(channels[1].0.values.as_ref(), [0.5]);
    assert!(
        matches!(&tree.nodes[2], Node::Waveform { peaks, playhead: 0.625 }
        if peaks.values.as_ref() == [0.25, 0.75] && (peaks.first, peaks.total) == (1, 4)
            && (peaks.start, peaks.span) == (0.25, 0.5))
    );
    assert!(matches!(
        &tree.nodes[3],
        Node::Waveform { playhead: 0.1, .. }
    ));
    Ok(())
}

#[gpui::test]
fn zoom_anchors_to_the_pointer_and_pan_cancels_across_rebuilds(cx: &mut TestAppContext) {
    let mut instance = instantiate(r#"
        local ui = require("@test/ui")
        local log = {}
        return {log = log, createView = function()
            local view = nil
            return {build = function()
                return ui.scope {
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let left = MouseButton::Left;
    let keys = Modifiers::default();
    cx.simulate_mouse_down(center, left, keys);
    cx.simulate_event(zoom.clone());
    cx.simulate_mouse_move(position, left, keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_event(ScrollEvent {
        delta: ScrollDelta::Lines(point(0., -100.)),
        ..zoom
    });
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
                    ui.mediaPlayhead {id = "seek", height = 40, value = value, onValueChange = seek},
                    ui.waveform {
                        id = "wave", peaks = {0.5, 1, 0, 0.25}, value = value, height = 40,
                        interval = view, onValueChange = seek, onIntervalChange = pan,
                    },
                }, { width = 200, height = 80 })
            end}
        end}
    "#).unwrap();
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let left = MouseButton::Left;
    let keys = Modifiers::default();
    let point_on_wave = center + point(px(50.), px(20.));
    cx.simulate_click(center - point(px(50.), px(20.)), keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_mouse_down(point_on_wave, left, keys);
    cx.simulate_mouse_move(point_on_wave + point(px(100.), px(0.)), left, keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_mouse_down(point_on_wave, left, Modifiers { alt: true, ..keys });
    let moved = point_on_wave - point(px(50.), px(0.));
    cx.simulate_mouse_move(moved, left, keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_mouse_up(moved, left, keys);
    flush_events(cx, &mut views, &mut instance, &mut rx);
    let seeks: Vec<f32> = instance.exports().get("seeks").unwrap();
    let pans: Vec<f32> = instance.exports().get("pans").unwrap();
    assert_eq!(seeks, [0.25, 0.25, 0.625, 0.75, 0.25]);
    assert_eq!(pans, [0.25, 0.375, 0.375]);
}

#[test]
fn invalid_signal_data_fails_at_build_and_axes_use_the_visible_range() -> Result<()> {
    let tree = build_once(
        r#"
        assert(not pcall(ui.scope, {id = "scope", samples = {}, interval = {start = 0.9, span = 0.5}}))
        assert(not pcall(ui.scope, {id = "scope", samples = {}, interval = {start = 0, span = 0}}))
        assert(not pcall(ui.spectrum, {id = "spectrum", channels = {{values = {}, color = -1}}}))
        assert(not pcall(ui.waveform, {id = "wave", peaks = {}, value = 0/0, onValueChange = error}))
        assert(not pcall(ui.mediaPlayhead, {id = "seek", value = 0.5}))
        local labels = {}
        local plot = ui.spectrum {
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
        tree.nodes
            .iter()
            .any(|node| matches!(node, Node::Spectrum(channels) if channels.is_empty()))
    );
    Ok(())
}

#[gpui::test]
fn timeline_wheel_axes_and_clipped_edges_keep_separate_roles(cx: &mut TestAppContext) {
    let mut instance = instantiate(
        r#"
        local ui = require("@test/ui")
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
                local lane = ui.trackLane {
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
                    ui.timelineRuler {id = "ruler", frames = 100, value = 0.5, height = 40,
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_keystrokes("escape");
    flush_events(cx, &mut views, &mut instance, &mut rx);
    for (y, dx, dy) in [(0., -50., 0.), (-50., 50., 0.), (0., 0., -20.)] {
        cx.simulate_event(ScrollEvent {
            position: center + point(px(0.), px(y)),
            delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
            ..Default::default()
        });
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
        local log = {}
        return {log = log, createView = function()
            local clip = {start = 30, length = 40, offset = 10, sourceLength = 60, fadeIn = 8, fadeOut = 12}
            return {build = function()
                return ui.trackLane {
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
        flush_events(cx, &mut views, &mut instance, &mut rx);
        cx.simulate_keystrokes("escape");
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
    flush_events(cx, &mut views, &mut instance, &mut rx);
    cx.simulate_mouse_up(
        shifted,
        left,
        Modifiers {
            shift: true,
            ..keys
        },
    );
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
        local log = {}
        return {log = log, createView = function()
            local keys = {{frame = 20, value = 0}, {frame = 50, value = 0.5}, {frame = 65, value = 1}}
            local range = {start = 25, finish = 75}
            local position = 0.3
            return {build = function()
                return ui.column({
                    ui.keyLane {
                        id = "keys", width = 200, height = 80, keys = keys, color = 1, frames = 100,
                        onKeyChange = function(e)
                            keys[e.index] = e.key
                            table.insert(log, {e.key.frame, e.key.value})
                            ui.notify()
                        end,
                    },
                    ui.playbackRange {
                        id = "range", range = range, height = 20, frames = 100,
                        onRangeChange = function(e)
                            range = e.range
                            table.insert(log, {range.start, range.finish})
                            ui.notify()
                        end,
                    },
                    ui.timecode {id = "clock", height = 40, frames = 100, value = position,
                        onValueChange = function(e) position = e.value; table.insert(log, {position, 0}); ui.notify() end},
                }, {width = 200, height = 140})
            end}
        end}
    "#).unwrap();
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
        flush_events(cx, &mut views, &mut instance, &mut rx);
        cx.simulate_keystrokes("escape");
        flush_events(cx, &mut views, &mut instance, &mut rx);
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
        local points = {{x = 0, y = 0.2}, {x = 0.75, y = 1}}
        local curve = ui.keyCurve {points = points, color = 0x112233}
        points[1].x = 1
        return ui.stack({
            curve,
            ui.timeScale {labels = {"0", "1"}},
            ui.trackGrid {divisions = 2},
            ui.playhead {value = 0.25, cap = true},
            ui.trackHeading {text = "A", color = 1},
            ui.clipFace {
                text = "B", color = 1, selected = true, fadeOut = 0.25,
                preview = ui.peakEnvelope {peaks = {0, 0.5, 1}, color = 1},
            },
            ui.rangeTrack {start = 0.1, finish = 0.5},
            ui.timeReadout("01:23"),
        })
    "#,
    )?;
    assert!(tree.interactions.is_empty());
    assert!(matches!(&tree.nodes[0], Node::KeyCurve { points, .. } if points[0].x == 0.));
    assert!(tree.nodes.iter().any(|node| matches!(
        node,
        Node::ClipFace {
            selected: true,
            fades: [0., 0.25],
            preview: Some(index),
            ..
        } if matches!(tree.nodes[*index], Node::PeakEnvelope { .. })
    )));
    Ok(())
}

#[test]
fn a_clip_preview_cannot_also_appear_outside_the_track() {
    let error = build_once(
        r#"
        local child = ui.text("frame")
        local face = ui.clipFace {text = "B", color = 1, preview = child}
        return ui.row({child, ui.trackGrid {divisions = 2, content = face}})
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
        local view = {start = 0.25, span = 0.5}
        local keys = {{frame = 0, value = 0.2}, {frame = 20, value = 0.8}}
        assert(ui.keyValueAt({}, 0) == nil)
        assert(ui.keyValueAt(keys, 10) == 0.5 and ui.keyValueAt(keys, 10, true) == 0.2)
        assert(ui.keyValueAt(keys, -1) == 0.2 and ui.keyValueAt(keys, 25) == 0.8)
        assert(not pcall(ui.trackGrid, {divisions = -1}))
        assert(not pcall(ui.timeScale, {labels = {[2] = "1"}}))
        assert(not pcall(ui.rangeTrack, {start = 0.75, finish = 0.25}))
        assert(not pcall(ui.keyCurve, {color = 1, points = {{x = 1, y = 0/0}}}))
        assert(not pcall(ui.clipWaveform, {clip = {start = 0, length = 2, sourceLength = 1}, peaks = {}, color = 0}))
        return ui.column({
            ui.timelineRuler {
                id = "ruler", frames = 120, frameRate = 24, divisions = 2, interval = view,
                value = 0.375, onValueChange = error,
            },
            ui.timelinePlayhead {value = 0.8, interval = view},
            ui.timecode {id = "clock", frames = 120, frameRate = 24, value = 0.375, onValueChange = error},
            ui.clipWaveform {
                clip = {start = 32, length = 2, offset = 3, sourceLength = 8},
                peaks = {0, 0.5, 1, 0.75}, color = 1,
            },
            ui.clipWaveform {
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
            Node::Playhead { value, .. } => lines.push(*value),
            Node::PeakEnvelope { peaks, .. } => slices.push(peaks),
            _ => {}
        }
    }
    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, Node::TimeScale(labels) if labels == &["1:06", "2:12"]))
    );
    assert!(
        tree.nodes
            .iter()
            .any(|n| matches!(n, Node::TimeReadout(text) if text == "00:00:01:21"))
    );
    assert_eq!(lines, [0.25]);
    assert_eq!((slices[0].first, slices[0].total), (1, 4));
    assert_eq!(slices[0].values.as_ref(), [0.5, 1.]);
    assert_eq!(slices[1].values.as_ref(), [0.75]);
    Ok(())
}

// Supply a manual clock so the example can be exercised at exact timestamps.
fn timeline_example() -> Instance {
    let app = tempdir().unwrap();
    fs::write(
        app.path().join("init.luau"),
        r#"
            require("@app/example").init()
            local create = require("@app/runtime").timeline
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
                    function app.registerView(spec) app[spec.id] = spec.create end
                    return app
                "#,
                )
                .source(
                    "example",
                    include_str!("../../.lightforest/extensions/04-timeline/app/init.luau"),
                ),
        )
        .build()
        .unwrap()
        .load_module(app.path())
        .unwrap()
        .instantiate(InstanceConfig::new())
        .unwrap()
}

#[test]
fn timeline_playback_uses_elapsed_time_and_stops_on_close() -> Result<()> {
    block_on(async {
        let mut instance = timeline_example();
        let mut views = Views::new();
        let mut mount = Mount::new(1, &mut instance, &mut views).await?;
        let tree = mount.trees.try_recv()?;
        mount.rendered(&mut instance, &mut views).await?;
        let play = tree
            .interactions
            .iter()
            .find(|(_, item)| item.target.key == "transport/toggle")
            .unwrap()
            .0;
        views
            .dispatch(&mut instance, mount.click(&tree, *play))
            .await?;
        mount.trees.try_recv()?;
        mount.rendered(&mut instance, &mut views).await?;
        let tick = instance
            .exports()
            .get::<lightforest_runtime::mlua::Function>("tick")?;
        assert_eq!(
            instance.call::<(bool, bool)>(tick.clone(), 10.01).await?,
            (false, true)
        );
        assert_eq!(
            instance.call::<(bool, bool)>(tick.clone(), 10.5).await?,
            (true, true)
        );
        views.notify(&mut instance, mount.id).await?;
        let updated = mount.trees.try_recv()?;
        assert!(
            updated
                .nodes
                .iter()
                .any(|node| matches!(node, Node::TimeReadout(text) if text == "00:00:06:12"))
        );
        views
            .dispatch(&mut instance, Event(mount.id, Action::Close))
            .await?;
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
    let mut views = Views::new();
    let (cx, mut rx, center) = interactive_view(cx, &mut instance, &mut views);
    flush_events(cx, &mut views, &mut instance, &mut rx);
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
    flush_events(cx, &mut views, &mut instance, &mut rx);
    check_lines(cx, 0.1);
    let mut second = block_on(Mount::new(999, &mut instance, &mut views)).unwrap();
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
            .filter(|n| matches!(n, Node::Playhead { value: 0.3, .. }))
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
        block_on(second.rendered(&mut instance, &mut views)).unwrap();
        block_on(views.dispatch(&mut instance, second.click(tree, *index))).unwrap();
        second.trees.try_recv().unwrap()
    };
    let changed = click(&tree, "transport/next");
    assert!(
        changed
            .nodes
            .iter()
            .any(|n| matches!(n, Node::TimeReadout(text) if text == "00:00:06:01"))
    );
    assert!(
        changed
            .nodes
            .iter()
            .any(|n| matches!(n, Node::InOutReadout(a, b) if a == "1:00" && b == "19:00"))
    );
    let frames = click(&changed, "units/tab/frames");
    assert!(
        frames
            .nodes
            .iter()
            .any(|n| matches!(n, Node::ChoiceSegment(text, true) if text == "Frames"))
    );
    assert!(
        frames
            .nodes
            .iter()
            .any(|n| matches!(n, Node::InOutReadout(a, b) if a == "24" && b == "456"))
    );
    assert!(
        frames
            .nodes
            .iter()
            .any(|n| matches!(n, Node::TimeReadout(text) if text == "145"))
    );
}

#[test]
fn targeted_notifications_and_disposal_follow_the_mount() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            local closed = {}
            return {closed = closed, createView = function()
                return {
                    build = function() return ui.text("open") end,
                    dispose = function() table.insert(closed, true) end,
                }
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut left = Mount::new(1, &mut instance, &mut views).await?;
        let mut right = Mount::new(2, &mut instance, &mut views).await?;
        for mount in [&mut left, &mut right] {
            mount.trees.try_recv()?;
            mount.rendered(&mut instance, &mut views).await?;
        }
        views.notify(&mut instance, left.id).await?;
        left.trees.try_recv()?;
        assert!(right.trees.is_empty());
        for _ in 0..2 {
            views
                .dispatch(&mut instance, Event(left.id, Action::Close))
                .await?;
            views.notify(&mut instance, left.id).await?;
        }
        assert_eq!(instance.exports().get::<Vec<bool>>("closed")?, [true]);
        assert!(right.trees.is_empty());
        Ok(())
    })
}
