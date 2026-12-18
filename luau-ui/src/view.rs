use gpui::{
    AnyElement, App, AppContext, Context, Entity, EntityId, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Task, Window, div, rgb,
};
use tokio::sync::mpsc;

use crate::tree::{ElementTree, Generation, Node};
use crate::{Action, Event, ViewConnection};

pub struct View {
    id: EntityId,
    tree: Option<ElementTree>,
    rendered: Option<Generation>,
    send: Box<dyn Fn(Event)>,
    _listener: Task<()>,
}

impl View {
    /// The entity can be mounted immediately, before its first tree arrives.
    pub fn new(cx: &mut App, on_event: impl Fn(Event) + 'static) -> (Entity<Self>, ViewConnection) {
        let (trees, mut incoming) = mpsc::unbounded_channel();
        let view = cx.new(|cx: &mut Context<Self>| Self {
            id: cx.entity_id(),
            tree: None,
            rendered: None,
            send: Box::new(on_event),
            _listener: cx.spawn(async move |view, cx| {
                while let Some(tree) = incoming.recv().await {
                    view.update(cx, |view, cx| {
                        view.tree = Some(tree);
                        cx.notify();
                    })
                    .ok();
                }
                // The worker stopped or the first build failed.
                view.update(cx, |view, cx| {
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
}

impl Drop for View {
    fn drop(&mut self) {
        (self.send)(Event(self.id, Action::Close));
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = div()
            .id(("luau-view", self.id))
            .size_full()
            .flex()
            .items_center()
            .justify_center();
        let Some(tree) = &self.tree else {
            return content;
        };

        let generation = tree.generation;
        if self.rendered != Some(generation) {
            self.rendered = Some(generation);
            let view = cx.weak_entity();
            // A newer tree may arrive before GPUI finishes this frame.
            window.on_next_frame(move |_, cx| {
                let _ = view.update(cx, |view, _| {
                    (view.send)(Event(view.id, Action::Rendered(generation)));
                });
            });
        }

        content.child(render_node(tree, tree.root, cx))
    }
}

fn render_node(tree: &ElementTree, index: usize, cx: &Context<View>) -> AnyElement {
    let render_child = |&child| render_node(tree, child, cx);
    match tree.nodes.get(index) {
        Some(Node::Column(children)) => div()
            .flex()
            .flex_col()
            .children(children.iter().map(render_child))
            .into_any_element(),
        Some(Node::Grid { columns, children }) => div()
            .grid()
            .grid_cols(*columns)
            .children(children.iter().map(render_child))
            .into_any_element(),
        Some(Node::Text(text)) => div().child(text.clone()).into_any_element(),
        Some(Node::Button { text, on_click }) => {
            let click = Event(cx.entity_id(), Action::Click(tree.generation, *on_click));
            div()
                .id(("button", index))
                .cursor_pointer()
                .px_4()
                .py_2()
                .rounded_md()
                .bg(rgb(0x365c50))
                .text_color(rgb(0xffffff))
                .hover(|style| style.bg(rgb(0x447666)))
                .child(text.clone())
                .on_click(cx.listener(move |view, _, _, _| (view.send)(click)))
                .into_any_element()
        }
        None => div().into_any_element(),
    }
}
