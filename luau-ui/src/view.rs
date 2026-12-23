//! Render published trees in GPUI and forward input to the worker.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, CursorStyle, Div, Edges, ElementId, Entity,
    EntityId, InteractiveElement, IntoElement, ParentElement, Pixels, Render, ScrollEvent,
    ScrollHandle, Stateful, StatefulInteractiveElement, Styled, Task, Window, auto, div,
    prelude::FluentBuilder, px, rgb,
};
use lightforest_ui::components::{
    axis_label, branch_header, caption, choice_segment, choice_tab, clip_face, control_strip,
    control_tab, dial, elapsed_time, footer_grip, footer_panel, group_header, in_out_readout,
    key_curve, label, labeled_dial, level_meter, media_placeholder, navigation_heading,
    navigation_item, navigation_message, navigation_status, peak_envelope, playhead, progress,
    range_track, rule, scope, scroll_thumb, seek_track, sigil, slider_track, sparkbars, sparkline,
    spectrum, time_readout, time_scale, title, track_grid, track_heading, transport_button,
    waveform,
};
use lightforest_ui::gestures::drag::{DragExt, DragHandle};
use lightforest_ui::graphics::image;
use lightforest_ui::icons::icon;
use lightforest_ui::layout::{column, grid, observe_layout, row, stack};
use lightforest_ui::theme::Theme;
use tokio::sync::mpsc;

use crate::tree::{
    ElementTree, Flex, Interactions, Layout, Measure, MountId, Node, NodeIndex, Propagation,
    ScrollRequest, Visual,
};
use crate::{Action, Event, Input, Measurement, ViewConnection};

fn element_id(mount: MountId) -> ElementId {
    ("mount", mount.0).into()
}

fn apply_layout<E: Styled + FluentBuilder>(
    element: E,
    layout: Layout,
    insets: Option<&Edges<Option<Pixels>>>,
) -> E {
    let mut element = element
        .when_some(layout.width, |el, width| el.w(width))
        .when_some(layout.height, |el, height| el.h(height));
    if let Some(overflow) = layout.overflow_x {
        element.style().overflow.x = Some(overflow);
    }
    if let Some(overflow) = layout.overflow_y {
        element.style().overflow.y = Some(overflow);
    }
    if let Some(edges) = insets {
        element = element
            .absolute()
            .when_some(edges.top, |el, offset| el.top(offset))
            .when_some(edges.right, |el, offset| el.right(offset))
            .when_some(edges.bottom, |el, offset| el.bottom(offset))
            .when_some(edges.left, |el, offset| el.left(offset));
        if edges.left.is_some() && edges.right.is_some() {
            element = element.w(auto());
        }
        if edges.top.is_some() && edges.bottom.is_some() {
            element = element.h(auto());
        }
    }
    match layout.flex {
        Some(Flex::Weight(weight)) => element.flex_1().flex_grow(weight),
        Some(Flex::Auto) => element.flex_auto(),
        Some(Flex::None) => element.flex_none(),
        None => element,
    }
}

#[derive(Default)]
struct ScrollState {
    handle: ScrollHandle,
    pending: Option<ScrollRequest>,
}

impl ScrollState {
    fn apply_request(&mut self) {
        match self.pending.take() {
            // GPUI offsets translate the content in the opposite direction.
            Some(ScrollRequest::To(position)) => self.handle.set_offset(-position),
            Some(ScrollRequest::Bottom) => self.handle.scroll_to_bottom(),
            None => {}
        }
    }
}

pub struct View {
    id: EntityId,
    theme: Theme,
    tree: Option<ElementTree>,
    unacknowledged: bool,
    scrolls: HashMap<MountId, ScrollState>,
    drags: DragHandle,
    send: Box<dyn Fn(Event)>,
    _listener: Task<()>,
}

