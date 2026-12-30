//! What an ordinary printer with a 0.4 mm nozzle makes without support.

use crate::device::{foot, show};
use crate::{Mesh, Solid};
use nihilo_geom::exact::{self, Area, circle, polygon};
use nihilo_geom::{Point, Rect, bounds, contains, edges, grow, subtract};
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;

/// Thinnest wall: two passes of the nozzle.
pub use nihilo_geom::place::WALL_MM;
/// Longest way across nothing from one support to the other.
pub const BRIDGE_MM: f64 = 10.0;
/// Height of a printed layer. At 45 degrees each reaches out this far over the
/// one before.
pub use nihilo_geom::plunger::STEP_MM;
/// The same for a printer that is set to coarse layers.
pub const COARSE_MM: f64 = 0.3;
/// Height in which [`narrow`] gets from the wide hole to the narrow one.
pub const NARROWING_MM: f64 = 3.0 * COARSE_MM;

/// Rounding of curves and corners in the polygons compared here.
const SLACK_MM: f64 = 0.02;

/// Radius of a disc that has to get everywhere: as wide as the thinnest wall. It does
/// not fill corners, but down to half a right angle those are no thin walls: the nozzle
/// rounds them off. So far from the middle of the disc is the tip of such a corner.
pub const DISC_MM: f64 = WALL_MM / 2.0 - SLACK_MM;
pub const CORNER_MM: f64 = DISC_MM / 0.382_683;

/// How far a piece lies, at most, from the outline of the places where the middle of
/// the disc can be.
pub fn farthest(piece: &Polygon, core: &[Polygon]) -> f64 {
    let gap = |q: Point| edges(core).map(|(s, t)| foot(q, s, t)).map(|f| (f.0 - q.0).hypot_(f.1 - q.1)).fold(f64::INFINITY, f64::min);
    edges(std::slice::from_ref(piece)).map(|(s, t)| gap(s).max(gap(((s.0 + t.0) / 2.0, (s.1 + t.1) / 2.0)))).fold(0.0, f64::max)
}

/// Which side lies on the printer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bed {
    Lowest,
    Highest,
}

