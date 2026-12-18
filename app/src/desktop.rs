use std::env;
use std::path::PathBuf;

use gpui::{AppContext, Context, Entity, IntoElement, Render, Window};
use lightforest_ui::theme::Theme;
use lightforest_workspace::layout::{Direction, Layout, RegionId};
use lightforest_workspace::space::{Space, space};

use crate::extensions::Extensions;
use crate::region::Region;

pub struct Desktop {
    theme: Theme,
    space: Entity<Space>,
    regions: [(RegionId, Entity<Region>); 2],
    _extensions: Option<Entity<Extensions>>,
}

impl Desktop {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let [left, right] = [RegionId(1), RegionId(2)];
        let layout = Layout::split(left, Direction::Right, right);
        let regions = [left, right].map(|id| (id, cx.new(|_| Region::default())));
        let extensions = env::var_os("LIGHTFOREST_EXTENSION").and_then(|path| {
            let targets = regions
                .iter()
                .map(|(_, region)| region.downgrade())
                .collect();
            Extensions::install(PathBuf::from(path), targets, cx)
                .inspect_err(|error| {
                    eprintln!("Could not start extension host. {error:#}");
                })
                .ok()
        });
        Self {
            theme: Theme::default(),
            space: Space::new(layout, window, cx),
            regions,
            _extensions: extensions,
        }
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        space(&self.space, &self.theme).regions(self.regions.clone())
    }
}
