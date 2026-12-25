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
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::segm::boolean::ShapeCountBoolean;
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// Largest distance between an arc and the chords that stand for it.
const CHORD: f64 = 0.0005;
/// Corners closer than this are the same.
const SAME: f64 = 1e-5;
/// Lines and circles closer than this are the same, or touch.
const NEAR: f64 = 1e-7;
/// Rings thinner than this are left over where corners became the same.
const SLIVER: f64 = 2.0 * SAME;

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
        let angle = |p: Point| (p.1 - c.centre.1).atan2_(p.0 - c.centre.0);
        let turn = (angle(self.to) - angle(self.from)).rem_euclid(TAU);
        if ccw { turn } else { turn - TAU }
    }

    /// The middle of an arc.
    pub fn middle(&self) -> Option<Point> {
        let (c, _) = self.arc?;
        let start = (self.from.1 - c.centre.1).atan2_(self.from.0 - c.centre.0);
        Some(on(c, start + self.sweep() / 2.0))
    }

    /// Points along the edge without its end, on the curve, so close that the
    /// chords between them err by at most `error`.
    pub fn points(&self, error: f64) -> Vec<Point> {
        let Some((c, _)) = self.arc else { return vec![self.from] };
        let sweep = self.sweep();
        let steps = (sweep.abs() / chord_angle(c.radius, error)).ceil().max(1.0);
        let start = (self.from.1 - c.centre.1).atan2_(self.from.0 - c.centre.0);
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
        bounds(&self.outer)
    }
}

pub fn bounds(r: &Ring) -> Rect {
    let corners = r.iter().map(Edge::bounds).flat_map(|r| [r.min, r.max]);
    Rect::around(corners).expect("a ring has edges")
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
    2.0 * (1.0 - (error / radius).min(0.5)).acos_()
}

fn on(c: Circle, angle: f64) -> Point {
    (c.centre.0 + c.radius * angle.cos_(), c.centre.1 + c.radius * angle.sin_())
}