/// The same in words, for a part by its name: the files show all of them as they are
/// mounted.
pub fn how_to_print(name: &str) -> &'static str {
    match name {
        n if n == "lid" || n == "jig-clamp" || n.starts_with("lid-door") => "turned over",
        n if n.starts_with("button-") => "standing on the end that touches the button",
        "stand" => "on its wide flat face, the slot up",
        _ => "as it lies in the file",
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// It falls apart into this many pieces.
    Pieces(usize),
    /// It only touches itself.
    Touch,
    /// Thinner than [`WALL_MM`].
    Thin,
    /// Hangs in the air with nothing on both sides to span to.
    Overhang,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fault {
    pub kind: Kind,
    pub at: [f64; 3],
}

impl Fault {
    /// The sentence for a diagnostic about the solid `name`.
    pub fn about(&self, name: &str) -> String {
        let at = show((self.at[0], self.at[1]));
        match self.kind {
            Kind::Pieces(n) => format!("the {name} falls apart into {n} pieces"),
            Kind::Touch => format!("the {name} only touches itself at {at}"),
            Kind::Thin => format!("the {name} is thinner than {WALL_MM} mm at {at}"),
            Kind::Overhang => format!("the {name} hangs in the air at {at} while it is printed"),
        }
    }
}

/// Whether a printer can make the solid; if not, the first reason.
pub fn fault(s: &Solid, bed: Bed) -> Option<Fault> {
    let (low, _) = s.bounds()?;
    let b = s.boundary();
    if let Some(at) = b.flaw() {
        return Some(Fault { kind: Kind::Touch, at });
    }
    if b.shells().len() != 1 {
        return Some(Fault { kind: Kind::Pieces(b.shells().len()), at: low });
    }
    if !Mesh::from(&b).is_closed() {
        return Some(Fault { kind: Kind::Touch, at: low });
    }
    let layers: Vec<(f64, f64, Vec<Polygon>)> = s.layers().iter().map(|l| (l.from, l.to, polygons(&l.area))).collect();
    let touch = layers
        .iter()
        .find_map(|(from, to, a)| closest(a.iter().flat_map(rings), SLACK_MM).map(middle).map(|p| [p.0, p.1, (from + to) / 2.0]));
    if let Some(at) = touch {
        return Some(Fault { kind: Kind::Touch, at });
    }
    let thin = layers.iter().find_map(|(from, to, a)| thin(a).map(|p| [p.0, p.1, (from + to) / 2.0]));
    if let Some(at) = thin.or_else(|| shallow(&layers)) {
        return Some(Fault { kind: Kind::Thin, at });
    }
    let hanging = layers.iter().find_map(|(from, to, above)| {
        // What was printed one layer before; on the bed itself nothing hangs.
        let (z, before) = match bed {
            Bed::Lowest => (*from, from - STEP_MM + 1e-6),
            Bed::Highest => (*to, to + STEP_MM - 1e-6),
        };
        let below = layers.iter().find(|l| l.0 < before && before < l.1)?;
        overhang(&below.2, above, STEP_MM).map(|p| [p.0, p.1, z])
    });
    hanging.map(|at| Fault { kind: Kind::Overhang, at })
}

/// Goes on upwards from a wide round hole with a narrow one. Printed over nothing,
/// a ring would hang from its outer rim only. So the first strands leave a slot
/// open and run beside it, the next ones run across, the third cut the corners,
/// and the round hole follows on top of those. What is printed on its upper side goes from a higher z to a lower one.
pub fn narrow(s: &mut Solid, centre: Point, wide: f64, narrow: f64, z: (f64, f64)) {
    // Just wide enough that the corners stay within a step of the round hole.
    let w = narrow + 0.05;
    let at = |x: f64, y: f64| (centre.0 + x, centre.1 + y);
    let rect = |x: f64, y: f64| polygon(&[at(-x, -y), at(x, -y), at(x, y), at(-x, y)]);
    let v = w * std::f64::consts::FRAC_PI_8.tan_();
    let octagon = [(w, -v), (w, v), (v, w), (-v, w), (-w, v), (-w, -v), (-v, -w), (v, -w)].map(|(x, y)| at(x, y));
    let up = (z.1 - z.0).signum();
    let mut cut = |a: f64, b: f64, open: &[Area]| s.cut(a.min(b), a.max(b), open);
    let slot = exact::intersect(&[circle(centre, wide)], &[rect(w, wide + 1.0)]);
    for (k, open) in [slot, vec![rect(w, w)], vec![polygon(&octagon)]].iter().enumerate() {
        let from = z.0 + up * COARSE_MM * k as f64;
        cut(from, from + up * COARSE_MM, open);
    }
    cut(z.0 + up * NARROWING_MM, z.1, &[circle(centre, narrow)]);
}

fn polygons(a: &[Area]) -> Vec<Polygon> {
    a.iter().map(|a| a.polygon(0.005)).collect()
}

/// A point of the largest piece, unless all are crumbs.
fn somewhere(a: &[Polygon]) -> Option<Point> {
    let size = |p: &&Polygon| nihilo_geom::area(std::slice::from_ref(*p));
    let largest = a.iter().filter(|p| size(p) > SLACK_MM * SLACK_MM).max_by(|a, b| size(a).total_cmp(&size(b)))?;
    let n = largest.outer.len() as f64;
    let sum = largest.outer.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    Some((sum.0 / n, sum.1 / n))
}

/// Where a disc as wide as the thinnest wall does not fit in, or does not get
/// through from one part of the area to another.
pub fn thin(a: &[Polygon]) -> Option<Point> {
    let core = grow(a, -DISC_MM);
    let rest = subtract(a, &grow(&core, DISC_MM + SLACK_MM / 2.0));
    // A thin neck parts the core, a thin web between two holes makes them one.
    let holes = |a: &[Polygon]| a.iter().map(|p| p.holes.len()).sum::<usize>();
    let rest: Vec<Polygon> = rest.into_iter().filter(|p| farthest(p, &core) > CORNER_MM).collect();
    somewhere(&rest).or_else(|| {
        let whole = core.len() == a.len() && holes(&core) == holes(a);
        let narrowest = |a: &[Polygon]| closest(a.iter().flat_map(rings), WALL_MM).map(middle);
        if whole { None } else { narrowest(a).or(narrowest(&core)) }
    })
}

fn middle((p, q): (Point, Point)) -> Point {
    ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0)
}

fn rings(p: &Polygon) -> impl Iterator<Item = &Vec<Point>> {
    std::iter::once(&p.outer).chain(&p.holes)
}

