//! VM-local handlers for the current view. A key survives reordering, but
//! disappearing from even one published tree ends its mount.
use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use gpui::SharedString;
use lightforest_runtime::mlua::{
    self, AnyUserData, Error, FromLua, Function, Lua, LuaString, Table, Value,
};
use lightforest_ui::gestures::drag::{DragPhase, DragStart};

use crate::tree::{ElementTree, Interactions, MountId, Propagation, Target};

struct Listener {
    handler: Function,
    propagation: Propagation,
}

impl FromLua for Listener {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        match value {
            Value::Function(handler) => Ok(Self {
                handler,
                propagation: Propagation::Bubble,
            }),
            Value::Table(table) if table.raw_get::<LuaString>("propagation")? == "stop" => {
                Ok(Self {
                    handler: table.raw_get("handler")?,
                    propagation: Propagation::Stop,
                })
            }
            _ => Err(Error::runtime(
                "expected a function or ui.stopEvent(handler)",
            )),
        }
    }
}

pub struct Binding {
    key: SharedString,
    click: Option<Listener>,
    drag: Option<Function>,
    drag_start: DragStart,
    scroll: Option<Listener>,
}

impl Binding {
    pub fn read(props: &Table) -> mlua::Result<Option<Self>> {
        let click = props.raw_get::<Option<Listener>>("onClick")?;
        let drag = props.raw_get::<Option<Function>>("onDrag")?;
        let scroll = props.raw_get::<Option<Listener>>("onScroll")?;
        let key = match props.raw_get::<Value>("id")? {
            Value::String(key) if !key.as_bytes().is_empty() => {
                SharedString::from(key.to_str()?.to_owned())
            }
            Value::Nil if click.is_none() && drag.is_none() && scroll.is_none() => return Ok(None),
            _ => {
                return Err(Error::runtime(
                    "interactive elements require a nonempty string id",
                ));
            }
        };
        let drag_start = match props.raw_get::<Option<String>>("dragStart")?.as_deref() {
            None | Some("threshold") => DragStart::Threshold,
            Some("immediate") => DragStart::Immediate,
            _ => {
                return Err(Error::runtime(
                    "expected dragStart 'threshold' or 'immediate'",
                ));
            }
        };
        Ok(Some(Self {
            key,
            click,
            drag,
            drag_start,
            scroll,
        }))
    }
}

// The userdata itself is the Luau key for one drag.
struct Gesture;

struct Mount {
    id: MountId,
    click: Option<Function>,
    drag: Option<Function>,
    scroll: Option<Function>,
    gesture: Option<AnyUserData>,
}

#[derive(Default)]
pub struct Mounts {
    elements: HashMap<SharedString, Mount>,
    next: u64,
}

impl Mounts {
    // Stage a replacement so a failed build never changes the live handlers.
    pub fn reconcile(
        &self,
        tree: &mut ElementTree,
        bindings: Vec<(usize, Binding)>,
    ) -> Result<Self> {
        let reachable = tree.validate()?;
        let mut next = self.next;
        let mut elements = HashMap::with_capacity(bindings.len());
        for (index, binding) in bindings {
            if !reachable[index] {
                continue;
            }
            let Binding {
                key,
                click,
                drag,
                drag_start,
                scroll,
            } = binding;
            ensure!(!elements.contains_key(&key), "duplicate element id '{key}'");
            let (id, gesture) = if let Some(previous) = self.elements.get(&key) {
                let gesture = previous.gesture.clone().filter(|_| drag.is_some());
                (previous.id, gesture)
            } else {
                next = next.checked_add(1).context("mount IDs exhausted")?;
                (MountId(next), None)
            };
            tree.interactions.insert(
                index,
                Interactions {
                    target: Target {
                        key: key.clone(),
                        mount: id,
                    },
                    click: click.as_ref().map(|listener| listener.propagation),
                    drag: drag.as_ref().map(|_| drag_start),
                    scroll: scroll.as_ref().map(|listener| listener.propagation),
                },
            );
            elements.insert(
                key,
                Mount {
                    id,
                    click: click.map(|listener| listener.handler),
                    drag,
                    scroll: scroll.map(|listener| listener.handler),
                    gesture,
                },
            );
        }
        Ok(Self { elements, next })
    }

    fn mount(&mut self, target: &Target) -> Option<&mut Mount> {
        self.elements
            .get_mut(&target.key)
            .filter(|mount| mount.id == target.mount)
    }

    pub fn click(&mut self, target: &Target) -> Option<Function> {
        self.mount(target)?.click.clone()
    }

    pub fn scroll(&mut self, target: &Target) -> Option<Function> {
        self.mount(target)?.scroll.clone()
    }

    pub fn drag(
        &mut self,
        target: &Target,
        phase: DragPhase,
    ) -> Result<Option<(Function, AnyUserData)>> {
        let Some(mount) = self.mount(target) else {
            return Ok(None);
        };
        let Some(handler) = &mount.drag else {
            return Ok(None);
        };
        let gesture = match phase {
            DragPhase::Start => {
                let lua = handler
                    .weak_lua()
                    .try_upgrade()
                    .context("view VM was dropped")?;
                let key = lua.create_any_userdata(Gesture)?;
                mount.gesture = Some(key.clone());
                Some(key)
            }
            DragPhase::Update => mount.gesture.clone(),
            DragPhase::End | DragPhase::Cancel => mount.gesture.take(),
        };
        Ok(gesture.map(|key| (handler.clone(), key)))
    }
}
