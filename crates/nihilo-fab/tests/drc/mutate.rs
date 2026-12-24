//! Boards that were good until somebody touched them.

#![allow(dead_code)]

use super::board::Random;
use nihilo_geom::{Shape, copper, place, subtract, union};
use nihilo_ir::*;

pub struct Mutant {
    pub name: String,
    pub layout: Layout,
}

type Mutation = fn(&Design, &mut Layout, &mut Random) -> Option<String>;

pub const MUTATIONS: &[(&str, Mutation)] = &[
    ("track moved", track_moved),
    ("via moved", via_moved),
    ("track missing", track_missing),
    ("via missing", via_missing),
    ("bridge", bridge),
    ("hole near hole", hole_near_hole),
    ("near edge", near_edge),
    ("neck", neck),
    ("part shifted", part_shifted),
    ("part turned", part_turned),
    ("track narrower", track_narrower),
    ("via smaller", via_smaller),
    ("track in keep-out", track_in_keepout),
    ("via in keep-out", via_in_keepout),
    ("area grown", area_grown),
    ("area over a hole", area_over_hole),
    ("pad cut off", pad_cut_off),
    ("wrong net", wrong_net),
    ("track beside peg", track_beside_peg),
    ("track under screw", track_under_screw),
    ("track end short", track_end_short),
    ("area removed", area_removed),
];

/// `n` boards, each with one thing changed.
pub fn mutants(d: &Design, good: &Layout, seed: u64, n: usize) -> Vec<Mutant> {
    let mut r = Random(seed);
    let mut out = Vec::new();
    let mut k = 0;
    while out.len() < n {
        let (kind, mutation) = MUTATIONS[k % MUTATIONS.len()];
        k += 1;
        let mut layout = good.clone();
        if let Some(how) = mutation(d, &mut layout, &mut r) {
            out.push(Mutant { name: format!("{kind}: {how}"), layout });
        }
        assert!(k < 100 * n, "too few mutations apply to this board");
    }
    out
}

/// Steps of a hundredth of a millimetre.
fn steps(r: &mut Random, most: usize) -> f64 {
    (1 + r.below(most)) as f64 / 100.0
}

fn away(r: &mut Random, by: f64) -> (f64, f64) {
    let turn = r.within(0.0, std::f64::consts::TAU);
    (by * turn.cos(), by * turn.sin())
}

fn plus(p: (f64, f64), v: (f64, f64)) -> (f64, f64) {
    (p.0 + v.0, p.1 + v.1)
}

fn track_moved(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.tracks.len());
    let t = &mut l.tracks[i];
    let long = (t.to.0 - t.from.0).hypot(t.to.1 - t.from.1);
    let by = steps(r, 40) * if r.below(2) == 0 { 1.0 } else { -1.0 };
    let v = (-by * (t.to.1 - t.from.1) / long, by * (t.to.0 - t.from.0) / long);
    (t.from, t.to) = (plus(t.from, v), plus(t.to, v));
    Some(format!("{i} of {} by {by}", d.nets[t.net].name))
}

fn via_moved(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.vias.len().max(1));
    let v = l.vias.get_mut(i)?;
    let by = steps(r, 60);
    (v.x_mm, v.y_mm) = plus((v.x_mm, v.y_mm), away(r, by));
    Some(format!("{i} of {} by {by}", d.nets[v.net].name))
}

fn track_missing(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let t = l.tracks.remove(r.below(l.tracks.len()));
    Some(format!("{} {:?} to {:?}", d.nets[t.net].name, t.from, t.to))
}

fn via_missing(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.vias.len().max(1));
    (i < l.vias.len()).then(|| l.vias.remove(i)).map(|v| format!("{} at {} {}", d.nets[v.net].name, v.x_mm, v.y_mm))
}

