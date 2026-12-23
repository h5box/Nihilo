//! Areas bounded by straight lines and circular arcs. Set operations keep both
//! exact, as CAD files need them: a corner stays a cylinder and does not become
//! a hundred facets.
//!
//! The work is done on fine polygons whose sides remember the line or circle
//! they came from; corners are then computed again from those.

use crate::region::{from_grid, to_grid};
use crate::{Point, Rect, cross, dot, length, sub};
use i_overlay::core::edge_data::{EdgeDataMerge, OverlayEdgeData};
use i_overlay::core::edge_overlay::{EdgeOverlay, InputEdge};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::ShapeType;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::segm::boolean::ShapeCountBoolean;
use nihilo_ir::Polygon;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// Largest distance between an arc and the chords that stand for it.
const CHORD: f64 = 0.0005;
/// Rings thinner than this are left over from surfaces that just touch.
const SLIVER: f64 = 0.004;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub centre: Point,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub from: Point,
    pub to: Point,
    /// For an arc its circle and whether it runs counter-clockwise.
    pub arc: Option<(Circle, bool)>,
}

pub type Ring = Vec<Edge>;

/// The outer ring runs counter-clockwise, holes run clockwise. A full circle is
/// two arcs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    pub outer: Ring,
    pub holes: Vec<Ring>,
}

impl Edge {
    /// Angle an arc covers, positive when counter-clockwise; 0 for a line.
    pub fn sweep(&self) -> f64 {
        let Some((c, ccw)) = self.arc else { return 0.0 };
        let angle = |p: Point| (p.1 - c.centre.1).atan2(p.0 - c.centre.0);
        let turn = (angle(self.to) - angle(self.from)).rem_euclid(TAU);
        if ccw { turn } else { turn - TAU }
    }

    /// Points along the edge without its end, on the curve, so close that the
    /// chords between them err by at most `error`.
    pub fn points(&self, error: f64) -> Vec<Point> {
        let Some((c, _)) = self.arc else { return vec![self.from] };
        let sweep = self.sweep();
        let steps = (sweep.abs() / chord_angle(c.radius, error)).ceil().max(1.0);
        let start = (self.from.1 - c.centre.1).atan2(self.from.0 - c.centre.0);
        let at = |k: usize| on(c, start + sweep * k as f64 / steps);
        std::iter::once(self.from).chain((1..steps as usize).map(at)).collect()
    }
}

impl Edge {
    fn bounds(&self) -> Rect {
        let turned = |k: i32| self.arc.map(|(c, ccw)| (on(c, f64::from(k) * PI / 2.0), c, ccw));
        let inside = |(p, c, ccw)| {
            let part = Edge { to: p, arc: Some((c, ccw)), ..*self }.sweep();
            (part.abs() < self.sweep().abs()).then_some(p)
        };
        let extremes = (0..4).filter_map(turned).filter_map(inside);
        Rect::around([self.from, self.to].into_iter().chain(extremes)).expect("two points at least")
    }
}

impl From<&Area> for Polygon {
    fn from(a: &Area) -> Polygon {
        a.polygon(crate::TOLERANCE_MM)
    }
}

impl Area {
    pub fn polygon(&self, error: f64) -> Polygon {
        let ring = |r: &Ring| r.iter().flat_map(|e| e.points(error)).collect();
        Polygon { outer: ring(&self.outer), holes: self.holes.iter().map(ring).collect() }
    }

    pub fn rings(&self) -> impl Iterator<Item = &Ring> {
        std::iter::once(&self.outer).chain(&self.holes)
    }

    pub fn size(&self) -> f64 {
        self.rings().map(ring_area).sum()
    }

    pub fn bounds(&self) -> Rect {
        let corners = self.outer.iter().map(Edge::bounds).flat_map(|r| [r.min, r.max]);
        Rect::around(corners).expect("an area has a rim")
    }
}

pub fn polygon(corners: &[Point]) -> Area {
    let n = corners.len();
    let edge = |i: usize| Edge { from: corners[i], to: corners[(i + 1) % n], arc: None };
    Area { outer: (0..n).map(edge).collect(), holes: Vec::new() }
}

