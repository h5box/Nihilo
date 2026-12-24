//! Whether the copper that came out carries what the source says of a net.

use super::place::contact_mm2;
use nihilo_ir::*;
use nihilo_physics::{findings, rail_drop};

/// Of more contacts not every two are looked at, but the largest with every other.
const FEW: usize = 6;

/// What the rule of the product (P003) refuses, the warmest place first.
pub fn too_warm(d: &Design, l: &Layout) -> Vec<Diag> {
    warm_ways(d, l).into_iter().map(|way| way.finding).filter(|f| f.severity == Severity::Error).collect()
}

/// A part that much current can get into a net through.
struct Stop {
    copper: f64,
    pins: Vec<PinRef>,
    /// What its pins are made for together, where their part says so.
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
/// contact than its part is made for (`max`).
pub fn warm_ways(d: &Design, l: &Layout) -> Vec<Warm> {
    let heavy = d.nets.iter().enumerate().filter(|(n, _)| *n != d.ground);
    let mut out: Vec<Warm> = Vec::new();
    for (net, amps) in heavy.filter_map(|(n, net)| Some((n, net.class.amps?))) {
        let mut stops: Vec<Stop> = Vec::new();
        for r in &d.nets[net].pins {
            let part = &d.parts[r.part];
            let is_capacitor =
                d.def(r.part).class == PartClass::Capacitor || part.elements.iter().any(|e| e.kind == ElementKind::Capacitor);
            let most = d.def(r.part).pins[r.pin].max_amps.unwrap_or(f64::INFINITY);
            match stops.iter_mut().find(|s| s.pins[0].part == r.part) {
                Some(stop) => {
                    stop.pins.push(*r);
                    stop.amps += most;
                }
                None => stops.extend(contact_mm2(d, r.part, net).filter(|_| !is_capacitor).map(|copper| Stop {
                    copper,
                    pins: vec![*r],
                    amps: most,
                })),
            }
        }
        stops.sort_by(|a, b| b.copper.total_cmp(&a.copper).then(a.pins[0].part.cmp(&b.pins[0].part)));
        // Stated currents are only looked at on supplies.
        let mut alone = d.clone();
        alone.nets[net].kind = NetKind::Power;
        let from = if stops.len() > FEW { 1 } else { stops.len() };
        for (i, a) in stops.iter().enumerate().take(from) {
            for b in &stops[i + 1..] {
                let amps = amps.min(a.amps).min(b.amps);
                let mut rails = rail_drop(&alone, l, &[a.share(-amps), b.share(amps)].concat());
                rails.retain(|r| r.net == net);
                for r in rails {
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
        }
    }
    out.sort_by(|a, b| kelvin(&b.finding).total_cmp(&kelvin(&a.finding)));
    out
}

/// By which the place that a finding names gets warmer than the board.
pub fn kelvin(f: &Diag) -> f64 {
    f.data["rise_kelvin"].as_f64().unwrap_or(0.0)
}

fn layer(d: &Design, name: CopperName) -> Copper {
    match name {
        CopperName::Top => Copper::TOP,
        CopperName::Inner(n) => Copper(n),
        CopperName::Bottom => Copper(d.board.layers - 1),
    }
}
