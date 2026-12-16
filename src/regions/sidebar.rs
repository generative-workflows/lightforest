use gpui::{Context, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div, px};
use gpui_kit::component::ActiveTheme;

pub struct Sidebar;

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(192.))
            .h_full()
            .flex_shrink_0()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .px_4()
            .py_3()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().sidebar_foreground)
            .child("LIGHTFOREST")
    }
}
