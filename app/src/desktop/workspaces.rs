//! One history entry holds all nine layouts. A transfer changes two of them
//! atomically. Only region IDs are stored here, so undo never rewinds content.
use std::collections::VecDeque;
use std::mem;

use lightforest_workspace::layout::{Direction, Layout, Placement, RegionId, Surface};

use super::shortcuts::Command;

pub const COUNT: usize = 9;
const HISTORY_LIMIT: usize = 64;

#[derive(Clone, Default)]
struct Snapshot {
    layouts: [Layout; COUNT],
    active: usize,
}

#[derive(Default)]
pub struct Workspaces {
    current: Snapshot,
    past: VecDeque<Snapshot>,
    future: Vec<Snapshot>,
}

impl Workspaces {
    pub fn new(first: Layout) -> Self {
        let mut spaces = Self::default();
        spaces.current.layouts[0] = first;
        spaces
    }

    pub fn active(&self) -> usize {
        self.current.active
    }

    pub fn layouts(&self) -> &[Layout; COUNT] {
        &self.current.layouts
    }

    pub fn layout(&self) -> &Layout {
        &self.current.layouts[self.current.active]
    }

    pub fn switch(&mut self, index: usize) {
        self.current.active = index;
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    fn checkpoint(&mut self) {
        if self.past.len() == HISTORY_LIMIT {
            self.past.pop_front();
        }
        self.past.push_back(self.current.clone());
        self.future.clear();
    }

    // Space also notifies on focus changes, previews and layouts installed by
    // the desktop. Only a new committed arrangement belongs in history.
    pub fn commit(&mut self, layout: &Layout) {
        let i = self.active();
        if self.layout().focused() != layout.focused()
            && let Some(id) = layout.focused()
        {
            self.current.layouts[i].focus(id);
        }
        if self.layout() != layout {
            self.checkpoint();
            self.current.layouts[i].clone_from(layout);
        }
    }

    pub fn transfer(&mut self, id: RegionId, target: usize, follow: bool, surface: Surface) {
        let source = self.active();
        if target == source || !self.layout().ids().contains(&id) {
            return;
        }
        self.checkpoint();
        let floating = self.layout().floating_frame(id);
        self.current.layouts[source].remove(id);
        let destination = &mut self.current.layouts[target];
        let area = surface.bounds;
        if let Some(frame) = floating {
            destination.float(id, frame);
        } else if destination.focused().is_none()
            || destination.ids().iter().any(|&id| destination.floating(id))
        {
            destination.float(id, area.centered(area.w * 0.32, area.h * 0.4));
        } else {
            destination.dock(id, Placement::Auto, area);
        }
        destination.settle(surface);
        if follow {
            self.switch(target);
        }
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.past.pop_back() {
            self.future.push(mem::replace(&mut self.current, previous));
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.future.pop() {
            self.past.push_back(mem::replace(&mut self.current, next));
        }
    }

    pub fn adjust(&mut self, command: Command, surface: Surface) {
        use Command::*;
        let mut layout = self.layout().clone();
        let Some(id) = layout.focused() else { return };
        match command {
            Fullscreen => layout.toggle_maximized(),
            Float => layout.toggle_float(surface),
            Pseudo => layout.toggle_pseudo(),
            Split => layout.toggle_split(),
            SwapSplit => layout.swap_split(),
            Balance => layout.balance(),
            FloatAll => layout.float_all(surface),
            TileAll => layout.tile_all(surface),
            Center => {
                if let Some(r) = layout.floating_frame(id) {
                    let center = surface.bounds.centered(r.w, r.h);
                    layout.move_float(id, [center.x, center.y], surface);
                }
            }
            Focus(dir) => {
                if let Some(other) = layout.neighbor(id, dir, surface) {
                    layout.focus(other);
                }
            }
            Cycle(step) => {
                let mut ids = layout.ids();
                ids.sort_unstable();
                if let Some(i) = ids.iter().position(|v| *v == id) {
                    layout.focus(ids[(i as i32 + step).rem_euclid(ids.len() as i32) as usize]);
                }
            }
            Move(dir) => move_region(&mut layout, id, dir, surface),
            Resize(dir) => resize(&mut layout, id, dir, surface),
            _ => return,
        }
        if !matches!(command, Focus(_) | Cycle(_) | Fullscreen) {
            layout.settle(surface);
        }
        self.commit(&layout);
    }
}

fn step(dir: Direction) -> f32 {
    match dir {
        Direction::Left | Direction::Up => -32.,
        Direction::Right | Direction::Down => 32.,
    }
}

fn move_region(layout: &mut Layout, id: RegionId, dir: Direction, surface: Surface) {
    if let Some(mut rect) = layout.floating_frame(id) {
        match dir {
            Direction::Left | Direction::Right => rect.x += step(dir),
            Direction::Up | Direction::Down => rect.y += step(dir),
        }
        layout.move_float(id, [rect.x, rect.y], surface);
    } else if let Some(other) = layout.neighbor(id, dir, surface)
        && !layout.floating(other)
    {
        layout.swap(id, other);
    } else {
        layout.move_to_edge(id, dir);
    }
}

fn resize(layout: &mut Layout, id: RegionId, dir: Direction, surface: Surface) {
    if layout.maximized() {
        return;
    }
    if !layout.floating(id)
        && let Some((_, frame)) = layout
            .frames(surface)
            .into_iter()
            .find(|(key, _)| *key == id)
    {
        layout.lift(id, frame);
    }
    let edge = match dir {
        Direction::Left | Direction::Right => Direction::Right,
        Direction::Up | Direction::Down => Direction::Down,
    };
    layout.resize(id, edge, step(dir), surface);
}
