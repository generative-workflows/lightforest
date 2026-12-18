use std::fs;

use anyhow::Result;
use futures_lite::future::block_on;
use gpui::EntityId;
use lightforest_runtime::{Instance, InstanceConfig, Runtime};
use tempfile::tempdir;
use tokio::sync::mpsc;

use crate::tree::{ElementTree, Node};
use crate::{Action, Event, ViewConnection, Views, library};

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

    fn button(&mut self, expected: &str) -> (Event, Event) {
        let tree = self.trees.try_recv().unwrap();
        let Node::Button { text, on_click } = &tree.nodes[tree.root] else {
            panic!("expected button");
        };
        assert_eq!(text, expected);
        (
            Event(self.id, Action::Click(tree.generation, *on_click)),
            Event(self.id, Action::Rendered(tree.generation)),
        )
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
                        text = `{id}/{count}`,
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
        let (click, _) = left.button("1/0");
        let (other, _) = right.button("2/0");
        // Both clicks target the first tree. GPUI skips the intermediate build.
        views.dispatch(&mut instance, click).await?;
        views.dispatch(&mut instance, click).await?;
        let (skipped, _) = left.button("1/1");
        let (current, rendered) = left.button("1/2");

        // A new build can already be in transit when the acknowledgement arrives.
        views.dispatch(&mut instance, current).await?;
        let (pending, _) = left.button("1/3");
        views.dispatch(&mut instance, rendered).await?;
        for stale in [click, skipped] {
            views.dispatch(&mut instance, stale).await?;
        }
        assert!(left.trees.is_empty());
        views.dispatch(&mut instance, current).await?;
        views.dispatch(&mut instance, pending).await?;
        left.button("1/4");
        left.button("1/5");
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
                    old = ui.button {text = "go", onClick = function()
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
        let (click, _) = view.button("go");
        let error = views.dispatch(&mut instance, click).await.unwrap_err();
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
                    return ui.button {text = "idle", onClick = function()
                        task.spawn(function() ui.notify() end)
                    end}
                end}
            end}
        "#,
        )?;
        let mut views = Views::new();
        let mut view = Mount::new(1, &mut instance, &mut views).await?;
        let (click, _) = view.button("idle");
        views.dispatch(&mut instance, click).await?;
        assert!(view.trees.is_empty());
        Ok(())
    })
}
