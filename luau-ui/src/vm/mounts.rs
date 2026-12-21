//! VM-local handlers for the current view. A key survives reordering, but
//! disappearing from even one published tree ends its mount.
use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use gpui::{
    Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource, SharedString, TouchPhase,
};
use lightforest_runtime::mlua::{
    self, AnyUserData, Error, FromLua, Function, IntoLuaMulti, Lua, LuaString, MultiValue, Table,
    Value,
};
use lightforest_ui::gestures::drag::{DragPhase, DragStart};

use crate::tree::{
    BuildId, Interactions, LayoutListener, Measure, MountId, NodeIndex, Propagation, Scroll, Target,
};
use crate::{Input, Measurement};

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
    wheel: Option<Listener>,
    scroll: Option<Scroll>,
    measure: Option<(Measure, Function)>,
}

impl Binding {
    pub fn read(props: &Table, scroll: Option<Scroll>) -> mlua::Result<Option<Self>> {
        let click = props.raw_get::<Option<Listener>>("onClick")?;
        let drag = props.raw_get::<Option<Function>>("onDrag")?;
        let wheel = props.raw_get::<Option<Listener>>("onWheel")?;
        let measure = match (props.raw_get("onSize")?, props.raw_get("onBounds")?) {
            (None, None) => None,
            (Some(f), None) => Some((Measure::Size, f)),
            (None, Some(f)) => Some((Measure::Bounds, f)),
            (Some(_), Some(_)) => return Err(Error::runtime("choose either onSize or onBounds")),
        };
        let key = match props.raw_get::<Value>("id")? {
            Value::String(key) if !key.as_bytes().is_empty() => {
                SharedString::from(key.to_str()?.to_owned())
            }
            Value::Nil
                if click.is_none()
                    && drag.is_none()
                    && wheel.is_none()
                    && scroll.is_none()
                    && measure.is_none() =>
            {
                return Ok(None);
            }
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
            wheel,
            scroll,
            measure,
        }))
    }
}

// Luau uses these as opaque keys in weak tables.
struct EventTarget;
struct Gesture;

struct Mount {
    id: MountId,
    target: AnyUserData,
    click: Option<Function>,
    drag: Option<Function>,
    wheel: Option<Function>,
    gesture: Option<AnyUserData>,
    measure: Option<(LayoutListener, Function)>,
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
        lua: &Lua,
        build: BuildId,
        interactions: &mut HashMap<NodeIndex, Interactions>,
        bindings: Vec<(NodeIndex, Binding)>,
    ) -> Result<Self> {
        let mut next = self.next;
        let mut elements = HashMap::with_capacity(bindings.len());
        for (index, binding) in bindings {
            let Binding {
                key,
                click,
                drag,
                drag_start,
                wheel,
                scroll,
                measure,
            } = binding;
            ensure!(!elements.contains_key(&key), "duplicate element id '{key}'");
            let previous = self.elements.get(&key);
            let (id, target, gesture) = if let Some(previous) = previous {
                let gesture = previous.gesture.clone().filter(|_| drag.is_some());
                (previous.id, previous.target.clone(), gesture)
            } else {
                next = next.checked_add(1).context("mount IDs exhausted")?;
                (MountId(next), lua.create_any_userdata(EventTarget)?, None)
            };
            // Replacing a callback continues observation. A gap or a change of
            // kind starts a new one, even if both builds precede the next frame.
            let measure = measure.map(|(kind, function)| {
                let listener = match previous.and_then(|mount| mount.measure.as_ref()) {
                    Some((listener, _)) if listener.kind == kind => *listener,
                    _ => LayoutListener { kind, since: build },
                };
                (listener, function)
            });
            interactions.insert(
                index,
                Interactions {
                    target: Target {
                        key: key.clone(),
                        mount: id,
                    },
                    click: click.as_ref().map(|listener| listener.propagation),
                    drag: drag.as_ref().map(|_| drag_start),
                    wheel: wheel.as_ref().map(|listener| listener.propagation),
                    scroll,
                    measure: measure.as_ref().map(|(listener, _)| *listener),
                },
            );
            elements.insert(
                key,
                Mount {
                    id,
                    target,
                    click: click.map(|listener| listener.handler),
                    drag,
                    wheel: wheel.map(|listener| listener.handler),
                    gesture,
                    measure,
                },
            );
        }
        Ok(Self { elements, next })
    }

    /// Queued input follows the latest handler, but never a replacement mount.
    pub fn resolve(
        &mut self,
        target: Target,
        input: Input,
    ) -> Result<Option<(Function, MultiValue)>> {
        let Some(mount) = self
            .elements
            .get_mut(&target.key)
            .filter(|m| m.id == target.mount)
        else {
            return Ok(None);
        };
        let handler = match &input {
            Input::Click => mount.click.as_ref(),
            Input::Wheel(_) => mount.wheel.as_ref(),
            Input::Drag(_) => mount.drag.as_ref(),
            Input::Measured(since, _) => mount
                .measure
                .as_ref()
                .filter(|(listener, _)| listener.since == *since)
                .map(|(_, handler)| handler),
        };
        let Some(handler) = handler else {
            return Ok(None);
        };
        let lua = handler
            .weak_lua()
            .try_upgrade()
            .context("view VM was dropped")?;
        let id = target.key.as_ref();
        let current = mount.target.clone();
        let args = match input {
            Input::Click => (id, current).into_lua_multi(&lua)?,
            Input::Measured(_, event) => {
                measurement(&lua, id, current, event)?.into_lua_multi(&lua)?
            }
            Input::Wheel(event) => wheel(&lua, id, current, event)?.into_lua_multi(&lua)?,
            Input::Drag(event) => {
                let gesture = match event.phase {
                    DragPhase::Start => {
                        let key = lua.create_any_userdata(Gesture)?;
                        mount.gesture = Some(key.clone());
                        Some(key)
                    }
                    DragPhase::Update => mount.gesture.clone(),
                    DragPhase::End | DragPhase::Cancel => mount.gesture.take(),
                };
                let Some(gesture) = gesture else {
                    return Ok(None);
                };
                let data = pointer_event(&lua, id, current, event.position, event.modifiers)?;
                data.set("gesture", gesture)?;
                data.set("origin", point(&lua, event.origin.map(f32::from))?)?;
                data.set(
                    "phase",
                    match event.phase {
                        DragPhase::Start => "start",
                        DragPhase::Update => "update",
                        DragPhase::End => "end",
                        DragPhase::Cancel => "cancel",
                    },
                )?;
                data.into_lua_multi(&lua)?
            }
        };
        Ok(Some((handler.clone(), args)))
    }
}

