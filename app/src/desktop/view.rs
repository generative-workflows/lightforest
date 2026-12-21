use std::time::{Duration, Instant};

use gpui::{
    AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Render, ScrollEvent, Styled,
    Window, actions, div, px,
};
use lightforest_ui::gestures::drag::DragHandle;
use lightforest_ui::layout::{observe_layout, row};
use lightforest_ui::theme::Theme;
use lightforest_workspace::layout::{Direction, Layout, Rect, RegionId, Surface};
use lightforest_workspace::sidebar::sidebar;
use lightforest_workspace::space::{RegionDroppedOutside, Space, space};

use super::navigation::{Navigation, workspace_rail};
use super::palette::Palette;
use super::shortcuts::{self, Command};
use super::workspaces::{COUNT, Workspaces};
use crate::extensions::Extensions;
use crate::region::Region;

actions!(lightforest, [ReloadExtension]);

pub struct Desktop {
    theme: Theme,
    navigation: Navigation,
    drags: DragHandle,
    space: Entity<Space>,
    workspaces: Workspaces,
    bounds: Bounds<Pixels>,
    targets: [Bounds<Pixels>; COUNT],
    focus: FocusHandle,
    palette: Option<Palette>,
    last_send: Option<Instant>,
    regions: [(RegionId, Entity<Region>); 2],
    extensions: Entity<Extensions>,
}

impl Desktop {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = Theme::default();
        let [left, right] = [RegionId(1), RegionId(2)];
        let layout = Layout::split(left, Direction::Right, right);
        let regions = [left, right].map(|id| (id, cx.new(|_| Region::default())));
        let extensions = cx.new(|cx| Extensions::discover(theme, window.to_async(cx)));
        cx.observe(&extensions, |_, _, cx| cx.notify()).detach();
        cx.bind_keys([KeyBinding::new("ctrl-r", ReloadExtension, None)]);
        let space = Space::new(layout.clone(), window, cx);
        cx.observe(&space, |desktop, space, cx| {
            desktop.workspaces.commit(space.read(cx).layout());
            cx.notify();
        })
        .detach();
        cx.subscribe(&space, |desktop, _, event: &RegionDroppedOutside, cx| {
            if let Some(target) = desktop
                .targets
                .iter()
                .position(|b| b.contains(&event.position))
            {
                desktop
                    .workspaces
                    .transfer(event.region, target, true, desktop.surface());
                desktop.show_layout(cx);
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            theme,
            navigation: Navigation::default(),
            drags: DragHandle::new(cx),
            space,
            workspaces: Workspaces::new(layout),
            bounds: Bounds::default(),
            targets: [Bounds::default(); COUNT],
            focus,
            palette: None,
            last_send: None,
            regions,
            extensions,
        }
    }

    fn surface(&self) -> Surface {
        Surface {
            bounds: Rect {
                w: self.bounds.size.width.into(),
                h: self.bounds.size.height.into(),
                ..Default::default()
            },
            gap: self.theme.gap.into(),
        }
    }

    fn run(&mut self, command: Command, cx: &mut Context<Self>) {
        use Command::*;
        let surface = self.surface();
        let previous = self.palette.take();
        let spaces = &mut self.workspaces;
        match command {
            Overview if !matches!(previous, Some(Palette::Overview(_))) => {
                self.palette = Some(Palette::Overview(spaces.active()))
            }
            Help if !matches!(previous, Some(Palette::Help)) => self.palette = Some(Palette::Help),
            Dismiss | Overview | Help => {}
            Undo => spaces.undo(),
            Redo => spaces.redo(),
            Switch(i) => spaces.switch(i),
            CycleWorkspace(delta) => {
                spaces.switch((spaces.active() as i32 + delta).rem_euclid(COUNT as i32) as usize)
            }
            Send(i) | SendSilent(i) => {
                if let Some(id) = spaces.layout().focused() {
                    spaces.transfer(id, i, matches!(command, Send(_)), surface);
                }
            }
            _ => spaces.adjust(command, surface),
        }
        self.show_layout(cx);
    }

    fn show_layout(&mut self, cx: &mut Context<Self>) {
        let layout = self.workspaces.layout().clone();
        self.space
            .update(cx, |space, cx| space.set_layout(layout, cx));
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let command = if let Some(command) = shortcuts::command(&event.keystroke) {
            command
        } else if let Some(palette) = &mut self.palette {
            let Some(command) = palette.key(key) else {
                cx.notify();
                cx.stop_propagation();
                return;
            };
            command
        } else if key == "escape" && self.workspaces.layout().maximized() {
            Command::Fullscreen
        } else {
            return;
        };
        if !event.is_held
            || matches!(
                command,
                Command::Move(_) | Command::Resize(_) | Command::Focus(_)
            )
        {
            self.run(command, cx);
        }
        cx.stop_propagation();
    }

    fn actions(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let p = event.position - self.bounds.origin;
        let mut layout = self.workspaces.layout().clone();
        if let Some((id, _)) = layout
            .frames(self.surface())
            .into_iter()
            .rev()
            .find(|(_, r)| r.contains([p.x.into(), p.y.into()]))
        {
            layout.focus(id);
            self.workspaces.commit(&layout);
            self.palette = Some(Palette::Actions(0));
            window.focus(&self.focus, cx);
            self.show_layout(cx);
            cx.stop_propagation();
        }
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = event.modifiers;
        if !keys.shift || keys.control || !shortcuts::modified(&keys) {
            return;
        }
        cx.stop_propagation();
        let y = f32::from(event.delta.pixel_delta(px(32.)).y);
        let now = cx.background_executor().now();
        if y.abs() < 0.5
            || self
                .last_send
                .is_some_and(|t| now.duration_since(t) < Duration::from_millis(145))
        {
            return;
        }
        self.last_send = Some(now);
        let step = if y < 0. { 1 } else { COUNT - 1 };
        self.run(Command::Send((self.workspaces.active() + step) % COUNT), cx);
    }

    fn focused_region(&self, cx: &Context<Self>) -> Option<&Entity<Region>> {
        let focused = self.space.read(cx).layout().focused()?;
        self.regions
            .iter()
            .find(|(id, _)| *id == focused)
            .map(|(_, region)| region)
    }

    fn render_navigation(&self, cx: &Context<Self>) -> impl IntoElement {
        let rail = self
            .navigation
            .rail(
                &self.theme,
                cx.listener(|desktop, tool, _, cx| {
                    desktop.navigation.select(*tool);
                    cx.notify();
                }),
            )
            .child(workspace_rail(
                &self.theme,
                &self.workspaces,
                cx.listener(|desktop, command, window, cx| {
                    window.focus(&desktop.focus, cx);
                    desktop.run(*command, cx);
                }),
                cx.listener(|desktop, &(i, bounds), _, _| desktop.targets[i] = bounds),
            ));
        sidebar(
            &self.theme,
            self.navigation.sidebar,
            &self.drags,
            rail,
            || {
                self.navigation
                    .drawer(&self.theme, &self.extensions, self.focused_region(cx), cx)
            },
            cx.listener(|desktop, state, _, cx| {
                desktop.navigation.sidebar = *state;
                cx.notify();
            }),
        )
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gap = self.theme.gap;
        let workspace = observe_layout(
            div()
                .id("workspace")
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(space(&self.space, &self.theme).regions(self.regions.clone()))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .on_scroll(cx.listener(Self::wheel))
                        .on_mouse_down(MouseButton::Right, cx.listener(Self::actions)),
                ),
            move |bounds| bounds.dilate(-gap),
            cx.listener(|desktop, bounds: &Bounds<Pixels>, _, _| desktop.bounds = *bounds),
        );
        row()
            .relative()
            .track_focus(&self.focus)
            .on_action(cx.listener(|desktop, _: &ReloadExtension, _, cx| {
                if let Some(region) = desktop.focused_region(cx) {
                    desktop
                        .extensions
                        .update(cx, |ext, cx| ext.reload_region(region, cx));
                }
            }))
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .bg(self.theme.canvas)
            .child(self.drags.tracker())
            .child(self.render_navigation(cx))
            .child(workspace)
            .children(self.palette.map(|palette| {
                palette.render(
                    self.theme,
                    &self.workspaces,
                    self.surface(),
                    cx.listener(|desktop, command, _, cx| desktop.run(*command, cx)),
                )
            }))
    }
}

