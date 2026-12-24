//! Everything a finished board has to fulfil, tried pair by pair. Slow, simple,
//! and without a line in common with the router.

use nihilo_geom::copper::{Hole, Origin, Piece, holes, pieces};
use nihilo_geom::{Point, Shape, TOLERANCE_MM, area, contains, distance, edges, grow, intersect, place, subtract, union};
use nihilo_ir::*;
use std::collections::BTreeMap;

const FORGIVEN: f64 = 0.0005;

/// What is wrong with a layout, in words.
pub fn audit(d: &Design, l: &Layout) -> Vec<String> {
    let mut out = Vec::new();
    let holes = holes(d, l);
    for layer in d.board.coppers() {
        let pieces = pieces(d, l, layer);
        gaps(d, &pieces, &mut out);
        to_holes(d, &pieces, &holes, &mut out);
        if d.board.face(layer).is_none() {
            to_holes_inside(d, l, layer, &pieces, &holes, &mut out);
        }
        to_board(d, l, layer, &pieces, &mut out);
        keepouts(d, l, layer, &mut out);
        bridges(d, l, layer, &mut out);
        poured(d, l, layer, &pieces, &holes, &mut out);
        threads(d, l, layer, &pieces, &mut out);
    }
    drilled(d, &holes, &mut out);
    vias_in_pads(d, l, &mut out);
    drawing(d, l, &mut out);
    circles(d, l, &mut out);
    connected(d, l, &mut out);
    out
}

fn laid(p: &Piece) -> bool {
    !matches!(p.origin, Origin::Pad(..))
}

/// Tracks and vias against everything of another net.
fn gaps(d: &Design, pieces: &[Piece], out: &mut Vec<String>) {
    for (i, a) in pieces.iter().enumerate() {
        for b in &pieces[i + 1..] {
            if (laid(a) || laid(b)) && (a.net != b.net || a.net.is_none()) {
                let gap = a.shape.distance(&b.shape);
                if gap < d.board.rules.clearance_mm - FORGIVEN {
                    out.push(format!("clearance {gap:.4} between {} and {}", name(d, a), name(d, b)));
                }
            }
        }
    }
}

fn name(d: &Design, p: &Piece) -> String {
    let net = p.net.map_or("nothing", |n| &d.nets[n].name);
    let b = p.shape.bounds();
    let at = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
    let what = match p.origin {
        Origin::Pad(part, i) => format!("pad {}.{}", d.parts[part].path, d.footprint(part).pads[i].num),
        o => format!("{o:?}"),
    };
    format!("{what} of {net} at {:.3} {:.3}", at.0, at.1)
}

fn to_holes(d: &Design, pieces: &[Piece], holes: &[Hole], out: &mut Vec<String>) {
    for p in pieces.iter().filter(|p| laid(p)) {
        for h in holes.iter().filter(|h| !h.plated) {
            let gap = p.shape.distance(&h.shape);
            if gap < d.board.rules.hole_clearance_mm - FORGIVEN {
                out.push(format!("{gap:.4} between {} and an unplated hole", name(d, p)));
            }
        }
    }
}

/// Inside of a board copper stays 0.3 mm away from the holes of pads of other nets.
fn to_holes_inside(d: &Design, l: &Layout, layer: Copper, pieces: &[Piece], holes: &[Hole], out: &mut Vec<String>) {
    for h in holes.iter().filter(|h| h.plated && matches!(h.origin, Origin::Pad(..))) {
        let at = h.shape.bounds().min;
        for p in pieces.iter().filter(|p| laid(p) && p.net != h.net && p.shape.distance(&h.shape) < 0.3 - FORGIVEN) {
            out.push(format!("{} is too close to a hole at {:.2} {:.2} inside of the board", name(d, p), at.0, at.1));
        }
        for pour in l.pours.iter().filter(|p| p.layer == layer && Some(p.net) != h.net) {
            if distance(&pour.polygons, &h.shape) < 0.3 - FORGIVEN {
                out.push(format!("the area of {} is too close to a hole at {:.2} {:.2}", d.nets[pour.net].name, at.0, at.1));
            }
        }
    }
}

