use gpui::{Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div};
use lightforest_app_host::View;

#[derive(Default)]
pub struct Region {
    view: Option<Entity<View>>,
}

impl Region {
    #[cfg(test)]
    pub fn view_id(&self) -> Option<gpui::EntityId> {
        self.view.as_ref().map(Entity::entity_id)
    }

    pub fn mount(&mut self, view: Option<Entity<View>>, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }
}

impl Render for Region {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.view.clone())
    }
}
