//! Connects the pads of placed parts.

pub(crate) mod apart;
mod blame;
mod double;
mod draw;
mod ground;
mod lines;
mod mend;
mod missing;
mod necks;
mod negotiate;
mod net;
mod raster;
mod rooms;
pub(crate) mod scene;
mod search;
mod sparks;
mod taps;
#[cfg(test)]
pub(crate) mod trial;
mod zone;

use super::back::Flows;
use super::crew::{heard_by, news};
use super::pairs;
use super::pour::fill;
pub(super) use double::drawn_once;
use missing::{missing, short_cuts};
use negotiate::Router;
use nihilo_geom::{Point, share};
use nihilo_ir::{Copper, Design, Layout, NetId, Placement, Pour};
use scene::{Role, Scene};
use search::{MOST_LAYERS, Prices};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use taps::Split;

/// A place on the board where the copper of a net gets hot, or a via, where no layer is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub net: NetId,
    pub layer: Option<Copper>,
    pub at: Point,
}

/// What to heed because of what came out before.
#[derive(Clone, Debug, Default)]
pub struct Care {
    pub seed: u64,
    /// The rooms of these nets are planned before those of others.
    pub first: Vec<NetId>,
    /// Others keep away from here if they can.
    pub spots: Vec<Spot>,
    /// A narrow piece of an area here is taken out.
    pub cuts: Vec<Spot>,
    /// What goes through parts, and through ground.
    pub flows: Flows,
}

/// A layout without letters: tracks, vias, areas, and the connections that
/// could not be made. `placements` ascend by part and do not clash. Another seed
/// gives another attempt of the same quality.
pub fn route(d: &Design, placements: Vec<Placement>, seed: u64) -> Layout {
    let care = Care { seed, ..Care::default() };
    let mut best = route_quick(d, placements, &care);
    let quick = best.clone();
    for k in 0..FURTHER {
        if best.unrouted.is_empty() {
            break;
        }
        let Some(next) = insist(d, &quick, &care, k) else { break };
        if next.unrouted.len() < best.unrouted.len() {
            best = next;
        }
    }
    best
}

/// Only the ways that usually do: enough to tell which of several arrangements is the better one.
pub fn route_quick(d: &Design, placements: Vec<Placement>, care: &Care) -> Layout {
    let quick = || once(d, placements.clone(), care, QUICK_TO_LEARN, false, &Arc::default());
    // No way is the best on every board. The other one takes as long again, so it begins as soon as a processor has nothing to do.
    let (best, other) = heard_by(|hear| {
        let slow = |given_up: &Arc<AtomicBool>| {
            hear();
            once(d, placements.clone(), care, SLOW_TO_LEARN, false, given_up)
        };
        share::ahead(quick, |l| is_worth_it(d, l), slow)
    });
    match other {
        Some(other) if other.unrouted.len() < best.unrouted.len() => other,
        _ => best,
    }
}

/// So many times it is worth to begin anew where few connections are missing after the quick ways. A board that
/// one of them does not finish another often does, and in less time than the first would need to go on.
pub const FURTHER: usize = 8;

/// One of them, which takes minutes. None where so many are missing that there is no room.
pub fn insist(d: &Design, quick: &Layout, care: &Care, k: usize) -> Option<Layout> {
    let care = Care { seed: lot(care.seed, FIRST_FURTHER + k as u64), ..care.clone() };
    let slowness = if k.is_multiple_of(2) { QUICK_TO_LEARN } else { SLOW_TO_LEARN };
    is_worth_it(d, quick).then(|| once(d, quick.placements.clone(), &care, slowness, true, &Arc::default()))
}

/// Whether something is missing, but only little: where there is no room every other time takes as long.
fn is_worth_it(d: &Design, l: &Layout) -> bool {
    let pads: usize = l.placements.iter().map(|p| d.footprint(p.part).pads.len()).sum();
    !l.unrouted.is_empty() && l.unrouted.len() * FEW <= pads
}

/// The higher, the less a place gets dearer each time that two nets fight over it. Who learns
/// quickly gets by where many want to pass, and runs into dead ends where little is left.
const QUICK_TO_LEARN: u32 = 2;
const SLOW_TO_LEARN: u32 = 8;
/// Above the numbers of all nets, so that a new beginning draws other lots than the order of the nets did.
const FIRST_FURTHER: u64 = 1 << 32;
/// One of so many pads without its connection is few enough to try again.
const FEW: usize = 25;

fn once(d: &Design, placements: Vec<Placement>, care: &Care, slowness: u32, thorough: bool, given_up: &Arc<AtomicBool>) -> Layout {
    let seed = care.seed;
    let mut l = Layout { placements, ..Layout::default() };
    let split = Split::new(d);
    let d = &split.design;
    let mut scene = Scene::new(d, &l.placements, care);
    let laid = pairs::lay(d, &scene, &l.placements);
    scene.take(&laid);
    let stubs = split.open(&mut scene, &l.placements);
    let mut router = Router::new(&scene, prices(seed, &scene.roles), &care.spots);
    let mut order: Vec<usize> = (0..router.nets.len()).collect();
    order.sort_by_key(|n| lot(seed, *n as u64));
    (router.slowness, router.thorough) = (slowness, thorough);
    router.search.given_up = given_up.clone();
    router.run(&order);
    if given_up.load(Ordering::Relaxed) {
        return l;
    }
    draw::draw(&router, &mut l);
    l.tracks.extend(laid.tracks);
    // One that nothing leads to would hang loose.
    let used: Vec<_> =
        stubs.into_iter().filter(|s| l.tracks.iter().any(|t| t.net == s.net) || l.vias.iter().any(|v| v.net == s.net)).collect();
    l.tracks.extend(used);
    news(|| "filling the areas".into());
    let mut fills = fill(d, &scene, &l);
    necks::take_out(d, &scene, &l, &mut fills, &care.cuts);
    l.unrouted = missing(&scene, &l, &fills);
    router.explain(&mut l.unrouted);
    let gone = short_cuts(&scene, &l, &fills);
    let mut i = 0..;
    l.tracks.retain(|_| !gone.tracks.contains(&i.next().expect("there is always another")));
    let mut i = 0..;
    l.vias.retain(|_| !gone.vias.contains(&i.next().expect("there is always another")));
    let pours = fills.into_iter().filter(|f| !f.polygons.is_empty());
    l.pours = pours.map(|f| Pour { net: f.net, layer: f.layer, polygons: f.polygons }).collect();
    split.close(&scene, &mut l);
    drawn_once(&mut l.tracks);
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

#[cfg(test)]
mod tests {
    use super::trial::{Random, device, scattered};
    use super::*;

    /// Whether a second way was begun beforehand, or none had a processor for that, is not to be seen on the board.
    #[test]
    fn idle_processors_change_nothing() {
        let d = device();
        let care = Care::default();
        // The first needs no second way, and what was begun for it is thrown away. The others get one.
        for (seed, again) in [(0, false), (19, true), (54, true)] {
            let placements = scattered(&d, &mut Random(seed));
            let first = once(&d, placements.clone(), &care, QUICK_TO_LEARN, false, &Arc::default());
            assert_eq!(is_worth_it(&d, &first), again, "{seed}");
            let all: Vec<_> = (0..64).map(|_| share::busy()).collect();
            let alone = route_quick(&d, placements.clone(), &care);
            drop(all);
            assert_eq!(route_quick(&d, placements, &care), alone, "{seed}");
        }
    }
}
