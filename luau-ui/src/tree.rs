//! Only owned data crosses to GPUI. Functions stay in the VM.

use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use gpui::{ElementId, SharedString};
use lightforest_ui::gestures::drag::DragStart;

const MAX_DEPTH: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MountId(pub u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Target {
    pub key: SharedString,
    pub mount: MountId,
}

impl Target {
    pub fn element_id(&self) -> ElementId {
        ("mount", self.mount.0).into()
    }
}

pub struct Interactions {
    pub target: Target,
    pub click: bool,
    pub drag: Option<DragStart>,
    pub stop_propagation: bool,
}

pub enum Node {
    Column(Vec<usize>),
    Grid { columns: u16, children: Vec<usize> },
    Text(String),
    Button { text: String },
    Dial { value: f32, diameter: Option<f32> },
    SliderTrack { value: f32, text: Option<String> },
}

pub struct ElementTree {
    pub interactions: HashMap<usize, Interactions>,
    pub nodes: Vec<Node>,
    pub root: usize,
}

impl ElementTree {
    /// Bound recursion and avoid expanding shared subtrees exponentially on the UI thread.
    pub fn validate(&self) -> Result<Vec<bool>> {
        let mut seen = vec![false; self.nodes.len()];
        validate_node(&self.nodes, self.root, &mut seen, 1)?;
        Ok(seen)
    }
}

fn validate_node(nodes: &[Node], index: usize, seen: &mut [bool], depth: usize) -> Result<()> {
    ensure!(
        depth <= MAX_DEPTH,
        "element tree exceeds {MAX_DEPTH} levels"
    );
    let visited = seen.get_mut(index).context("invalid child index")?;
    ensure!(!*visited, "an element can only appear once in a tree");
    *visited = true;
    if let Some(Node::Column(children) | Node::Grid { children, .. }) = nodes.get(index) {
        for &child in children {
            validate_node(nodes, child, seen, depth + 1)?;
        }
    }
    Ok(())
}