/// Where two rings are closest to each other, if that is closer than `limit`.
pub fn closest<'a>(rings: impl Iterator<Item = &'a Vec<Point>>, limit: f64) -> Option<(Point, Point)> {
    let rings: Vec<(Rect, &Vec<Point>)> = rings.filter_map(|r| Some((Rect::around(r.iter().copied())?, r))).collect();
    let sides = |r: &'a Vec<Point>| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()]));
    let mut best = (limit, None);
    for (i, (around, a)) in rings.iter().enumerate() {
        for (_, b) in rings[i + 1..].iter().filter(|(o, _)| around.grown(limit).touches(o)) {
            for (corners, others) in [(a, b), (b, a)] {
                for p in corners.iter() {
                    for (s, t) in sides(others) {
                        let q = foot(*p, s, t);
                        let d = (p.0 - q.0).hypot_(p.1 - q.1);
                        if d < best.0 {
                            best = (d, Some((*p, q)));
                        }
                    }
                }
            }
        }
    }
    best.1
}

/// Where the solid is too thin from its lower to its upper face.
fn shallow(layers: &[(f64, f64, Vec<Polygon>)]) -> Option<[f64; 3]> {
    let none = Vec::new();
    for (i, (from, _, area)) in layers.iter().enumerate() {
        let below = if i > 0 { &layers[i - 1].2 } else { &none };
        let mut standing = grow(&subtract(area, below), -SLACK_MM);
        for (j, (_, to, _)) in layers.iter().enumerate().skip(i) {
            if to - from >= WALL_MM - 1e-6 || standing.is_empty() {
                break;
            }
            let above = layers.get(j + 1).map_or(&none, |l| &l.2);
            if let Some(p) = somewhere(&grow(&subtract(&standing, above), -SLACK_MM)) {
                return Some([p.0, p.1, (from + to) / 2.0]);
            }
            standing = nihilo_geom::intersect(&standing, above);
        }
    }
    None
}

/// Where a layer reaches out over the one before by more than `reach` and does
/// not span from one side to another either.
fn overhang(below: &[Polygon], above: &[Polygon], reach: f64) -> Option<Point> {
    let far = subtract(above, &grow(below, reach + SLACK_MM));
    let (open, held) = (subtract(above, below), nihilo_geom::intersect(above, below));
    far.iter().filter(|p| somewhere(std::slice::from_ref(p)).is_some()).find_map(|p| {
        let bridged = |quarter: i32| spans(p, &open, &held, f64::from(quarter) * 45.0);
        if (0..4).any(bridged) { None } else { somewhere(std::slice::from_ref(p)) }
    })
}

/// Whether straight strands in one direction carry the piece: each runs from
/// what holds it on one side to what holds it on the other.
fn spans(piece: &Polygon, open: &[Polygon], held: &[Polygon], degrees: f64) -> bool {
    const PITCH: f64 = 0.1;
    let (s, c) = nihilo_ir::sin_cos_deg(-degrees);
    let turn = |p: &Point| (c * p.0 - s * p.1, s * p.0 + c * p.1);
    let turned = |a: &[Polygon]| -> Vec<Polygon> {
        let ring = |r: &Vec<Point>| r.iter().map(turn).collect();
        a.iter().map(|p| Polygon { outer: ring(&p.outer), holes: p.holes.iter().map(ring).collect() }).collect()
    };
    let (piece, open, held) = (turned(std::slice::from_ref(piece)), turned(open), turned(held));
    let Some(box_) = bounds(&piece) else { return true };
    let count = ((box_.max.1 - box_.min.1) / PITCH).ceil().max(1.0);
    (0..count as usize).all(|k| {
        let y = box_.min.1 + (box_.max.1 - box_.min.1) * (k as f64 + 0.5) / count;
        let strands = crossings(&open, y);
        crossings(&piece, y).iter().all(|(a, b)| {
            let middle = (a + b) / 2.0;
            strands.iter().find(|(from, to)| *from <= middle && middle <= *to).is_some_and(|(from, to)| {
                let anchored = |x: f64| contains(&held, (x, y));
                to - from <= BRIDGE_MM + SLACK_MM && anchored(from - SLACK_MM) && anchored(to + SLACK_MM)
            })
        })
    })
}

