//! Build views in a thread-local Luau instance and mount them in GPUI.

mod icons;
mod mounts;
#[cfg(test)]
mod tests;
mod tree;
mod view;
mod vm;

use gpui::{Bounds, EntityId, Pixels, ScrollEvent, Size};
use lightforest_runtime::Library;
use lightforest_ui::gestures::drag::DragEvent;
use tokio::sync::mpsc::UnboundedSender;

use crate::tree::{BuildId, ElementTree, Target};

pub use icons::IconValue;
pub use view::View;
pub use vm::Views;

/// Register under a host-chosen namespace. Scripts import @namespace/ui and @namespace/icons.
pub fn library() -> Library {
    Library::new()
        .source("icons", include_str!("../luau/icons.luau"))
        .source("ui", include_str!("../luau/ui/init.luau"))
        .source(
            "ui/internal/types",
            include_str!("../luau/ui/internal/types.luau"),
        )
        .source(
            "ui/internal/value",
            include_str!("../luau/ui/internal/value.luau"),
        )
        .source("ui/clip", include_str!("../luau/ui/clip.luau"))
        .source("ui/knob", include_str!("../luau/ui/knob.luau"))
        .source("ui/scrollbar", include_str!("../luau/ui/scrollbar.luau"))
        .source("ui/signal", include_str!("../luau/ui/signal.luau"))
        .source("ui/slider", include_str!("../luau/ui/slider.luau"))
        .source("ui/timeline", include_str!("../luau/ui/timeline.luau"))
        .native("icons", icons::bindings)
        .native("ui", vm::bindings)
        .initialize(vm::initialize)
}

/// Send the endpoint returned by View::new to Views::attach on the VM thread.
pub struct ViewConnection {
    id: EntityId,
    trees: UnboundedSender<ElementTree>,
}

impl ViewConnection {
    pub fn id(&self) -> EntityId {
        self.id
    }
}

/// Forward to Views::dispatch on the originating VM in emission order.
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
    Click(Target),
    Drag(Target, DragEvent),
    Wheel(Target, ScrollEvent),
    Measured(Target, BuildId, Measurement),
    Close,
}