/// A pad: its net, place, layers and copper.
type PadAt = (NetId, (f64, f64), &'static [Face], Shape);

fn pads(d: &Design, l: &Layout) -> Vec<PadAt> {
    let of = |p: &Placement| -> Vec<_> {
        let own = d.footprint(p.part).pads.iter().filter(|x| x.kind != PadKind::Npth);
        own.filter_map(|x| Some((d.pad_net(p.part, x)?, p.apply((x.x, x.y)), p.pad_faces(x), place::pad(p, x)))).collect()
    };
    l.placements.iter().flat_map(of).collect()
}

/// A track of one net into a pad of another.
fn bridge(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let all = pads(d, l);
    let (net, from, layers, _) = all[r.below(all.len())].clone();
    let near = |x: &&PadAt| {
        let far = (x.1.0 - from.0).hypot(x.1.1 - from.1);
        x.0 != net && far < 4.0 && x.2.contains(&layers[0])
    };
    let others: Vec<_> = all.iter().filter(near).collect();
    let (other, to, _, _) = others.get(r.below(others.len().max(1)))?;
    // Ends somewhere between the two, or in the other pad.
    let part = 0.4 + 0.1 * r.below(7) as f64;
    let to = (from.0 + part * (to.0 - from.0), from.1 + part * (to.1 - from.1));
    l.tracks.push(Track { net, layer: d.board.copper(layers[0]), width_mm: d.board.rules.track_mm, from, to });
    Some(format!("{} to {}, {part} of the way", d.nets[net].name, d.nets[*other].name))
}

/// A via of ground beside another hole.
fn hole_near_hole(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let holes = copper::holes(d, l);
    let h = holes[r.below(holes.len())].shape.bounds();
    let wall = steps(r, 60);
    let turn = (h.max.0 - h.min.0) / 2.0 + wall + d.board.rules.via_drill_mm / 2.0;
    let at = ((h.min.0 + h.max.0) / 2.0 + if r.below(2) == 0 { turn } else { -turn }, (h.min.1 + h.max.1) / 2.0);
    l.vias.push(Via { net: d.ground, x_mm: at.0, y_mm: at.1, drill_mm: d.board.rules.via_drill_mm, diameter_mm: d.board.rules.via_mm });
    Some(format!("{wall} from the one at {:?}", h))
}

fn near_edge(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let gap = steps(r, 70);
    let (x, y) = (r.within(8.0, d.board.width_mm - 8.0), gap + d.board.rules.track_mm / 2.0);
    let layer = Face::ALL[r.below(2)];
    l.tracks.push(Track { net: d.ground, layer: d.board.copper(layer), width_mm: d.board.rules.track_mm, from: (x, y), to: (x + 2.0, y) });
    // Leads into the area.
    l.tracks.push(Track { net: d.ground, layer: d.board.copper(layer), width_mm: d.board.rules.track_mm, from: (x, y), to: (x, y + 0.8) });
    Some(format!("{gap} at {x}"))
}

/// Polygons of an area without a shape.
fn cut(l: &mut Layout, layer: Face, by: &[Polygon]) {
    for p in l.pours.iter_mut().filter(|p| p.layer == Copper(layer as u8)) {
        p.polygons = subtract(&p.polygons, by);
    }
}

/// A moat around a pad of the area, with one bridge across.
fn neck(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let all = pads(d, l);
    let own: Vec<_> = all.iter().filter(|p| p.0 == d.ground && p.2.len() == 1).collect();
    let (_, at, layers, shape) = own.get(r.below(own.len().max(1)))?;
    let width = steps(r, 30);
    let (outer, inner) = (shape.grown(0.5).polygon(0.001), shape.grown(0.25).polygon(0.001));
    let bridge = Shape::rect((at.0, at.1 + 5.0), (width, 10.0), 0.0, 0.0).polygon(0.001);
    let moat = subtract(&subtract(&[outer.into()], &[inner.into()]), &[bridge.into()]);
    cut(l, layers[0], &moat);
    Some(format!("{width} beside the pad at {at:?}"))
}

fn pad_cut_off(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let all = pads(d, l);
    let own: Vec<_> = all.iter().filter(|p| p.0 == d.ground).collect();
    let (_, at, layers, shape) = own.get(r.below(own.len().max(1)))?;
    for layer in *layers {
        cut(l, *layer, &[shape.grown(0.25).polygon(0.001).into()]);
    }
    Some(format!("at {at:?}"))
}

fn part_shifted(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.placements.len());
    let by = away(r, 0.0);
    let far = steps(r, 100);
    let v = if r.below(2) == 0 { (far, by.1) } else { (by.0, -far) };
    let p = &mut l.placements[i];
    (p.x_mm, p.y_mm) = plus((p.x_mm, p.y_mm), v);
    Some(format!("{} by {v:?}", d.parts[p.part].path))
}

fn part_turned(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.placements.len());
    let p = &mut l.placements[i];
    let by = [1.0, 5.0, 37.0, 90.0, 180.0][r.below(5)];
    p.rot_deg += by;
    Some(format!("{} by {by} degrees", d.parts[p.part].path))
}

fn track_narrower(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.tracks.len());
    let t = &mut l.tracks[i];
    t.width_mm -= steps(r, 12) / if r.below(3) == 0 { 100.0 } else { 1.0 };
    Some(format!("{i} of {}: {}", d.nets[t.net].name, t.width_mm))
}

fn via_smaller(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.vias.len().max(1));
    let v = l.vias.get_mut(i)?;
    match r.below(3) {
        0 => v.diameter_mm -= steps(r, 20),
        1 => v.drill_mm -= steps(r, 10),
        _ => v.drill_mm += steps(r, 25),
    }
    Some(format!("{i} of {}: {} in {}", d.nets[v.net].name, v.drill_mm, v.diameter_mm))
}

