use anyhow::Result;
use futures_lite::future::block_on;
use gpui::EntityId;
use lightforest_ui::layout::Columns;
use tokio::sync::mpsc;

use super::support::*;
use crate::tree::{Node, NodeIndex, Scroll, ScrollRequest, Visual};
use crate::{Action, Event, ViewConnection};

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
        let mut left = Mount::new(1, &mut instance).await?;
        let mut right = Mount::new(2, &mut instance).await?;
        let click = left.button("1/0");
        let other = right.button("2/0");
        instance.dispatch(click.clone()).await?;
        instance.dispatch(click).await?;
        assert!(left.trees.is_empty());
        instance.dispatch(Event(left.id, Action::Rendered)).await?;
        left.button("1/2");
        instance.dispatch(Event(right.id, Action::Rendered)).await?;
        assert!(left.trees.is_empty() && right.trees.is_empty());
        instance.dispatch(Event(left.id, Action::Close)).await?;
        assert!(left.trees.is_closed());
        instance.dispatch(other).await?;
        right.button("2/1");
        Ok(())
    })
}

#[test]
fn attaching_a_foreign_view_fails_before_publication() -> Result<()> {
    block_on(async {
        let foreign = instantiate(
            r#"
            local ui = require("@test/ui")
            return {build = function() return ui.text("foreign") end}
        "#,
        )?;
        let mut instance = instantiate(
            r#"
            local ui = require("@test/ui")
            return {createView = function()
                return {build = function() return ui.text("local") end}
            end}
        "#,
        )?;
        let (trees, rx) = mpsc::unbounded_channel();
        let connection = ViewConnection {
            id: EntityId::from(1),
            trees,
        };
        let error = instance
            .attach(foreign.exports(), connection)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("different instance"));
        assert!(rx.is_closed() && rx.is_empty());
        let mut local = Mount::new(2, &mut instance).await?;
        let tree = local.trees.try_recv()?;
        assert!(matches!(&tree.nodes[tree.root.0], Node::Leaf(Visual::Text(t)) if t == "local"));
        Ok(())
    })
}

