use gpui::{
    App, Div, Entity, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement,
    Styled, div, prelude::FluentBuilder, px,
};
use lightforest_ui::components::{button, caption, label};
use lightforest_ui::icons::icon;
use lightforest_ui::layout::{column, row};
use lightforest_ui::theme::Theme;

use super::manager::Extensions;
use super::registry::{Contents, ExtensionId};
use crate::region::Region;

pub fn drawer(
    theme: &Theme,
    extensions: &Entity<Extensions>,
    target: Option<&Entity<Region>>,
    cx: &App,
) -> Div {
    let state = extensions.read(cx);
    let scan = extensions.clone();
    let header = row()
        .h(theme.control_height * 1.5)
        .flex_none()
        .px(theme.gap * 3.)
        .justify_between()
        .border_b_1()
        .border_color(theme.border)
        .child(label(theme, "Extensions").font_weight(FontWeight::SEMIBOLD))
        .child(
            button(theme, "scan-extensions", "Scan")
                .debug_selector(|| "scan-extensions".into())
                .on_click(move |_, _, cx| {
                    scan.update(cx, |extensions, cx| {
                        extensions.scan();
                        cx.notify();
                    });
                }),
        );

    let mut list = column()
        .id("extension-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(theme.gap * 3.)
        .children(
            state
                .scan_errors()
                .iter()
                .map(|error| diagnostic(theme, error)),
        );
    if state.entries().next().is_none() && state.missing().next().is_none() {
        list = list.child(
            label(theme, "No extensions found")
                .py(theme.gap * 3.)
                .text_color(theme.muted),
        );
    }
    for (scope, id, entry) in state.entries() {
        let folder = entry
            .path
            .file_name()
            .unwrap_or(entry.path.as_os_str())
            .to_string_lossy();
        let loaded = state.is_loaded(id);
        let mut actions = row().gap(theme.gap);
        if state.is_loading(id) {
            actions = actions.child(caption(theme, "Loading…"));
        } else if loaded {
            let owner = extensions.clone();
            actions = actions.child(button(theme, "reload", "Reload").on_click(move |_, _, cx| {
                owner.update(cx, |extensions, cx| extensions.reload(id, cx));
            }));
        } else if matches!(entry.contents, Contents::Assets) {
            actions = actions.child(caption(theme, "No app module"));
        } else {
            let owner = extensions.clone();
            actions = actions.child(
                button(theme, "load", "Load")
                    .debug_selector(|| format!("load-{folder}"))
                    .on_click(move |_, _, cx| {
                        owner.update(cx, |extensions, cx| extensions.load(id, cx));
                    }),
            );
        }
        if loaded || state.is_loading(id) {
            actions = actions.child(unload(
                theme,
                extensions,
                id,
                if loaded { "Unload" } else { "Cancel" },
            ));
        }
        let error = state.error(id).or(match &entry.contents {
            Contents::Invalid(error) => Some(error.as_str()),
            _ => None,
        });
        list = list.child(
            column()
                .id(id.0)
                .flex_none()
                .gap(theme.gap)
                .py(theme.gap * 3.)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    row()
                        .gap(theme.gap * 2.)
                        .when(loaded, |line| {
                            line.child(
                                div()
                                    .flex_none()
                                    .size(theme.gap * 1.5)
                                    .rounded_full()
                                    .bg(theme.accent),
                            )
                        })
                        .child(label(theme, entry.name.clone()).truncate()),
                )
                .child(caption(theme, format!("{scope} · {folder}")))
                .children(view_rows(theme, extensions, id, target, cx))
                .children(error.map(|message| diagnostic(theme, message)))
                .child(actions.mt(theme.gap)),
        );
    }
    for (id, name) in state.missing() {
        list = list.child(
            column()
                .id(id.0)
                .gap(theme.gap)
                .py(theme.gap * 3.)
                .child(label(theme, name.to_owned()).truncate())
                .child(caption(theme, "Directory removed"))
                .children(view_rows(theme, extensions, id, target, cx))
                .child(unload(theme, extensions, id, "Unload")),
        );
    }
    column().size_full().child(header).child(list)
}

fn view_rows(
    theme: &Theme,
    extensions: &Entity<Extensions>,
    id: ExtensionId,
    target: Option<&Entity<Region>>,
    cx: &App,
) -> Vec<impl gpui::IntoElement + use<>> {
    let state = extensions.read(cx);
    let current = target.and_then(|region| state.current(region));
    state
        .views(id)
        .iter()
        .map(|view| {
            let mut title = row()
                .gap(theme.gap)
                .items_center()
                .children(
                    view.icon
                        .map(|glyph| icon(glyph).text_color(theme.foreground)),
                )
                .child(label(theme, view.name.clone()).truncate().flex_1());
            if let Some(region) = target.cloned() {
                let owner = extensions.clone();
                let key = view.id.clone();
                let active = current == Some((id, key.as_str()));
                if !state.is_loading(id) {
                    let action = if active { "Close" } else { "Open" };
                    title = title.child(
                        button(theme, "toggle", action)
                            .debug_selector({
                                let selector = format!("{}-{key}", action.to_lowercase());
                                move || selector.clone()
                            })
                            .on_click(move |_, _, cx| {
                                owner.update(cx, |state, cx| {
                                    if active {
                                        state.close(&region, cx);
                                    } else {
                                        state.open(id, &key, region.clone(), cx);
                                    }
                                });
                            }),
                    );
                }
            } else {
                title = title.child(caption(theme, "Select a region"));
            }
            column()
                .id(gpui::SharedString::from(view.id.clone()))
                .gap(theme.gap)
                .child(title)
                .children(
                    view.description
                        .as_ref()
                        .map(|text| caption(theme, text.clone())),
                )
        })
        .collect()
}

fn diagnostic(theme: &Theme, message: &str) -> Div {
    div()
        .text_size(px(12.))
        .text_color(theme.error)
        .child(message.to_owned())
}

fn unload(
    theme: &Theme,
    extensions: &Entity<Extensions>,
    id: ExtensionId,
    text: &'static str,
) -> impl gpui::IntoElement + use<> {
    let owner = extensions.clone();
    button(theme, "unload", text)
        .debug_selector(|| "unload-extension".into())
        .on_click(move |_, _, cx| {
            owner.update(cx, |extensions, cx| extensions.unload(id, cx));
        })
}
