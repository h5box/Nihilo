//! Whether the copper that came out carries what the source says of a net.

use super::demands::{Most, contact_mm2, takes};
use nihilo_ir::*;
use nihilo_physics::{CopperHeat, RAIL_CELL_MM, Warmer, copper_heat_at, findings, rail_drop_at, warmest_everywhere};

/// Of more contacts not every two are looked at, but the largest with every other.
const FEW: usize = 6;

/// What the rule of the product (P003) refuses, the warmest place first.
pub fn too_warm(d: &Design, most: &[Most], l: &Layout) -> Vec<Diag> {
    warm_ways(d, most, l).into_iter().map(|way| way.finding).filter(|f| f.severity == Severity::Error).collect()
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
/// contact than [`takes`] says. For ground the runs tell between which it flows, and then that is the only way.
pub fn warm_ways(d: &Design, most: &[Most], l: &Layout) -> Vec<Warm> {
    let heavy = d.nets.iter().enumerate();
    // Of ground the runs say how much goes where.
    let measured: Vec<&Most> = most.iter().filter(|m| m.net == d.ground).collect();
    let mut out: Vec<Warm> = Vec::new();
    let mut warmer: Option<Warmer> = None;
    let through = measured.iter().map(|m| m.amps.max(0.0)).sum::<f64>();
    let amps_of = |n: NetId, net: &Net| if n == d.ground && through > 0.0 { Some(through) } else { net.class.amps };
    for (net, amps) in heavy.filter_map(|(n, net)| Some((n, amps_of(n, net)?))) {
        let mut stops: Vec<Stop> = Vec::new();
        for r in &d.nets[net].pins {
            let part = &d.parts[r.part];
            // A regulator has capacitors in its model as well, but its first element tells what it is for.
            let is_capacitor =
                d.def(r.part).class == PartClass::Capacitor || part.elements.first().is_some_and(|e| e.kind == ElementKind::Capacitor);
            match stops.iter_mut().find(|s| s.pins[0].part == r.part) {
                Some(stop) => stop.pins.push(*r),
                None => stops.extend(contact_mm2(d, r.part, net).filter(|_| !is_capacitor).map(|copper| Stop {
                    copper,
                    pins: vec![*r],
                    amps: takes(d, most, net, r.part),
                })),
            }
        }
        stops.sort_by(|a, b| b.copper.total_cmp(&a.copper).then(a.pins[0].part.cmp(&b.pins[0].part)));
        // Stated currents are only looked at on supplies.
        let mut alone = d.clone();
        alone.nets[net].kind = NetKind::Power;
        // Each way with its heat, where the formula for a track by itself is alarmed.
        let mut ways: Vec<(RailDrop, Option<Vec<CopperHeat>>)> = Vec::new();
        let from = if stops.len() > FEW { 1 } else { stops.len() };
        let mut flows: Vec<Vec<(PinRef, f64)>> = Vec::new();
        if net == d.ground && through > 0.0 {
            let pins = |part: PartId| d.nets[net].pins.iter().filter(|p| p.part == part).copied().collect::<Vec<_>>();
            let each = measured.iter().map(|m| Stop { copper: 0.0, pins: pins(m.part), amps: 0.0 }.share(m.amps));
            flows.push(each.flatten().collect());
        } else {
            for (i, a) in stops.iter().enumerate().take(from) {
                let amps = |b: &Stop| amps.min(a.amps).min(b.amps);
                flows.extend(stops[i + 1..].iter().filter(|b| amps(b) != 0.0).map(|b| [a.share(-amps(b)), b.share(amps(b))].concat()));
            }
        }
        for loads in flows {
            for r in rail_drop_at(&alone, l, &loads, RAIL_CELL_MM).into_iter().filter(|r| r.net == net) {
                let alarmed = warmest(&alone, &r) > ALARMING_K;
                ways.push((r, alarmed.then(|| copper_heat_at(&alone, l, net, &loads))));
            }
        }
        // All ways at once are at least as warm as each of them: mostly that is not much, and
        // nothing more has to be solved.
        let alarmed = ways.iter().filter_map(|(_, heat)| heat.clone());
        let bound = warmest_everywhere(alarmed);
        let mut solve = |heat: &[CopperHeat]| warmer.get_or_insert_with(|| Warmer::new(d, l)).by(heat);
        let bound = if bound.is_empty() { 0.0 } else { solve(&bound) };
        for (mut r, heat) in ways {
            if let Some(heat) = heat {
                r.solved_kelvin = Some(if bound <= ALARMING_K { bound } else { solve(&heat) });
            }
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
    }
    out.sort_by(|a, b| kelvin(&b.finding).total_cmp(&kelvin(&a.finding)));
    out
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
