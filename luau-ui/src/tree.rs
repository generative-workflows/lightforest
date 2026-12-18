//! Only owned data crosses to GPUI. Functions stay in the VM.

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Generation(pub u32);

#[derive(Clone, Copy, Debug)]
pub struct CallbackId(pub usize);

pub enum Node {
    Text(String),
    Button { text: String, on_click: CallbackId },
}

pub struct ElementTree {
    pub generation: Generation,
    pub nodes: Vec<Node>,
    pub root: usize,
}
