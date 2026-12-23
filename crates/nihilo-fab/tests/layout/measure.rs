//! What a placement is worth, calculated a second time and without the placer.

use nihilo_geom::Point;
use nihilo_ir::*;

/// Centres of the pads of a net.
fn contacts(d: &Design, placements: &[Placement], net: NetId) -> Vec<Point> {
    let mut out = Vec::new();
    for p in placements {
        for pad in &d.footprint(p.part).pads {
            if d.pad_net(p.part, pad) == Some(net) {
                out.push(p.apply((pad.x, pad.y)));
            }
        }
    }
    out
}

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The shortest straight lines that connect every net but ground.
pub fn wires(d: &Design, placements: &[Placement]) -> Vec<(NetId, Point, Point)> {
    let mut out = Vec::new();
    for net in (0..d.nets.len()).filter(|n| *n != d.ground) {
        let mut rest = contacts(d, placements, net);
        let Some(first) = rest.pop() else { continue };
        let mut tree = vec![first];
        while !rest.is_empty() {
            let pairs = rest.iter().enumerate().flat_map(|(i, r)| tree.iter().map(move |t| (distance(*r, *t), i, *t)));
            let (_, i, t) = pairs.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            let next = rest.swap_remove(i);
            out.push((net, t, next));
            tree.push(next);
        }
    }
    out
}

pub fn wire_length(d: &Design, placements: &[Placement]) -> f64 {
    wires(d, placements).iter().map(|(_, a, b)| distance(*a, *b)).sum()
}

/// For every decoupling capacitor: from the pin to the capacitor and from there
/// back to the closest ground pin of the chip.
pub fn loops(d: &Design, placements: &[Placement]) -> Vec<(PartId, f64)> {
    let at = |part: PartId| placements.iter().find(|p| p.part == part).unwrap();
    let pads = |part: PartId, wanted: &dyn Fn(&Pad) -> bool| -> Vec<Point> {
        d.footprint(part).pads.iter().filter(|p| wanted(p)).map(|p| at(part).apply((p.x, p.y))).collect()
    };
    let shortest = |a: &[Point], b: &[Point]| {
        a.iter().flat_map(|a| b.iter().map(|b| distance(*a, *b))).fold(f64::INFINITY, f64::min)
    };
    let mut out = Vec::new();
    for (chip, _) in d.real_parts() {
        for need in &d.def(chip).needs {
            let Need::Decoupling { pin, .. } = *need else { continue };
            let net = d.parts[chip].pins[pin];
            for (cap, p) in d.real_parts() {
                let serves = |h: &PlacementHint| matches!(h, PlacementHint::Near { part, pin: Some(q), .. } if *part == chip && *q == pin);
                if d.def(cap).class != PartClass::Capacitor || !p.hints.iter().any(serves) {
                    continue;
                }
                let on = |part: PartId, net: Option<NetId>| pads(part, &|pad: &Pad| net.is_some() && d.pad_net(part, pad) == net);
                let there = shortest(&on(cap, net), &on(chip, net));
                let back = shortest(&on(cap, Some(d.ground)), &on(chip, Some(d.ground)));
                out.push((cap, there + back));
            }
        }
    }
    out
}
