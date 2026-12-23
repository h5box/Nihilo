//! What is too narrow: tracks, vias, rings around holes, holes for the factory's
//! tools, and necks where copper hangs together by a thread.

use super::fault::{Fault, Faults, Owner, short};
use super::scene::{Copper, EPS_MM, Form, Scene, What, closest, pad_name, pad_path, side_by_side};
use nihilo_geom::{Grid, Point, Rect, Shape, point_segment, union};
use nihilo_ir::*;

/// Half of what a neck may lack: polygons that stand for arcs come and go by as much.
pub const NECK_MM: f64 = 0.002;
/// Limits of the factory that no rule of the source covers.
const RING_MM: f64 = 0.18;
const PLATED_HOLE_MM: f64 = 0.15;
const PLATED_SLOT_MM: f64 = 0.5;
/// How many times longer than wide a plated slot is at least.
const SLOT_LENGTH: f64 = 2.0;
const PLAIN_HOLE_MM: f64 = 0.5;
const PLAIN_SLOT_MM: f64 = 1.0;
const SURFACE_PAD_MM: f64 = 0.25;
/// Necks closer to each other are one.
const SAME_NECK_MM: f64 = 1.0;

/// The narrowest hole that can be plated: into those that are more than ten times deeper
/// than wide the copper does not get.
pub fn to_plate(b: &BoardSpec) -> f64 {
    b.thickness_mm / 10.0
}

pub fn tracks(s: &Scene, out: &mut Faults) {
    let must = s.d.board.rules.track_mm;
    for t in s.l.tracks.iter().filter(|t| t.width_mm < must - EPS_MM) {
        let net = s.d.nets[t.net].name.clone();
        out.add(Fault {
            code: "F014",
            rule: "track",
            owners: vec![Owner::Wires(t.net)],
            text: format!("a track of {net} is {} mm wide", short(t.width_mm)),
            at: ((t.from.0 + t.to.0) / 2.0, (t.from.1 + t.to.1) / 2.0),
            layer: Some(t.layer),
            mm: Some((t.width_mm, must)),
            help: "make it wider".into(),
            subject: vec![net],
        });
    }
}

pub fn vias(s: &Scene, out: &mut Faults) {
    let r = &s.d.board.rules;
    let ring = (r.via_mm - r.via_drill_mm) / 2.0;
    let (wide, hole) = (short(r.via_mm), short(r.via_drill_mm));
    let help = match r.via_drill_mm > to_plate(&s.d.board) {
        true => format!("make it {wide} mm wide with a hole of {hole} mm"),
        false => format!("write `via {wide}mm drill {hole}mm` in `rules`: this board is too thick to plate narrower holes"),
    };
    for v in &s.l.vias {
        let sizes = [
            ("via hole", format!("has a hole of {} mm", short(v.drill_mm)), v.drill_mm, r.via_drill_mm),
            ("via", format!("is {} mm wide", short(v.diameter_mm)), v.diameter_mm, r.via_mm),
            (
                "via ring",
                format!("has a ring of {} mm", short((v.diameter_mm - v.drill_mm) / 2.0)),
                (v.diameter_mm - v.drill_mm) / 2.0,
                ring,
            ),
        ];
        // The first that applies: a small pad always has a thin ring too.
        let Some((rule, what, is, must)) = sizes.into_iter().find(|x| x.2 < x.3 - EPS_MM) else { continue };
        let net = s.d.nets[v.net].name.clone();
        out.add(Fault {
            code: "F014",
            rule,
            owners: vec![Owner::Wires(v.net)],
            text: format!("a via of {net} {what}"),
            at: (v.x_mm, v.y_mm),
            layer: None,
            mm: Some((is, must)),
            help: help.clone(),
            subject: vec![net],
        });
    }
}

