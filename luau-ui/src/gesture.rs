//! One primary-button gesture per view, independent of tree rebuilds.
use std::mem;

use gpui::{Bounds, Modifiers, MouseDownEvent, Pixels, Point, Subscription};
use lightforest_runtime::mlua::{self, IntoLua, Lua, Value};

use crate::tree::{DragStart, Target};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Begin,
    Preview,
    Commit,
    Cancel,
}

#[derive(Clone)]
pub struct DragEvent {
    pub target: Target,
    pub phase: Phase,
    pub origin: Point<Pixels>,
    pub position: Point<Pixels>,
    pub bounds: Bounds<Pixels>,
    pub modifiers: Modifiers,
}

#[derive(Default)]
pub enum Gesture {
    #[default]
    Idle,
    Pressed(Press),
    Dragging(Press),
    // Keep ignoring mouse clicks through release and bubbling until the next press.
    SuppressClick,
}

pub struct Press {
    start: DragEvent,
    _escape: Subscription,
}

impl Gesture {
    pub fn press(
        target: Target,
        down: &MouseDownEvent,
        bounds: Bounds<Pixels>,
        mode: DragStart,
        escape: Subscription,
    ) -> (Self, Option<DragEvent>) {
        let press = Press {
            start: DragEvent {
                target,
                phase: Phase::Begin,
                origin: down.position,
                position: down.position,
                bounds,
                modifiers: down.modifiers,
            },
            _escape: escape,
        };
        match mode {
            DragStart::Threshold => (Self::Pressed(press), None),
            DragStart::Immediate => {
                let begin = press.start.clone();
                (Self::Dragging(press), Some(begin))
            }
        }
    }

    pub fn target(&self) -> Option<&Target> {
        match self {
            Self::Pressed(press) | Self::Dragging(press) => Some(&press.start.target),
            Self::Idle | Self::SuppressClick => None,
        }
    }

    pub fn advance(
        &mut self,
        position: Point<Pixels>,
        modifiers: Modifiers,
        mut send: impl FnMut(DragEvent),
    ) {
        // Match GPUI's two-pixel drag threshold.
        *self = match mem::take(self) {
            Self::Pressed(press) if (position - press.start.origin).magnitude() > 2. => {
                send(press.start.clone());
                Self::Dragging(press)
            }
            state => state,
        };
        if let Self::Dragging(press) = self {
            send(DragEvent {
                phase: Phase::Preview,
                position,
                modifiers,
                ..press.start.clone()
            });
        }
    }

    pub fn commit(&mut self, position: Point<Pixels>, modifiers: Modifiers) -> Option<DragEvent> {
        match self {
            Self::Pressed(_) => {
                *self = Self::Idle;
                None
            }
            Self::Dragging(press) => {
                let event = DragEvent {
                    phase: Phase::Commit,
                    position,
                    modifiers,
                    ..press.start.clone()
                };
                *self = Self::SuppressClick;
                Some(event)
            }
            Self::Idle | Self::SuppressClick => None,
        }
    }

    pub fn cancel(&mut self) -> Option<DragEvent> {
        let event = match self {
            Self::Dragging(press) => Some(DragEvent {
                phase: Phase::Cancel,
                ..press.start.clone()
            }),
            Self::Pressed(_) => None,
            Self::Idle | Self::SuppressClick => return None,
        };
        *self = Self::SuppressClick;
        event
    }
}

impl IntoLua for DragEvent {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let data = lua.create_table()?;
        data.set("id", self.target.key.as_ref())?;
        data.set(
            "phase",
            match self.phase {
                Phase::Begin => "begin",
                Phase::Preview => "preview",
                Phase::Commit => "commit",
                Phase::Cancel => "cancel",
            },
        )?;
        let point = |p: Point<Pixels>| {
            let t = lua.create_table()?;
            t.set("x", f32::from(p.x))?;
            t.set("y", f32::from(p.y))?;
            mlua::Result::Ok(t)
        };
        data.set("origin", point(self.origin)?)?;
        data.set("position", point(self.position)?)?;
        data.set("delta", point(self.position - self.origin)?)?;
        let bounds = point(self.bounds.origin)?;
        bounds.set("width", f32::from(self.bounds.size.width))?;
        bounds.set("height", f32::from(self.bounds.size.height))?;
        data.set("bounds", bounds)?;
        let modifiers = lua.create_table()?;
        modifiers.set("shift", self.modifiers.shift)?;
        modifiers.set("control", self.modifiers.control)?;
        modifiers.set("alt", self.modifiers.alt)?;
        modifiers.set("platform", self.modifiers.platform)?;
        data.set("modifiers", modifiers)?;
        Ok(Value::Table(data))
    }
}
