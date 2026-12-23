//! Connects the pads of placed parts.

mod draw;
mod ground;
mod missing;
mod negotiate;
mod net;
mod raster;
pub(crate) mod scene;
mod search;
#[cfg(test)]
pub(crate) mod trial;
mod zone;

use super::pour::fill;
use missing::missing;
use negotiate::Router;
use nihilo_ir::{Design, Layout, Placement, Pour};
use scene::Scene;
use search::Prices;

/// A layout without letters: tracks, vias, areas, and the connections that
/// could not be made. `placements` ascend by part and do not clash. Another seed
/// gives another attempt of the same quality.
pub fn route(d: &Design, placements: Vec<Placement>, seed: u64) -> Layout {
    let mut l = Layout { placements, ..Layout::default() };
    let scene = Scene::new(d, &l.placements);
    let mut router = Router::new(&scene, prices(seed));
    let mut order: Vec<usize> = (0..router.nets.len()).collect();
    order.sort_by_key(|n| lot(seed, *n as u64));
    router.run(&order);
    draw::draw(&router, &mut l);
    let fills = fill(d, &scene, &l);
    l.unrouted = missing(&scene, &l, &fills);
    let pours = fills.into_iter().filter(|f| !f.polygons.is_empty());
    l.pours = pours.filter_map(|f| f.net.map(|net| Pour { net, layer: f.layer, polygons: f.polygons })).collect();
    l
}

/// What the lower side and vias cost differs a little from attempt to attempt.
fn prices(seed: u64) -> Prices {
    let below = 13 + (lot(seed, u64::MAX) % 5) as u32;
    let via = 200 + 25 * (lot(seed, u64::MAX - 1) % 5) as u32;
    Prices { step: [[10, 14], [below, below * 7 / 5]], via: [via, via * 3 / 2], bend: [8, 40], thin: [30, 300], tight: 20 }
}

/// A number drawn by lot, the same one for the same arguments (SplitMix64).
fn lot(seed: u64, i: u64) -> u64 {
    let mut z = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(i).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
