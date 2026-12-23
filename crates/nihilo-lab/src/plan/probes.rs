//! Where spring contacts can touch the board.

use nihilo_ir::*;

/// Contacts of the usual sort (P75) stand at least this far apart, mm, middle to
/// middle.
const PITCH_MM: f64 = 2.4;

/// A place that takes a contact.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    net: NetId,
    at_mm: (f64, f64),
    below: bool,
    /// Made for it, rather than the end of a lead.
    test_point: bool,
}

/// Test points, and round plated holes from the side the part does not cover.
fn places(d: &Design, l: &Layout) -> Vec<Place> {
    let mut all = Vec::new();
    for p in &l.placements {
        let test_point = d.def(p.part).class == PartClass::TestPoint;
        for pad in &d.footprint(p.part).pads {
            let Some(net) = d.pad_net(p.part, pad) else { continue };
            let round = pad.kind == PadKind::Tht && pad.drill.is_some_and(|(w, h)| w == h);
            let on_top = p.layer == Layer::Top;
            let below = match pad.kind {
                PadKind::Smd if test_point => !on_top,
                PadKind::Tht if round => on_top,
                _ => continue,
            };
            all.push(Place { net, at_mm: p.apply((pad.x, pad.y)), below, test_point });
        }
    }
    all
}

/// One contact for each net that has a place for it, in the order of `nets`. All
/// stand on one side if they can: below, unless only the upper side reaches
/// them all.
pub fn probes(d: &Design, l: &Layout, nets: &[NetId]) -> Vec<Probe> {
    let places = places(d, l);
    let from = |sides: &[bool]| {
        let mut chosen: Vec<Place> = Vec::new();
        let mut order: Vec<NetId> = nets.to_vec();
        // Those with the fewest places choose first.
        order.sort_by_key(|n| places.iter().filter(|p| p.net == *n && sides.contains(&p.below)).count());
        for net in order {
            let free = |p: &&Place| chosen.iter().all(|c| c.below != p.below || distance(c.at_mm, p.at_mm) >= PITCH_MM);
            let open = places.iter().filter(|p| p.net == net && sides.contains(&p.below)).filter(free);
            if let Some(best) = open.max_by_key(|p| (sides[0] == p.below, p.test_point)) {
                chosen.push(best.clone());
            }
        }
        chosen
    };
    let plans = [from(&[true]), from(&[false]), from(&[true, false])];
    let most = plans.iter().map(Vec::len).max().unwrap_or(0);
    let Some(chosen) = plans.into_iter().find(|c| c.len() == most) else { return Vec::new() };
    let of = |net: &NetId| chosen.iter().find(|p| p.net == *net);
    let named = nets.iter().filter_map(of).enumerate();
    named.map(|(i, p)| Probe { name: format!("P{}", i + 1), net: p.net, at_mm: p.at_mm, from_below: p.below }).collect()
}

/// Nets that can be reached at all, ground first, then supplies.
pub fn reachable(d: &Design, l: &Layout) -> Vec<NetId> {
    let places = places(d, l);
    let mut nets: Vec<NetId> = (0..d.nets.len()).filter(|n| places.iter().any(|p| p.net == *n)).collect();
    nets.sort_by_key(|n| (d.nets[*n].kind as usize, *n));
    nets
}

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