/// The edge, and the places where screws press.
fn to_board(d: &Design, l: &Layout, layer: Copper, pieces: &[Piece], out: &mut Vec<String>) {
    let inside = place::outline(&d.board, d.board.rules.edge_mm);
    for p in pieces.iter().filter(|p| laid(p)) {
        let rim = p.shape.polygon(1e-5);
        let over = rim.iter().map(|q| inside.distance_to(*q)).fold(0.0, f64::max);
        if over > FORGIVEN {
            out.push(format!("{} is {over:.4} too close to the edge", name(d, p)));
        }
    }
    for h in &d.board.holes {
        let screw = Shape::disc((h.x_mm, h.y_mm), h.keepout_mm);
        for p in pieces.iter().filter(|p| laid(p) && p.shape.distance(&screw) == 0.0) {
            out.push(format!("{} lies under a screw", name(d, p)));
        }
        for pour in l.pours.iter().filter(|p| p.layer == layer) {
            if distance(&pour.polygons, &screw.grown(-FORGIVEN)) == 0.0 {
                out.push("the pour reaches under a screw".into());
            }
        }
    }
}

/// Where tracks may lie that end on a pad inside a keep-out of its own part: around the
/// pad as far as its shortest way out is, and 0.2 mm more. With the net of the pad.
pub fn ways_out(d: &Design, p: &Placement, k: &Keepout) -> Vec<(Option<NetId>, Polygon)> {
    let (closed, a) = (place::rect(p, &k.area), &k.area);
    let pads = d.footprint(p.part).pads.iter().filter(|x| place::pad(p, x).distance(&closed) == 0.0);
    let way = |x: &Pad| {
        let (w, h) = (x.w / 2.0, x.h / 2.0);
        [x.x - w - a.x0, a.x1 - x.x - w, x.y - h - a.y0, a.y1 - x.y - h].into_iter().fold(f64::INFINITY, f64::min).max(0.0)
    };
    pads.map(|x| (d.pad_net(p.part, x), place::pad(p, x).grown(way(x) + 0.2).polygon(0.001).into())).collect()
}

fn keepouts(d: &Design, l: &Layout, layer: Copper, out: &mut Vec<String>) {
    let face = d.board.face(layer);
    for p in &l.placements {
        let here = |k: &&Keepout| d.board.copper(p.face) == layer || if face.is_some() { k.through } else { k.tracks && k.vias && k.pour };
        for k in d.footprint(p.part).keepouts.iter().filter(here) {
            let area = place::rect(p, &k.area).grown(-FORGIVEN);
            let ways = ways_out(d, p, k);
            for t in l.tracks.iter().filter(|t| k.tracks && t.layer == layer) {
                let track = Shape::stroke(t.from, t.to, t.width_mm);
                if track.distance(&area) > 0.0 {
                    continue;
                }
                let own: Vec<Polygon> = ways.iter().filter(|w| w.0 == Some(t.net)).map(|w| w.1.clone()).collect();
                let inside = intersect(&[track.polygon(0.001).into()], &[area.polygon(0.001).into()]);
                if nihilo_geom::area(&subtract(&inside, &own)) > 1e-4 {
                    out.push(format!("a track of {} runs through the keep-out of {}", d.nets[t.net].name, d.parts[p.part].path));
                }
            }
            for v in l.vias.iter().filter(|_| k.vias) {
                if Shape::disc((v.x_mm, v.y_mm), v.diameter_mm).distance(&area) == 0.0 {
                    out.push(format!("a via of {} is in the keep-out of {}", d.nets[v.net].name, d.parts[p.part].path));
                }
            }
            for pour in l.pours.iter().filter(|x| k.pour && x.layer == layer) {
                if distance(&pour.polygons, &area) == 0.0 {
                    out.push(format!("the pour reaches into the keep-out of {}", d.parts[p.part].path));
                }
            }
        }
    }
}

