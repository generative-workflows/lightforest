use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result};
use gpui::EntityId;
use lightforest_runtime::Instance;
use lightforest_runtime::mlua::{self, Error, FromLuaMulti, Function, Lua, Table, Thread};

use crate::tree::{CallbackId, ElementTree, Generation, Node};
use crate::{Action, Event, ViewConnection};

// Keep the handle exactly representable as a Luau number (32 + 20 bits).
const STRIDE: u64 = 1 << 20;

struct Build {
    generation: Generation,
    nodes: Vec<Node>,
    callbacks: Vec<Function>,
}

impl Build {
    fn push(&mut self, node: Node) -> mlua::Result<u64> {
        let index = self.nodes.len() as u64;
        if index >= STRIDE {
            return Err(Error::runtime("too many elements in one build"));
        }
        self.nodes.push(node);
        Ok(u64::from(self.generation.0) * STRIDE + index)
    }

    fn index(&self, handle: f64) -> mlua::Result<usize> {
        let index = handle - f64::from(self.generation.0) * STRIDE as f64;
        if index.fract() != 0.0 || index < 0.0 || index >= self.nodes.len() as f64 {
            return Err(Error::runtime("expected an element from the current build"));
        }
        Ok(index as usize)
    }

    fn children(&self, table: Table) -> mlua::Result<Vec<usize>> {
        let mut children = Vec::with_capacity(table.raw_len().min(self.nodes.len()));
        table.for_each(|key: f64, handle| {
            if key != (children.len() + 1) as f64 {
                return Err(Error::runtime("expected a dense array of children"));
            }
            children.push(self.index(handle)?);
            Ok(())
        })?;
        Ok(children)
    }

    fn finish(self, handle: f64) -> Result<(ElementTree, Vec<Function>)> {
        let root = self.index(handle)?;
        let tree = ElementTree {
            generation: self.generation,
            nodes: self.nodes,
            root,
        };
        tree.validate()?;
        Ok((tree, self.callbacks))
    }
}

#[derive(Default)]
struct Callback {
    notified: bool,
}

// Instance::call may drive other coroutines while awaiting an async guest.
// Only the coroutine that entered the UI call may use its temporary state.
struct Active<T> {
    thread: Thread,
    state: T,
}

struct Invoke(Function);

pub fn initialize(lua: &Lua) -> mlua::Result<()> {
    let invoke = lua
        .load("local enter, fn = ...; enter(); return fn()")
        .set_name("ui/invoke")
        .into_function()?;
    lua.set_app_data(Invoke(invoke));
    Ok(())
}

async fn invoke<T: 'static, R: FromLuaMulti>(
    instance: &mut Instance,
    function: Function,
    state: T,
) -> Result<(T, R)> {
    let lua = function
        .weak_lua()
        .try_upgrade()
        .context("view VM was dropped")?;
    let invoke = lua
        .app_data_ref::<Invoke>()
        .context("UI library missing")?
        .0
        .clone();
    let mut state = Some(state);
    let enter = lua.create_function_mut(move |lua, ()| {
        let state = state
            .take()
            .ok_or_else(|| Error::runtime("UI call already entered"))?;
        lua.set_app_data(Active {
            thread: lua.current_thread(),
            state,
        });
        Ok(())
    })?;
    let result = instance.call(invoke, (enter, function)).await;
    let active = lua.remove_app_data::<Active<T>>();
    let value = result?;
    Ok((active.context("UI call did not enter")?.state, value))
}

fn construct(lua: &Lua, node: impl FnOnce(&mut Build) -> mlua::Result<Node>) -> mlua::Result<u64> {
    let mut active = lua
        .app_data_mut::<Active<Build>>()
        .filter(|active| active.thread == lua.current_thread())
        .ok_or_else(|| Error::runtime("elements can only be created during build"))?;
    let node = node(&mut active.state)?;
    active.state.push(node)
}

pub fn bindings(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    ui.set(
        "text",
        lua.create_function(|lua, text: String| construct(lua, |_| Ok(Node::Text(text))))?,
    )?;
    ui.set(
        "button",
        lua.create_function(|lua, (text, callback): (String, Function)| {
            construct(lua, |build| {
                let on_click = CallbackId(build.callbacks.len());
                build.callbacks.push(callback);
                Ok(Node::Button { text, on_click })
            })
        })?,
    )?;
    ui.set(
        "column",
        lua.create_function(|lua, children: Table| {
            construct(lua, |build| Ok(Node::Column(build.children(children)?)))
        })?,
    )?;
    ui.set(
        "grid",
        lua.create_function(|lua, (columns, children): (f64, Table)| {
            if columns.fract() != 0.0 || !(1.0..=f64::from(u16::MAX)).contains(&columns) {
                return Err(Error::runtime(
                    "expected a positive integer column count up to 65535",
                ));
            }
            construct(lua, |build| {
                Ok(Node::Grid {
                    columns: columns as u16,
                    children: build.children(children)?,
                })
            })
        })?,
    )?;
    ui.set(
        "notify",
        lua.create_function(|lua, ()| {
            if let Some(mut active) = lua
                .app_data_mut::<Active<Callback>>()
                .filter(|active| active.thread == lua.current_thread())
            {
                active.state.notified = true;
            }
            Ok(())
        })?,
    )?;
    Ok(ui)
}

struct LiveView {
    view: Table,
    connection: ViewConnection,
    callbacks: BTreeMap<Generation, Vec<Function>>,
}

/// One collection per instance. Drive attach and dispatch serially on its worker.
#[derive(Default)]
pub struct Views {
    live: HashMap<EntityId, LiveView>,
    generation: u32,
}

impl Views {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn attach(
        &mut self,
        instance: &mut Instance,
        view: Table,
        connection: ViewConnection,
    ) -> Result<()> {
        let mut live = LiveView {
            view,
            connection,
            callbacks: BTreeMap::new(),
        };
        rebuild(instance, &mut live, &mut self.generation).await?;
        self.live.insert(live.connection.id, live);
        Ok(())
    }

    pub async fn dispatch(
        &mut self,
        instance: &mut Instance,
        Event(id, action): Event,
    ) -> Result<()> {
        let Some(live) = self.live.get_mut(&id) else {
            return Ok(());
        };
        match action {
            Action::Close => {
                self.live.remove(&id);
            }
            Action::Rendered(generation) => {
                // Older clicks precede this acknowledgement in the same inbox.
                // Keep this generation and any newer builds still in transit.
                live.callbacks = live.callbacks.split_off(&generation);
            }
            Action::Click(generation, id) => {
                let Some(callback) = live
                    .callbacks
                    .get(&generation)
                    .and_then(|callbacks| callbacks.get(id.0))
                else {
                    return Ok(());
                };
                let (state, ()) = invoke(instance, callback.clone(), Callback::default()).await?;
                if state.notified {
                    rebuild(instance, live, &mut self.generation).await?;
                }
            }
        }
        Ok(())
    }
}

async fn rebuild(instance: &mut Instance, live: &mut LiveView, generation: &mut u32) -> Result<()> {
    *generation = generation
        .checked_add(1)
        .context("UI generation exhausted")?;
    let build = Build {
        generation: Generation(*generation),
        nodes: Vec::new(),
        callbacks: Vec::new(),
    };
    let (build, handle) = invoke(instance, live.view.raw_get("build")?, build).await?;
    let (tree, callbacks) = build.finish(handle)?;
    let generation = tree.generation;
    if live.connection.trees.send(tree).is_ok() {
        live.callbacks.insert(generation, callbacks);
    }
    Ok(())
}
