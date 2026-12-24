//! Where much flows the copper is routed again until it stays cool: what gets hot is computed,
//! others keep away from there, and narrow pieces that only look like a help go.

use super::route::{CONTACT_MM2, Care, Spot, route_with};
use super::side_by_side;
use crate::drc::drc;
use nihilo_ir::{Copper, CopperName, Design, Layout, NetId, NetKind, PartClass, PhysicsReport, PinRef, Severity};

/// Copper may get warmer than the board by so much without anybody trying again. P003 is an
/// error from 30 K on.
const COOL_K: f64 = 25.0;
/// How often the best layout is taken as the beginning of new ones.
const ROUNDS: usize = 5;
/// Layouts side by side in a round, whatever the number of threads.
const TRIES: usize = 4;

/// What gets too warm in a layout.
#[derive(Clone, Debug, Default)]
pub struct Heat {
    /// Kelvin beyond [`COOL_K`], summed over the nets.
    pub kelvin: f64,
    pub spots: Vec<Spot>,
}

/// The hottest places of all nets that carry much. Which pins feed a net is not known here:
/// the current is taken to go between its largest contact and each of the others.
pub fn heat(d: &Design, l: &Layout) -> Heat {
    let mut out = Heat::default();
    for net in (0..d.nets.len()).filter(|n| nihilo_geom::classes::is_solid(&d.board, &d.nets[*n].class)) {
        let Some(amps) = d.nets[net].class.amps else { continue };
        let contacts = contacts(d, l, net);
        let Some((first, others)) = contacts.split_first() else { continue };
        // Currents that somebody states are looked at in supplies only.
        let mut alone = d.clone();
        alone.nets[net].kind = NetKind::Power;
        let mut worst = 0.0f64;
        for other in others {
            let share = |pins: &[PinRef], amps: f64| pins.iter().map(|p| (*p, amps / pins.len() as f64)).collect::<Vec<_>>();
            let flows = [share(first, -amps), share(other, amps)].concat();
            let rails = nihilo_physics::rail_drop(&alone, l, &flows).into_iter().filter(|r| r.net == net).collect::<Vec<_>>();
            for r in rails {
                let (dense, via) = (r.dense_at, r.via);
                let report = PhysicsReport { rails: vec![r], ..PhysicsReport::default() };
                for f in nihilo_physics::findings(&alone, &report).0.iter().filter(|f| f.code == "P003") {
                    let Some(kelvin) = f.data["rise_kelvin"].as_f64().filter(|k| *k > COOL_K) else { continue };
                    worst = worst.max(kelvin - COOL_K);
                    // Only a via has a hole.
                    let spot = match (f.data.get("drill_mm"), via, dense) {
                        (Some(_), Some(v), _) => Spot { net, layer: None, at: v.at },
                        (None, _, Some((name, x, y))) => Spot { net, layer: Some(layer(d, name)), at: (x, y) },
                        _ => continue,
                    };
                    out.spots.push(spot);
                }
            }
        }
        out.kelvin += worst;
    }
    out
}

fn layer(d: &Design, name: CopperName) -> Copper {
    match name {
        CopperName::Top => Copper::TOP,
        CopperName::Inner(n) => Copper(n),
        CopperName::Bottom => Copper(d.board.layers - 1),
    }
}

/// Pins through which much current can get into a net, part by part: a plug first, then
/// those with the most copper.
fn contacts(d: &Design, l: &Layout, net: NetId) -> Vec<Vec<PinRef>> {
    let mut found: Vec<(bool, f64, Vec<PinRef>)> = Vec::new();
    for p in &l.placements {
        let own = |pad: &&nihilo_ir::Pad| pad.kind.is_land() && d.pad_net(p.part, pad) == Some(net);
        let pads: Vec<_> = d.footprint(p.part).pads.iter().filter(own).collect();
        let copper = pads.iter().map(|p| p.w * p.h).sum::<f64>();
        let mut pins: Vec<PinRef> = pads.iter().filter_map(|pad| d.pad_pin(p.part, pad)).collect();
        pins.sort_unstable_by_key(|p| (p.part, p.pin));
        pins.dedup();
        if copper >= CONTACT_MM2 && !pins.is_empty() {
            found.push((d.def(p.part).class != PartClass::Connector, copper, pins));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2[0].part.cmp(&b.2[0].part)));
    found.into_iter().map(|(.., pins)| pins).collect()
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
    heat: Heat,
    score: Score,
}

impl Try {
    fn new(d: &Design, layout: Layout, care: Care) -> Try {
        let heat = heat(d, &layout);
        let faults = drc(d, &layout).0.iter().filter(|f| f.severity == Severity::Error && f.code != "F002").count();
        let score = Score { unrouted: layout.unrouted.len(), faults, kelvin: heat.kelvin };
        Try { layout, care, heat, score }
    }
}

/// The layout itself, or a cooler one of the same places, without letters.
pub fn cooled(d: &Design, layout: Layout, seed: u64, threads: usize) -> Layout {
    let mut best = Try::new(d, layout, Care { seed, ..Care::default() });
    for round in 0..ROUNDS as u64 {
        if best.heat.spots.is_empty() {
            break;
        }
        let known = |more: &[Spot]| [&best.care.spots, more].concat();
        let cares = |k: usize| match k {
            0 => Care { spots: known(&best.heat.spots), ..best.care.clone() },
            1 => Care { cuts: [&best.care.cuts[..], &best.heat.spots].concat(), ..best.care.clone() },
            2 => Care { spots: known(&best.heat.spots), cuts: [&best.care.cuts[..], &best.heat.spots].concat(), ..best.care.clone() },
            _ => Care { spots: known(&best.heat.spots), seed: seed ^ (round + 1) << 32, ..best.care.clone() },
        };
        let tries = side_by_side(threads, TRIES, |k| {
            let care = cares(k);
            Try::new(d, route_with(d, best.layout.placements.clone(), &care), care)
        });
        let next = tries.into_iter().reduce(|a, b| if b.score < a.score { b } else { a }).expect("there are some");
        if next.score >= best.score {
            break;
        }
        best = next;
    }
    best.layout
}