/// Holes and pads as their packages make them, against what the factory can do.
pub fn packages(s: &Scene, out: &mut Faults) {
    for p in &s.l.placements {
        for (i, pad) in s.d.footprint(p.part).pads.iter().enumerate() {
            let Some((what, is, must)) = pad_fault(pad, PLATED_HOLE_MM.max(to_plate(&s.d.board))) else { continue };
            out.add(Fault {
                code: "F014",
                rule: "package",
                owners: vec![Owner::Part(p.part)],
                text: match pad.kind {
                    PadKind::Npth => format!("an unplated hole of {}{what}", s.d.parts[p.part].path),
                    _ => format!("{}{what}", pad_name(s.d, p.part, i)),
                },
                at: p.apply((pad.x, pad.y)),
                layer: None,
                mm: Some((is, must)),
                help: "correct the footprint in its package".into(),
                subject: vec![pad_path(s.d, p.part, i)],
            });
        }
    }
    for (i, h) in s.d.board.holes.iter().enumerate().filter(|(_, h)| h.drill_mm < PLAIN_HOLE_MM - EPS_MM) {
        out.add(Fault {
            code: "F014",
            rule: "screw",
            owners: vec![Owner::Screw(i)],
            text: format!("a screw hole is {} mm wide", short(h.drill_mm)),
            at: (h.x_mm, h.y_mm),
            layer: None,
            mm: Some((h.drill_mm, PLAIN_HOLE_MM)),
            help: "the factory has no smaller drill for holes without copper".into(),
            subject: Vec::new(),
        });
    }
}

/// What the factory cannot make of a pad: the end of a sentence, what it is, what it must be.
/// `narrowest` is the smallest hole that it can plate in this board.
fn pad_fault(pad: &Pad, narrowest: f64) -> Option<(String, f64, f64)> {
    let all = match (pad.kind, pad.drill) {
        (PadKind::Npth, hole) => {
            let (w, h) = hole.unwrap_or((pad.w, pad.h));
            vec![(" is {} mm wide", w.min(h), if w == h { PLAIN_HOLE_MM } else { PLAIN_SLOT_MM })]
        }
        (PadKind::Tht, Some((w, h))) if w == h => {
            vec![(" has a hole of {} mm", w, narrowest), (" has a ring of {} mm around its hole", ring(pad, (w, h)), RING_MM)]
        }
        (PadKind::Tht, Some((w, h))) => vec![
            (" has a slot {} mm wide", w.min(h), PLATED_SLOT_MM),
            (" has a slot {} mm long, less than twice its width", w.max(h), SLOT_LENGTH * w.min(h)),
            (" has a ring of {} mm around its slot", ring(pad, (w, h)), RING_MM),
        ],
        _ => vec![(" is {} mm wide", pad.w.min(pad.h), SURFACE_PAD_MM)],
    };
    let (what, is, must) = all.into_iter().find(|(_, is, must)| *is < must - EPS_MM)?;
    Some((what.replace("{}", &short(is)), is, must))
}

/// Copper around the hole of a pad where there is least. Hole and pad share their
/// middle and their axes.
pub fn ring(pad: &Pad, (w, h): (f64, f64)) -> f64 {
    let short = pad.w.min(pad.h);
    let corner = match pad.shape {
        PadShape::Rect => 0.0,
        PadShape::RoundRect => 0.25 * short,
        PadShape::Oval | PadShape::Circle => 0.5 * short,
    };
    // From the end of the slot's axis to the rim of the pad.
    let r = w.min(h) / 2.0;
    let (x, y) = (w / 2.0 - r - (pad.w / 2.0 - corner), h / 2.0 - r - (pad.h / 2.0 - corner));
    let rim = corner - if x > 0.0 && y > 0.0 { x.hypot(y) } else { x.max(y) };
    rim - r
}

/// A place where copper of one net is narrower than a track may be.
#[derive(Clone, Copy, Debug)]
pub struct Neck {
    pub mm: f64,
    /// Where it is, straight across from rim to rim.
    pub rims: (Point, Point),
    /// From where to where it is as narrow as this.
    along: (Point, Point),
}

