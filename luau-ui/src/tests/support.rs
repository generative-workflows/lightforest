use std::fs;

use anyhow::Result;
use futures_lite::future::block_on;
use gpui::{
    Context, Entity, EntityId, IntoElement, Pixels, Point, Render, TestAppContext,
    VisualTestContext, Window, point,
};
use lightforest_runtime::mlua::{AnyUserData, Table};
use lightforest_runtime::{InstanceConfig, Runtime};
use tempfile::tempdir;
use tokio::sync::mpsc;

use crate::tree::{ElementTree, Node, NodeIndex, Visual};
use crate::{Action, Event, Input, Instance, View, ViewConnection, library};

pub fn instantiate(source: &str) -> Result<Instance> {
    let root = tempdir()?;
    fs::write(root.path().join("init.luau"), source)?;
    Runtime::builder()
        .library("media", lightforest_media_luau::library())
        .library("test", library())
        .build()?
        .load_module(root.path())?
        .instantiate(InstanceConfig::new())
        .map(Instance::new)
}

pub struct Mount {
    pub id: EntityId,
    pub trees: mpsc::UnboundedReceiver<ElementTree>,
}

impl Mount {
    pub async fn new(n: u64, instance: &mut Instance) -> Result<Self> {
        let id = EntityId::from(n);
        let (tx, trees) = mpsc::unbounded_channel();
        let factory = instance.exports().get("createView")?;
        let view = instance.call(factory, ()).await?;
        instance
            .attach(view, ViewConnection { id, trees: tx })
            .await?;
        Ok(Self { id, trees })
    }

    pub async fn rendered(&self, instance: &mut Instance) -> Result<()> {
        instance.dispatch(Event(self.id, Action::Rendered)).await
    }

    pub fn button(&mut self, expected: &str) -> Event {
        let tree = self.trees.try_recv().unwrap();
        let Node::Leaf(Visual::Button { text }) = &tree.nodes[tree.root.0] else {
            panic!("expected button");
        };
        assert_eq!(text, expected);
        self.click(&tree, tree.root)
    }

    pub fn click(&self, tree: &ElementTree, index: NodeIndex) -> Event {
        let props = &tree.interactions[&index];
        assert!(props.click.is_some());
        Event(self.id, Action::Input(props.target.clone(), Input::Click))
    }
}

pub struct Host(pub Entity<View>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

pub fn interactive_view<'a>(
    cx: &'a mut TestAppContext,
    instance: &mut Instance,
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
    block_on(instance.attach(table, connection)).unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Host(view));
    let center = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let size = window.viewport_size();
        point(size.width * 0.5, size.height * 0.5)
    });
    let first = rx.try_recv().unwrap();
    assert!(matches!(first.1, Action::Rendered));
    block_on(instance.dispatch(first)).unwrap();
    (cx, rx, center)
}

pub fn flush_events(
    cx: &mut VisualTestContext,
    instance: &mut Instance,
    rx: &mut mpsc::UnboundedReceiver<Event>,
) {
    cx.run_until_parked();
    while let Ok(event) = rx.try_recv() {
        block_on(instance.dispatch(event)).unwrap();
        cx.run_until_parked();
    }
}

pub fn weak_key_count(instance: &Instance) -> usize {
    let keys: Table = instance.exports().get("keys").unwrap();
    let lua = keys.weak_lua().try_upgrade().unwrap();
    lua.gc_collect().unwrap();
    keys.pairs::<AnyUserData, bool>().count()
}

pub fn build_once(body: &str) -> Result<ElementTree> {
    let mut instance = instantiate(&format!(
        r#"
        local ui = require("@test/ui")
        local function build()
            {body}
        end
        return {{createView = function() return {{build = build}} end}}
    "#,
    ))?;
    let mut view = block_on(Mount::new(1, &mut instance))?;
    Ok(view.trees.try_recv()?)
}