fn point(lua: &Lua, p: Point<f32>) -> mlua::Result<Table> {
    let data = lua.create_table()?;
    data.set("x", p.x)?;
    data.set("y", p.y)?;
    Ok(data)
}

fn event_table(lua: &Lua, id: &str, current_target: AnyUserData) -> mlua::Result<Table> {
    let data = lua.create_table()?;
    data.set("id", id)?;
    data.set("currentTarget", current_target)?;
    Ok(data)
}

fn measurement(
    lua: &Lua,
    id: &str,
    target: AnyUserData,
    event: Measurement,
) -> mlua::Result<Table> {
    let data = event_table(lua, id, target)?;
    let geometry = lua.create_table()?;
    let (field, size) = match event {
        Measurement::Size(size) => ("size", size),
        Measurement::Bounds(bounds) => {
            geometry.set("x", f32::from(bounds.origin.x))?;
            geometry.set("y", f32::from(bounds.origin.y))?;
            ("bounds", bounds.size)
        }
    };
    geometry.set("width", f32::from(size.width))?;
    geometry.set("height", f32::from(size.height))?;
    geometry.set_readonly(true);
    data.set(field, geometry)?;
    Ok(data)
}

fn pointer_event(
    lua: &Lua,
    id: &str,
    target: AnyUserData,
    position: Point<Pixels>,
    modifiers: Modifiers,
) -> mlua::Result<Table> {
    let data = event_table(lua, id, target)?;
    data.set("position", point(lua, position.map(f32::from))?)?;
    let keys = lua.create_table()?;
    keys.set("shift", modifiers.shift)?;
    keys.set("control", modifiers.control)?;
    keys.set("alt", modifiers.alt)?;
    keys.set("platform", modifiers.platform)?;
    keys.set("function", modifiers.function)?;
    data.set("modifiers", keys)?;
    Ok(data)
}

fn wheel(lua: &Lua, id: &str, target: AnyUserData, event: ScrollEvent) -> mlua::Result<Table> {
    let data = pointer_event(lua, id, target, event.position, event.modifiers)?;
    let (unit, delta) = match event.delta {
        ScrollDelta::Pixels(p) => ("pixels", point(lua, p.map(f32::from))?),
        ScrollDelta::Lines(p) => ("lines", point(lua, p)?),
    };
    delta.set("unit", unit)?;
    data.set("delta", delta)?;
    data.set(
        "touchPhase",
        match event.touch_phase {
            TouchPhase::Started => "started",
            TouchPhase::Moved => "moved",
            TouchPhase::Ended => "ended",
            TouchPhase::Cancelled => "cancelled",
        },
    )?;
    data.set(
        "source",
        match event.source {
            ScrollSource::Pointer => "pointer",
            ScrollSource::Touch => "touch",
        },
    )?;
    Ok(data)
}