fn ring_area(r: &Ring) -> f64 {
    let part = |e: &Edge| {
        let bow = e.arc.map_or(0.0, |(c, _)| c.radius * c.radius * (e.sweep() - e.sweep().sin_()));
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
        match (self, o) {
            (Carrier::Circle(a), Carrier::Circle(b)) => length(sub(a.centre, b.centre)) < NEAR && (a.radius - b.radius).abs() < NEAR,
            (Carrier::Line { through: p, along: d }, Carrier::Line { through: q, along: e }) => {
                cross(*d, *e).abs() < 1e-9 && cross(sub(*q, *p), *d).abs() < NEAR
            }
            _ => false,
        }
    }

    /// The point on it that is closest to `p`.
    fn foot(&self, p: Point) -> Point {
        match self {
            Carrier::Line { through: a, along: d } => {
                let t = dot(sub(p, *a), *d);
                (a.0 + t * d.0, a.1 + t * d.1)
            }
            Carrier::Circle(c) => {
                let (d, l) = (sub(p, c.centre), length(sub(p, c.centre)));
                if l > 0.0 { (c.centre.0 + d.0 / l * c.radius, c.centre.1 + d.1 / l * c.radius) } else { on(*c, 0.0) }
            }
        }
    }

    /// Whether the two are so close to each other from `p` to `q` that the polygons
    /// may cross anywhere there.
    fn runs_along(&self, o: &Carrier, p: Point, q: Point) -> bool {
        let gap = |t: f64| {
            let a = self.foot((p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1)));
            length(sub(o.foot(a), a))
        };
        [0.25, 0.5, 0.75].into_iter().all(|t| gap(t) < 3.0 * CHORD)
    }

    /// The point where the two touch without crossing each other.
    fn touch(&self, o: &Carrier) -> Option<Point> {
        match (self, o) {
            (Carrier::Line { .. }, Carrier::Line { .. }) => None,
            (Carrier::Line { .. }, Carrier::Circle(c)) => {
                let foot = self.foot(c.centre);
                ((length(sub(foot, c.centre)) - c.radius).abs() < NEAR).then_some(foot)
            }
            (Carrier::Circle(a), Carrier::Circle(b)) if a.radius >= b.radius => {
                let d = length(sub(b.centre, a.centre));
                let off = (d - a.radius - b.radius).abs().min((d - a.radius + b.radius).abs());
                (off < NEAR && d > NEAR).then(|| self.foot(b.centre))
            }
            _ => o.touch(self),
        }
    }

    /// Where the two meet or touch, closest to `p`. `None` if they do not, or hardly.
    fn meet(&self, o: &Carrier, p: Point) -> Option<Point> {
        let closest = |a: Point, b: Point| if length(sub(a, p)) <= length(sub(b, p)) { a } else { b };
        // Half of the chord whose square this is, in a circle.
        let half = |h2: f64, radius: f64| (h2 > -2.0 * radius * NEAR).then(|| h2.max(0.0).sqrt());
        match (self, o) {
            (Carrier::Line { through: a, along: d }, Carrier::Line { through: b, along: e }) => {
                let sine = cross(*d, *e);
                let t = cross(sub(*b, *a), *e) / sine;
                (sine.abs() > 1e-6).then_some((a.0 + t * d.0, a.1 + t * d.1))
            }
            (Carrier::Line { through: a, along: d }, Carrier::Circle(c)) => {
                let t = dot(sub(c.centre, *a), *d);
                let foot = (a.0 + t * d.0, a.1 + t * d.1);
                let h = half(c.radius * c.radius - dot(sub(foot, c.centre), sub(foot, c.centre)), c.radius)?;
                Some(closest((foot.0 + h * d.0, foot.1 + h * d.1), (foot.0 - h * d.0, foot.1 - h * d.1)))
            }
            (Carrier::Circle(_), Carrier::Line { .. }) => o.meet(self, p),
            (Carrier::Circle(a), Carrier::Circle(b)) => {
                let between = sub(b.centre, a.centre);
                let d = length(between);
                if d < NEAR {
                    return None;
                }
                let t = (d * d + a.radius * a.radius - b.radius * b.radius) / (2.0 * d);
                let h = half(a.radius * a.radius - t * t, a.radius)?;
                let u = (between.0 / d, between.1 / d);
                let m = (a.centre.0 + t * u.0, a.centre.1 + t * u.1);
                Some(closest((m.0 - h * u.1, m.1 + h * u.0), (m.0 + h * u.1, m.1 - h * u.0)))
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
    let mut corners = Corners::default();
    let mut runs: Vec<Run> = Vec::new();
    for (areas, side) in [(a, ShapeType::Subject), (b, ShapeType::Clip)] {
        for e in areas.iter().flat_map(Area::rings).flatten().filter(|e| e.from != e.to) {
            let c = Carrier::of(e);
            let carrier = carriers.iter().position(|o| o.same(&c)).unwrap_or_else(|| {
                carriers.push(c);
                carriers.len() - 1
            });
            let (from, to) = (corners.add(e.from), corners.add(e.to));
            if from != to || e.sweep().abs() > PI {
                runs.push(Run { from, to, carrier, back: matches!(e.arc, Some((_, false))), side });
            }
        }
    }
    // Polygons need a corner where their curves touch, or they pass each other there.
    let mut touching = vec![Vec::new(); carriers.len()];
    for (i, c) in carriers.iter().enumerate() {
        for (j, o) in carriers.iter().enumerate().skip(i + 1) {
            if let Some(p) = c.touch(o).map(|p| corners.add(p)) {
                touching[i].push(p);
                touching[j].push(p);
            }
        }
    }
    let mut overlay = EdgeOverlay::<i64, Id>::new(256);
    for (i, c) in carriers.iter().enumerate() {
        let here: Vec<&Run> = runs.iter().filter(|r| r.carrier == i).collect();
        let track = Track::new(*c, here.iter().flat_map(|r| [r.from, r.to]).chain(touching[i].iter().copied()));
        let data = Id(i as u32);
        for r in here {
            overlay.add_edges(track.points(r).windows(2).map(|w| InputEdge { a: w[0], b: w[1], data }), r.side);
        }
    }
    let ring = |sides: Vec<_>| -> Ring {
        let sides: Vec<(Point, Point, usize)> = sides;
        rebuild(&sides, &carriers, &corners)
    };
    let mut out = Vec::new();
    for shape in overlay.build_vector_shapes(rule, FillRule::NonZero) {
        let mut rings =
            shape.into_iter().map(|r| ring(r.into_iter().map(|e| (from_grid(e.a), from_grid(e.b), e.data.0 as usize)).collect()));
        let outer = rings.next().unwrap_or_default();
        if !outer.is_empty() {
            out.push(Area { outer, holes: rings.filter(|r| !r.is_empty()).collect() });
        }
    }
    out
}

/// An edge of an operand.
struct Run {
    from: Point,
    to: Point,
    carrier: usize,
    /// An arc that runs clockwise.
    back: bool,
    side: ShapeType,
}

/// The corners of both operands, those closer than [`SAME`] as one.
#[derive(Default)]
struct Corners {
    cells: HashMap<(i64, i64), Vec<Point>>,
}

impl Corners {
    fn cell(p: Point) -> (i64, i64) {
        ((p.0 / SAME).floor() as i64, (p.1 / SAME).floor() as i64)
    }

    fn near(&self, p: Point) -> Option<Point> {
        let (x, y) = Self::cell(p);
        let around = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j)));
        around.filter_map(|c| self.cells.get(&c)).flatten().copied().find(|q| length(sub(*q, p)) < SAME)
    }

    fn add(&mut self, p: Point) -> Point {
        self.near(p).unwrap_or_else(|| {
            self.cells.entry(Self::cell(p)).or_default().push(p);
            p
        })
    }
}

