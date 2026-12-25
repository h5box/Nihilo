use crate::{Point, Rect, cross, point_segment, segments, sub};
use nihilo_ir::math::Exact as _;
use nihilo_ir::sin_cos_deg;
use std::f64::consts::{PI, TAU};

/// A point, a segment or a convex polygon, grown by a radius. Every pad, track,
/// via and drill is one of these, which makes the gaps between them exact.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// Counter-clockwise, without repeated points.
    core: Vec<Point>,
    radius: f64,
}

impl Shape {
    pub fn disc(centre: Point, diameter: f64) -> Shape {
        Shape { core: vec![centre], radius: diameter / 2.0 }
    }

    /// A line with round ends.
    pub fn stroke(from: Point, to: Point, width: f64) -> Shape {
        let core = if from == to { vec![from] } else { vec![from, to] };
        Shape { core, radius: width / 2.0 }
    }

    /// A rectangle turned counter-clockwise by `rot_deg`, its corners rounded by
    /// `corner`. With the largest possible `corner` it is a slot or a disc.
    pub fn rect(centre: Point, size: (f64, f64), rot_deg: f64, corner: f64) -> Shape {
        let corner = corner.min(size.0 / 2.0).min(size.1 / 2.0).max(0.0);
        let (x, y) = (size.0 / 2.0 - corner, size.1 / 2.0 - corner);
        let (s, c) = sin_cos_deg(rot_deg);
        let mut core = Vec::with_capacity(4);
        for (px, py) in [(-x, -y), (x, -y), (x, y), (-x, y)] {
            let p = (centre.0 + c * px - s * py, centre.1 + s * px + c * py);
            if !core.contains(&p) {
                core.push(p);
            }
        }
        Shape { core, radius: corner }
    }

    /// A convex polygon whose corners run counter-clockwise, none of them twice.
    pub fn convex(core: Vec<Point>) -> Shape {
        Shape { core, radius: 0.0 }
    }

    pub fn grown(&self, by: f64) -> Shape {
        Shape { core: self.core.clone(), radius: self.radius + by }
    }

