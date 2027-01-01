//! What two solids that move have in common at a moment: whether they stand in one another, where, and how deep.

use crate::Mesh;
use crate::columns::Columns;
use crate::rays::{Node, Rays, V, add, cross, dot, scale, sub, unit};
use nihilo_ir::solid::Pose;
use std::collections::BTreeSet;

/// So many directions are enough to measure across.
const WAYS: usize = 256;

/// A closed mesh that is asked again and again.
pub struct Hard {
    rays: Rays,
    corners: Vec<V>,
    /// Its triangles as seen along x.
    columns: Option<Columns>,
}

/// A round bar without an end.
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    /// A point on its axis, and the way of the axis, of length 1.
    pub at_mm: V,
    pub along: V,
    pub radius_mm: f64,
}

impl Bar {
    pub fn from_axis(&self, p: V) -> f64 {
        let far = sub(p, self.at_mm);
        let beside = sub(far, scale(self.along, dot(far, self.along)));
        dot(beside, beside).sqrt()
    }
    fn holds(&self, p: V) -> bool {
        self.from_axis(p) <= self.radius_mm
    }
    /// A bar is convex: with the corners of a box all of it is in there.
    fn holds_box(&self, low: V, high: V) -> bool {
        (0..8).all(|i| self.holds([0, 1, 2].map(|k| if i >> k & 1 == 1 { high[k] } else { low[k] })))
    }
}

/// Points around what two solids have in common, and the ways that their faces look there.
pub struct Shared {
    /// In the axes of the first, which stands at `at`.
    at: Pose,
    points: Vec<V>,
    ways: BTreeSet<[i32; 3]>,
}

/// What two solids share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Common {
    /// Of what they share, the smallest measure across: so far one must at least go back if both are convex. 0: they only touch.
    pub thick_mm: f64,
    /// In the middle of it, seen from outside.
    pub at_mm: V,
}

/// A turn and a step: from the axes of one to those of the other.
struct Way {
    rows: [V; 3],
    step: V,
}

impl Way {
    fn new(from: &Pose, to: &Pose) -> Way {
        let columns = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| from.direction(a));
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| to.direction(a));
        let away = sub(from.at_mm, to.at_mm);
        Way { rows: axes.map(|a| columns.map(|c| dot(a, c))), step: axes.map(|a| dot(a, away)) }
    }
    fn point(&self, p: V) -> V {
        [0, 1, 2].map(|i| dot(self.rows[i], p) + self.step[i])
    }
    /// The box around a box.
    fn around(&self, low: V, high: V) -> (V, V) {
        let (middle, half) = (self.point(scale(add(low, high), 0.5)), scale(sub(high, low), 0.5));
        let far = self.rows.map(|r| r.iter().zip(half).map(|(r, h)| r.abs() * h).sum::<f64>());
        (sub(middle, far), add(middle, far))
    }
}

fn apart(a: (V, V), b: (V, V)) -> bool {
    (0..3).any(|i| a.0[i] > b.1[i] || b.0[i] > a.1[i])
}

/// A triangle, and the way that its face looks, as long as twice its area.
struct Face([V; 3], V);

impl Face {
    fn new(corners: [V; 3]) -> Face {
        let [a, b, c] = corners;
        Face(corners, cross(sub(b, a), sub(c, a)))
    }

    /// Where the edges of another one go through this one. Not one that ends in its plane or lies in it: then they only touch.
    fn pierced(&self, by: &Face, points: &mut Vec<V>) {
        let Face([a, b, c], normal) = self;
        let off = by.0.map(|p| dot(*normal, sub(p, *a)));
        // Most of them lie on one side of it as a whole.
        if off.iter().all(|d| *d >= 0.0) || off.iter().all(|d| *d <= 0.0) {
            return;
        }
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (from, to) = (off[i], off[j]);
            if from * to >= 0.0 {
                continue;
            }
            let (p, q) = (by.0[i], by.0[j]);
            let at = add(p, scale(sub(q, p), from / (from - to)));
            // What goes through an edge between two triangles belongs to both, or it could get lost.
            let near = -1e-9 * dot(*normal, *normal);
            if [(a, b), (b, c), (c, a)].iter().all(|(x, y)| dot(*normal, cross(sub(**y, **x), sub(at, **x))) >= near) {
                points.push(at);
            }
        }
    }
}

impl Hard {
    pub fn new(mesh: Mesh) -> Hard {
        let rays = Rays::new(&mesh);
        let columns = Columns::new(&rays, |p| [p[1], p[2]]);
        Hard { rays, corners: mesh.corners, columns }
    }