impl View {
    /// The entity can be mounted immediately, before its first tree arrives.
    pub fn new(
        theme: Theme,
        cx: &mut App,
        on_event: impl Fn(Event) + 'static,
    ) -> (Entity<Self>, ViewConnection) {
        let (trees, mut incoming) = mpsc::unbounded_channel::<ElementTree>();
        let view = cx.new(|cx: &mut Context<Self>| Self {
            id: cx.entity_id(),
            theme,
            tree: None,
            unacknowledged: false,
            scrolls: HashMap::new(),
            drags: DragHandle::new(cx),
            send: Box::new(on_event),
            _listener: cx.spawn(async move |view, cx| {
                while let Some(tree) = incoming.recv().await {
                    view.update(cx, |view, cx| {
                        if let Some(id) = view.drags.active_id(cx)
                            && !tree
                                .interactions
                                .values()
                                .any(|i| i.drag.is_some() && element_id(i.target.mount) == *id)
                        {
                            view.drags.abandon(cx);
                        }
                        view.reconcile_scrolls(&tree);
                        view.tree = Some(tree);
                        view.unacknowledged = true;
                        cx.notify();
                    })
                    .ok();
                }
                // The worker stopped or the first build failed.
                view.update(cx, |view, cx| {
                    view.drags.abandon(cx);
                    view.scrolls.clear();
                    view.tree = None;
                    cx.notify();
                })
                .ok();
            }),
        });
        let connection = ViewConnection {
            id: view.entity_id(),
            trees,
        };
        (view, connection)
    }

    // Several trees can arrive before the next render. A new destination
    // replaces a pending one, while a rebuild with no destination keeps it.
    fn reconcile_scrolls(&mut self, tree: &ElementTree) {
        let mut next = HashMap::new();
        for props in tree.interactions.values() {
            let Some(scroll) = &props.scroll else {
                continue;
            };
            let id = props.target.mount;
            let mut state = self.scrolls.remove(&id).unwrap_or_default();
            state.pending = scroll.request.or(state.pending);
            next.insert(id, state);
        }
        self.scrolls = next;
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.dispatch(Action::Close);
    }
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = div()
            .id(("luau-view", self.id))
            .size_full()
            .flex()
            .items_center()
            .justify_center();
        let Some(tree) = &self.tree else {
            return content;
        };

        for state in self.scrolls.values_mut() {
            state.apply_request();
        }
        let has_drag = tree.interactions.values().any(|i| i.drag.is_some());
        let content = if has_drag || self.drags.is_consumed(cx) {
            content.child(self.drags.tracker())
        } else {
            content
        };
        let content = content.child(self.render_node(tree, tree.root, None, cx));
        // GPUI may render the same tree again for unrelated window updates.
        if self.unacknowledged {
            self.unacknowledged = false;
            self.dispatch(Action::Rendered);
        }
        content
    }
}

impl View {
    fn dispatch(&self, action: Action) {
        (self.send)(Event(self.id, action));
    }

