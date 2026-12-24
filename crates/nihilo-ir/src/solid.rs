//! Parts that carry load, as somebody describes them: features with names, one after the
//! other. What they enclose is computed by `nihilo-solid`.
//!
//! Lengths are millimetres. No face or edge has a number: a feature is spoken of by its name
//! and its sides by `plate.top`, so that a change in one place does not move what is meant in
//! another.

use crate::Span;
use serde::{Deserialize, Serialize};

/// Where something stands and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub at_mm: [f64; 3],
    /// w x y z, of length 1.
    pub quat: [f64; 4],
}

impl Default for Pose {
    fn default() -> Pose {
        Pose { at_mm: [0.0; 3], quat: [1.0, 0.0, 0.0, 0.0] }
    }
}

impl Pose {
    pub fn at(x: f64, y: f64, z: f64) -> Pose {
        Pose { at_mm: [x, y, z], ..Pose::default() }
    }

    /// Turned in place about an axis of the outside, after what it is turned by already.
    pub fn turned(self, axis: [f64; 3], degrees: f64) -> Pose {
        let length = axis.iter().map(|v| v * v).sum::<f64>().sqrt();
        if length == 0.0 {
            return self;
        }
        let (s, c) = (degrees.to_radians() / 2.0).sin_cos();
        let [x, y, z] = axis.map(|v| v / length * s);
        let turn = Pose { at_mm: [0.0; 3], quat: [c, x, y, z] };
        Pose { at_mm: self.at_mm, quat: turn.then(&self).quat }
    }

    /// A direction seen from outside. Right angles come out exact.
    pub fn direction(&self, v: [f64; 3]) -> [f64; 3] {
        let m = self.matrix();
        [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
    }

    pub fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let d = self.direction(p);
        [0, 1, 2].map(|i| self.at_mm[i] + d[i])
    }

    /// First this one, then `outer`: a place within something that has a place itself.
    pub fn then(&self, outer: &Pose) -> Pose {
        let ([a, b, c, d], [e, f, g, h]) = (outer.quat, self.quat);
        let q =
            [a * e - b * f - c * g - d * h, a * f + b * e + c * h - d * g, a * g - b * h + c * e + d * f, a * h + b * g - c * f + d * e];
        let length = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        Pose { at_mm: outer.point(self.at_mm), quat: q.map(|v| v / length) }
    }

