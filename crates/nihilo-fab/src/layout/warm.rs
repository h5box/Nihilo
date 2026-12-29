//! Whether the copper that came out carries what the source says of a net.

use super::back::{Back, Flows, Told, is_capacitor};
use super::demands::{Shown, contact_mm2, places, takes};
use nihilo_geom::share;
use nihilo_ir::*;
use nihilo_physics::{CopperHeat, NetCopper, RAIL_CELL_MM, Warmer, copper_heat_in, drop_in, findings, warmest_everywhere};
use std::sync::OnceLock;

/// Of more contacts not every two are looked at, but the largest with every other.
const FEW: usize = 6;

/// What the rule of the product (P003) refuses, the warmest place first.
pub fn too_warm(d: &Design, flows: &Flows, l: &Layout) -> Vec<Diag> {
    warm_ways(d, flows, l).into_iter().map(|way| way.finding).filter(|f| f.severity == Severity::Error).collect()
}

/// Above this by the formula for a track alone, what the board does about it is solved.
const ALARMING_K: f64 = 25.0;

/// A part that much current can get into a net through.
struct Stop {
    copper: f64,
    pins: Vec<PinRef>,
    /// See [`takes`].
    amps: f64,
}

impl Stop {
    fn share(&self, amps: f64) -> Vec<(PinRef, f64)> {
        self.pins.iter().map(|pin| (*pin, amps / self.pins.len() as f64)).collect()
    }
}

/// Where the current of a net warms its copper, and what the rule says of it.
pub struct Warm {
    pub net: NetId,
    pub finding: Diag,
    /// `None` as its layer is a via.
    pub place: Option<(Option<Copper>, (f64, f64))>,
}

/// What P003 finds, warnings too, if all of the current of a net goes from one of its contacts to
/// another, one finding for each such way, the warmest place first. Nobody says between which it
/// flows, so all count but capacitors, through which none flows for good. No more goes through a
/// contact than [`takes`] says. For ground [`Flows`] tells between which it flows, and then no other ways are looked at.
pub fn warm_ways(d: &Design, flows: &Flows, l: &Layout) -> Vec<Warm> {
    let warmer = OnceLock::new();
    let nets: Vec<NetId> = (0..d.nets.len()).collect();
    let of_net = |net: &NetId| {
        let (net, mut out) = (*net, Vec::new());
        // Stated currents are only looked at on supplies.
        let mut alone = d.clone();
        alone.nets[net].kind = NetKind::Power;
        for r in drops(d, &alone, l, net, flows, &warmer) {
            let (dense, via) = (r.dense_at, r.via);
            let report = PhysicsReport { rails: vec![r], ..PhysicsReport::default() };
            for finding in findings(&alone, &report).0.into_iter().filter(|f| f.code == "P003") {
                // Only a via has a hole.
                let place = match finding.data.get("drill_mm") {
                    Some(_) => via.map(|v| (None, v.at)),
                    None => dense.map(|(name, x, y)| (Some(layer(d, name)), (x, y))),
                };
                out.push(Warm { net, finding, place });
            }
        }
        out
    };
    let mut out: Vec<Warm> = share::each(&nets, of_net).into_iter().flatten().collect();
    out.sort_by(|a, b| kelvin(&b.finding).total_cmp(&kelvin(&a.finding)));
    out
}

/// What ground carries by the source, where that is more than the runs have shown.
pub fn said_of_ground(d: &Design, shown: &Shown, l: &Layout) -> Option<SaidOfGround> {
    let flows = Flows::of(d, shown);
    let says_more = match &flows.ground {
        Some(back) => back.told == Told::Nets,
        None => d.nets[d.ground].class.amps.is_some(),
    };
    if !says_more {
        return None;
    }
    let mut alone = d.clone();
    alone.nets[d.ground].kind = NetKind::Power;
    let all = drops(d, &alone, l, d.ground, &flows, &OnceLock::new());
    let worse = |a: RailDrop, b: RailDrop| if (warmest(&alone, &b), b.amps_per_mm) > (warmest(&alone, &a), a.amps_per_mm) { b } else { a };
    let amps = flows.ground.as_ref().map(Back::amps).or(d.nets[d.ground].class.amps)?;
    all.into_iter().reduce(worse).map(|rail| SaidOfGround { amps, rail, seen_amps: shown.through_ground() })
}