    fn render_node(
        &self,
        tree: &ElementTree,
        index: NodeIndex,
        insets: Option<&Edges<Option<Pixels>>>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let render_child = |&child| self.render_node(tree, child, None, cx);
        let interactions = tree.interactions.get(&index);
        let layout = tree.layouts.get(&index).copied().unwrap_or_default();
        let draggable = interactions.is_some_and(|i| i.drag.is_some());
        let element = match &tree.nodes[index.0] {
            Node::Row(children) => row().children(children.iter().map(render_child)),
            Node::Column(children) => column().children(children.iter().map(render_child)),
            Node::Grid { columns, children } => grid(*columns)
                .children(children.iter().map(render_child))
                .into_div(),
            Node::Stack(layers) => {
                let children = layers
                    .iter()
                    .map(|layer| self.render_node(tree, layer.child, layer.insets.as_ref(), cx));
                stack().children(children).into_div()
            }
            Node::FooterPanel(children) => {
                footer_panel().children(children.iter().map(render_child))
            }
            Node::TrackGrid { divisions, content } => {
                track_grid(&self.theme, *divisions).children(content.as_ref().map(render_child))
            }
            Node::ClipFace {
                text,
                color,
                selected,
                fades,
                preview,
            } => clip_face(
                &self.theme,
                text.clone(),
                *color,
                *selected,
                *fades,
                preview.as_ref().map(render_child),
            ),
            Node::Leaf(visual) => match visual {
                Visual::Text(text) => div().child(text.clone()),
                Visual::Title(text) => title(&self.theme, text.clone()),
                Visual::Label(text) => label(&self.theme, text.clone()),
                Visual::AxisLabel(text) => axis_label(&self.theme, text.clone()),
                Visual::Caption(text) => caption(&self.theme, text.clone()),
                Visual::NavigationHeading(text) => navigation_heading(&self.theme, text.clone()),
                Visual::NavigationItem(text, selected) => {
                    navigation_item(&self.theme, text.clone(), *selected)
                }
                Visual::BranchHeader(text, expanded) => {
                    branch_header(&self.theme, text.clone(), *expanded)
                }
                Visual::GroupHeader(text, expanded) => {
                    group_header(&self.theme, text.clone(), *expanded)
                }
                Visual::FooterGrip => footer_grip(),
                Visual::ControlStrip => control_strip(&self.theme),
                Visual::ControlTab(text, active) => control_tab(&self.theme, text.clone(), *active),
                Visual::ChoiceTab(text, active) => choice_tab(&self.theme, text.clone(), *active),
                Visual::ScrollThumb { axis, dragging } => {
                    scroll_thumb(&self.theme, *axis, *dragging)
                }
                Visual::NavigationMessage(text) => navigation_message(&self.theme, text.clone()),
                Visual::NavigationStatus(text) => navigation_status(&self.theme, text.clone()),
                Visual::Sigil(size) => sigil(&self.theme, px(*size)),
                Visual::Image(source) => div().child(
                    image(source.clone())
                        .when_some(layout.width, |el, width| el.w(width))
                        .when_some(layout.height, |el, height| el.h(height)),
                ),
                Visual::Icon { glyph, size } => {
                    let icon = icon(*glyph)
                        .size(size.map(px).unwrap_or(self.theme.control_height * 0.5))
                        .text_color(self.theme.foreground);
                    return apply_layout(icon, layout, insets).into_any_element();
                }
                Visual::ElapsedTime(seconds) => elapsed_time(&self.theme, *seconds),
                Visual::MediaPlaceholder { status, text } => {
                    media_placeholder(&self.theme, *status, text.clone())
                }
                Visual::Rule => rule(&self.theme),
                Visual::Progress(value) => progress(&self.theme, *value),
                Visual::Sparkbars(samples) => sparkbars(&self.theme, samples.clone()),
                Visual::Sparkline(samples) => sparkline(&self.theme, samples.clone()),
                Visual::Scope(samples) => scope(&self.theme, samples.clone()),
                Visual::Spectrum(channels) => spectrum(&self.theme, channels.clone()),
                Visual::Waveform { peaks, playhead } => waveform(peaks.clone(), *playhead),
                Visual::SeekTrack(value) => seek_track(&self.theme, *value),
                Visual::TimeScale(labels) => time_scale(&self.theme, labels.iter().cloned()),
                Visual::Playhead { value, cap } => playhead(&self.theme, *value, *cap),
                Visual::TrackHeading {
                    text,
                    color,
                    selected,
                } => track_heading(&self.theme, text.clone(), *color, *selected),
                Visual::PeakEnvelope { peaks, color } => peak_envelope(peaks.clone(), *color),
                Visual::KeyCurve { points, color } => {
                    key_curve(&self.theme, points.clone(), *color)
                }
                Visual::RangeTrack { start, finish } => range_track(&self.theme, *start, *finish),
                Visual::TimeReadout(text) => time_readout(&self.theme, text.clone()),
                Visual::InOutReadout(start, end) => {
                    in_out_readout(&self.theme, start.clone(), end.clone())
                }
                Visual::ChoiceSegment(text, active) => {
                    choice_segment(&self.theme, text.clone(), *active)
                }
                Visual::TransportButton { glyph, primary } => {
                    transport_button(&self.theme, *glyph, *primary)
                }
                Visual::LevelMeter {
                    value,
                    peak,
                    readout,
                } => level_meter(&self.theme, *value, *peak, readout.clone()).w_full(),
                Visual::Dial { value, diameter } => {
                    let diameter = diameter.map(px).unwrap_or(self.theme.control_height);
                    dial(&self.theme, *value, diameter)
                        .when(draggable, |el| el.cursor(CursorStyle::ResizeUpDown))
                }
                Visual::LabeledDial {
                    label,
                    value,
                    readout,
                } => labeled_dial(&self.theme, label.clone(), *value, readout.clone())
                    .when(draggable, |el| el.cursor(CursorStyle::ResizeUpDown)),
                Visual::SliderTrack { value, readout } => slider_track(&self.theme, *value)
                    .children(readout.clone())
                    .when(draggable, |el| el.cursor(CursorStyle::ResizeLeftRight)),
                Visual::Button { text } => div()
                    .cursor_pointer()
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(0x365c50))
                    .text_color(rgb(0xffffff))
                    .hover(|style| style.bg(rgb(0x447666)))
                    .child(text.clone()),
            },
        };
        let element = apply_layout(element, layout, insets);
        let Some(props) = interactions else {
            return element.into_any_element();
        };
        let element = element.id(element_id(props.target.mount)).when(
            matches!(
                tree.nodes[index.0],
                Node::Leaf(
                    Visual::NavigationItem(..)
                        | Visual::GroupHeader(..)
                        | Visual::BranchHeader(..)
                        | Visual::ChoiceTab(..)
                        | Visual::ChoiceSegment(..)
                        | Visual::TransportButton { .. }
                )
            ),
            |el| el.active(|style| style.bg(self.theme.control.blend(self.theme.pressed))),
        );
        self.attach_interactions(element, props, cx)
    }

    fn attach_interactions(
        &self,
        mut element: Stateful<Div>,
        props: &Interactions,
        cx: &Context<Self>,
    ) -> AnyElement {
        if let Some(state) = self.scrolls.get(&props.target.mount) {
            element = element.track_scroll(&state.handle);
        }
        if let Some(start) = props.drag {
            let target = props.target.clone();
            element = element.on_drag_gesture(
                &self.drags,
                start,
                cx.listener(move |view, event, _, _| {
                    view.dispatch(Action::Input(target.clone(), Input::Drag(*event)));
                }),
            );
        }
        if let Some(propagation) = props.click {
            let target = props.target.clone();
            element = element.on_click(cx.listener(move |view, event, _, cx| {
                if matches!(event, ClickEvent::Mouse(_)) && view.drags.is_consumed(cx) {
                    return;
                }
                if propagation == Propagation::Stop {
                    cx.stop_propagation();
                }
                view.dispatch(Action::Input(target.clone(), Input::Click));
            }));
        }
        if let Some(propagation) = props.wheel {
            let target = props.target.clone();
            element = element.on_scroll(cx.listener(move |view, event: &ScrollEvent, _, cx| {
                if propagation == Propagation::Stop {
                    cx.stop_propagation();
                }
                view.dispatch(Action::Input(target.clone(), Input::Wheel(event.clone())));
            }));
        }
        let Some(listener) = props.measure else {
            return element.into_any_element();
        };
        let target = props.target.clone();
        observe_layout(
            element,
            move |bounds| {
                let value = match listener.kind {
                    Measure::Size => Measurement::Size(bounds.size),
                    Measure::Bounds => Measurement::Bounds(bounds),
                };
                (listener.since, value)
            },
            cx.listener(move |view, &(since, value), _, _| {
                view.dispatch(Action::Input(target.clone(), Input::Measured(since, value)));
            }),
        )
        .into_any_element()
    }
}