pub fn circle(centre: Point, radius: f64) -> Area {
    let c = Circle { centre, radius };
    let (right, left) = ((centre.0 + radius, centre.1), (centre.0 - radius, centre.1));
    let half = |from, to| Edge { from, to, arc: Some((c, true)) };
    Area { outer: vec![half(right, left), half(left, right)], holes: Vec::new() }
}

/// Axis-parallel rectangle; `corner` is limited to half of the shorter side, so
/// that a large value gives a slot.
pub fn rounded_rect(min: Point, max: Point, corner: f64) -> Area {
    let r = corner.min((max.0 - min.0) / 2.0).min((max.1 - min.1) / 2.0).max(0.0);
    if r == 0.0 {
        return polygon(&[min, (max.0, min.1), max, (min.0, max.1)]);
    }
    let (x0, y0, x1, y1) = (min.0 + r, min.1 + r, max.0 - r, max.1 - r);
    let arc = |x, y, from, to| Edge { from, to, arc: Some((Circle { centre: (x, y), radius: r }, true)) };
    let line = |from, to| Edge { from, to, arc: None };
    let sides = [
        line((x0, min.1), (x1, min.1)),
        arc(x1, y0, (x1, min.1), (max.0, y0)),
        line((max.0, y0), (max.0, y1)),
        arc(x1, y1, (max.0, y1), (x1, max.1)),
        line((x1, max.1), (x0, max.1)),
        arc(x0, y1, (x0, max.1), (min.0, y1)),
        line((min.0, y1), (min.0, y0)),
        arc(x0, y0, (min.0, y0), (x0, min.1)),
    ];
    Area { outer: sides.into_iter().filter(|e| e.from != e.to).collect(), holes: Vec::new() }
}

pub fn union(a: &[Area], b: &[Area]) -> Vec<Area> {
    combine(a, b, OverlayRule::Union)
}
/// `a` without `b`.
pub fn subtract(a: &[Area], b: &[Area]) -> Vec<Area> {
    combine(a, b, OverlayRule::Difference)
}
pub fn intersect(a: &[Area], b: &[Area]) -> Vec<Area> {
    combine(a, b, OverlayRule::Intersect)
}

fn chord_angle(radius: f64, error: f64) -> f64 {
    2.0 * (1.0 - (error / radius).min(0.5)).acos()
}

fn on(c: Circle, angle: f64) -> Point {
    (c.centre.0 + c.radius * angle.cos(), c.centre.1 + c.radius * angle.sin())
}

fn ring_area(r: &Ring) -> f64 {
    let part = |e: &Edge| {
        let bow = e.arc.map_or(0.0, |(c, _)| c.radius * c.radius * (e.sweep() - e.sweep().sin()));
        (cross(e.from, e.to) + bow) / 2.0
    };
    r.iter().map(part).sum()
}

// ---------------------------------------------------------------------------

/// What a side lies on.
#[derive(Clone, Copy, Debug)]
enum Carrier {
    Line { through: Point, along: Point },
    Circle(Circle),
}

impl Carrier {
    fn of(e: &Edge) -> Carrier {
        match e.arc {
            Some((c, _)) => Carrier::Circle(c),
            None => {
                let d = sub(e.to, e.from);
                let l = length(d);
                Carrier::Line { through: e.from, along: (d.0 / l, d.1 / l) }
            }
        }
    }

    fn same(&self, o: &Carrier) -> bool {
        const NEAR: f64 = 1e-7;
        match (self, o) {
            (Carrier::Circle(a), Carrier::Circle(b)) => {
                length(sub(a.centre, b.centre)) < NEAR && (a.radius - b.radius).abs() < NEAR
            }
            (Carrier::Line { through: p, along: d }, Carrier::Line { through: q, along: e }) => {
                cross(*d, *e).abs() < 1e-9 && cross(sub(*q, *p), *d).abs() < NEAR
            }
            _ => false,
        }
    }