/// The points that every edge on one carrier runs through, so that edges that
/// lie on each other agree everywhere and leave nothing between them.
struct Track {
    carrier: Carrier,
    /// Ascending; around a circle counted in chords.
    stops: Vec<(f64, Point)>,
    /// Chords around a circle.
    chords: f64,
}

impl Track {
    fn new(carrier: Carrier, ends: impl Iterator<Item = Point>) -> Track {
        let chords = match carrier {
            Carrier::Line { .. } => 0.0,
            Carrier::Circle(c) => (TAU / chord_angle(c.radius, CHORD)).ceil().max(8.0),
        };
        let mut t = Track { carrier, stops: Vec::new(), chords };
        t.stops = ends.map(|p| (t.position(p), p)).collect();
        t.stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        t.stops.dedup_by(|a, b| a.1 == b.1);
        if let Carrier::Circle(c) = carrier {
            let corners = t.stops.clone();
            let next = |k: f64| corners.partition_point(|(at, _)| *at < k);
            let far = |a: f64, b: f64| {
                let d = (a - b).abs();
                d.min(chords - d) > 1e-3
            };
            let free = |k: f64| {
                let i = next(k);
                far(corners[i % corners.len()].0, k) && far(corners[(i + corners.len() - 1) % corners.len()].0, k)
            };
            let between = (0..chords as i64).map(|k| k as f64).filter(|k| free(*k));
            t.stops.extend(between.map(|k| (k, on(c, k / chords * TAU))));
            t.stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        t
    }

    fn position(&self, p: Point) -> f64 {
        match self.carrier {
            Carrier::Line { through, along } => dot(sub(p, through), along),
            Carrier::Circle(c) => {
                let turn = (p.1 - c.centre.1).atan2_(p.0 - c.centre.0) / TAU;
                turn.rem_euclid(1.0) * self.chords
            }
        }
    }

    fn points(&self, r: &Run) -> Vec<IntPoint<i64>> {
        let n = self.stops.len();
        let index = |p: Point| {
            let at = self.position(p);
            let i = self.stops.partition_point(|(s, _)| *s < at);
            (0..n).map(|k| (i + n - 1 + k) % n).find(|k| self.stops[*k].1 == p).expect("every end is a stop")
        };
        let (from, to) = (index(r.from), index(r.to));
        let way = match self.carrier {
            Carrier::Line { .. } => (from as i64 - to as i64).unsigned_abs() as usize,
            Carrier::Circle(_) if r.back => (from + n - to - 1) % n + 1,
            Carrier::Circle(_) => (to + n - from - 1) % n + 1,
        };
        let down = if self.chords > 0.0 { r.back } else { from > to };
        let step = |k: usize| if down { (from + n - k % n) % n } else { (from + k) % n };
        (0..=way).map(|k| to_grid(self.stops[step(k)].1)).collect()
    }
}

/// Joins sides on the same carrier and computes the corners between them.
fn rebuild(sides: &[(Point, Point, usize)], carriers: &[Carrier], corners: &Corners) -> Ring {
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
        let (p, _, after) = sides[i];
        let (before, after) = (&carriers[sides[(i + n - 1) % n].2], &carriers[after]);
        let exact = || before.meet(after, p).filter(|q| length(sub(*q, p)) < 0.05 || before.runs_along(after, p, *q));
        corners.near(p).or_else(exact).unwrap_or(p)
    };
    let points: Vec<Point> = starts.iter().map(|i| corner(*i)).collect();
    let edges = |k: usize| -> Vec<Edge> {
        let (first, next) = (starts[k], starts[(k + 1) % starts.len()]);
        let count = (next + n - first - 1) % n + 1;
        let (from, to) = (points[k], points[(k + 1) % points.len()]);
        let nowhere = length(sub(to, from)) <= 1e-6;
        let Carrier::Circle(c) = carriers[sides[first].2] else {
            return if nowhere { Vec::new() } else { vec![Edge { from, to, arc: None }] };
        };
        let turn = |i: usize| cross(sub(sides[i % n].0, c.centre), sub(sides[i % n].1, c.centre)) / (c.radius * c.radius);
        let turned: f64 = (first..first + count).map(turn).sum();
        let way = |from, to, ccw| Edge { from, to, arc: Some((c, ccw)) };
        // Where the ends have moved past each other, a tiny arc runs backwards.
        let off = |e: &Edge| (e.sweep() - turned).abs();
        let (left, right) = (way(from, to, true), way(from, to, false));
        let direct = if off(&left) <= off(&right) { left } else { right };
        if turned.abs() < PI {
            return if nowhere { Vec::new() } else { vec![direct] };
        }
        if !nowhere && off(&direct) < PI {
            return vec![direct];
        }
        // All the way round, from a point where the ring touches itself.
        let across = (2.0 * c.centre.0 - from.0, 2.0 * c.centre.1 - from.1);
        vec![way(from, across, turned > 0.0), way(across, to, turned > 0.0)]
    };
    let mut ring: Ring = (0..starts.len()).flat_map(edges).collect();
    // The ends of an edge that was left out may differ by a rounding error.
    for i in 0..ring.len() {
        let next = (i + 1) % ring.len();
        ring[next].from = ring[i].to;
    }
    ring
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