/// A track across the narrow gap between two pads of a part looks like a solder
/// bridge, whatever its net.
fn bridges(d: &Design, l: &Layout, layer: Copper, out: &mut Vec<String>) {
    let r = &d.board.rules;
    for p in l.placements.iter().filter(|p| d.board.copper(p.face) == layer) {
        let pads: Vec<Shape> = d.footprint(p.part).pads.iter().filter(|x| x.kind == PadKind::Smd).map(|x| place::pad(p, x)).collect();
        for (i, a) in pads.iter().enumerate() {
            for b in &pads[i + 1..] {
                let gap = a.distance(b);
                // Where a track just fits, coordinates are not exact enough to tell.
                if gap == 0.0 || gap > r.track_mm + 2.0 * r.clearance_mm - 1e-6 {
                    continue;
                }
                // On the shortest ways from pad to pad both distances add up to the gap.
                let between = |t: &&Track| {
                    let n = ((t.to.0 - t.from.0).hypot(t.to.1 - t.from.1) / 0.02).ceil();
                    let at = |k: usize| (t.from.0 + (t.to.0 - t.from.0) * k as f64 / n, t.from.1 + (t.to.1 - t.from.1) * k as f64 / n);
                    (0..=n as usize).map(at).any(|q| {
                        let (to_a, to_b) = (a.distance_to(q), b.distance_to(q));
                        to_a.min(to_b) > 0.01 && to_a + to_b < gap + 1e-4
                    })
                };
                for t in l.tracks.iter().filter(|t| t.layer == layer).filter(between) {
                    out.push(format!("a track of {} runs between two pads of {}", d.nets[t.net].name, d.parts[p.part].path));
                }
            }
        }
    }
}

/// The areas: clear of everything else, wide enough everywhere, well formed.
fn poured(d: &Design, l: &Layout, layer: Copper, pieces: &[Piece], holes: &[Hole], out: &mut Vec<String>) {
    let r = &d.board.rules;
    for pour in l.pours.iter().filter(|p| p.layer == layer) {
        for p in pieces.iter().filter(|p| p.net != Some(pour.net)) {
            let gap = distance(&pour.polygons, &p.shape);
            if gap < r.clearance_mm - FORGIVEN {
                out.push(format!("clearance {gap:.4} between the pour and {}", name(d, p)));
            }
        }
        for other in l.pours.iter().filter(|p| p.layer == layer && p.net != pour.net) {
            let near = intersect(&grow(&pour.polygons, r.clearance_mm - FORGIVEN), &other.polygons);
            if area(&near) > 1e-4 {
                out.push(format!("areas of {} and {} are too close", d.nets[pour.net].name, d.nets[other.net].name));
            }
        }
        for h in holes.iter().filter(|h| !h.plated) {
            let gap = distance(&pour.polygons, &h.shape);
            if gap < r.hole_clearance_mm - FORGIVEN {
                out.push(format!("{gap:.4} between the pour and an unplated hole"));
            }
        }
        let inside = place::outline(&d.board, r.edge_mm);
        let over = edges(&pour.polygons).map(|(p, _)| inside.distance_to(p)).fold(0.0, f64::max);
        if over > FORGIVEN {
            out.push(format!("the pour is {over:.4} too close to the edge"));
        }
        for p in &pour.polygons {
            let turned = area(&[p.outer.clone().into()]) <= 0.0 || p.holes.iter().any(|h| area(&[h.clone().into()]) >= 0.0);
            if turned {
                out.push("a ring of the pour runs the wrong way round".into());
            }
        }
        let flat = area(&pour.polygons) - area(&union(&pour.polygons, &[]));
        if flat.abs() > 1e-3 {
            out.push(format!("polygons of the pour overlap by {flat:.4} mm2"));
        }
        // What a disc of the narrowest width does not reach is too thin.
        let core = grow(&pour.polygons, -(r.track_mm / 2.0 - 0.002));
        let thin = subtract(&pour.polygons, &grow(&core, r.track_mm / 2.0 + 0.004));
        if area(&thin) > 1e-3 {
            let at = thin[0].outer[0];
            out.push(format!("{:.4} mm2 of the pour are too thin, at {:.3} {:.3}", area(&thin), at.0, at.1));
        }
        for p in &pour.polygons {
            let one = std::slice::from_ref(p);
            if !pieces.iter().any(|x| x.net == Some(pour.net) && distance(one, &x.shape) == 0.0) {
                let at = p.outer[0];
                out.push(format!("a piece of the pour of {:.3} mm2 at {:.2} {:.2} is connected to nothing", area(one), at.0, at.1));
            }
        }
    }
}

/// Where a hole of an area is no longer one hole of its own after the rim moved, or a new
/// one appeared.
fn changed(before: &[Polygon], after: &[Polygon]) -> Option<Point> {
    let holes = |all: &[Polygon]| all.iter().flat_map(|p| &p.holes).map(|h| Polygon::from(h.clone())).collect::<Vec<_>>();
    let (before, after) = (holes(before), holes(after));
    let alone = |one: &Polygon, others: &[Polygon]| {
        let touched = others.iter().filter(|o| !intersect(std::slice::from_ref(one), std::slice::from_ref(o)).is_empty());
        touched.count() == 1
    };
    let lost = before.iter().find(|h| !alone(h, &after));
    lost.or_else(|| after.iter().find(|h| !alone(h, &before))).map(|h| h.outer[0])
}

