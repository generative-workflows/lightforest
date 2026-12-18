use gpui::{Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div};
use lightforest_extension::View;

#[derive(Default)]
pub struct Region {
    view: Option<Entity<View>>,
}

impl Region {
    pub fn mount(&mut self, view: Entity<View>, cx: &mut Context<Self>) {
        self.view = Some(view);
        cx.notify();
    }
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.view.clone())
    }
}
