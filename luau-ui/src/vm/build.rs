//! One build owns the numeric handle space and stages a replacement tree.
use std::collections::{HashMap, HashSet};

use anyhow::{Result, ensure};
use gpui::{DefiniteLength, Edges, Overflow, Pixels, Point, px, relative};
use lightforest_runtime::mlua::{
    self, AnyUserData, Error, FromLua, FromLuaMulti, Function, Lua, Table, UserData,
    UserDataMethods, Value,
};

use super::instance::with_active;
use super::mounts::{Binding, Mounts};
use crate::tree::{
    BuildId, ElementTree, Flex, Layer, Layout, Node, NodeIndex, Scroll, ScrollRequest,
};
use crate::{ViewConnection, finite, number};

// Keep the handle exactly representable as a Luau number (32 + 20 bits).
const STRIDE: u64 = 1 << 20;

pub struct Build {
    id: BuildId,
    nodes: Vec<Node>,
    layouts: HashMap<NodeIndex, Layout>,
    bindings: Vec<(NodeIndex, Binding)>,
    scroll_handles: Vec<(NodeIndex, AnyUserData)>,
}

impl Build {
    pub fn new(id: BuildId) -> Self {
        Self {
            id,
            nodes: Vec::new(),
            layouts: HashMap::new(),
            bindings: Vec::new(),
            scroll_handles: Vec::new(),
        }
    }

    fn push(&mut self, node: Node, props: Option<Table>) -> mlua::Result<u64> {
        let index = NodeIndex(self.nodes.len());
        if index.0 as u64 >= STRIDE {
            return Err(Error::runtime("too many elements in one build"));
        }
        if let Some(props) = props {
            let layout = layout(&props)?;
            let handle = match props.raw_get("scrollHandle")? {
                Value::Nil => None,
                Value::UserData(handle) if handle.is::<ScrollHandle>() => Some(handle),
                _ => return Err(Error::runtime("expected a ui.scrollHandle()")),
            };
            let scroll = (layout.scrolls() || handle.is_some()).then(Scroll::default);
            if let Some(binding) = Binding::read(&props, scroll)? {
                self.bindings.push((index, binding));
            }
            if let Some(handle) = handle {
                self.scroll_handles.push((index, handle));
            }
            if layout != Layout::default() {
                self.layouts.insert(index, layout);
            }
        }
        self.nodes.push(node);
        Ok(u64::from(self.id.0) * STRIDE + index.0 as u64)
    }

    pub fn index(&self, handle: f64) -> mlua::Result<NodeIndex> {
        let index = handle - f64::from(self.id.0) * STRIDE as f64;
        if index.fract() != 0.0 || index < 0.0 || index >= self.nodes.len() as f64 {
            return Err(Error::runtime("expected an element from the current build"));
        }
        Ok(NodeIndex(index as usize))
    }

    pub fn children(&self, table: Table) -> mlua::Result<Vec<NodeIndex>> {
        self.read_children(table, |handle| self.index(handle))
    }

    pub fn layers(&self, table: Table) -> mlua::Result<Vec<Layer>> {
        self.read_children(table, |value| self.layer(value))
    }

    fn layer(&self, value: Value) -> mlua::Result<Layer> {
        let (child, insets) = match value {
            Value::Table(layer) => {
                let insets: Table = layer.raw_get("insets")?;
                let edge = |key| -> mlua::Result<Option<Pixels>> {
                    match insets.raw_get::<Value>(key)? {
                        Value::Nil => Ok(None),
                        value => Ok(Some(px(finite(value, key)?))),
                    }
                };
                let edges = Edges {
                    top: edge("top")?,
                    right: edge("right")?,
                    bottom: edge("bottom")?,
                    left: edge("left")?,
                };
                (self.index(layer.raw_get("child")?)?, Some(edges))
            }
            value => {
                let handle =
                    number(value).ok_or_else(|| Error::runtime("expected a stack child"))?;
                (self.index(handle)?, None)
            }
        };
        Ok(Layer { child, insets })
    }

    fn read_children<T: FromLua, U>(
        &self,
        table: Table,
        read: impl Fn(T) -> mlua::Result<U>,
    ) -> mlua::Result<Vec<U>> {
        let mut children = Vec::with_capacity(table.raw_len().min(self.nodes.len()));
        table.for_each(|key: Value, item| {
            if key.as_usize() != Some(children.len() + 1) {
                return Err(Error::runtime("expected a dense array of children"));
            }
            children.push(read(item)?);
            Ok(())
        })?;
        Ok(children)
    }

