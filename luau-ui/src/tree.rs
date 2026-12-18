//! Only owned data crosses to GPUI. Functions stay in the VM.

use anyhow::{Context, Result, ensure};

const MAX_DEPTH: usize = 256;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Generation(pub u32);

#[derive(Clone, Copy, Debug)]
pub struct CallbackId(pub usize);

pub enum Node {
    Column(Vec<usize>),
    Grid { columns: u16, children: Vec<usize> },
    Text(String),
    Button { text: String, on_click: CallbackId },
}

pub struct ElementTree {
    pub generation: Generation,
    pub nodes: Vec<Node>,
    pub root: usize,
}

impl ElementTree {
    /// Bound recursion and avoid expanding shared subtrees exponentially on the UI thread.
    pub fn validate(&self) -> Result<()> {
        let mut seen = vec![false; self.nodes.len()];
        validate_node(&self.nodes, self.root, &mut seen, 1)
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