    /// Rows. What is a rounding error away from 0 or 1 is 0 or 1, so that faces meant to lie
    /// in one plane do.
    pub fn matrix(&self) -> [[f64; 3]; 3] {
        let [w, x, y, z] = self.quat;
        let m = [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
            [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
            [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
        ];
        m.map(|row| row.map(|v| if (v - v.round()).abs() < 1e-14 { v.round() } else { v }))
    }
}

/// A closed line in a plane.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Loop {
    Circle {
        centre: [f64; 2],
        radius: f64,
    },
    /// From `start` along the pieces; the last one ends where the first began.
    Path {
        start: [f64; 2],
        pieces: Vec<Piece>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub to: [f64; 2],
    /// A point in the middle of an arc; without one the piece is straight.
    pub via: Option<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    pub outer: Loop,
    pub holes: Vec<Loop>,
}

impl From<Loop> for Outline {
    fn from(outer: Loop) -> Outline {
        Outline { outer, holes: Vec::new() }
    }
}

impl Loop {
    pub fn circle(centre: [f64; 2], radius: f64) -> Loop {
        Loop::Circle { centre, radius }
    }

    pub fn polygon(corners: &[[f64; 2]]) -> Loop {
        let Some(start) = corners.first() else { return Loop::Path { start: [0.0; 2], pieces: Vec::new() } };
        let round = corners[1..].iter().chain([start]);
        Loop::Path { start: *start, pieces: round.map(|p| Piece { to: *p, via: None }).collect() }
    }

    pub fn rect(low: [f64; 2], high: [f64; 2]) -> Loop {
        Loop::polygon(&[low, [high[0], low[1]], high, [low[0], high[1]]])
    }

    /// Straight sides between two circles that touch them: a slot, and the outline of a link.
    /// The circles must not lie in each other.
    pub fn belt(a: [f64; 2], ra: f64, b: [f64; 2], rb: f64) -> Option<Loop> {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let d = dx.hypot(dy);
        if d <= (ra - rb).abs() {
            return None;
        }
        let along = dy.atan2(dx);
        // Angle between the line of centres and the radius to where a side touches.
        let half = ((ra - rb) / d).acos();
        let on = |c: [f64; 2], r: f64, t: f64| [c[0] + r * t.cos(), c[1] + r * t.sin()];
        let arc = |to, via| Piece { to, via: Some(via) };
        Some(Loop::Path {
            start: on(a, ra, along - half),
            pieces: vec![
                Piece { to: on(b, rb, along - half), via: None },
                arc(on(b, rb, along + half), on(b, rb, along)),
                Piece { to: on(a, ra, along + half), via: None },
                arc(on(a, ra, along - half), on(a, ra, along + std::f64::consts::PI)),
            ],
        })
    }
}

/// A shape at its own origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Form {
    /// Sides `left` and `right` (low and high x), `front` and `back` (y), `bottom` and `top`.
    Box { low: [f64; 3], high: [f64; 3] },
    /// Along z, from 0 up. Sides `bottom`, `top`, `side`.
    Cylinder { radius: f64, height: f64 },
    /// An outline drawn up along z from 0. Sides `bottom`, `top`, `side`; `side1` belongs to the
    /// first piece of the outline.
    Prism { outline: Outline, height: f64 },
    /// An outline of radius and height, turned once around z. Side `side`, or `side1` ...
    Turned { outline: Outline },
}

/// The edges at which two sides meet: `("plate.side", "plate.side")` are the upright ones of a
/// plate, `("hole", "plate.top")` the rim of a hole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Between(pub String, pub String);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Work {
    Add {
        form: Form,
        places: Vec<Pose>,
    },
    Cut {
        form: Form,
        places: Vec<Pose>,
    },
    Round {
        edges: Vec<Between>,
        radius: f64,
    },
    /// Both legs of the bevel are `size` long.
    Bevel {
        edges: Vec<Between>,
        size: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub name: String,
    pub work: Work,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SolidSpec {
    pub name: String,
    /// `#rrggbb`
    pub color: String,
    /// In the order in which they are made.
    pub features: Vec<Feature>,
}

impl SolidSpec {
    pub fn new(name: &str, color: &str) -> SolidSpec {
        SolidSpec { name: name.into(), color: color.into(), features: Vec::new() }
    }

    fn with(mut self, name: &str, work: Work) -> SolidSpec {
        self.features.push(Feature { name: name.into(), work, span: None });
        self
    }

    pub fn add(self, name: &str, form: Form, places: &[Pose]) -> SolidSpec {
        self.with(name, Work::Add { form, places: places.to_vec() })
    }

    pub fn cut(self, name: &str, form: Form, places: &[Pose]) -> SolidSpec {
        self.with(name, Work::Cut { form, places: places.to_vec() })
    }

    pub fn round(self, name: &str, radius: f64, edges: &[(&str, &str)]) -> SolidSpec {
        self.with(name, Work::Round { edges: between(edges), radius })
    }

    pub fn bevel(self, name: &str, size: f64, edges: &[(&str, &str)]) -> SolidSpec {
        self.with(name, Work::Bevel { edges: between(edges), size })
    }
}

fn between(edges: &[(&str, &str)]) -> Vec<Between> {
    edges.iter().map(|(a, b)| Between((*a).into(), (*b).into())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_angles_are_exact_and_turns_add_up() {
        let p = Pose::at(1.0, 2.0, 3.0).turned([1.0, 0.0, 0.0], 90.0);
        assert_eq!(p.direction([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(p.point([0.0, 0.0, 1.0]), [1.0, 1.0, 3.0]);
        let twice = p.then(&Pose::at(0.0, 0.0, 10.0).turned([0.0, 0.0, 1.0], 90.0));
        assert_eq!(twice.point([0.0; 3]), [-2.0, 1.0, 13.0]);
        // Both axes are those outside.
        let q = Pose::default().turned([1.0, 0.0, 0.0], 90.0).turned([0.0, 0.0, 1.0], 90.0);
        assert_eq!(q.direction([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
        assert_eq!(q.direction([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn a_belt_touches_its_circles() {
        let Some(Loop::Path { start, pieces }) = Loop::belt([0.0, 0.0], 5.0, [20.0, 0.0], 3.0) else { panic!() };
        let to = pieces[0].to;
        let side = [to[0] - start[0], to[1] - start[1]];
        assert!((side[0] * start[0] + side[1] * start[1]).abs() < 1e-12);
        assert!(start[1] < 0.0 && (side[0].hypot(side[1]) - (400.0_f64 - 4.0).sqrt()).abs() < 1e-12);
        assert_eq!(Loop::belt([0.0, 0.0], 5.0, [1.0, 0.0], 3.0), None);
    }
}