#[test]
fn lists_layers_and_optional_children_use_the_current_build() -> Result<()> {
    block_on(async {
        let mut instance = instantiate(
            r#"
            local timeline = require("@test/ui/timeline")
            local ui = require("@test/ui")
            return {createView = function()
                local old
                return {build = function()
                    local child = ui.label("preview")
                    if old then
                        assert(not pcall(ui.row, {old}))
                        assert(not pcall(ui.stack, {ui.positioned(old, {left = 0})}))
                        assert(not pcall(timeline.trackGrid, {divisions = 2, content = old}))
                        assert(not pcall(timeline.clipFace, {text = "clip", color = 1, preview = old}))
                    end
                    old = child
                    local face = timeline.clipFace {text = "clip", color = 1, preview = child}
                    return timeline.trackGrid {divisions = 2, content = face}
                end}
            end}
        "#,
        )?;
        let mut mount = Mount::new(1, &mut instance).await?;
        mount.trees.try_recv()?;
        mount.rendered(&mut instance).await?;
        instance.notify(mount.id).await?;
        let tree = mount.trees.try_recv()?;
        assert!(matches!(
            tree.nodes[tree.root.0],
            Node::TrackGrid {
                content: Some(_),
                ..
            }
        ));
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
        let mut view = Mount::new(1, &mut instance).await?;
        view.rendered(&mut instance).await?;
        let click = view.button("go");
        let error = instance.dispatch(click.clone()).await.unwrap_err();
        assert!(error.to_string().contains("current build"));
        assert!(view.trees.is_empty());
        instance.dispatch(click).await?;
        let tree = view.trees.try_recv()?;
        assert!(
            matches!(&tree.nodes[tree.root.0], Node::Leaf(Visual::Text(text)) if text == "recovered")
        );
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
        let mut view = Mount::new(1, &mut instance).await?;
        let click = view.button("idle");
        instance.dispatch(click).await?;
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
        let mut mount = Mount::new(1, &mut instance).await?;
        mount.rendered(&mut instance).await?;
        let tree = mount.trees.try_recv()?;
        let Node::Grid {
            columns: Columns::Fixed(2),
            children,
        } = &tree.nodes[tree.root.0]
        else {
            panic!("expected two-column grid");
        };
        assert_eq!(children.len(), 2);
        assert!(
            matches!(&tree.nodes[children[1].0], Node::Leaf(Visual::Button {text, ..}) if text == "last")
        );
        let Node::Column(column) = &tree.nodes[children[0].0] else {
            panic!("expected a column in the first cell");
        };
        let click = mount.click(&tree, column[1]);
        instance.dispatch(click).await?;
        let updated = mount.trees.try_recv()?;
        assert!(
            updated
                .nodes
                .iter()
                .any(|node| matches!(node, Node::Leaf(Visual::Text(text)) if text == "first"))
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
        let _first = Mount::new(1, &mut instance).await?;
        let error = Mount::new(2, &mut instance).await.err().unwrap();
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
        let mut mount = Mount::new(1, &mut instance).await?;
        mount.rendered(&mut instance).await?;
        let show = mount.button("show");
        let error = instance.dispatch(show.clone()).await.unwrap_err();
        assert!(error.to_string().contains("one element"));
        instance.dispatch(show).await?;
        mount.rendered(&mut instance).await?;
        let tree = mount.trees.try_recv()?;
        assert!(matches!(
            tree.interactions[&tree.root].scroll,
            Some(Scroll {
                request: Some(ScrollRequest::Bottom)
            })
        ));
        instance.dispatch(mount.click(&tree, tree.root)).await?;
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
        let error = Mount::new(1, &mut instance).await.err().unwrap();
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
        let mut allowed = Mount::new(1, &mut instance).await?;
        assert_eq!(allowed.trees.try_recv()?.nodes.len(), 256);
        let error = Mount::new(2, &mut instance).await.err().unwrap();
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
        let mut view = Mount::new(1, &mut instance).await?;
        view.rendered(&mut instance).await?;
        let first = view.trees.try_recv()?;
        let click = view.click(&first, NodeIndex(1));
        instance.dispatch(click.clone()).await?;
        view.rendered(&mut instance).await?;
        instance.dispatch(click).await?;
        let second = view.trees.try_recv()?;
        let third = view.trees.try_recv()?;
        assert_eq!(
            first.interactions[&NodeIndex(1)].target,
            second.interactions[&NodeIndex(1)].target
        );
        assert!(matches!(&third.nodes[1], Node::Leaf(Visual::Button { text }) if text == "2"));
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
        let mut view = Mount::new(1, &mut instance).await?;
        view.rendered(&mut instance).await?;
        let stale = view.button("remove");
        instance.dispatch(stale.clone()).await?;
        view.rendered(&mut instance).await?;
        let restore = view.button("restore");
        instance.dispatch(stale.clone()).await?;
        assert!(view.trees.is_empty());
        instance.dispatch(restore).await?;
        view.rendered(&mut instance).await?;
        let fresh = view.button("remove");
        instance.dispatch(stale).await?;
        assert!(view.trees.is_empty());
        instance.dispatch(fresh).await?;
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
        let mut view = Mount::new(1, &mut instance).await?;
        view.rendered(&mut instance).await?;
        let tree = view.trees.try_recv()?;
        let click = view.click(&tree, tree.root);
        let error = instance.dispatch(click.clone()).await.unwrap_err();
        assert!(error.to_string().contains("duplicate element id"));
        assert!(view.trees.is_empty());
        instance.dispatch(click.clone()).await?;
        let updated = view.trees.try_recv()?;
        assert!(updated.interactions[&updated.root].click.is_none());
        instance.dispatch(click).await?;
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
        let mut left = Mount::new(1, &mut instance).await?;
        let mut right = Mount::new(2, &mut instance).await?;
        instance.dispatch(left.button("go")).await?;
        instance.dispatch(right.button("go")).await?;
        assert_eq!(weak_key_count(&instance), 2);
        instance.dispatch(Event(left.id, Action::Close)).await?;
        assert_eq!(weak_key_count(&instance), 1);
        Ok(())
    })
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
        let mut left = Mount::new(1, &mut instance).await?;
        let mut right = Mount::new(2, &mut instance).await?;
        for mount in [&mut left, &mut right] {
            mount.trees.try_recv()?;
            mount.rendered(&mut instance).await?;
        }
        instance.notify(left.id).await?;
        left.trees.try_recv()?;
        assert!(right.trees.is_empty());
        for _ in 0..2 {
            instance.dispatch(Event(left.id, Action::Close)).await?;
            instance.notify(left.id).await?;
        }
        assert_eq!(instance.exports().get::<Vec<bool>>("closed")?, [true]);
        assert!(right.trees.is_empty());
        Ok(())
    })
}
