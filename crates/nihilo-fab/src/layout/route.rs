//! Connects the pads of placed parts.

mod draw;
mod ground;
mod missing;
mod negotiate;
mod net;
mod raster;
pub(crate) mod scene;
mod search;
mod zone;

use super::pour::fill;
use missing::missing;
use negotiate::Router;
use nihilo_ir::{Design, Layout, Placement, Pour};
use scene::Scene;
use search::Prices;

/// A layout without letters: tracks, vias, areas, and the connections that
/// could not be made. `placements` ascend by part and do not clash.
pub fn route(d: &Design, placements: Vec<Placement>, _seed: u64) -> Layout {
    let mut l = Layout { placements, ..Layout::default() };
    let scene = Scene::new(d, &l.placements);
    let prices = Prices { step: [[10, 14], [15, 21]], via: 250, bend: [8, 40], thin: 3 };
    let mut router = Router::new(&scene, prices);
    let order: Vec<usize> = (0..router.nets.len()).collect();
    router.run(&order);
    draw::draw(&router, &mut l);
    let fills = fill(d, &scene, &l);
    l.unrouted = missing(&scene, &l, &fills);
    let pours = fills.into_iter().filter(|f| !f.polygons.is_empty());
    l.pours = pours.filter_map(|f| f.net.map(|net| Pour { net, layer: f.layer, polygons: f.polygons })).collect();
    l
}
