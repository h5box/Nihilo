//! Whether the copper that came out carries what the source says of a net.

use super::place::contact_mm2;
use nihilo_ir::*;
use nihilo_physics::{findings, rail_drop};

/// Of more contacts not every two are looked at, but the largest with every other.
const FEW: usize = 6;

/// How many ways from one contact of a net to another get too warm by the rule of the product
/// (P003) if all of the current goes there. Nobody says between which it flows, so all count but
/// capacitors, through which none flows for good.
pub fn too_warm(d: &Design, l: &Layout) -> usize {
    let heavy = d.nets.iter().enumerate().filter(|(n, _)| *n != d.ground);
    let mut count = 0;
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
                let mut rails = rail_drop(&alone, l, &[(a.1, -amps), (b.1, amps)]);
                rails.retain(|r| r.net == net);
                let report = PhysicsReport { rails, ..PhysicsReport::default() };
                count += findings(&alone, &report).0.iter().filter(|f| f.code == "P003" && f.severity == Severity::Error).count();
            }
        }
    }
    count
}
