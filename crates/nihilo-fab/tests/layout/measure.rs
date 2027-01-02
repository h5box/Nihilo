//! What a placement is worth, calculated a second time and without the placer.
#![allow(clippy::disallowed_methods)] // it calculates in another way than what it tests

use nihilo_geom::{Point, Shape, place};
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

/// The corners of the board where the test jig can hold it: at a screw hole, or on
/// a pillar 3 mm thick with half a millimetre of air around it on both sides.
pub fn held_corners(d: &Design, placements: &[Placement]) -> usize {
    const PILLAR_MM: f64 = 1.5 + 0.5;
    // The jig refuses what rounding makes too close.
    const APART_MM: f64 = PILLAR_MM + 1e-6;
    let (w, h) = (d.board.width_mm, d.board.height_mm);
    let near = |corner: Point, p: Point| distance(corner, p) <= 0.2 * distance((0.0, 0.0), (w, h));
    let stands = |p: &Placement, at: Point| {
        let (x, y, low) = d.body(p.part).offset_mm;
        let (bw, bh, height) = d.body(p.part).size_mm;
        let body = Shape::rect(p.apply((x, y)), (bw, bh), p.rot_deg, 0.0);
        let leads = d.footprint(p.part).pads.iter().filter(|x| x.kind == PadKind::Tht).map(|x| place::pad(p, x));
        // A contact 1.52 mm thick touches a test point.
        let tip = (d.def(p.part).class == PartClass::TestPoint).then(|| Shape::disc((p.x_mm, p.y_mm), 1.52));
        // The jig has an opening 0.8 mm larger all round over what is reached from above.
        let reached = d.body(p.part).openings.iter().filter(|_| p.face == Face::Top).filter_map(|o| {
            let (at, (w, h)) = (p.apply((o.at_mm.0, o.at_mm.1)), o.size_mm);
            match o.kind {
                OpeningKind::Window => Some(Shape::rect(at, (w + 1.6, h + 1.6), p.rot_deg, 0.0)),
                OpeningKind::Light | OpeningKind::Button | OpeningKind::Shaft => Some(Shape::disc(at, w + 1.6)),
                OpeningKind::Plug => {
                    assert!(d.footprint(p.part).edge.is_some(), "no part of the registry is plugged in from above");
                    None
                }
                OpeningKind::Vent | OpeningKind::Sound => None,
            }
        });
        (low + height > 0.0 && body.distance_to(at) < APART_MM) || leads.chain(tip).chain(reached).any(|s| s.distance_to(at) < APART_MM)
    };
    let board = Shape::rect((w / 2.0, h / 2.0), (w - 2.0 * PILLAR_MM, h - 2.0 * PILLAR_MM), 0.0, d.board.corner_mm - PILLAR_MM);
    let is_free = |at: Point| board.distance_to(at) < 1e-9 && !placements.iter().any(|p| stands(p, at));
    let raster = || (0..=(2.0 * h) as i32).flat_map(|j| (0..=(2.0 * w) as i32).map(move |i| (0.5 * f64::from(i), 0.5 * f64::from(j))));
    let is_held = |c: &&Point| {
        let screw = d.board.holes.iter().any(|x| near(**c, (x.x_mm, x.y_mm)));
        screw || raster().any(|p| near(**c, p) && is_free(p))
    };
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].iter().filter(is_held).count()
}

/// A decoupling capacitor and the pin that it is for.
#[derive(Clone, Copy, Debug)]
pub struct Decoupling {
    pub cap: PartId,
    pub chip: PartId,
    pub pin: usize,
}

pub fn decoupling(d: &Design) -> Vec<Decoupling> {
    let mut out = Vec::new();
    for (chip, _) in d.real_parts() {
        for need in &d.def(chip).needs {
            let Need::Decoupling { pin, .. } = *need else { continue };
            let serves = |h: &PlacementHint| matches!(h, PlacementHint::Near { part, pin: Some(q), .. } if *part == chip && *q == pin);
            let caps = d.real_parts().filter(|(cap, p)| d.def(*cap).class == PartClass::Capacitor && p.hints.iter().any(serves));
            out.extend(caps.map(|(cap, _)| Decoupling { cap, chip, pin }));
        }
    }
    out
}

/// The way of its current: from the pin to the capacitor, and from there back to
/// the closest ground pin of the chip.
fn way(d: &Design, x: &Decoupling, cap: &Placement, chip: &Placement) -> f64 {
    let net = d.parts[x.chip].pins[x.pin];
    let on = |p: &Placement, net: Option<NetId>| -> Vec<Point> {
        let pads = d.footprint(p.part).pads.iter().filter(|pad| net.is_some() && d.pad_net(p.part, pad) == net);
        pads.map(|pad| p.apply((pad.x, pad.y))).collect()
    };
    let shortest = |net: Option<NetId>| {
        let (a, b) = (on(cap, net), on(chip, net));
        a.iter().flat_map(|a| b.iter().map(|b| distance(*a, *b))).fold(f64::INFINITY, f64::min)
    };
    shortest(net) + shortest(Some(d.ground))
}

pub fn loops(d: &Design, placements: &[Placement]) -> Vec<(Decoupling, f64)> {
    let at = |part: PartId| placements.iter().find(|p| p.part == part).unwrap();
    decoupling(d).iter().map(|x| (*x, way(d, x, at(x.cap), at(x.chip)))).collect()
}

/// The shortest way there is if nothing else is on the board: tried out at all
/// places around the chip.
pub fn least_loop(d: &Design, x: &Decoupling) -> f64 {
    const STEP: f64 = 0.1;
    let layer = place::face(d, x.chip);
    let chip = Placement { part: x.chip, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: layer };
    let (c, r) = (d.footprint(x.chip).courtyard, d.footprint(x.cap).courtyard);
    let far = r.width().max(r.height()) + 0.5;
    let steps = |from: f64, to: f64| (0..=((to - from) / STEP) as i32).map(move |k| from + f64::from(k) * STEP);
    // Parts below are mirrored, their courtyards with them.
    let (low, high) = if layer == Face::Top { (c.x0, c.x1) } else { (-c.x1, -c.x0) };
    let mut least = f64::INFINITY;
    for rot_deg in [0.0, 90.0, 180.0, 270.0] {
        for x_mm in steps(low - far, high + far) {
            for y_mm in steps(c.y0 - far, c.y1 + far) {
                let cap = Placement { part: x.cap, x_mm, y_mm, rot_deg, face: place::face(d, x.cap) };
                let l = way(d, x, &cap, &chip);
                if l < least && !place::clashes(d, &[chip, cap]).iter().any(|c| c.1.is_some()) {
                    least = l;
                }
            }
        }
    }
    least
}
