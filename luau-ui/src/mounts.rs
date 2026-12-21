//! VM-local handlers for the current view. A key survives reordering, but
//! disappearing from even one published tree ends its mount.
use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use gpui::SharedString;
use lightforest_runtime::mlua::{
    self, AnyUserData, Error, FromLua, Function, Lua, LuaString, Table, Value,
};
use lightforest_ui::gestures::drag::{DragPhase, DragStart};

use crate::tree::{
    BuildId, ElementTree, Interactions, LayoutListener, Measure, MountId, Propagation, Scroll,
    Target,
};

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

pub struct Handler {
    pub function: Function,
    pub target: AnyUserData,
}

struct Mount {
    id: MountId,
    target: AnyUserData,
    click: Option<Function>,
    drag: Option<Function>,
    wheel: Option<Function>,
    gesture: Option<AnyUserData>,
    measure: Option<(LayoutListener, Function)>,
}

impl Mount {
    fn handler(&self, function: &Function) -> Handler {
        Handler {
            function: function.clone(),
            target: self.target.clone(),
        }
    }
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
            tree.interactions.insert(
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

    fn mount(&mut self, target: &Target) -> Option<&mut Mount> {
        self.elements
            .get_mut(&target.key)
            .filter(|mount| mount.id == target.mount)
    }

    pub fn measure(&mut self, target: &Target, since: BuildId) -> Option<Handler> {
        let mount = self.mount(target)?;
        let (listener, function) = mount.measure.as_ref()?;
        (listener.since == since).then(|| mount.handler(function))
    }

    pub fn click(&mut self, target: &Target) -> Option<Handler> {
        let mount = self.mount(target)?;
        Some(mount.handler(mount.click.as_ref()?))
    }

    pub fn wheel(&mut self, target: &Target) -> Option<Handler> {
        let mount = self.mount(target)?;
        Some(mount.handler(mount.wheel.as_ref()?))
    }

    pub fn drag(
        &mut self,
        target: &Target,
        phase: DragPhase,
    ) -> Result<Option<(Handler, AnyUserData)>> {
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
        Ok(gesture.map(|key| (mount.handler(handler), key)))
    }
}