    /// The box around it in its own axes. None around nothing.
    pub fn bounds(&self) -> Option<(V, V)> {
        self.rays.nodes.first().filter(|_| !self.corners.is_empty()).map(|n| (n.low, n.high))
    }

    /// How far one gets from a point until its surface, mm; `way` has the length 1.
    pub fn first_mm(&self, from: V, way: V) -> Option<f64> {
        self.rays.first(from, way).map(|(mm, _)| mm)
    }

    fn holds(&self, p: V) -> bool {
        let Some(columns) = &self.columns else { return self.rays.inside(p, 0).iter().any(|run| p[0] > run[0] && p[0] < run[1]) };
        let from = [self.rays.nodes[0].low[0] - 1.0, p[1], p[2]];
        let runs = self.rays.through_some(columns.at([p[1], p[2]]), from, [1.0, 0.0, 0.0]);
        runs.iter().any(|run| p[0] > run[0] + from[0] && p[0] < run[1] + from[0])
    }

    /// Its corners in the other one, in the axes of the other one.
    fn corners_in(&self, other: &Hard, way: &Way, but: Option<&Bar>) -> Vec<V> {
        let Some((low, high)) = other.bounds() else { return Vec::new() };
        let inside = |p: &V| (0..3).all(|i| p[i] > low[i] && p[i] < high[i]) && !but.is_some_and(|b| b.holds(*p)) && other.holds(*p);
        self.corners.iter().map(|c| way.point(*c)).filter(inside).collect()
    }

    /// What this one shares with another; None if they do not even touch, or only along faces.
    pub fn common(&self, at: &Pose, other: &Hard, there: &Pose) -> Option<Common> {
        Some(self.shared(at, other, there)?.measured())
    }

    pub fn shared(&self, at: &Pose, other: &Hard, there: &Pose) -> Option<Shared> {
        self.shared_but(at, other, there, None)
    }

    /// How far from the axis of a bar, seen from outside, they share something, if that is out of the bar.
    pub fn farthest_out_of(&self, bar: &Bar, at: &Pose, other: &Hard, there: &Pose) -> Option<f64> {
        let far = self.shared_but(at, other, there, Some(bar))?.farthest(|p| bar.from_axis(p));
        (far > bar.radius_mm).then_some(far)
    }

    /// What is in the bar may be missing.
    fn shared_but(&self, at: &Pose, other: &Hard, there: &Pose, but: Option<&Bar>) -> Option<Shared> {
        let but = |own: &Pose| {
            let along = |b: &Bar| [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| dot(own.direction(a), b.along));
            but.map(|b| Bar { at_mm: Way::new(&Pose::default(), own).point(b.at_mm), along: along(b), ..*b })
        };
        let (here, over) = (but(at), but(there));
        let (to, back) = (Way::new(there, at), Way::new(at, there));
        let (mine, theirs) = (self.bounds()?, other.bounds()?);
        if apart(mine, to.around(theirs.0, theirs.1)) || apart(theirs, back.around(mine.0, mine.1)) {
            return None;
        }
        let mut points: Vec<V> = Vec::new();
        // Rounded, so that a flat face of many triangles is one direction.
        let mut ways: BTreeSet<[i32; 3]> = BTreeSet::new();
        let mut open = vec![(0, 0)];
        while let Some((a, b)) = open.pop() {
            let (x, y): (&Node, &Node) = (&self.rays.nodes[a], &other.rays.nodes[b]);
            if apart((x.low, x.high), to.around(y.low, y.high)) || apart((y.low, y.high), back.around(x.low, x.high)) {
                continue;
            }
            if here.is_some_and(|b| b.holds_box(x.low, x.high)) || over.is_some_and(|b| b.holds_box(y.low, y.high)) {
                continue;
            }
            let long = |n: &Node| dot(sub(n.high, n.low), sub(n.high, n.low));
            match (&x.next, &y.next) {
                (Ok(halves), Err(_)) => open.extend(halves.iter().map(|h| (*h, b))),
                (Ok(halves), Ok(_)) if long(x) >= long(y) => open.extend(halves.iter().map(|h| (*h, b))),
                (_, Ok(halves)) => open.extend(halves.iter().map(|h| (a, *h))),
                (Err(first), Err(second)) => {
                    let second: Vec<Face> =
                        other.rays.order[second.clone()].iter().map(|t| Face::new(other.rays.triangles[*t].map(|p| to.point(p)))).collect();
                    for one in self.rays.order[first.clone()].iter().map(|t| Face::new(self.rays.triangles[*t])) {
                        for two in &second {
                            let before = points.len();
                            one.pierced(two, &mut points);
                            two.pierced(&one, &mut points);
                            if points.len() > before {
                                ways.extend([&one, two].map(|f| unit(f.1).map(|v| (v * 1e4).round() as i32)));
                            }
                        }
                    }
                }
            }
        }
        if points.is_empty() && here.is_none() {
            // One of them may be in the other as a whole: then any corner is.
            // A ray from one that lies in the other's face may say so as well, and then not all of them are between its ends.
            let within = |a: &Hard, b: &Hard, way: &Way| {
                let ends = b.bounds();
                let between = |p: V| ends.is_some_and(|(low, high)| (0..3).all(|i| low[i] <= p[i] && p[i] <= high[i]));
                a.corners.first().is_some_and(|c| b.holds(way.point(*c))) && a.corners.iter().all(|c| between(way.point(*c)))
            };
            if within(other, self, &to) {
                points = other.corners.iter().map(|c| to.point(*c)).collect();
            } else if within(self, other, &back) {
                points = self.corners.clone();
            } else {
                return None;
            }
        } else {
            points.extend(other.corners_in(self, &to, here.as_ref()));
            points.extend(self.corners_in(other, &back, over.as_ref()).into_iter().map(|p| to.point(p)));
        }
        if points.is_empty() {
            return None;
        }
        Some(Shared { at: *at, points, ways })
    }
}