/// Neither threads of copper nor hairs of a gap: when the rim moves by less than
/// what a track needs, or by a little outwards, there are as many pieces and holes
/// as before.
fn threads(d: &Design, l: &Layout, layer: Copper, pieces: &[Piece], out: &mut Vec<String>) {
    let half = d.board.rules.track_mm / 2.0 - 0.003;
    let hair = 0.05;
    for pour in l.pours.iter().filter(|p| p.layer == layer) {
        let own = pieces.iter().filter(|p| p.net == Some(pour.net));
        let copper = union(&own.map(|p| p.shape.polygon(TOLERANCE_MM).into()).collect::<Vec<_>>(), &pour.polygons);
        let count = |all: &[Polygon]| {
            let real = || all.iter().filter(|p| area(std::slice::from_ref(p)) > 1e-6);
            (real().count(), real().map(|p| p.holes.len()).sum::<usize>())
        };
        let (thin, fat) = (grow(&copper, -half), grow(&copper, hair));
        for (what, moved) in [("thread of copper", &thin), ("hair of a gap", &fat)] {
            if count(moved) != count(&copper) {
                let at = changed(&copper, moved).unwrap_or(copper[0].outer[0]);
                let net = &d.nets[pour.net].name;
                out.push(format!("a {what} in the area of {net} in layer {}, at {:.2} {:.2}", layer.0, at.0, at.1));
            }
        }
    }
}

fn drilled(d: &Design, holes: &[Hole], out: &mut Vec<String>) {
    for (i, a) in holes.iter().enumerate() {
        for b in &holes[i + 1..] {
            let via = [a, b].into_iter().any(|h| matches!(h.origin, Origin::Via(_)));
            let wall = a.shape.distance(&b.shape);
            if via && wall < d.board.rules.hole_to_hole_mm - FORGIVEN {
                let at = a.shape.bounds().min;
                out.push(format!("holes {wall:.4} apart: {:?} and {:?} near {:.2} {:.2}", a.origin, b.origin, at.0, at.1));
            }
        }
    }
}

/// Solder runs off through a hole in a pad. The pad below a chip is large and has some to
/// spare. So has the tab of a transistor through which much flows, if holes are no more than a
/// twentieth of it; no other one has.
fn vias_in_pads(d: &Design, l: &Layout, out: &mut Vec<String>) {
    for p in &l.placements {
        let fp = d.footprint(p.part);
        // The ends of a tab that stand out below the chip are drawn as pads of their own.
        let on_tab = |pad: &Pad| fp.pads.iter().any(|t| fp.is_thermal(t) && place::pad(p, t).distance(&place::pad(p, pad)) == 0.0);
        for (pad, ..) in p.pads(fp).filter(|(pad, ..)| !on_tab(pad)) {
            let shape = place::pad(p, pad);
            let within = |v: &&Via| shape.distance(&Shape::disc((v.x_mm, v.y_mm), v.diameter_mm)) < 0.05;
            let much = d.pad_net(p.part, pad).is_some_and(|net| d.nets[net].class.amps.is_some());
            let holes: f64 = l.vias.iter().filter(within).map(|v| std::f64::consts::PI / 4.0 * v.drill_mm.powi(2)).sum();
            if much && pad.w.min(pad.h) >= 2.5 && holes <= pad.w * pad.h / 20.0 {
                continue;
            }
            for v in l.vias.iter().filter(within) {
                out.push(format!("a via of {} sits in pad {}.{}", d.nets[v.net].name, d.parts[p.part].path, pad.num));
            }
        }
    }
}

