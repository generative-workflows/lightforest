//! VM-local handlers for the current view. A key survives reordering, but
//! disappearing from even one published tree ends its mount.
use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use gpui::SharedString;
use lightforest_runtime::mlua::{self, Error, Function, Table, Value};
use lightforest_ui::gestures::drag::DragStart;

use crate::tree::{ElementTree, Interactions, MountId, Target};

pub struct Listeners {
    pub click: Option<Function>,
    pub drag: Option<Function>,
}

pub struct Binding {
    key: SharedString,
    listeners: Listeners,
    drag_start: DragStart,
    stop_propagation: bool,
}

impl Binding {
    pub fn read(props: &Table) -> mlua::Result<Option<Self>> {
        let click = props.raw_get::<Option<Function>>("onClick")?;
        let drag = props.raw_get::<Option<Function>>("onDrag")?;
        let key = match props.raw_get::<Value>("id")? {
            Value::String(key) if !key.as_bytes().is_empty() => {
                SharedString::from(key.to_str()?.to_owned())
            }
            Value::Nil if click.is_none() && drag.is_none() => return Ok(None),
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
        let stop_propagation = match props.raw_get::<Option<String>>("propagation")?.as_deref() {
            None | Some("bubble") => false,
            Some("stop") => true,
            _ => return Err(Error::runtime("expected propagation 'bubble' or 'stop'")),
        };
        Ok(Some(Self {
            key,
            listeners: Listeners { click, drag },
            drag_start,
            stop_propagation,
        }))
    }
}

struct Mount {
    id: MountId,
    listeners: Listeners,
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
                listeners,
                drag_start,
                stop_propagation,
            } = binding;
            ensure!(!elements.contains_key(&key), "duplicate element id '{key}'");
            let id = if let Some(previous) = self.elements.get(&key) {
                previous.id
            } else {
                next = next.checked_add(1).context("mount IDs exhausted")?;
                MountId(next)
            };
            tree.interactions.insert(
                index,
                Interactions {
                    target: Target {
                        key: key.clone(),
                        mount: id,
                    },
                    click: listeners.click.is_some(),
                    drag: listeners.drag.as_ref().map(|_| drag_start),
                    stop_propagation,
                },
            );
            elements.insert(key, Mount { id, listeners });
        }
        Ok(Self { elements, next })
    }

    pub fn listeners(&self, target: &Target) -> Option<&Listeners> {
        let mount = self.elements.get(&target.key)?;
        (mount.id == target.mount).then_some(&mount.listeners)
    }
}