    pub fn bounds(&self) -> Rect {
        Rect::around(self.core.iter().copied()).expect("a shape has at least one point").grown(self.radius)
    }

    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        // One point is an edge of no length; two points have one edge, not two.
        let n = self.core.len();
        (0..if n == 2 { 1 } else { n }).map(move |i| (self.core[i], self.core[(i + 1) % n]))
    }

    fn core_contains(&self, p: Point) -> bool {
        self.core.len() > 2 && self.edges().all(|(a, b)| cross(sub(b, a), sub(p, a)) >= 0.0)
    }

    /// Gap between the shape and a point, 0 inside.
    pub fn distance_to(&self, p: Point) -> f64 {
        if self.core_contains(p) {
            return 0.0;
        }
        let d = self.edges().map(|(a, b)| point_segment(p, a, b)).fold(f64::INFINITY, f64::min);
        (d - self.radius).max(0.0)
    }

    /// Gap between the shape and the segment `a`-`b`.
    pub fn distance_to_segment(&self, a: Point, b: Point) -> f64 {
        if self.core_contains(a) || self.core_contains(b) {
            return 0.0;
        }
        let gap = |(p, q): (Point, Point)| if p == q { point_segment(p, a, b) } else { segments(p, q, a, b) };
        let d = self.edges().map(gap).fold(f64::INFINITY, f64::min);
        (d - self.radius).max(0.0)
    }

    /// Gap between two shapes, 0 where they touch or overlap.
    pub fn distance(&self, other: &Shape) -> f64 {
        if other.core.iter().any(|p| self.core_contains(*p)) || self.core.iter().any(|p| other.core_contains(*p)) {
            return 0.0;
        }
        let mut d = f64::INFINITY;
        for (a, b) in self.edges() {
            for (c, e) in other.edges() {
                let gap = if a == b { point_segment(a, c, e) } else { segments(a, b, c, e) };
                d = d.min(gap);
            }
        }
        (d - self.radius - other.radius).max(0.0)
    }

    /// Ends of the shortest line from this shape to another; `None` where they
    /// touch or overlap.
    pub fn closest(&self, other: &Shape) -> Option<(Point, Point)> {
        if self.distance(other) == 0.0 {
            return None;
        }
        // Two convex cores apart are closest at a corner of one of them.
        let from = self.core.iter().flat_map(|p| other.edges().map(|e| (*p, foot(*p, e))));
        let to = other.core.iter().flat_map(|q| self.edges().map(|e| (foot(*q, e), *q)));
        let length = |(p, q): &(Point, Point)| crate::length((q.0 - p.0, q.1 - p.1));
        let line = from.chain(to).min_by(|a, b| length(a).total_cmp(&length(b)))?;
        let ((p, q), whole) = (line, length(&line));
        let at = |t: f64| (p.0 + t / whole * (q.0 - p.0), p.1 + t / whole * (q.1 - p.1));
        Some((at(self.radius), at(whole - other.radius)))
    }

    /// The line around it, counter-clockwise, as straight pieces and arcs of at most half
    /// a turn.
    pub fn ring(&self) -> Vec<Bow> {
        let (n, r) = (self.core.len(), self.radius);
        if let [m] = self.core[..] {
            let (left, right) = ((m.0 - r, m.1), (m.0 + r, m.1));
            return vec![Bow { from: right, to: left, centre: Some(m) }, Bow { from: left, to: right, centre: Some(m) }];
        }
        let mut out = Vec::new();
        for i in 0..n {
            let (a, b, c) = (self.core[i], self.core[(i + 1) % n], self.core[(i + 2) % n]);
            let beside = |a: Point, b: Point, p: Point| {
                let (way, length) = (sub(b, a), crate::length((b.0 - a.0, b.1 - a.1)));
                (p.0 + r * way.1 / length, p.1 - r * way.0 / length)
            };
            let to = beside(a, b, b);
            out.push(Bow { from: beside(a, b, a), to, centre: None });
            if r > 0.0 {
                out.push(Bow { from: to, to: beside(b, c, b), centre: Some(b) });
            }
        }
        out
    }

    /// A polygon that covers the shape and is nowhere more than `error` larger.
    pub fn polygon(&self, error: f64) -> Vec<Point> {
        let n = self.core.len();
        if self.radius <= 0.0 {
            return self.core.clone();
        }
        // Direction in which the outside of the edge a-b lies.
        let outward = |a: Point, b: Point| (-(b.0 - a.0)).atan2_(b.1 - a.1);
        let mut out = Vec::new();
        for i in 0..n {
            let (before, p, after) = (self.core[(i + n - 1) % n], self.core[i], self.core[(i + 1) % n]);
            let (start, sweep) = match n {
                1 => (0.0, TAU),
                2 => (outward(before, p), PI),
                _ => (outward(before, p), (outward(p, after) - outward(before, p)).rem_euclid(TAU)),
            };
            // The arc is replaced by tangents, whose corners lie outside it.
            let widest = 2.0 * (self.radius / (self.radius + error)).acos_();
            let steps = (sweep / widest).ceil().max(1.0);
            let half = sweep / steps / 2.0;
            let far = self.radius / half.cos_();
            for k in 0..steps as usize {
                let (s, c) = (start + (2 * k + 1) as f64 * half).sin_cos_();
                out.push((p.0 + far * c, p.1 + far * s));
            }
        }
        out
    }
}

/// A piece of an outline: straight, or an arc counter-clockwise about a centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bow {
    pub from: Point,
    pub to: Point,
    pub centre: Option<Point>,
}