    /// Only the tree crosses threads. Its matching handlers stay on the worker.
    pub fn publish(
        mut self,
        lua: &Lua,
        handle: f64,
        connection: &ViewConnection,
        current: &Mounts,
    ) -> Result<Option<Mounts>> {
        let root = self.index(handle)?;
        let mut tree = ElementTree {
            interactions: HashMap::with_capacity(self.bindings.len()),
            layouts: self.layouts,
            nodes: self.nodes,
            root,
        };
        let reachable = tree.validate()?;
        self.bindings.retain(|(index, _)| reachable[index.0]);
        let mounts = current.reconcile(lua, self.id, &mut tree.interactions, self.bindings)?;

        // A failed build or an unreachable element must leave its request intact.
        let mut seen = HashSet::new();
        let mut pending = Vec::new();
        for (index, handle) in self.scroll_handles {
            let Some(scroll) = tree
                .interactions
                .get_mut(&index)
                .and_then(|i| i.scroll.as_mut())
            else {
                continue;
            };
            ensure!(
                seen.insert(handle.to_pointer()),
                "a scroll handle can only drive one element"
            );
            let handle = handle.borrow_mut::<ScrollHandle>()?;
            if handle.pending.is_some() {
                scroll.request = handle.pending;
                pending.push(handle);
            }
        }
        if connection.trees.send(tree).is_err() {
            return Ok(None);
        }
        for mut handle in pending {
            handle.pending = None;
        }
        Ok(Some(mounts))
    }
}

/// Resolve the active build once per constructor. Only this boundary inserts nodes.
pub fn element<A: FromLuaMulti>(
    lua: &Lua,
    constructor: impl Fn(&Build, A) -> mlua::Result<(Node, Option<Table>)> + 'static,
) -> mlua::Result<Function> {
    lua.create_function(move |lua, args| {
        with_active(lua, |build: &mut Build| {
            let (node, props) = constructor(build, args)?;
            build.push(node, props)
        })
        .ok_or_else(|| Error::runtime("elements can only be created during build"))?
    })
}

pub fn scroll_handle(lua: &Lua, (): ()) -> mlua::Result<AnyUserData> {
    lua.create_userdata(ScrollHandle::default())
}

#[derive(Default)]
struct ScrollHandle {
    pending: Option<ScrollRequest>,
}

impl UserData for ScrollHandle {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("scrollTo", |_, handle, position: Table| {
            let x = finite(position.raw_get("x")?, "x")?;
            let y = finite(position.raw_get("y")?, "y")?;
            handle.pending = Some(ScrollRequest::To(Point::new(px(x), px(y))));
            Ok(())
        });
        methods.add_method_mut("scrollToBottom", |_, handle, ()| {
            handle.pending = Some(ScrollRequest::Bottom);
            Ok(())
        });
    }
}

fn length(props: &Table, key: &str) -> mlua::Result<Option<DefiniteLength>> {
    match props.raw_get::<Value>(key)? {
        Value::Nil => Ok(None),
        Value::String(s) if s == "full" => Ok(Some(relative(1.))),
        value => {
            let pixels = finite(value, key)?;
            if pixels < 0. {
                return Err(Error::runtime(format!("expected nonnegative {key}")));
            }
            Ok(Some(px(pixels).into()))
        }
    }
}

fn overflow(props: &Table, key: &str) -> mlua::Result<Option<Overflow>> {
    match props.raw_get::<Value>(key)? {
        Value::Nil => Ok(None),
        Value::String(s) if s == "visible" => Ok(Some(Overflow::Visible)),
        Value::String(s) if s == "clip" => Ok(Some(Overflow::Clip)),
        Value::String(s) if s == "hidden" => Ok(Some(Overflow::Hidden)),
        Value::String(s) if s == "scroll" => Ok(Some(Overflow::Scroll)),
        _ => Err(Error::runtime(format!(
            "expected 'visible', 'clip', 'hidden' or 'scroll' for {key}"
        ))),
    }
}

fn layout(props: &Table) -> mlua::Result<Layout> {
    let flex = match props.raw_get::<Value>("flex")? {
        Value::Nil => None,
        Value::String(s) if s == "auto" => Some(Flex::Auto),
        Value::String(s) if s == "none" => Some(Flex::None),
        value => {
            let weight = finite(value, "flex")?;
            if weight <= 0. {
                return Err(Error::runtime("expected a positive flex weight"));
            }
            Some(Flex::Weight(weight))
        }
    };
    Ok(Layout {
        width: length(props, "width")?,
        height: length(props, "height")?,
        flex,
        overflow_x: overflow(props, "overflowX")?,
        overflow_y: overflow(props, "overflowY")?,
    })
}
