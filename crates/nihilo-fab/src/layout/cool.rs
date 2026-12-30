//! Where much flows the copper is routed again until it stays cool: what gets hot is computed,
//! others keep away from there, and narrow pieces that only look like a help go.

use super::back::Flows;
use super::crew::Crew;
use super::route::{Care, Spot, route_quick};
use super::warm::{Warm, kelvin, warm_ways};
use crate::drc::drc;
use nihilo_ir::{Design, Layout, NetId, Severity};

/// Copper may get warmer than the board by so much without anybody trying again. P003 is an
/// error from 30 K on.
const COOL_K: f64 = 25.0;
/// How often the best layout is taken as the beginning of new ones.
const ROUNDS: usize = 5;
/// Layouts side by side in a round, whatever the number of threads.
const TRIES: usize = 4;

/// What gets too warm in a layout.
#[derive(Clone, Debug, Default)]
struct Heat {
    /// Kelvin beyond [`COOL_K`], summed over the ways that a current may go.
    kelvin: f64,
    spots: Vec<Spot>,
}

/// The hottest places of all ways that a stated current may go.
fn heat(ways: &[Warm]) -> Heat {
    let mut out = Heat::default();
    for way in ways {
        let beyond = kelvin(&way.finding) - COOL_K;
        if beyond > 0.0 {
            out.kelvin += beyond;
            let spot = way.place.map(|(layer, at)| Spot { net: way.net, layer, at });
            out.spots.extend(spot.filter(|s| !out.spots.contains(s)));
        }
    }
    out
}

/// How layouts of the same places are compared, the first field first. Less is better.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
struct Score {
    unrouted: usize,
    faults: usize,
    kelvin: f64,
}

struct Try {
    layout: Layout,
    care: Care,
    ways: Vec<Warm>,
    heat: Heat,
    score: Score,
}

impl Try {
    fn new(d: &Design, layout: Layout, care: Care, ways: Vec<Warm>) -> Try {
        let heat = heat(&ways);
        let faults = drc(d, &layout).0.iter().filter(|f| f.severity == Severity::Error && f.code != "F002").count();
        let score = Score { unrouted: layout.unrouted.len(), faults, kelvin: heat.kelvin };
        Try { layout, care, ways, heat, score }
    }
}

/// A cooler layout of the same places, without letters, if there is one and it is needed, with what [`warm_ways`] finds in it. `ways` is what
/// it finds in this one: to solve large areas of copper takes as long as to route many boards, so nobody does it twice.
pub fn cooled(d: &Design, flows: &Flows, (layout, ways): (&Layout, &[Warm]), seed: u64, crew: &mut Crew) -> Option<(Layout, Vec<Warm>)> {
    let care = Care { seed, flows: flows.clone(), ..Care::default() };
    let mut best = Try::new(d, layout.clone(), care, ways.to_vec());
    let mut found = false;
    for round in 0..ROUNDS as u64 {
        if best.heat.spots.is_empty() {
            break;
        }
        let hot = &best.heat.spots;
        let spots = || [&best.care.spots[..], hot].concat();
        let cuts = || [&best.care.cuts[..], hot].concat();
        let first = || {
            let mut nets: Vec<NetId> = best.care.first.iter().copied().chain(hot.iter().map(|s| s.net)).collect();
            nets.sort_unstable();
            nets.dedup();
            nets
        };
        let cares = |k: usize| match k {
            0 => Care { spots: spots(), ..best.care.clone() },
            1 => Care { cuts: cuts(), ..best.care.clone() },
            2 => Care { first: first(), spots: spots(), ..best.care.clone() },
            // The others have set their room aside before ground was poured into what was left.
            _ if hot.iter().any(|s| s.net == d.ground) => Care { first: vec![d.ground], spots: spots(), ..best.care.clone() },
            _ => Care { spots: spots(), cuts: cuts(), seed: seed ^ (round + 1) << 32, ..best.care.clone() },
        };
        let tries = crew.all("laying the tracks so that they stay cool", TRIES, |k| {
            let care = cares(k);
            let l = route_quick(d, best.layout.placements.clone(), &care);
            let ways = warm_ways(d, flows, &l);
            Try::new(d, l, care, ways)
        });
        let next = tries.into_iter().reduce(|a, b| if b.score < a.score { b } else { a }).expect("there are some");
        if next.score >= best.score {
            break;
        }
        (best, found) = (next, true);
    }
    found.then_some((best.layout, best.ways))
}