/// What the currents that may flow in a net do in its copper, way by way, with the heat of those that alarm.
fn drops<'a>(d: &'a Design, alone: &Design, l: &'a Layout, net: NetId, flows: &Flows, warmer: &OnceLock<Warmer<'a>>) -> Vec<RailDrop> {
    let back = flows.ground.as_ref().filter(|_| net == d.ground);
    let Some(amps) = back.map(Back::amps).or(d.nets[net].class.amps) else { return Vec::new() };
    let mut stops: Vec<Stop> = Vec::new();
    let mut parts: Vec<PartId> = d.nets[net].pins.iter().map(|r| r.part).collect();
    parts.dedup();
    for part in parts {
        if stops.iter().any(|s| s.pins[0].part == part) {
            continue;
        }
        // A regulator has capacitors in its model as well, but its first element tells what it is for.
        let Some(copper) = contact_mm2(d, part, net).filter(|_| !is_capacitor(d, part)) else { continue };
        let place = |pins: Vec<usize>| Stop {
            copper,
            pins: pins.into_iter().map(|pin| PinRef { part, pin }).collect(),
            amps: takes(d, &flows.most, net, part),
        };
        stops.extend(places(d, net, part).into_iter().map(place));
    }
    stops.sort_by(|a, b| b.copper.total_cmp(&a.copper).then(a.pins[0].part.cmp(&b.pins[0].part)));
    // Each way with its heat, where the formula for a track by itself is alarmed.
    let from = if stops.len() > FEW { 1 } else { stops.len() };
    let mut flows: Vec<Vec<(PinRef, f64)>> = Vec::new();
    if let Some(back) = back {
        let pins = |part: PartId| d.nets[net].pins.iter().filter(|p| p.part == part).copied().collect::<Vec<_>>();
        let share = |x: &(PartId, f64)| Stop { copper: 0.0, pins: pins(x.0), amps: 0.0 }.share(x.1);
        flows.extend(back.ways.iter().map(|way| way.iter().flat_map(share).collect()));
    } else {
        for (i, a) in stops.iter().enumerate().take(from) {
            let amps = |b: &Stop| amps.min(a.amps).min(b.amps);
            flows.extend(stops[i + 1..].iter().filter(|b| amps(b) != 0.0).map(|b| [a.share(-amps(b)), b.share(amps(b))].concat()));
        }
    }
    let copper = NetCopper::new(alone, l, net, RAIL_CELL_MM);
    let way = |loads: &Vec<(PinRef, f64)>| {
        let r = drop_in(&copper, loads)?;
        Some((r, (warmest(alone, &r) > ALARMING_K).then(|| copper_heat_in(&copper, loads))))
    };
    let ways: Vec<(RailDrop, Option<Vec<CopperHeat>>)> = share::each(&flows, way).into_iter().flatten().collect();
    // All ways at once are at least as warm as each of them: mostly that is not much, and
    // nothing more has to be solved.
    let alarmed = ways.iter().filter_map(|(_, heat)| heat.clone());
    let bound = warmest_everywhere(alarmed);
    let solve = |heat: &[CopperHeat]| warmer.get_or_init(|| Warmer::new(d, l)).by(heat);
    let bound = if bound.is_empty() { 0.0 } else { solve(&bound) };
    let solved = |(r, heat): &(RailDrop, Option<Vec<CopperHeat>>)| {
        let mut r = *r;
        if let Some(heat) = heat {
            r.solved_kelvin = Some(if bound <= ALARMING_K { bound } else { solve(heat) });
        }
        r
    };
    share::each(&ways, solved)
}

/// What the rule says of a rail, as kelvin.
fn warmest(d: &Design, r: &RailDrop) -> f64 {
    let report = PhysicsReport { rails: vec![*r], ..PhysicsReport::default() };
    findings(d, &report).0.iter().filter(|f| f.code == "P003" && f.data.get("drill_mm").is_none()).map(kelvin).fold(0.0, f64::max)
}

/// By which the place that a finding names gets warmer than the board. Endless where copper makes
/// more heat with every kelvin than the board takes away: JSON has no word for that.
pub fn kelvin(f: &Diag) -> f64 {
    f.data["rise_kelvin"].as_f64().unwrap_or(f64::INFINITY)
}

fn layer(d: &Design, name: CopperName) -> Copper {
    match name {
        CopperName::Top => Copper::TOP,
        CopperName::Inner(n) => Copper(n),
        CopperName::Bottom => Copper(d.board.layers - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_burns_is_not_cool() {
        let found = |rise: f64| kelvin(&Diag::error("P003", "").data(json!({ "rise_kelvin": rise })));
        assert_eq!([12.5, f64::INFINITY].map(found), [12.5, f64::INFINITY]);
    }
}