    /// Where the two meet, closest to `p`. `None` if they do not, or hardly.
    fn meet(&self, o: &Carrier, p: Point) -> Option<Point> {
        let closest = |a: Point, b: Point| if length(sub(a, p)) <= length(sub(b, p)) { a } else { b };
        match (self, o) {
            (Carrier::Line { through: a, along: d }, Carrier::Line { through: b, along: e }) => {
                let sine = cross(*d, *e);
                let t = cross(sub(*b, *a), *e) / sine;
                (sine.abs() > 1e-6).then_some((a.0 + t * d.0, a.1 + t * d.1))
            }
            (Carrier::Line { through: a, along: d }, Carrier::Circle(c)) => {
                let t = dot(sub(c.centre, *a), *d);
                let foot = (a.0 + t * d.0, a.1 + t * d.1);
                let h2 = c.radius * c.radius - dot(sub(foot, c.centre), sub(foot, c.centre));
                (h2 > 0.0).then(|| {
                    let h = h2.sqrt();
                    closest((foot.0 + h * d.0, foot.1 + h * d.1), (foot.0 - h * d.0, foot.1 - h * d.1))
                })
            }
            (Carrier::Circle(_), Carrier::Line { .. }) => o.meet(self, p),
            (Carrier::Circle(a), Carrier::Circle(b)) => {
                let between = sub(b.centre, a.centre);
                let d = length(between);
                let t = (d * d + a.radius * a.radius - b.radius * b.radius) / (2.0 * d);
                let h2 = a.radius * a.radius - t * t;
                (d > 0.0 && h2 > 0.0).then(|| {
                    let (u, h) = ((between.0 / d, between.1 / d), h2.sqrt());
                    let m = (a.centre.0 + t * u.0, a.centre.1 + t * u.1);
                    closest((m.0 - h * u.1, m.1 + h * u.0), (m.0 + h * u.1, m.1 - h * u.0))
                })
            }
        }
    }
}

/// Number of a [`Carrier`].
#[derive(Clone, Copy, PartialEq)]
struct Id(u32);

impl OverlayEdgeData for Id {
    type Store = ();
    fn merge(m: EdgeDataMerge<ShapeCountBoolean, Self>, _: &mut ()) -> Self {
        Id(m.lhs_data.0.min(m.rhs_data.0))
    }
}

fn combine(a: &[Area], b: &[Area], rule: OverlayRule) -> Vec<Area> {
    let mut carriers: Vec<Carrier> = Vec::new();
    let mut corners: HashMap<(i64, i64), Point> = HashMap::new();
    let mut overlay = EdgeOverlay::<i64, Id>::new(256);
    for (areas, side) in [(a, ShapeType::Subject), (b, ShapeType::Clip)] {
        for e in areas.iter().flat_map(Area::rings).flatten().filter(|e| e.from != e.to) {
            let c = Carrier::of(e);
            let id = carriers.iter().position(|o| o.same(&c)).unwrap_or_else(|| {
                carriers.push(c);
                carriers.len() - 1
            });
            let (from, to) = (to_grid(e.from), to_grid(e.to));
            corners.insert((from.x, from.y), e.from);
            corners.insert((to.x, to.y), e.to);
            let mut points = vec![from];
            if let Carrier::Circle(c) = carriers[id] {
                points.extend(chord_points(e, c).into_iter().map(to_grid));
            }
            points.push(to);
            let data = Id(id as u32);
            overlay.add_edges(points.windows(2).map(|w| InputEdge { a: w[0], b: w[1], data }), side);
        }
    }
    let ring = |sides: Vec<_>| -> Ring {
        let sides: Vec<(Point, Point, usize)> = sides;
        rebuild(&sides, &carriers, &corners)
    };
    let mut out = Vec::new();
    for shape in overlay.build_vector_shapes(rule, FillRule::NonZero) {
        let mut rings = shape.into_iter().map(|r| {
            ring(r.into_iter().map(|e| (from_grid(e.a), from_grid(e.b), e.data.0 as usize)).collect())
        });
        let outer = rings.next().unwrap_or_default();
        if !outer.is_empty() {
            out.push(Area { outer, holes: rings.filter(|r| !r.is_empty()).collect() });
        }
    }
    out
}

