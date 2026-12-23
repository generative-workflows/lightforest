//! Build views in a thread-local Luau instance and mount them in GPUI.

mod bindings;
mod graphics;
mod icons;
#[cfg(test)]
mod tests;
mod tree;
mod view;
mod vm;

use gpui::{Bounds, EntityId, Pixels, ScrollEvent, Size};
use lightforest_runtime::mlua::{self, Error, Value};
use lightforest_ui::gestures::drag::DragEvent;
use tokio::sync::mpsc::UnboundedSender;

use crate::tree::{BuildId, ElementTree, Target};

pub use bindings::library;
pub use icons::IconValue;
pub use view::View;
pub use vm::Instance;

/// Send the endpoint returned by View::new to Instance::attach on the VM thread.
pub struct ViewConnection {
    id: EntityId,
    trees: UnboundedSender<ElementTree>,
}

impl ViewConnection {
    pub fn id(&self) -> EntityId {
        self.id
    }
}

/// Forward to Instance::dispatch on the originating VM in emission order.
#[derive(Clone)]
pub struct Event(EntityId, Action);

impl Event {
    /// Expire handles before running the mount's cleanup callback.
    pub fn closed_view(&self) -> Option<EntityId> {
        matches!(self.1, Action::Close).then_some(self.0)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Measurement {
    Size(Size<Pixels>),
    Bounds(Bounds<Pixels>),
}

#[derive(Clone)]
enum Action {
    Rendered,
    Close,
    Input(Target, Input),
}

#[derive(Clone)]
enum Input {
    Click,
    Drag(DragEvent),
    Wheel(ScrollEvent),
    Measured(BuildId, Measurement),
}

fn number(value: Value) -> Option<f64> {
    match value {
        Value::Integer(n) => Some(n as f64),
        Value::Number(n) => Some(n),
        _ => None,
    }
}

fn finite(value: Value, key: &str) -> mlua::Result<f32> {
    number(value)
        .map(|n| n as f32)
        .filter(|n| n.is_finite())
        .ok_or_else(|| Error::runtime(format!("expected a finite number for {key}")))
}
