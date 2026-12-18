mod extensions;
mod regions;
mod workspace;

use gpui::{AppContext, WindowOptions};
use gpui_kit::assets::Assets;

use workspace::Workspace;

/// Run the Lightforest desktop application.
pub fn run() {
    gpui_kit::application().with_assets(Assets).run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let window = gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            window.set_window_title("Lightforest");
            cx.new(|cx| Workspace::new(window, cx))
        });
        cx.spawn(async move |cx| match window.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => {
                eprintln!("Could not open Lightforest. {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