impl Bow {
    /// The middle of an arc.
    pub fn middle(&self) -> Option<Point> {
        let m = self.centre?;
        let ((x, y), (u, v)) = (sub(self.from, m), sub(self.to, m));
        let r = crate::length((x, y));
        // Half of the angle, counted from where it begins.
        let half = cross((x, y), (u, v)).atan2_(x * u + y * v).rem_euclid(TAU) / 2.0;
        let angle = y.atan2_(x) + half;
        Some((m.0 + r * angle.cos_(), m.1 + r * angle.sin_()))
    }
}

/// The point of a segment that is closest to `p`.
fn foot(p: Point, (a, b): (Point, Point)) -> Point {
    let (way, to) = (sub(b, a), sub(p, a));
    let length2 = way.0 * way.0 + way.1 * way.1;
    let t = if length2 == 0.0 { 0.0 } else { ((to.0 * way.0 + to.1 * way.1) / length2).clamp(0.0, 1.0) };
    (a.0 + t * way.0, a.1 + t * way.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    fn some_shape(r: &mut Random) -> Shape {
        let p = (r.within(-3.0, 3.0), r.within(-3.0, 3.0));
        match r.below(3) {
            0 => Shape::disc(p, r.within(0.1, 2.0)),
            1 => Shape::stroke(p, (p.0 + r.within(-2.0, 2.0), p.1 + r.within(-2.0, 2.0)), r.within(0.1, 1.0)),
            _ => {
                let size = (r.within(0.2, 3.0), r.within(0.2, 3.0));
                Shape::rect(p, size, r.within(0.0, 360.0), r.within(0.0, 0.8))
            }
        }
    }

    #[test]
    fn known_gaps() {
        let pad = Shape::rect((0.0, 0.0), (2.0, 1.0), 0.0, 0.0);
        assert_eq!(pad.distance(&Shape::rect((3.0, 0.0), (2.0, 1.0), 0.0, 0.0)), 1.0);
        assert_eq!(pad.distance(&Shape::disc((0.0, 2.0), 1.0)), 1.0);
        assert_eq!(pad.distance(&Shape::disc((0.0, 0.0), 0.1)), 0.0);
        assert_eq!(Shape::disc((0.0, 0.0), 4.0).distance(&pad), 0.0);
        let slot = Shape::rect((0.0, 0.0), (3.0, 1.0), 90.0, 9.0);
        assert_eq!(slot.distance_to((0.0, 2.5)), 1.0);
        assert_eq!(slot.distance_to((1.5, 0.0)), 1.0);
        // Two strokes crossing far from their ends.
        let across = Shape::stroke((-5.0, 0.0), (5.0, 0.0), 0.2);
        assert_eq!(across.distance(&Shape::stroke((0.0, -5.0), (0.0, 5.0), 0.2)), 0.0);
        assert_eq!(slot.bounds(), Rect { min: (-0.5, -1.5), max: (0.5, 1.5) });
    }

    /// The ring closes, runs on the rim and once around: with its arcs taken as chords through
    /// their middle it has the area of a polygon inside the shape.
    #[test]
    fn rings_go_once_around() {
        let mut r = Random::new(5);
        for _ in 0..300 {
            let s = some_shape(&mut r);
            let ring = s.ring();
            let mut points = Vec::new();
            for (i, bow) in ring.iter().enumerate() {
                let next = ring[(i + 1) % ring.len()].from;
                assert!(crate::length((bow.to.0 - next.0, bow.to.1 - next.1)) < 1e-9, "{ring:?}");
                points.push(bow.from);
                points.extend(bow.middle());
            }
            for p in &points {
                assert!(s.distance_to(*p) < 1e-9 && s.grown(-1e-6).distance_to(*p) > 0.0, "{p:?} of {s:?}");
            }
            let area = |p: Vec<Point>| crate::area(&[p.into()]);
            let (inner, whole) = (area(points), area(s.polygon(1e-4)));
            assert!(inner <= whole && inner > 0.6 * whole, "{inner} of {whole}: {s:?}");
        }
    }

    /// What ends inside touches, also when it comes in through a corner, where no
    /// side is really crossed.
    #[test]
    fn in_through_a_corner() {
        let mut r = Random::new(3);
        for _ in 0..200 {
            let (w, h) = (r.within(0.3, 2.0), r.within(0.3, 2.0));
            let pad = Shape::rect((r.within(-9.0, 9.0), r.within(-9.0, 9.0)), (w, h), 0.0, 0.0);
            let corner = pad.bounds().min;
            let (inside, outside) = ((corner.0 + 0.01, corner.1 + 0.01), (corner.0 - 1.1, corner.1 - 1.1));
            assert_eq!(pad.distance_to_segment(outside, inside), 0.0);
            assert_eq!(pad.distance(&Shape::stroke(outside, inside, 0.0)), 0.0);
            assert_eq!(Shape::stroke(outside, inside, 0.0).distance(&pad), 0.0);
        }
    }

    /// The gap is what a search over both outlines finds.
    #[test]
    fn gaps_agree_with_a_search() {
        let mut r = Random::new(7);
        for _ in 0..300 {
            let (a, b) = (some_shape(&mut r), some_shape(&mut r));
            let d = a.distance(&b);
            assert!((d - b.distance(&a)).abs() < 1e-12);
            let (p, q) = ((r.within(-3.0, 3.0), r.within(-3.0, 3.0)), (r.within(-3.0, 3.0), r.within(-3.0, 3.0)));
            assert!((a.distance_to(p) - a.distance(&Shape::disc(p, 0.0))).abs() < 1e-12);
            assert!((a.distance_to_segment(p, q) - a.distance(&Shape::stroke(p, q, 0.0))).abs() < 1e-12);
            let (pa, pb) = (a.polygon(1e-4), b.polygon(1e-4));
            let sides = |p: &[Point]| -> Vec<(Point, Point)> { (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect() };
            let mut found = f64::INFINITY;
            for (p, q) in sides(&pa) {
                for (s, t) in sides(&pb) {
                    found = found.min(segments(p, q, s, t));
                }
            }
            if a.distance_to(pb[0]) == 0.0 || b.distance_to(pa[0]) == 0.0 {
                found = 0.0;
            }
            assert!(found <= d + 1e-9 && found >= d - 2.1e-4, "{a:?} {b:?}: {d} but {found}");
        }
    }

    /// The shortest line begins and ends on the rims and is as long as the gap.
    #[test]
    fn closest_points_lie_on_the_rims() {
        let mut r = Random::new(5);
        let mut apart = 0;
        for _ in 0..500 {
            let (a, b) = (some_shape(&mut r), some_shape(&mut r));
            let Some((p, q)) = a.closest(&b) else {
                assert_eq!(a.distance(&b), 0.0);
                continue;
            };
            apart += 1;
            let length = crate::length((q.0 - p.0, q.1 - p.1));
            assert!((length - a.distance(&b)).abs() < 1e-9, "{a:?} {b:?}");
            assert!(a.distance_to(p) < 1e-9 && b.distance_to(q) < 1e-9);
            assert!((a.distance_to(q) - length).abs() < 1e-9 && (b.distance_to(p) - length).abs() < 1e-9);
        }
        assert!(apart > 100);
    }

    #[test]
    fn polygons_cover_their_shape() {
        let mut r = Random::new(11);
        for _ in 0..200 {
            let s = some_shape(&mut r);
            let p = s.polygon(0.01);
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                // Convex, counter-clockwise, corners outside, sides touching.
                assert!(cross(sub(b, a), sub(p[(i + 2) % p.len()], b)) > -1e-12);
                let corner = s.distance_to(a);
                assert!(corner <= 0.01 + 1e-9, "{corner}");
                assert!(s.distance_to_segment(a, b) < 1e-9);
            }
        }
    }
}