fn keepouts<'d>(d: &'d Design, l: &Layout, wanted: fn(&Keepout) -> bool) -> Vec<(Placement, &'d Keepout)> {
    let of = |p: &Placement| d.footprint(p.part).keepouts.iter().map(|k| (*p, k)).collect::<Vec<_>>();
    l.placements.iter().flat_map(of).filter(|(_, k)| wanted(k)).collect()
}

fn track_in_keepout(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let all = keepouts(d, l, |k| k.tracks);
    let (p, k) = *all.get(r.below(all.len().max(1)))?;
    // Along the lower side, inside or outside.
    let y = k.area.y0 + steps(r, 30) - 0.25;
    let (from, to) = (p.apply((k.area.x0 - 1.0, y)), p.apply((k.area.x1 + 1.0, y)));
    l.tracks.push(Track { net: d.ground, layer: d.board.copper(p.face), width_mm: d.board.rules.track_mm, from, to });
    Some(format!("of {} at {y}", d.parts[p.part].path))
}

fn via_in_keepout(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let all = keepouts(d, l, |k| k.vias);
    let (p, k) = *all.get(r.below(all.len().max(1)))?;
    let x = k.area.x1 + d.board.rules.via_mm / 2.0 - steps(r, 20) + 0.1;
    let at = p.apply((x, (k.area.y0 + k.area.y1) / 2.0));
    l.vias.push(Via { net: d.ground, x_mm: at.0, y_mm: at.1, drill_mm: d.board.rules.via_drill_mm, diameter_mm: d.board.rules.via_mm });
    Some(format!("of {} at {x}", d.parts[p.part].path))
}

fn area_grown(_: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.pours.len().max(1));
    let by = steps(r, 25) / 10.0;
    let p = l.pours.get_mut(i)?;
    p.polygons = nihilo_geom::grow(&p.polygons, by);
    Some(format!("{by} on {:?}", p.layer))
}

/// Fills up the room around a hole, up to a ring.
fn area_over_hole(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let holes = copper::holes(d, l);
    let h = &holes[r.below(holes.len())];
    let ring = steps(r, 30) - 0.05;
    let patch = subtract(&[h.shape.grown(1.0).polygon(0.001).into()], &[h.shape.grown(ring).polygon(0.001).into()]);
    let p = &mut l.pours[r.below(2)];
    p.polygons = union(&p.polygons, &patch);
    Some(format!("{ring} from {:?}", h.origin))
}

fn wrong_net(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.tracks.len());
    let t = &mut l.tracks[i];
    let was = t.net;
    t.net = (t.net + 1 + r.below(d.nets.len() - 1)) % d.nets.len();
    Some(format!("{i} from {} to {}", d.nets[was].name, d.nets[t.net].name))
}

fn track_beside_peg(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let pegs: Vec<_> = copper::holes(d, l).into_iter().filter(|h| !h.plated).collect();
    let b = pegs.get(r.below(pegs.len().max(1)))?.shape.bounds();
    let gap = steps(r, 30);
    let x = b.max.0 + gap + 0.1;
    let y = (b.min.1 + b.max.1) / 2.0;
    l.tracks.push(Track {
        net: d.ground,
        layer: Copper(r.below(2) as u8),
        width_mm: d.board.rules.track_mm,
        from: (x, y - 1.0),
        to: (x, y + 1.0),
    });
    Some(format!("{gap} from {b:?}"))
}

fn track_under_screw(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let h = d.board.holes.get(r.below(d.board.holes.len().max(1)))?;
    let gap = steps(r, 30) - 0.2;
    let x = h.x_mm + (h.keepout_mm / 2.0 + gap + d.board.rules.track_mm / 2.0) * if h.x_mm < d.board.width_mm / 2.0 { 1.0 } else { -1.0 };
    let layer = Face::ALL[r.below(2)];
    l.tracks.push(Track {
        net: d.ground,
        layer: d.board.copper(layer),
        width_mm: d.board.rules.track_mm,
        from: (x, h.y_mm - 1.0),
        to: (x, h.y_mm + 1.0),
    });
    Some(format!("{gap} from the head at {} {}", h.x_mm, h.y_mm))
}

/// The end of a track is pulled back.
fn track_end_short(d: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.tracks.len());
    let t = &mut l.tracks[i];
    let long = (t.to.0 - t.from.0).hypot(t.to.1 - t.from.1);
    let by = steps(r, 60).min(long * 0.9);
    t.to = (t.to.0 - by * (t.to.0 - t.from.0) / long, t.to.1 - by * (t.to.1 - t.from.1) / long);
    Some(format!("{i} of {} by {by}", d.nets[t.net].name))
}

fn area_removed(_: &Design, l: &mut Layout, r: &mut Random) -> Option<String> {
    let i = r.below(l.pours.len().max(1));
    (i < l.pours.len()).then(|| format!("{:?}", l.pours.remove(i).layer))
}