/// Straight and 45 degree tracks without loose ends or sharp corners.
fn drawing(d: &Design, l: &Layout, out: &mut Vec<String>) {
    let r = &d.board.rules;
    let same = |a: Point, b: Point| (a.0 - b.0).hypot(a.1 - b.1) < 1e-6;
    let own_pads: Vec<Vec<(Copper, Shape)>> = pads_by_net(d, l);
    let anchored = |net: NetId, layer: Copper, p: Point| {
        own_pads[net].iter().any(|(on, s)| *on == layer && s.distance_to(p) == 0.0)
            || l.vias.iter().any(|v| v.net == net && (v.x_mm - p.0).hypot(v.y_mm - p.1) < v.diameter_mm / 2.0)
            || l.pours.iter().any(|x| x.net == net && x.layer == layer && contains(&x.polygons, p))
    };
    for (i, t) in l.tracks.iter().enumerate() {
        let net = &d.nets[t.net].name;
        if t.width_mm < r.track_mm - 1e-9 {
            out.push(format!("a track of {net} is only {:.4} wide", t.width_mm));
        }
        let (dx, dy) = (t.to.0 - t.from.0, t.to.1 - t.from.1);
        if dx.hypot(dy) < 1e-6 {
            out.push(format!("a track of {net} has no length"));
            continue;
        }
        let skew = dx.abs().min(dy.abs()).min((dx.abs() - dy.abs()).abs()) / dx.hypot(dy);
        if skew > 1e-4 {
            out.push(format!("a track of {net} runs at an odd angle at {:.3} {:.3}", t.from.0, t.from.1));
        }
        for (end, away) in [(t.from, t.to), (t.to, t.from)] {
            let mut met = anchored(t.net, t.layer, end);
            for (j, o) in l.tracks.iter().enumerate().filter(|(j, o)| *j != i && o.net == t.net && o.layer == t.layer) {
                let ends = [(o.from, o.to), (o.to, o.from)].into_iter().filter(|(e, _)| same(*e, end));
                let mut arms: Vec<Point> = ends.map(|(_, far)| far).collect();
                let within = arms.is_empty() && nihilo_geom::point_segment(end, o.from, o.to) < 1e-6;
                if within {
                    arms = vec![o.from, o.to];
                }
                met |= !arms.is_empty();
                for far in arms.into_iter().filter(|_| !anchored(t.net, t.layer, end)) {
                    let (a, b) = ((away.0 - end.0, away.1 - end.1), (far.0 - end.0, far.1 - end.1));
                    let cos = (a.0 * b.0 + a.1 * b.1) / (a.0.hypot(a.1) * b.0.hypot(b.1));
                    // Where two ends meet, each finds the other.
                    if cos > 1e-4 && (i < j || within) {
                        out.push(format!("tracks of {net} meet at a sharp angle at {:.3} {:.3}", end.0, end.1));
                    }
                }
            }
            if !met {
                out.push(format!("a track of {net} ends in nothing at {:.3} {:.3}", end.0, end.1));
            }
        }
    }
}

/// Tracks of a net make a tree: none leads around in a circle, and none lies on
/// another.
fn circles(d: &Design, l: &Layout, out: &mut Vec<String>) {
    for net in (0..d.nets.len()).filter(|net| l.pours.iter().all(|p| p.net != *net)) {
        let pads = l.placements.iter().flat_map(|p| d.footprint(p.part).pads.iter().map(move |x| (p, x)));
        let pads = pads.filter(|(p, x)| x.kind != PadKind::Npth && d.pad_net(p.part, x) == Some(net));
        let pads: Vec<(Vec<Copper>, Shape)> =
            pads.map(|(p, x)| (d.board.coppers().filter(|c| p.has_copper(x, &d.board, *c)).collect(), place::pad(p, x))).collect();
        let tracks: Vec<&Track> = l.tracks.iter().filter(|t| t.net == net).collect();
        let vias: Vec<Point> = l.vias.iter().filter(|v| v.net == net).map(|v| (v.x_mm, v.y_mm)).collect();
        let apart = |a: Point, b: Point| (a.0 - b.0).hypot(a.1 - b.1);
        // One node for every pad, every via, and every other place where tracks end.
        let mut nodes = Union::new(pads.len() + vias.len());
        for (i, (on, a)) in pads.iter().enumerate() {
            for (j, (too, b)) in pads.iter().enumerate().skip(i + 1) {
                if on.iter().any(|layer| too.contains(layer)) && a.distance(b) == 0.0 {
                    nodes.join(i, j);
                }
            }
        }
        let mut places: Vec<(Copper, Point)> = Vec::new();
        let mut node = |nodes: &mut Union, layer: Copper, p: Point| {
            let pad = pads.iter().position(|(on, s)| on.contains(&layer) && s.distance_to(p) == 0.0);
            let via = || vias.iter().position(|v| apart(*v, p) < 1e-6).map(|i| pads.len() + i);
            pad.or_else(via).unwrap_or_else(|| {
                let known = places.iter().position(|(on, q)| *on == layer && apart(*q, p) < 1e-6);
                let i = known.unwrap_or_else(|| {
                    places.push((layer, p));
                    nodes.add();
                    places.len() - 1
                });
                pads.len() + vias.len() + i
            })
        };
        for t in &tracks {
            let ends = tracks.iter().filter(|o| o.layer == t.layer).flat_map(|o| [o.from, o.to]);
            let on_it = |p: &Point| nihilo_geom::point_segment(*p, t.from, t.to) < 1e-6;
            let mut stops: Vec<Point> = ends.chain(vias.iter().copied()).filter(on_it).collect();
            stops.sort_by(|a, b| apart(*a, t.from).total_cmp(&apart(*b, t.from)));
            stops.dedup_by(|a, b| apart(*a, *b) < 1e-6);
            let met: Vec<usize> = stops.iter().map(|p| node(&mut nodes, t.layer, *p)).collect();
            for (w, p) in met.windows(2).zip(&stops).filter(|(w, _)| w[0] != w[1]) {
                if nodes.joined(w[0], w[1]) {
                    out.push(format!("tracks of {} lead around in a circle at {:.3} {:.3}", d.nets[net].name, p.0, p.1));
                }
                nodes.join(w[0], w[1]);
            }
        }
    }
}