impl Shared {
    /// The largest of what `of` says of its points, seen from outside.
    pub fn farthest(&self, of: impl Fn(V) -> f64) -> f64 {
        self.points.iter().map(|p| of(self.at.point(*p))).fold(0.0, f64::max)
    }

    pub fn measured(&self) -> Common {
        let across = |way: V| {
            let ends = |(low, high): (f64, f64), p: &V| (low.min(dot(way, *p)), high.max(dot(way, *p)));
            let (low, high) = self.points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), ends);
            high - low
        };
        let every = self.ways.len().div_ceil(WAYS).max(1);
        let ways = self.ways.iter().step_by(every).map(|w| unit(w.map(f64::from)));
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let thick_mm = ways.chain(axes).filter(|w| dot(*w, *w) > 0.5).map(across).fold(f64::INFINITY, f64::min);
        let ends = |(low, high): (V, V), p: &V| ([0, 1, 2].map(|i| low[i].min(p[i])), [0, 1, 2].map(|i| high[i].max(p[i])));
        let (low, high) = self.points.iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), ends);
        Common { thick_mm, at_mm: self.at.point(scale(add(low, high), 0.5)) }
    }
}

impl Mesh {
    /// A box between two corners.
    pub fn block(low: V, high: V) -> Mesh {
        let corners = (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { high[k] } else { low[k] })).collect();
        let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        Mesh { corners, triangles: sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect() }
    }

    /// A cylinder that stands on the origin along z. Its flat sides lie within `error_mm` of the round one, half of them outside of it.
    pub fn rod(radius: f64, height: f64, error_mm: f64) -> Mesh {
        // By doubling, the points need nothing but roots, which are the same on every machine.
        let mut ring = vec![[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
        let sag = |ring: &[[f64; 2]]| radius * (1.0 - (0.5 + 0.5 * (ring[0][0] * ring[1][0] + ring[0][1] * ring[1][1])).sqrt());
        while sag(&ring) > 2.0 * error_mm && ring.len() < 4096 {
            ring = (0..ring.len())
                .flat_map(|i| {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    let (x, y) = (a[0] + b[0], a[1] + b[1]);
                    let long = (x * x + y * y).sqrt();
                    [a, [x / long, y / long]]
                })
                .collect();
        }
        let out = radius + 0.5 * sag(&ring);
        let n = ring.len() as u32;
        let level = |z: f64| ring.iter().map(move |p| [p[0] * out, p[1] * out, z]);
        let corners = level(0.0).chain(level(height)).chain([[0.0; 3], [0.0, 0.0, height]]).collect();
        let side = |i: u32| {
            let next = (i + 1) % n;
            [[i, next, n + next], [i, n + next, n + i], [2 * n, next, i], [2 * n + 1, n + i, n + next]]
        };
        Mesh { corners, triangles: (0..n).flat_map(side).collect() }
    }

    /// The same at another place.
    pub fn placed(mut self, at: &Pose) -> Mesh {
        self.corners.iter_mut().for_each(|c| *c = at.point(*c));
        self
    }
}
