use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, Render,
    Styled, Window, div,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};

pub struct Placeholder {
    title: &'static str,
    focus: FocusHandle,
}

impl Placeholder {
    pub fn new(title: &'static str, cx: &App) -> Self {
        Self {
            title,
            focus: cx.focus_handle(),
        }
    }
}

impl BasePanel for Placeholder {
    fn panel_name(&self) -> &'static str {
        "Placeholder"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for Placeholder {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title
    }
}

impl EventEmitter<PanelEvent> for Placeholder {}

impl Focusable for Placeholder {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Placeholder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus)
    }
}