fn pads_by_net(d: &Design, l: &Layout) -> Vec<Vec<(Copper, Shape)>> {
    let mut out = vec![Vec::new(); d.nets.len()];
    for p in &l.placements {
        for pad in &d.footprint(p.part).pads {
            if let Some(net) = d.pad_net(p.part, pad) {
                out[net].extend(d.board.coppers().filter(|c| p.has_copper(pad, &d.board, *c)).map(|c| (c, place::pad(p, pad))));
            }
        }
    }
    out
}

/// Reads the nets from the copper and compares them with the netlist.
fn connected(d: &Design, l: &Layout, out: &mut Vec<String>) {
    let shrink = d.board.rules.track_mm / 2.0 - 0.002;
    let layers: Vec<Vec<Piece>> = d.board.coppers().map(|layer| pieces(d, l, layer)).collect();
    let mut missing: BTreeMap<NetId, usize> = BTreeMap::new();
    for u in &l.unrouted {
        *missing.entry(u.net).or_default() += 1;
    }
    for (net, n) in d.nets.iter().enumerate() {
        // Pads are the first nodes, then the holes that join the layers, then areas.
        let pads: Vec<(PartId, usize)> = l
            .placements
            .iter()
            .flat_map(|p| d.footprint(p.part).pads.iter().enumerate().map(move |(i, x)| (p, i, x)))
            .filter(|(p, _, x)| x.kind != PadKind::Npth && d.pad_net(p.part, x) == Some(net))
            .map(|(p, i, _)| (p.part, i))
            .collect();
        if pads.is_empty() {
            continue;
        }
        let vias: Vec<usize> = (0..l.vias.len()).filter(|i| l.vias[*i].net == net).collect();
        let mut nodes = Union::new(pads.len() + vias.len());
        for (layer, pieces) in d.board.coppers().zip(&layers) {
            let own: Vec<&Piece> = pieces.iter().filter(|p| p.net == Some(net)).collect();
            let solid: Vec<Polygon> = own.iter().map(|p| p.shape.polygon(TOLERANCE_MM).into()).collect();
            let poured: Vec<Polygon> =
                l.pours.iter().filter(|p| p.net == net && p.layer == layer).flat_map(|p| p.polygons.clone()).collect();
            let islands = grow(&union(&solid, &poured), -shrink);
            for island in &islands {
                let area = nodes.add();
                let one = std::slice::from_ref(island);
                for p in &own {
                    let node = match p.origin {
                        Origin::Pad(part, i) => pads.iter().position(|x| *x == (part, i)),
                        Origin::Via(i) => vias.iter().position(|x| *x == i).map(|x| pads.len() + x),
                        _ => None,
                    };
                    if let Some(node) = node
                        && !intersect(one, &[p.shape.grown(-shrink.min(0.1)).polygon(TOLERANCE_MM).into()]).is_empty()
                    {
                        nodes.join(node, area);
                    }
                }
            }
        }
        let mut roots: Vec<usize> = (0..pads.len()).map(|i| nodes.root(i)).collect();
        roots.sort_unstable();
        roots.dedup();
        let gaps = missing.get(&net).copied().unwrap_or(0);
        if roots.len() != gaps + 1 {
            out.push(format!("{} is in {} pieces, {gaps} connections are said to be missing", n.name, roots.len()));
        }
        for v in vias.iter().enumerate().filter(|(i, _)| !(0..pads.len()).any(|p| nodes.joined(p, pads.len() + i))) {
            let at = &l.vias[*v.1];
            out.push(format!("a via of {} at {:.2} {:.2} is connected to no pad", n.name, at.x_mm, at.y_mm));
        }
    }
    for u in &l.unrouted {
        if ![u.from, u.to].iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
            out.push("a missing connection has no place".into());
        }
    }
}