#[cfg(all(test, debug_assertions))]
#[gpui::test]
async fn drawer_loads_into_focus_and_ctrl_r_replaces_only_that_view(cx: &mut gpui::TestAppContext) {
    use std::fs;

    use gpui::{Modifiers, VisualTestContext};
    use tempfile::tempdir;

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let bounds = cx.debug_bounds(selector).expect("expected visible control");
        cx.simulate_click(bounds.center(), Modifiers::default());
    }

    cx.executor().allow_parking();
    let (desktop, cx) = cx.add_window_view(Desktop::new);
    let root = tempdir().unwrap();
    let window = cx.update(|window, cx| window.to_async(cx));
    let (focused, other) = desktop.update(cx, |desktop, cx| {
        desktop.navigation.sidebar.open();
        desktop.extensions.update(cx, |ext, cx| {
            *ext = Extensions::new(desktop.theme, window, [("Workspace", root.path().into())]);
            cx.notify();
        });
        let focused = desktop.focused_region(cx).unwrap();
        let other = desktop
            .regions
            .iter()
            .find(|(_, region)| region != focused)
            .unwrap();
        (focused.clone(), other.1.clone())
    });
    let path = root.path().join("counter");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("extension.toml"), "[app]\npath = '.'").unwrap();
    fs::write(
        path.join("init.luau"),
        include_str!("../../../.lightforest/extensions/01-counter/app/init.luau"),
    )
    .unwrap();
    click(cx, "scan-extensions");
    click(cx, "load-counter");
    let extensions = cx.read(|cx| desktop.read(cx).extensions.clone());
    cx.condition(&extensions, |state, _| {
        state.entries().any(|(_, id, _)| state.is_loaded(id))
    })
    .await;
    assert!(cx.read(|cx| focused.read(cx).view_id().is_none()));
    click(cx, "open-counter");
    cx.condition(&focused, |region, _| region.view_id().is_some())
        .await;
    let original = cx.read(|cx| focused.read(cx).view_id().unwrap());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes("ctrl-r");
    cx.condition(&focused, |region, _| {
        region.view_id().is_some_and(|id| id != original)
    })
    .await;
    assert!(cx.read(|cx| other.read(cx).view_id().is_none()));
    click(cx, "unload-extension");
    assert!(cx.read(|cx| focused.read(cx).view_id().is_none()));
}
