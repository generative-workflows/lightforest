use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, DispatchPhase, Entity, EntityId,
    HitboxBehavior, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Task, Window, canvas,
    div, rgb,
};
use tokio::sync::mpsc;

use crate::gesture::Gesture;
use crate::tree::{DragStart, ElementTree, Node, Target};
use crate::{Action, Event, ViewConnection};

pub struct View {
    id: EntityId,
    tree: Option<ElementTree>,
    gesture: Gesture,
    send: Box<dyn Fn(Event)>,
    _listener: Task<()>,
}

impl View {
    /// The entity can be mounted immediately, before its first tree arrives.
    pub fn new(cx: &mut App, on_event: impl Fn(Event) + 'static) -> (Entity<Self>, ViewConnection) {
        let (trees, mut incoming) = mpsc::unbounded_channel::<ElementTree>();
        let view = cx.new(|cx: &mut Context<Self>| Self {
            id: cx.entity_id(),
            tree: None,
            gesture: Gesture::Idle,
            send: Box::new(on_event),
            _listener: cx.spawn(async move |view, cx| {
                while let Some(tree) = incoming.recv().await {
                    view.update(cx, |view, cx| {
                        if let Some(target) = view.gesture.target()
                            && !tree
                                .interactions
                                .values()
                                .any(|i| &i.target == target && i.drag.is_some())
                        {
                            view.cancel();
                        }
                        view.tree = Some(tree);
                        cx.notify();
                    })
                    .ok();
                }
                // The worker stopped or the first build failed.
                view.update(cx, |view, cx| {
                    view.gesture = Gesture::Idle;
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

        let has_drag = tree.interactions.values().any(|i| i.drag.is_some());
        let mut content = content;
        // A drag can remove its own target. Reset suppression on the next press
        // even if that leaves only clickable elements in the new tree.
        if has_drag || matches!(self.gesture, Gesture::SuppressClick) {
            content =
                content.capture_any_mouse_down(cx.listener(|view, e: &MouseDownEvent, _, _| {
                    if e.button == MouseButton::Left {
                        view.cancel();
                        view.gesture = Gesture::Idle;
                    }
                }));
        }
        if has_drag {
            content = content.child(drag_tracker(cx));
        }
        content.child(render_node(tree, tree.root, cx))
    }
}

fn render_node(tree: &ElementTree, index: usize, cx: &Context<View>) -> AnyElement {
    let render_child = |&child| render_node(tree, child, cx);
    let interactions = tree.interactions.get(&index);
    let mut element = div();
    if let Some(props) = interactions
        && let Some(start) = props.drag
    {
        element = element
            .relative()
            .child(drag_target(props.target.clone(), start, cx));
    }
    let element = match &tree.nodes[index] {
        Node::Column(children) => element
            .flex()
            .flex_col()
            .children(children.iter().map(render_child)),
        Node::Grid { columns, children } => element
            .grid()
            .grid_cols(*columns)
            .children(children.iter().map(render_child)),
        Node::Text(text) => element.child(text.clone()),
        Node::Button { text } => element
            .cursor_pointer()
            .px_4()
            .py_2()
            .rounded_md()
            .bg(rgb(0x365c50))
            .text_color(rgb(0xffffff))
            .hover(|style| style.bg(rgb(0x447666)))
            .child(text.clone()),
    };
    let Some(props) = interactions else {
        return element.into_any_element();
    };
    let mut element = element.id(("mount", props.target.mount.0));
    let stop = props.stop_propagation;
    if stop && (props.click || props.drag.is_some()) {
        element = element.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    }
    if props.click {
        let click = Event(cx.entity_id(), Action::Click(props.target.clone()));
        element = element.on_click(cx.listener(move |view, event, _, cx| {
            if stop {
                cx.stop_propagation();
            }
            if !matches!(view.gesture, Gesture::SuppressClick)
                || matches!(event, ClickEvent::Keyboard(_))
            {
                (view.send)(click.clone());
            }
        }));
    }
    element.into_any_element()
}

impl View {
    fn cancel(&mut self) {
        if let Some(event) = self.gesture.cancel() {
            (self.send)(Event(self.id, Action::Drag(event)));
        }
    }
}

// Paint before children so the innermost drag target gets first refusal.
fn drag_target(target: Target, start: DragStart, cx: &Context<View>) -> impl IntoElement + use<> {
    let down = cx.listener(
        move |view, (event, bounds): &(MouseDownEvent, _), window, cx| {
            if !matches!(view.gesture, Gesture::Idle) {
                return;
            }
            let weak = cx.weak_entity();
            let id = window.window_handle().window_id();
            let escape = cx.intercept_keystrokes(move |key, w, cx| {
                if key.keystroke.key == "escape" && w.window_handle().window_id() == id {
                    let _ = weak.update(cx, |view, cx| {
                        view.cancel();
                        cx.stop_propagation();
                    });
                }
            });
            let (gesture, begin) = Gesture::press(target.clone(), event, *bounds, start, escape);
            view.gesture = gesture;
            if let Some(event) = begin {
                (view.send)(Event(view.id, Action::Drag(event)));
            }
        },
    );
    canvas(
        |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hit, w, _| {
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if phase == DispatchPhase::Bubble
                    && e.button == MouseButton::Left
                    && hit.is_hovered(w)
                {
                    down(&(e.clone(), bounds), w, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

// Capture continues outside the pressed element. Only the initial press needs a hit test.
fn drag_tracker(cx: &Context<View>) -> impl IntoElement + use<> {
    let movement = cx.listener(|view, e: &MouseMoveEvent, _, _| {
        if e.pressed_button != Some(MouseButton::Left) {
            view.cancel();
        } else {
            view.gesture.advance(e.position, e.modifiers, |event| {
                (view.send)(Event(view.id, Action::Drag(event)));
            });
        }
    });
    let up = cx.listener(|view, e: &MouseUpEvent, _, _| {
        if let Some(event) = view.gesture.commit(e.position, e.modifiers) {
            (view.send)(Event(view.id, Action::Drag(event)));
        }
    });
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                if phase == DispatchPhase::Capture {
                    movement(e, w, cx);
                }
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                    up(e, w, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}
