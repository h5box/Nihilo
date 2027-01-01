//! Plane geometry for copper, board and plastic: what the placer, the router, the
//! design rule check, the enclosure and the decompiler have in common.
//!
//! Lengths are millimetres. Outer rings run counter-clockwise, holes clockwise,
//! as in [`nihilo_ir::Polygon`]. Everything is deterministic: set operations run
//! on integers, one nanometre apart.
#![deny(clippy::disallowed_methods)]

pub mod classes;
pub mod copper;
pub mod edge;
pub mod exact;
pub mod font;
mod grid;
pub mod impedance;
mod indexed;
pub mod pads;
pub mod place;
pub mod plug;
pub mod plunger;
#[cfg(test)]
mod random;
mod region;
mod shape;
pub mod share;
pub mod surface;

pub use grid::Grid;
pub use indexed::Indexed;
pub use region::{area, bounds, contains, distance, edges, gap, grow, intersect, subtract, triangulate, union};
pub use shape::{Bow, Shape};

pub type Point = (f64, f64);

/// How far polygons may be from the curves they stand for.
pub const TOLERANCE_MM: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    /// Smallest rectangle around the points; `None` without any.
    pub fn around(points: impl IntoIterator<Item = Point>) -> Option<Rect> {
        points.into_iter().fold(None, |r, p| {
            let r = r.unwrap_or(Rect { min: p, max: p });
            Some(Rect { min: (r.min.0.min(p.0), r.min.1.min(p.1)), max: (r.max.0.max(p.0), r.max.1.max(p.1)) })
        })
    }
    pub fn middle(&self) -> Point {
        ((self.min.0 + self.max.0) / 2.0, (self.min.1 + self.max.1) / 2.0)
    }
    pub fn grown(self, by: f64) -> Rect {
        Rect { min: (self.min.0 - by, self.min.1 - by), max: (self.max.0 + by, self.max.1 + by) }
    }
    pub fn touches(&self, o: &Rect) -> bool {
        self.min.0 <= o.max.0 && o.min.0 <= self.max.0 && self.min.1 <= o.max.1 && o.min.1 <= self.max.1
    }
}

fn sub(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}
fn dot(a: Point, b: Point) -> f64 {
    a.0 * b.0 + a.1 * b.1
}
fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}
/// Length of a vector. No `hypot`: machines round it differently, and a square root they do not.
pub fn length(a: Point) -> f64 {
    dot(a, a).sqrt()
}

/// Distance of `p` from the segment `a`-`b`.
pub fn point_segment(p: Point, a: Point, b: Point) -> f64 {
    let (ab, ap) = (sub(b, a), sub(p, a));
    let l2 = dot(ab, ab);
    let t = if l2 > 0.0 { (dot(ap, ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    length(sub(ap, (ab.0 * t, ab.1 * t)))
}

/// Distance between two segments; 0 where they cross.
pub fn segments(a: Point, b: Point, c: Point, d: Point) -> f64 {
    let side = |p: Point, q: Point, r: Point| cross(sub(q, p), sub(r, p));
    let (c1, d1) = (side(a, b, c), side(a, b, d));
    let (a1, b1) = (side(c, d, a), side(c, d, b));
    if c1 * d1 < 0.0 && a1 * b1 < 0.0 {
        return 0.0;
    }
    point_segment(a, c, d).min(point_segment(b, c, d)).min(point_segment(c, a, b)).min(point_segment(d, a, b))
}