    /// Taking something away and looking at what is missing gives it back, also
    /// where the two parts have corners in the middle of each other's arcs.
    #[test]
    fn a_cut_can_be_undone() {
        let mut r = Random::new(4);
        let mut cuts = 0;
        for i in 0..400 {
            let plate = [rounded_rect((0.0, 0.0), (20.0, 14.0), 2.0)];
            let hole = [circle((r.within(1.0, 19.0), r.within(1.0, 13.0)), r.within(0.5, 4.0))];
            let near = (hole[0].bounds().min.0 + r.within(0.0, 3.0), hole[0].bounds().min.1 + r.within(0.0, 3.0));
            let pocket = if i % 2 == 0 {
                [circle(near, r.within(0.5, 4.0))]
            } else {
                [rounded_rect(near, (near.0 + r.within(1.0, 8.0), near.1 + r.within(1.0, 8.0)), r.within(0.0, 1.0))]
            };
            let above = subtract(&plate, &hole);
            let below = subtract(&above, &pocket);
            let missing = subtract(&above, &below);
            missing.iter().for_each(closed);
            let want = size(&intersect(&above, &pocket));
            assert!((size(&missing) - want).abs() < 1e-6, "{i}: {} {want}", size(&missing));
            assert!((size(&below) + size(&missing) - size(&above)).abs() < 1e-6, "{i}");
            let again = union(&below, &missing);
            assert!((size(&again) - size(&above)).abs() < 1e-6, "{i}");
            cuts += u32::from(want > 0.1);
        }
        assert!(cuts > 300, "{cuts}");
    }