/// Points between the ends of an arc, at angles that depend on the circle only:
/// two arcs of one circle share them where they overlap.
fn chord_points(e: &Edge, c: Circle) -> Vec<Point> {
    let n = (TAU / chord_angle(c.radius, CHORD)).ceil().max(8.0);
    let start = (e.from.1 - c.centre.1).atan2(e.from.0 - c.centre.0) / TAU * n;
    let end = start + e.sweep() / TAU * n;
    let at = |k: i64| on(c, k as f64 / n * TAU);
    if e.sweep() > 0.0 {
        ((start + 1e-6).ceil() as i64..=(end - 1e-6).floor() as i64).map(at).collect()
    } else {
        ((end + 1e-6).ceil() as i64..=(start - 1e-6).floor() as i64).rev().map(at).collect()
    }
}

/// Joins sides on the same carrier and computes the corners between them.
fn rebuild(sides: &[(Point, Point, usize)], carriers: &[Carrier], corners: &HashMap<(i64, i64), Point>) -> Ring {
    let n = sides.len();
    let around: f64 = sides.iter().map(|(a, b, _)| length(sub(*b, *a))).sum();
    let area: f64 = sides.iter().map(|(a, b, _)| cross(*a, *b)).sum::<f64>() / 2.0;
    if area.abs() < around / 2.0 * SLIVER {
        return Vec::new();
    }
    // First sides of the joined edges.
    let starts: Vec<usize> = (0..n).filter(|i| sides[*i].2 != sides[(i + n - 1) % n].2).collect();
    if let (true, Carrier::Circle(c)) = (starts.is_empty(), carriers[sides[0].2]) {
        let whole = circle(c.centre, c.radius).outer;
        let back = |e: &Edge| Edge { from: e.to, to: e.from, arc: Some((c, false)) };
        return if area > 0.0 { whole } else { whole.iter().rev().map(back).collect() };
    }
    let corner = |i: usize| -> Point {
        let (before, (p, _, after)) = (sides[(i + n - 1) % n].2, sides[i]);
        let key = to_grid(p);
        if let Some(original) = corners.get(&(key.x, key.y)) {
            return *original;
        }
        let exact = carriers[before].meet(&carriers[after], p);
        exact.filter(|q| length(sub(*q, p)) < 0.05).unwrap_or(p)
    };
    let points: Vec<Point> = starts.iter().map(|i| corner(*i)).collect();
    let edge = |k: usize| {
        let (first, second, carrier) = sides[starts[k]];
        let arc = match carriers[carrier] {
            Carrier::Line { .. } => None,
            Carrier::Circle(c) => Some((c, cross(sub(first, c.centre), sub(second, c.centre)) > 0.0)),
        };
        Edge { from: points[k], to: points[(k + 1) % points.len()], arc }
    };
    (0..starts.len()).map(edge).filter(|e| length(sub(e.to, e.from)) > 1e-6 || e.sweep().abs() > PI).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    fn size(a: &[Area]) -> f64 {
        a.iter().map(Area::size).sum()
    }
    fn arcs(r: &Ring) -> usize {
        r.iter().filter(|e| e.arc.is_some()).count()
    }
    fn closed(a: &Area) {
        for r in a.rings() {
            for (i, e) in r.iter().enumerate() {
                assert_eq!(e.to, r[(i + 1) % r.len()].from);
                if let Some((c, _)) = e.arc {
                    assert!((length(sub(e.from, c.centre)) - c.radius).abs() < 1e-6, "{e:?}");
                }
            }
        }
    }

    #[test]
    fn areas_of_basic_shapes() {
        assert!((circle((3.0, 4.0), 2.0).size() - 4.0 * PI).abs() < 1e-12);
        assert_eq!(circle((3.0, 4.0), 2.0).bounds(), Rect { min: (1.0, 2.0), max: (5.0, 6.0) });
        let r = rounded_rect((0.0, 0.0), (10.0, 6.0), 1.5);
        assert_eq!(r.bounds(), Rect { min: (0.0, 0.0), max: (10.0, 6.0) });
        assert!((r.size() - (60.0 - (4.0 - PI) * 2.25)).abs() < 1e-12);
        let slot = rounded_rect((0.0, 0.0), (10.0, 2.0), 9.0);
        assert_eq!(slot.outer.len(), 6);
        assert!((slot.size() - (16.0 + PI)).abs() < 1e-12);
        let p = slot.polygon(0.001);
        assert!((crate::area(&[p]) - slot.size()).abs() < 0.01);
    }

    #[test]
    fn a_lens_and_its_circles() {
        let (a, b) = ([circle((0.0, 0.0), 1.0)], [circle((1.0, 0.0), 1.0)]);
        let lens = 2.0 * PI / 3.0 - 3f64.sqrt() / 2.0;
        let both = intersect(&a, &b);
        assert_eq!((both.len(), both[0].outer.len()), (1, 2));
        assert!((size(&both) - lens).abs() < 1e-9);
        let tip = both[0].outer[0].from;
        assert!((tip.0 - 0.5).abs() < 1e-12 && (tip.1.abs() - 0.75f64.sqrt()).abs() < 1e-12, "{tip:?}");
        assert!((size(&union(&a, &b)) - (2.0 * PI - lens)).abs() < 1e-9);
        assert!((size(&subtract(&a, &b)) - (PI - lens)).abs() < 1e-9);
        // A circle combined with itself stays one.
        assert_eq!(union(&a, &a)[0].outer.len(), 2);
        assert!((size(&union(&a, &a)) - PI).abs() < 1e-12);
        assert!(subtract(&a, &a).is_empty());
    }

    #[test]
    fn a_box_keeps_its_cylinders() {
        let outer = [rounded_rect((0.0, 0.0), (50.0, 40.0), 3.0)];
        let ring = subtract(&outer, &[rounded_rect((2.0, 2.0), (48.0, 38.0), 1.0)]);
        assert_eq!((ring[0].outer.len(), arcs(&ring[0].outer)), (8, 4));
        assert_eq!((ring[0].holes.len(), arcs(&ring[0].holes[0])), (1, 4));
        // A post that grows out of two walls, with a hole through it.
        let post = union(&ring, &[circle((3.5, 3.5), 2.8)]);
        let post = subtract(&post, &[circle((3.5, 3.5), 1.0)]);
        assert_eq!(post.len(), 1);
        assert_eq!(post[0].holes.len(), 2);
        closed(&post[0]);
        // The same slit on a straight wall and through a round corner.
        let slit = subtract(&ring, &[polygon(&[(-1.0, 1.0), (9.0, 1.0), (9.0, 1.5), (-1.0, 1.5)])]);
        closed(&slit[0]);
        assert_eq!(arcs(&slit[0].outer), 5);
    }

    #[test]
    fn areas_add_up() {
        let mut r = Random::new(9);
        let mut exact = 0;
        for _ in 0..200 {
            let mut some = |n: u64| -> Vec<Area> {
                let one = |r: &mut Random| {
                    let p = (r.within(0.0, 10.0), r.within(0.0, 10.0));
                    if r.below(2) == 0 {
                        circle(p, r.within(0.2, 3.0))
                    } else {
                        rounded_rect(p, (p.0 + r.within(0.3, 5.0), p.1 + r.within(0.3, 5.0)), r.within(0.0, 1.0))
                    }
                };
                let all: Vec<Area> = (0..n).map(|_| one(&mut r)).collect();
                union(&all, &[])
            };
            let (a, b) = (some(4), some(4));
            let (either, both) = (union(&a, &b), intersect(&a, &b));
            let parts = size(&subtract(&a, &b)) + size(&subtract(&b, &a)) + size(&both);
            // Off by more only where a sliver was dropped.
            let off = (size(&either) - parts).abs().max((size(&a) + size(&b) - size(&both) - size(&either)).abs());
            assert!(off < 0.02, "{off}");
            exact += u32::from(off < 1e-6);
            either.iter().chain(&both).for_each(closed);
            let flat: Vec<Polygon> = either.iter().map(Polygon::from).collect();
            assert!((crate::area(&flat) - size(&either)).abs() < 0.2);
        }
        assert!(exact > 190, "{exact}");
    }
}
