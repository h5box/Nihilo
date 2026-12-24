//! Whether the copper that came out carries what the source says of a net.

use super::demands::Most;
use super::place::contact_mm2;
use nihilo_ir::*;
use nihilo_physics::{findings, rail_drop};

/// Of more contacts not every two are looked at, but the largest with every other.
const FEW: usize = 6;

/// What the rule of the product (P003) refuses if all of the current of a net goes from one of its
/// contacts to another, one finding for each such way, the warmest place first. Nobody says between which it flows, so all count but
/// capacitors, through which none flows for good.
pub fn too_warm(d: &Design, most: &[Most], l: &Layout) -> Vec<Diag> {
    let heavy = d.nets.iter().enumerate().filter(|(n, _)| *n != d.ground);
    let mut out = Vec::new();
    for (net, amps) in heavy.filter_map(|(n, net)| Some((n, net.class.amps?))) {
        let mut stops: Vec<(f64, PinRef)> = Vec::new();
        for r in &d.nets[net].pins {
            let part = &d.parts[r.part];
            let is_capacitor =
                d.def(r.part).class == PartClass::Capacitor || part.elements.iter().any(|e| e.kind == ElementKind::Capacitor);
            let copper = contact_mm2(d, r.part, net);
            if copper.is_some() && !is_capacitor && stops.iter().all(|(_, s)| s.part != r.part) {
                stops.push((copper.unwrap_or(0.0), *r));
            }
        }
        stops.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.part.cmp(&b.1.part)));
        // Stated currents are only looked at on supplies.
        let mut alone = d.clone();
        alone.nets[net].kind = NetKind::Power;
        let from = if stops.len() > FEW { 1 } else { stops.len() };
        for (i, a) in stops.iter().enumerate().take(from) {
            for b in &stops[i + 1..] {
                // A run tells more: no more than one part gives and the other takes.
                let through = |r: PinRef| most.iter().find(|m| (m.net, m.part) == (net, r.part)).map_or(0.0, |m| m.amps);
                let amps = if most.iter().any(|m| m.net == net) { amps.min(through(a.1)).min(through(b.1)) } else { amps };
                if amps == 0.0 {
                    continue;
                }
                let mut rails = rail_drop(&alone, l, &[(a.1, -amps), (b.1, amps)]);
                rails.retain(|r| r.net == net);
                let report = PhysicsReport { rails, ..PhysicsReport::default() };
                out.extend(findings(&alone, &report).0.into_iter().filter(|f| f.code == "P003" && f.severity == Severity::Error));
            }
        }
    }
    out.sort_by(|a, b| kelvin(b).total_cmp(&kelvin(a)));
    out
}

/// By which the place that a finding names gets warmer than the board.
pub fn kelvin(f: &Diag) -> f64 {
    f.data["rise_kelvin"].as_f64().unwrap_or(0.0)
}
