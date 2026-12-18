use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Window, div,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use lightforest_extension::View;

pub struct Region {
    title: &'static str,
    focus: FocusHandle,
    view: Option<Entity<View>>,
}

impl Region {
    pub fn new(title: &'static str, cx: &App) -> Self {
        Self {
            title,
            focus: cx.focus_handle(),
            view: None,
        }
    }

    pub fn mount(&mut self, view: Entity<View>, cx: &mut Context<Self>) {
        self.view = Some(view);
        cx.notify();
    }
}

impl BasePanel for Region {
    fn panel_name(&self) -> &'static str {
        "Region"
    }

    fn closable(&self, _: &App) -> bool {
        self.view.is_some()
    }
}

impl Panel for Region {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title
    }
}

impl EventEmitter<PanelEvent> for Region {}

impl Focusable for Region {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .children(self.view.clone())
    }
}