    /// A post beside a wall, and between them a bar as wide as the post. Every now
    /// and then the post touches the wall in just one point.
    #[test]
    fn a_post_is_joined_to_a_wall() {
        let mut r = Random::new(6);
        let mut touching = 0;
        for i in 0..800 {
            let radius = [1.2, 1.5, 1.6, 2.5][i % 4];
            let at = (0.05 * r.within(10.0, 60.0).round(), 10.0 + 0.05 * r.within(0.0, 200.0).round());
            let turn = |p: Point| [p, (-p.1, p.0), (-p.0, -p.1), (p.1, -p.0)][i / 8 % 4];
            let rect = |a: Point, b: Point| {
                let (a, b) = (turn(a), turn(b));
                rounded_rect((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)), 0.0)
            };
            let post = [circle(turn(at), radius)];
            let bar = rect((-0.3, at.1 - radius), (at.0, at.1 + radius));
            let walls = if i % 8 < 4 {
                vec![rect((-2.3, 0.0), (-0.3, 40.0))]
            } else {
                subtract(&[rect((-2.3, -2.3), (50.0, 50.0))], &[rect((-0.3, -0.3), (48.0, 48.0))])
            };
            touching += u32::from((at.0 - radius + 0.3).abs() < 1e-9);
            let both = union(&walls, &post);
            let outside = PI * radius * radius - size(&intersect(&walls, &post));
            assert!((size(&both) - size(&walls) - outside).abs() < 1e-6, "{i}: {radius} {at:?}");
            let all = union(&both, &[bar]);
            both.iter().chain(&all).for_each(closed);
            let want = size(&walls) + (at.0 + 0.3) * 2.0 * radius + PI / 2.0 * radius * radius;
            assert!((size(&all) - want).abs() < 1e-6, "{i}: {radius} {at:?} {} {want}", size(&all));
        }
        assert!(touching > 8, "{touching}");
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

    /// On a coarse grid most edges touch, meet at corners or run along each other.
    #[test]
    fn coincidences() {
        let mut r = Random::new(12);
        for i in 0..1000 {
            let mut some = |n: u64| -> Vec<Area> {
                let one = |r: &mut Random| {
                    let mut grid = |low: u64, high: u64| 0.5 * (low + r.below(high - low + 1)) as f64;
                    let (p, w, h) = ((grid(0, 12), grid(0, 12)), grid(1, 8), grid(1, 8));
                    match grid(0, 4) {
                        0.0 | 0.5 => circle(p, w / 2.0 + 0.5),
                        corner => rounded_rect(p, (p.0 + w, p.1 + h), corner - 1.0),
                    }
                };
                let all: Vec<Area> = (0..n).map(|_| one(&mut r)).collect();
                union(&all, &[])
            };
            let (a, b) = (some(3), some(3));
            let (either, both, only_a, only_b) = (union(&a, &b), intersect(&a, &b), subtract(&a, &b), subtract(&b, &a));
            [&a, &b, &either, &both, &only_a, &only_b].into_iter().flatten().for_each(closed);
            let sums = [
                (size(&either), size(&only_a) + size(&only_b) + size(&both)),
                (size(&a), size(&only_a) + size(&both)),
                (size(&b), size(&only_b) + size(&both)),
            ];
            for (whole, parts) in sums {
                assert!((whole - parts).abs() < 1e-9, "{i}: {whole} {parts}\n{a:?}\n{b:?}");
            }
        }
    }
}
