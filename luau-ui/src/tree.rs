//! Only owned data crosses to GPUI. Functions stay in the VM.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use gpui::{Axis, DefiniteLength, Edges, ElementId, Overflow, Pixels, Point, Rgba, SharedString};
use lightforest_ui::components::{MediaStatus, PlotSamples};
use lightforest_ui::gestures::drag::DragStart;
use lightforest_ui::layout::Columns;

use crate::icons::IconValue;

const MAX_DEPTH: usize = 256;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct BuildId(pub u32);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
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

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Propagation {
    Bubble,
    Stop,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Measure {
    Size,
    Bounds,
}

#[derive(Clone, Copy)]
pub struct LayoutListener {
    pub kind: Measure,
    pub since: BuildId,
}

pub struct Interactions {
    pub target: Target,
    pub click: Option<Propagation>,
    pub drag: Option<DragStart>,
    pub wheel: Option<Propagation>,
    pub scroll: Option<Scroll>,
    pub measure: Option<LayoutListener>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Flex {
    Auto,
    None,
    Weight(f32),
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Layout {
    pub width: Option<DefiniteLength>,
    pub height: Option<DefiniteLength>,
    pub flex: Option<Flex>,
    pub overflow_x: Option<Overflow>,
    pub overflow_y: Option<Overflow>,
}

impl Layout {
    pub fn scrolls(&self) -> bool {
        self.overflow_x == Some(Overflow::Scroll) || self.overflow_y == Some(Overflow::Scroll)
    }
}

pub struct Layer {
    pub child: usize,
    pub insets: Option<Edges<Option<Pixels>>>,
}

/// Keep the mount's current offset unless a destination was requested.
#[derive(Default)]
pub struct Scroll {
    pub request: Option<ScrollRequest>,
}

#[derive(Clone, Copy)]
pub enum ScrollRequest {
    To(Point<Pixels>),
    Bottom,
}

pub enum Node {
    Row(Vec<usize>),
    Column(Vec<usize>),
    Stack(Vec<Layer>),
    Grid {
        columns: Columns,
        children: Vec<usize>,
    },
    Text(String),
    Title(String),
    Label(String),
    Caption(String),
    AxisLabel(String),
    NavigationHeading(String),
    NavigationItem(String, bool),
    BranchHeader(String, bool),
    GroupHeader(String, bool),
    FooterGrip,
    FooterPanel(Vec<usize>),
    ControlStrip,
    ControlTab(String, bool),
    ChoiceTab(String, bool),
    ScrollThumb {
        axis: Axis,
        dragging: bool,
    },
    NavigationMessage(String),
    NavigationStatus(String),
    Sigil(f32),
    Icon {
        glyph: IconValue,
        size: Option<f32>,
    },
    ElapsedTime(f32),
    MediaPlaceholder {
        status: MediaStatus,
        text: String,
    },
    Rule,
    Progress(f32),
    Sparkbars(Arc<[f32]>),
    Sparkline(Arc<[f32]>),
    Scope(PlotSamples<Arc<[f32]>>),
    Spectrum(Vec<(PlotSamples<Arc<[f32]>>, Rgba)>),
    Waveform {
        peaks: PlotSamples<Arc<[f32]>>,
        playhead: f32,
    },
    SeekTrack(f32),
    TimeScale(Vec<String>),
    TrackGrid {
        divisions: usize,
        content: Option<usize>,
    },
    Playhead {
        value: f32,
        cap: bool,
    },
    TrackHeading {
        text: String,
        color: Rgba,
        selected: bool,
    },
    ClipFace {
        text: String,
        color: Rgba,
        selected: bool,
        fades: [f32; 2],
        preview: Option<usize>,
    },
    PeakEnvelope {
        peaks: PlotSamples<Arc<[f32]>>,
        color: Rgba,
    },
    KeyCurve {
        points: Arc<[Point<f32>]>,
        color: Rgba,
    },
    RangeTrack {
        start: f32,
        finish: f32,
    },
    TimeReadout(String),
    InOutReadout(String, String),
    ChoiceSegment(String, bool),
    TransportButton {
        glyph: IconValue,
        primary: bool,
    },
    LevelMeter {
        value: f32,
        peak: Option<f32>,
        readout: String,
    },
    Button {
        text: String,
    },
    Dial {
        value: f32,
        diameter: Option<f32>,
    },
    LabeledDial {
        label: String,
        value: f32,
        readout: String,
    },
    SliderTrack {
        value: f32,
        readout: Option<String>,
    },
}

pub struct ElementTree {
    pub interactions: HashMap<usize, Interactions>,
    pub layouts: HashMap<usize, Layout>,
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
    let visit = |child| validate_node(nodes, child, seen, depth + 1);
    match &nodes[index] {
        Node::Row(children)
        | Node::Column(children)
        | Node::FooterPanel(children)
        | Node::Grid { children, .. } => children.iter().copied().try_for_each(visit),
        Node::Stack(layers) => layers.iter().map(|layer| layer.child).try_for_each(visit),
        Node::TrackGrid { content, .. }
        | Node::ClipFace {
            preview: content, ..
        } => content.iter().copied().try_for_each(visit),
        _ => Ok(()),
    }
}