impl Neck {
    pub fn at(&self) -> Point {
        middle(self.rims.0, self.rims.1)
    }
}

/// All necks in the copper of one net on one layer, the narrowest first: lines from rim
/// to rim through the copper, shorter than a track is wide, that do not just cut a corner.
pub fn necks(s: &Scene, layer: Layer, net: NetId, copper: &[Polygon]) -> Vec<Neck> {
    let limit = s.d.board.rules.track_mm - 2.0 * NECK_MM;
    let own = s.copper[layer.index()].iter().filter(|c| c.net == Some(net));
    let slim: Vec<&Shape> = own.filter_map(|c| solid_width(s, c).filter(|(_, w)| *w < limit)).map(|(shape, _)| shape).collect();
    let mut found: Vec<Neck> = copper.iter().flat_map(|p| cuts(p, limit)).collect();
    // What is narrow as a whole is told as a whole.
    found.retain(|n| !slim.iter().any(|s| s.distance_to(n.at()) < NECK_MM));
    let about = |mm: f64| (mm / EPS_MM).round();
    let long = |n: &Neck| about(dist(n.along.0, n.along.1));
    found.sort_by(|a, b| {
        let same = about(a.mm).total_cmp(&about(b.mm)).then(long(b).total_cmp(&long(a)));
        same.then(a.at().0.total_cmp(&b.at().0)).then(a.at().1.total_cmp(&b.at().1))
    });
    let mut out: Vec<Neck> = Vec::new();
    for n in found {
        if !out.iter().any(|o| point_segment(n.at(), o.along.0, o.along.1) < SAME_NECK_MM) {
            out.push(n);
        }
    }
    out
}

/// The shape of a pad, a track or a via, and how wide it is where it is narrowest.
fn solid_width<'s>(s: &Scene, c: &'s Copper) -> Option<(&'s Shape, f64)> {
    let width = match c.what {
        What::Pad(part, i) => {
            let pad = &s.d.footprint(part).pads[i];
            pad.w.min(pad.h)
        }
        What::Track(i) => s.l.tracks[i].width_mm,
        What::Via(i) => s.l.vias[i].diameter_mm,
        What::Area(..) => return None,
    };
    match &c.form {
        Form::Solid(shape) => Some((shape, width)),
        Form::Area(_) => None,
    }
}

/// One side of a ring.
struct Side {
    ring: usize,
    from: Point,
    to: Point,
    /// Directions of the sides before and after it.
    before: Point,
    after: Point,
    /// Length of the ring up to here.
    start: f64,
}