/// The pieces of a horizontal line inside the polygons.
fn crossings(a: &[Polygon], y: f64) -> Vec<(f64, f64)> {
    let hits = edges(a).filter(|(p, q)| (p.1 > y) != (q.1 > y));
    let mut x: Vec<f64> = hits.map(|(p, q)| p.0 + (y - p.1) / (q.1 - p.1) * (q.0 - p.0)).collect();
    x.sort_by(f64::total_cmp);
    x.as_chunks().0.iter().map(|[from, to]| (*from, *to)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::exact::{circle, polygon, rounded_rect, subtract};

    fn block(x0: f64, y0: f64, x1: f64, y1: f64) -> Area {
        polygon(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    }

    fn tray() -> Solid {
        let mut s = Solid::new("tray", "");
        let outer = rounded_rect((0.0, 0.0), (40.0, 30.0), 3.0);
        s.add(0.0, 2.0, std::slice::from_ref(&outer));
        s.add(2.0, 10.0, &subtract(&[outer], &[rounded_rect((2.0, 2.0), (38.0, 28.0), 1.0)]));
        s
    }

    fn kind(s: &Solid, bed: Bed) -> Option<Kind> {
        fault(s, bed).map(|f| f.kind)
    }

    #[test]
    fn a_tray_prints_on_its_floor_only() {
        assert_eq!(fault(&tray(), Bed::Lowest), None);
        assert_eq!(kind(&tray(), Bed::Highest), Some(Kind::Overhang));
    }

    #[test]
    fn walls() {
        for (width, good) in [(0.85, true), (0.7, false)] {
            let mut s = tray();
            s.add(2.0, 8.0, &[block(20.0, 1.0, 20.0 + width, 29.0)]);
            assert_eq!(kind(&s, Bed::Lowest), (!good).then_some(Kind::Thin), "{width}");
            // The web between two holes.
            let mut s = tray();
            s.cut(0.0, 2.0, &[circle((15.0, 15.0), 3.0), circle((21.0 + width, 15.0), 3.0)]);
            assert_eq!(kind(&s, Bed::Lowest), (!good).then_some(Kind::Thin), "{width}");
            // A floor with a pocket from above.
            let mut s = tray();
            s.cut(width, 2.0, &[circle((15.0, 15.0), 3.0)]);
            assert_eq!(kind(&s, Bed::Lowest), (!good).then_some(Kind::Thin), "{width}");
        }
        let mut s = tray();
        s.add(12.0, 14.0, &[block(5.0, 5.0, 9.0, 9.0)]);
        assert_eq!(kind(&s, Bed::Lowest), Some(Kind::Pieces(2)));
        // A post that touches the wall in one point.
        for (x, y) in [(3.5, 15.0), (36.5, 15.0), (20.0, 3.5), (20.0, 26.5)] {
            let mut s = tray();
            s.add(2.0, 8.0, &[circle((x, y), 1.5)]);
            assert_eq!(kind(&s, Bed::Lowest), Some(Kind::Touch), "{x} {y}");
        }
    }

    #[test]
    fn bridges() {
        for (width, good) in [(9.9, true), (10.2, false)] {
            let mut s = tray();
            s.cut(3.0, 6.0, &[block(10.0, -1.0, 10.0 + width, 3.0)]);
            assert_eq!(kind(&s, Bed::Lowest), (!good).then_some(Kind::Overhang), "{width}");
        }
        // A shelf hangs in the air however short it is, unless it grows out
        // slowly.
        let mut s = tray();
        s.add(5.0, 6.0, &[block(1.0, 10.0, 2.5, 20.0)]);
        assert_eq!(kind(&s, Bed::Lowest), Some(Kind::Overhang));
        for k in 0..3 {
            let z = 4.4 + 0.2 * f64::from(k);
            s.add(z, 6.0, &[block(1.0, 10.0, 2.0 + 0.2 * f64::from(k), 20.0)]);
        }
        assert_eq!(fault(&s, Bed::Lowest), None);
    }

    /// The seat of a screw head seen from below: a ring with nothing under it
    /// hangs, strands laid crosswise do not.
    #[test]
    fn a_seat_for_a_screw() {
        let plate = || {
            let mut s = Solid::new("plate", "");
            s.add(0.0, 5.0, &[block(-6.0, -6.0, 6.0, 6.0)]);
            s.cut(0.0, 1.5, &[circle((0.0, 0.0), 2.6)]);
            s
        };
        let mut plain = plate();
        plain.cut(1.5, 5.0, &[circle((0.0, 0.0), 1.45)]);
        assert_eq!(kind(&plain, Bed::Lowest), Some(Kind::Overhang));
        let mut stepped = plate();
        super::narrow(&mut stepped, (0.0, 0.0), 2.6, 1.45, (1.5, 5.0));
        assert_eq!(fault(&stepped, Bed::Lowest), None);
    }
}
