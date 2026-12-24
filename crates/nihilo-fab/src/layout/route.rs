//! Connects the pads of placed parts.

mod blame;
mod draw;
mod ground;
mod lines;
mod missing;
mod negotiate;
mod net;
mod raster;
mod rooms;
pub(crate) mod scene;
mod search;
mod taps;
#[cfg(test)]
pub(crate) mod trial;
mod zone;

use super::pour::fill;
use missing::missing;
use negotiate::Router;
use nihilo_ir::{Design, Layout, Placement, Pour};
use scene::{Role, Scene};
use search::{MOST_LAYERS, Prices};
use taps::Split;

/// A layout without letters: tracks, vias, areas, and the connections that
/// could not be made. `placements` ascend by part and do not clash. Another seed
/// gives another attempt of the same quality.
pub fn route(d: &Design, placements: Vec<Placement>, seed: u64) -> Layout {
    let mut l = Layout { placements, ..Layout::default() };
    let split = Split::new(d);
    let d = &split.design;
    let mut scene = Scene::new(d, &l.placements);
    let stubs = split.open(&mut scene, &l.placements);
    let mut router = Router::new(&scene, prices(seed, &scene.roles));
    let mut order: Vec<usize> = (0..router.nets.len()).collect();
    order.sort_by_key(|n| lot(seed, *n as u64));
    router.run(&order);
    draw::draw(&router, &mut l);
    // One that nothing leads to would hang loose.
    let used: Vec<_> =
        stubs.into_iter().filter(|s| l.tracks.iter().any(|t| t.net == s.net) || l.vias.iter().any(|v| v.net == s.net)).collect();
    l.tracks.extend(used);
    let fills = fill(d, &scene, &l);
    l.unrouted = missing(&scene, &l, &fills);
    router.explain(&mut l.unrouted);
    let pours = fills.into_iter().filter(|f| !f.polygons.is_empty());
    l.pours = pours.map(|f| Pour { net: f.net, layer: f.layer, polygons: f.polygons }).collect();
    split.close(&scene, &mut l);
    l
}

/// What the lower side and vias cost differs a little from attempt to attempt.
fn prices(seed: u64, roles: &[Role]) -> Prices {
    let mut below = 13 + (lot(seed, u64::MAX) % 5) as u32;
    let mut via = 200 + 25 * (lot(seed, u64::MAX - 1) % 5) as u32;
    let inside = roles.len() > 2;
    if inside {
        // With ground of its own inside, tracks on the solder side part no way back, and a
        // hole little of it.
        (below, via) = (below - 3, via / 2);
    }
    let mut step = [[[10, 14]; MOST_LAYERS]; 2];
    for (layer, role) in roles.iter().enumerate().skip(1) {
        let of = |straight: u32| [straight, straight * 7 / 5];
        step[0][layer] = of(if *role == Role::Supplies { 3 * below } else { below });
        step[1][layer] = of(if *role == Role::Supplies { 5 } else { below });
    }
    Prices { step, via: [via, via * 3 / 2], bend: [8, 40], thin: [30, 300], tight: 20 }
}

/// A number drawn by lot, the same one for the same arguments (SplitMix64).
fn lot(seed: u64, i: u64) -> u64 {
    let mut z = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(i).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