/// Every line across a piece of copper, from side to side of its rim, that is shorter than
/// `limit` and has more of the copper on both sides than a corner or the rim of a pinhole.
pub fn cuts(p: &Polygon, limit: f64) -> Vec<Neck> {
    let rings: Vec<&Vec<Point>> = std::iter::once(&p.outer).chain(&p.holes).collect();
    let tiny: Vec<bool> = rings.iter().map(|r| is_pinhole(r, limit)).collect();
    let mut sides: Vec<Side> = Vec::new();
    let mut lengths: Vec<f64> = Vec::new();
    for (ring, r) in rings.iter().enumerate() {
        let n = r.len();
        let way = |i: usize| (r[(i + 1) % n].0 - r[i % n].0, r[(i + 1) % n].1 - r[i % n].1);
        let mut start = 0.0;
        for i in 0..n {
            sides.push(Side { ring, from: r[i], to: r[(i + 1) % n], before: way(i + n - 1), after: way(i + 1), start });
            start += way(i).0.hypot(way(i).1);
        }
        lengths.push(start);
    }
    let mut grid = Grid::new(2.0 * limit);
    let mut out = Vec::new();
    for b in &sides {
        let around = Rect::around([b.from, b.to]).expect("two points");
        for a in grid.near(&around.grown(limit)).into_iter().map(|i: usize| &sides[i]) {
            let (p, q) = closest(a.from, a.to, b.from, b.to);
            let mm = dist(p, q);
            if mm <= 0.0 || mm >= limit {
                continue;
            }
            let ends = side_by_side(a.from, a.to, b.from, b.to);
            // Along the rim from one end of the cut to the other. Around a corner and around
            // a strip that is no longer than wide the way is short.
            let way = |(p, q): (Point, Point)| {
                let way = (a.start + dist(a.from, p) - b.start - dist(b.from, q)).abs();
                way.min(lengths[a.ring] - way)
            };
            let small = match a.ring == b.ring {
                true => way(ends[0]).max(way(ends[1])) < 2.0 * limit + mm,
                false => tiny[a.ring] || tiny[b.ring],
            };
            if small {
                continue;
            }
            let (p, q) = (middle(ends[0].0, ends[1].0), middle(ends[0].1, ends[1].1));
            let along = (middle(ends[0].0, ends[0].1), middle(ends[1].0, ends[1].1));
            if a.inwards(p, (q.0 - p.0, q.1 - p.1)) && b.inwards(q, (p.0 - q.0, p.1 - q.1)) {
                out.push(Neck { mm, rims: (p, q), along });
            }
        }
        grid.insert(around);
    }
    out
}

/// Whether a hole in the copper is so small that nothing depends on what is beside it:
/// narrower than a track, and not more than five tracks are wide around.
fn is_pinhole(ring: &[Point], limit: f64) -> bool {
    let sides = || (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]));
    let rim: f64 = sides().map(|(a, b)| dist(a, b)).sum();
    let twice: f64 = sides().map(|(a, b)| a.0 * b.1 - a.1 * b.0).sum();
    // Four times the area over the rim is the width of a circle and of a square.
    rim < 5.0 * limit && 2.0 * twice.abs() < limit * rim
}

impl Side {
    /// Whether a step from the point `p` of this side leads into the copper, which is
    /// on the left.
    fn inwards(&self, p: Point, step: Point) -> bool {
        let left = |way: Point| way.0 * step.1 - way.1 * step.0 > 0.0;
        let own = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        // At a corner the other side has a say: at one that points outwards both
        // must agree, at one that points inwards either will do.
        let corner = |a: Point, b: Point| {
            let convex = a.0 * b.1 - a.1 * b.0 >= 0.0;
            if convex { left(a) && left(b) } else { left(a) || left(b) }
        };
        if p == self.from {
            corner(self.before, own)
        } else if p == self.to {
            corner(own, self.after)
        } else {
            left(own)
        }
    }
}

fn dist(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn middle(a: Point, b: Point) -> Point {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

/// The copper of one net on one layer as far as it carries: shrunk by half a track, less
/// what a neck may lack and the same again, so that whatever falls apart here is a neck.
/// What is narrow as a whole, and told as such, is taken as wide as it ought to be.
pub fn sturdy(s: &Scene, layer: Layer, net: NetId) -> Vec<Polygon> {
    let must = s.d.board.rules.track_mm;
    let by = must / 2.0 - 2.0 * NECK_MM;
    let own = s.copper[layer.index()].iter().filter(|c| c.net == Some(net));
    let whole = |c: &Copper| -> Polygon {
        match (&c.form, solid_width(s, c)) {
            (_, Some((shape, width))) => shape.grown((must - width).max(0.0) / 2.0).polygon(nihilo_geom::TOLERANCE_MM).into(),
            (Form::Area(a), None) => a.polygon.clone(),
            (Form::Solid(shape), None) => shape.polygon(nihilo_geom::TOLERANCE_MM).into(),
        }
    };
    nihilo_geom::grow(&union(&own.map(whole).collect::<Vec<_>>(), &[]), -by)
}
