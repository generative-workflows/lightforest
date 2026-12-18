mod desktop;
mod extensions;
mod region;

use gpui::{AppContext, WindowOptions};
use lightforest_ui::fonts;

use desktop::Desktop;

/// Run the Lightforest desktop application.
pub fn run() {
    gpui_platform::application().run(|cx| {
        if let Err(error) = cx.text_system().add_fonts(fonts()) {
            eprintln!("Cannot load Lightforest fonts. {error:#}");
            cx.quit();
            return;
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let window = cx.open_window(WindowOptions::default(), |window, cx| {
            window.set_window_title("Lightforest");
            cx.new(|cx| Desktop::new(window, cx))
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