pub struct Union(Vec<usize>);

impl Union {
    pub fn new(n: usize) -> Union {
        Union((0..n).collect())
    }
    pub fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }
    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
    pub fn joined(&mut self, a: usize, b: usize) -> bool {
        self.root(a) == self.root(b)
    }
}

/// How good a layout is, in numbers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Quality {
    /// Vias of all nets that are not poured, and those of the ground.
    pub vias: usize,
    pub ground_vias: usize,
    pub track_mm: f64,
    /// Sum of the shortest trees between the pads of each net that is not poured.
    pub least_mm: f64,
    /// Share of the second layer that is ground in one piece.
    pub plane: f64,
    /// Pieces of ground and other areas by layer.
    pub pieces: [usize; 8],
    /// Tracks on the upper side that lead across a track below, which cuts the
    /// ground under them.
    pub crossings: usize,
    /// Millimetres of supply tracks narrower than `power-track` that are more than
    /// 1 mm away from their pads.
    pub narrow_mm: f64,
}

pub fn quality(d: &Design, l: &Layout) -> Quality {
    let poured = l.pours.first().map(|p| p.net);
    let own = pads_by_net(d, l);
    let long = |t: &Track| (t.to.0 - t.from.0).hypot(t.to.1 - t.from.1);
    let ground_vias = l.vias.iter().filter(|v| Some(v.net) == poured).count();
    let mut q = Quality { vias: l.vias.len() - ground_vias, ground_vias, ..Quality::default() };
    q.track_mm = l.tracks.iter().filter(|t| Some(t.net) != poured).map(long).sum();
    for (_, pads) in own.iter().enumerate().filter(|(n, _)| Some(*n) != poured) {
        q.least_mm += tree(&pads.iter().map(|p| &p.1).collect::<Vec<_>>());
    }
    let board = place::outline(&d.board, 0.0).polygon(0.01);
    for p in &l.pours {
        q.pieces[p.layer.index()] += p.polygons.len();
        if p.layer == Copper(1) {
            let largest = p.polygons.iter().map(|x| area(std::slice::from_ref(x))).fold(0.0, f64::max);
            q.plane = largest / area(&[board.clone().into()]);
        }
    }
    let cuts = |t: &&Track| Some(t.net) != poured && t.layer == Copper(1);
    for t in l.tracks.iter().filter(|t| Some(t.net) != poured && t.layer == Copper(0)) {
        let crossed = |b: &&Track| b.net != t.net && nihilo_geom::segments(t.from, t.to, b.from, b.to) == 0.0;
        q.crossings += l.tracks.iter().filter(cuts).filter(crossed).count();
    }
    let r = &d.board.rules;
    for t in l.tracks.iter().filter(|t| d.nets[t.net].is_supply() && t.width_mm < r.power_track_mm - 1e-9) {
        let n = (long(t) / 0.05).ceil();
        for i in 0..n as usize {
            let k = (i as f64 + 0.5) / n;
            let p = (t.from.0 + k * (t.to.0 - t.from.0), t.from.1 + k * (t.to.1 - t.from.1));
            if own[t.net].iter().all(|(_, s)| s.distance_to(p) > 1.0) {
                q.narrow_mm += long(t) / n;
            }
        }
    }
    q
}

/// Shortest tree that joins the shapes, as the crow flies.
fn tree(shapes: &[&Shape]) -> f64 {
    let mut left: Vec<(f64, usize)> = (1..shapes.len()).map(|i| (shapes[0].distance(shapes[i]), i)).collect();
    let mut sum = 0.0;
    while let Some(k) = (0..left.len()).min_by(|a, b| left[*a].0.total_cmp(&left[*b].0)) {
        let (d, i) = left.swap_remove(k);
        sum += d;
        for (e, j) in &mut left {
            *e = e.min(shapes[i].distance(shapes[*j]));
        }
    }
    sum
}
