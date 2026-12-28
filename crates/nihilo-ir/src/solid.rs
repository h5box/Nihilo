//! Parts that carry load, as somebody describes them: features with names, one after the
//! other. What they enclose is computed by `nihilo-solid`.
//!
//! Lengths are millimetres. No face or edge has a number: a feature is spoken of by its name
//! and its sides by `plate.top`, so that a change in one place does not move what is meant in
//! another.

use crate::Span;
use crate::math::Exact as _;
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
        let (s, c) = (degrees.to_radians() / 2.0).sin_cos_();
        let [x, y, z] = axis.map(|v| v / length * s);
        let turn = Pose { at_mm: [0.0; 3], quat: [c, x, y, z] };
        Pose { at_mm: self.at_mm, quat: self.then(&turn).quat }
    }

    /// Turned about a line that points along `axis` through `over`, both of the outside.
    pub fn swung(&self, over: [f64; 3], axis: [f64; 3], degrees: f64) -> Pose {
        let turn = Pose::default().turned(axis, degrees);
        let moved = turn.direction(over);
        self.then(&Pose { at_mm: [0, 1, 2].map(|i| over[i] - moved[i]), ..turn })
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

    /// The turn that undoes the one of this, about the origin.
    pub fn turned_back(&self) -> Pose {
        let [w, x, y, z] = self.quat;
        Pose { at_mm: [0.0; 3], quat: [w, -x, -y, -z] }
    }

    /// Turned so that its z points along any direction, by the least turn. None if that has no length.
    pub fn towards(way: [f64; 3]) -> Option<Pose> {
        let length = way.iter().map(|v| v * v).sum::<f64>().sqrt();
        let [x, y, z] = way.map(|v| v / length);
        if !x.is_finite() || length < 1e-9 {
            return None;
        }
        if 1.0 + z < 1e-9 {
            return Some(Pose::facing(2, false));
        }
        // The quaternion half way between the two.
        let q = [1.0 + z, -y, x, 0.0];
        let long = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        Some(Pose { at_mm: [0.0; 3], quat: q.map(|v| v / long) })
    }

    /// Turned so that its z points along an axis of the outside (0 x, 1 y, 2 z), forwards or
    /// backwards. Seen against that z, from where it points, its x goes to the right and its y
    /// up: along z it is not turned at all, along x its x and y are the y and z outside.
    pub fn facing(axis: usize, forwards: bool) -> Pose {
        let h = 0.5;
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let quat = match (axis, forwards) {
            (0, true) => [h, h, h, h],
            (0, false) => [h, h, -h, -h],
            (1, true) => [0.0, 0.0, r, r],
            (1, false) => [r, r, 0.0, 0.0],
            (_, true) => [1.0, 0.0, 0.0, 0.0],
            (_, false) => [0.0, 1.0, 0.0, 0.0],
        };
        Pose { at_mm: [0.0; 3], quat }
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

    /// A polygon whose corners are rounded with the radius given beside each, 0 for a sharp one.
    /// Fails with the number of the first corner for which there is no room.
    pub fn rounded(corners: &[([f64; 2], f64)]) -> Result<Loop, usize> {
        let n = corners.len();
        let at = |i: usize| corners[i % n].0;
        // From a corner to its neighbour: direction and length.
        let to = |i: usize, j: usize| {
            let d = [at(j)[0] - at(i)[0], at(j)[1] - at(i)[1]];
            let l = d[0].hypot_(d[1]);
            ([d[0] / l, d[1] / l], l)
        };
        // How far from the corner the arc begins.
        let reach = |i: usize| {
            let r = corners[i % n].1;
            if r == 0.0 {
                return 0.0;
            }
            let ((a, _), (b, _)) = (to(i, i + n - 1), to(i, i + 1));
            let half = (a[0] * b[0] + a[1] * b[1]).clamp(-1.0, 1.0).acos_() / 2.0;
            r / half.tan_()
        };
        let mut pieces: Vec<Piece> = Vec::new();
        for (i, &(_, r)) in corners.iter().enumerate() {
            let (p, t) = (at(i), reach(i));
            let ((a, before), (b, after)) = (to(i, i + n - 1), to(i, i + 1));
            let room = |length: f64, other: f64| t + other <= length + 1e-9;
            if !(t.is_finite() && room(before, reach(i + n - 1)) && room(after, reach(i + 1))) {
                return Err(i);
            }
            let on = |d: [f64; 2]| [p[0] + t * d[0], p[1] + t * d[1]];
            pieces.push(Piece { to: on(a), via: None });
            if t > 0.0 {
                let middle = [a[0] + b[0], a[1] + b[1]];
                let l = middle[0].hypot_(middle[1]);
                let near = r.hypot_(t) - r;
                pieces.push(Piece { to: on(b), via: Some([p[0] + near * middle[0] / l, p[1] + near * middle[1] / l]) });
            }
        }
        // Arcs that use up a whole side leave nothing straight between them.
        let start = pieces.last().map_or([0.0; 2], |p| p.to);
        let mut last = start;
        pieces.retain(|p| {
            let gone = p.via.is_none() && (p.to[0] - last[0]).hypot_(p.to[1] - last[1]) < 1e-9;
            last = p.to;
            !gone
        });
        Ok(Loop::Path { start, pieces })
    }

    /// The shortest line around circles: one of two makes a link or a slot, one of four a plate
    /// with round corners. A radius of 0 is a point.
    pub fn around(circles: &[([f64; 2], f64)]) -> Option<Loop> {
        use std::f64::consts::{PI, TAU};
        const SAME: f64 = 1e-9;
        let on = |i: usize, direction: f64| {
            let ((c, r), side) = (circles[i], direction - PI / 2.0);
            [c[0] + r * side.cos_(), c[1] + r * side.sin_()]
        };
        let low = |i: &usize| circles[*i].0[1] - circles[*i].1;
        let first = (0..circles.len()).min_by(|a, b| low(a).total_cmp(&low(b)))?;
        // Around everything counter-clockwise. Each straight piece leaves one circle, reaches
        // another and has all others to its left.
        let mut sides: Vec<(usize, usize, f64)> = Vec::new();
        let (mut here, mut direction) = (first, 0.0);
        loop {
            let next = (0..circles.len()).filter_map(|j| {
                let ((a, ra), (b, rb)) = (circles[here], circles[j]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let length = d[0].hypot_(d[1]);
                (length > (ra - rb).abs() + SAME).then(|| {
                    let towards = d[1].atan2_(d[0]) + PI / 2.0 - ((ra - rb) / length).acos_();
                    let turn = (towards - direction).rem_euclid(TAU);
                    (if turn > TAU - SAME { 0.0 } else { turn }, length, j)
                })
            });
            // Of several in one line the farthest.
            let next = next.min_by(|a, b| if (a.0 - b.0).abs() < SAME { b.1.total_cmp(&a.1) } else { a.0.total_cmp(&b.0) });
            let Some((turn, _, j)) = next else {
                let (centre, radius) = circles[here];
                return (radius > 0.0).then_some(Loop::Circle { centre, radius });
            };
            direction += turn;
            if direction > TAU - SAME || sides.len() > 2 * circles.len() {
                break;
            }
            sides.push((here, j, direction));
            here = j;
        }
        let start = on(sides[0].0, sides[0].2);
        let mut pieces = Vec::new();
        for (k, (_, to, direction)) in sides.iter().enumerate() {
            pieces.push(Piece { to: on(*to, *direction), via: None });
            let next = sides.get(k + 1).map_or(sides[0].2 + TAU, |s| s.2);
            if circles[*to].1 > 0.0 && next - direction > SAME {
                pieces.push(Piece { to: on(*to, next), via: Some(on(*to, (direction + next) / 2.0)) });
            }
        }
        // Not a rounding error beside it.
        pieces.last_mut()?.to = start;
        Some(Loop::Path { start, pieces })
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

/// A flat side of a form: z of `out` points out of the material, x and y as [`Pose::facing`]
/// says. `depth` is how far the form reaches behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat {
    pub out: Pose,
    pub depth: f64,
}

impl Form {
    /// `None` for a side that is not flat, or that it has not.
    pub fn flat(&self, side: &str) -> Option<Flat> {
        let (low, high) = match self {
            Form::Box { low, high } => (*low, *high),
            Form::Cylinder { height, .. } | Form::Prism { height, .. } => ([0.0; 3], [0.0, 0.0, *height]),
            Form::Turned { .. } => return None,
        };
        let (axis, forwards) = match side {
            "bottom" => (2, false),
            "top" => (2, true),
            "left" => (0, false),
            "right" => (0, true),
            "front" => (1, false),
            "back" => (1, true),
            _ => return None,
        };
        if axis != 2 && !matches!(self, Form::Box { .. }) {
            return None;
        }
        let mut at_mm = [0, 1, 2].map(|i| (low[i] + high[i]) / 2.0);
        at_mm[axis] = if forwards { high[axis] } else { low[axis] };
        Some(Flat { out: Pose { at_mm, ..Pose::facing(axis, forwards) }, depth: high[axis] - low[axis] })
    }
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
    /// Taken as another program has drawn it. It is the only feature of its solid.
    File(Drawn),
}

/// A form in a file, STL or STEP.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawn {
    /// As the source names it.
    pub file: String,
    /// How many millimetres a 1 in an STL is, which does not say so itself. None for STEP, which does.
    pub unit_mm: Option<f64>,
    /// What is in the file.
    #[serde(with = "hex")]
    pub data: Vec<u8>,
}

/// Bytes as two digits each: as a list of numbers they would be three times as long.
mod hex {
    use serde::{Deserialize as _, Deserializer, Serializer, de::Error as _};

    const DIGITS: &[u8; 16] = b"0123456789abcdef";

    pub fn serialize<S: Serializer>(data: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&data.iter().flat_map(|b| [b >> 4, b & 15]).map(|d| char::from(DIGITS[usize::from(d)])).collect::<String>())
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        let digit = |c: u8| char::from(c).to_digit(16).ok_or_else(|| D::Error::custom("no hexadecimal digit"));
        let (pairs, rest) = text.as_bytes().as_chunks::<2>();
        if !rest.is_empty() {
            return Err(D::Error::custom("half a byte"));
        }
        pairs.iter().map(|[a, b]| Ok((digit(*a)? << 4 | digit(*b)?) as u8)).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub name: String,
    pub work: Work,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub name: &'static str,
    /// Grams per cubic centimetre.
    pub density: f64,
    /// Tensile strength or yield strength, whichever comes first, along the layers and across them.
    pub strength_mpa: f64,
    pub across_mpa: f64,
    /// Young's modulus, along the layers.
    pub modulus_mpa: f64,
    pub poisson: f64,
    /// The document that the strength and the modulus are from.
    pub source: &'static str,
}

const ALUMINIUM: &str = "typical values of the Aluminum Association for temper T6, as in ASM's data sheets";

/// What solids are made of. The plastics weigh what [`crate::PLASTICS`] says; PA12 as HP gives it
/// for its powder 3D High Reusability PA 12, the aluminium alloys as in EN 573 and the usual tables.
/// Printed samples were filled to 100 % and tested at room temperature.
///
/// Estimates, for want of a document: Poisson's ratio of the plastics and the steels, and the strength of PLA
/// across the layers, which is taken to fall as that of PETG does. Rubber keeps its volume, so TPU has almost 0.5.
pub const MATERIALS: [Material; 11] = [
    Material {
        name: "PLA",
        density: 1.24,
        strength_mpa: 51.0,
        across_mpa: 21.0,
        modulus_mpa: 2300.0,
        poisson: 0.38,
        source: "Prusament PLA, technical data sheet of 2021-10",
    },
    Material {
        name: "PETG",
        density: 1.27,
        strength_mpa: 31.9,
        across_mpa: 13.4,
        modulus_mpa: 1472.0,
        poisson: 0.38,
        source: "PolyLite PETG, technical data sheet V5.2",
    },
    Material {
        name: "ABS",
        density: 1.04,
        strength_mpa: 33.3,
        across_mpa: 25.4,
        modulus_mpa: 2174.0,
        poisson: 0.38,
        source: "PolyLite ABS, technical data sheet V5.2",
    },
    Material {
        name: "ASA",
        density: 1.07,
        strength_mpa: 43.8,
        across_mpa: 32.0,
        modulus_mpa: 2379.0,
        poisson: 0.38,
        source: "PolyLite ASA, technical data sheet V5.1",
    },
    Material {
        name: "PA12",
        density: 1.01,
        strength_mpa: 48.0,
        across_mpa: 48.0,
        modulus_mpa: 1700.0,
        poisson: 0.38,
        source: "HP 3D High Reusability PA 12, data sheet",
    },
    // It does not yield: the strength is the stress at which it tears, six times as long as before.
    Material {
        name: "TPU",
        density: 1.22,
        strength_mpa: 23.7,
        across_mpa: 6.4,
        modulus_mpa: 67.0,
        poisson: 0.48,
        source: "UltiMaker TPU 95A, technical data sheet v2.01 of 2025-09-15",
    },
    Material { name: "6061", density: 2.70, strength_mpa: 276.0, across_mpa: 276.0, modulus_mpa: 68.9e3, poisson: 0.33, source: ALUMINIUM },
    Material { name: "7075", density: 2.81, strength_mpa: 503.0, across_mpa: 503.0, modulus_mpa: 71.7e3, poisson: 0.33, source: ALUMINIUM },
    Material {
        name: "5052",
        density: 2.68,
        strength_mpa: 193.0,
        across_mpa: 193.0,
        modulus_mpa: 70.3e3,
        poisson: 0.33,
        source: "typical values of the Aluminum Association for temper H32",
    },
    Material {
        name: "304",
        density: 8.00,
        strength_mpa: 205.0,
        across_mpa: 205.0,
        modulus_mpa: 200.0e3,
        poisson: 0.3,
        source: "least yield strength of ASTM A240 for annealed sheet",
    },
    Material {
        name: "DC01",
        density: 7.85,
        strength_mpa: 140.0,
        across_mpa: 140.0,
        modulus_mpa: 210.0e3,
        poisson: 0.3,
        source: "data sheet DC01 / 1.0330 of Applus+ Laboratories, yield strength at 20 C",
    },
];

impl Material {
    /// Whether it stretches like rubber: it holds no thread, and what is computed for small strains says nothing about it. All others
    /// here are twenty times as stiff.
    pub fn is_soft(&self) -> bool {
        self.modulus_mpa < 500.0
    }

    pub fn named(name: &str) -> Option<Material> {
        MATERIALS.into_iter().find(|m| m.name.eq_ignore_ascii_case(name))
    }
}

/// How a solid comes into the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Made {
    /// Layer by layer along z.
    #[default]
    Printed,
    /// Cut from a block.
    Milled,
    /// Cut from a sheet with a laser and bent.
    Sheet,
}

/// Something bought that sits in a solid, such as a bearing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bought {
    pub name: String,
    /// The package that defines it, empty for the project itself, and its type there.
    pub package: String,
    pub part: String,
    /// Its z points out of the face it is mounted in.
    pub pose: Pose,
}

/// What a gear gives shape to in a solid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geared {
    pub name: String,
    pub gear: String,
    pub part: crate::gear::GearPart,
    /// From the axes of the gear to those of the solid.
    pub pose: Pose,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Push {
    /// Newtons.
    Force([f64; 3]),
    /// Newton metres, about an axis through the middle of the sides it acts on.
    Torque([f64; 3]),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Load {
    /// Loads of one name act together, others at another time.
    pub name: String,
    pub push: Push,
    /// Sides of features, such as `boss.side`.
    pub on: Vec<String>,
    pub span: Option<Span>,
}

/// Screws by which a solid is held.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Screwed {
    /// The feature that makes their holes.
    pub on: String,
    /// 4 for M4.
    pub wide_mm: f64,
    /// `8.8`
    pub class: String,
    /// What the thread is cut in and how deep they go into it; without it they have nuts.
    pub into: Option<String>,
    pub deep_mm: f64,
}

/// A metric thread, coarse, as in ISO 261.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    pub wide_mm: f64,
    pub pitch_mm: f64,
}

pub const THREADS: [Thread; 9] = [
    Thread { wide_mm: 2.0, pitch_mm: 0.4 },
    Thread { wide_mm: 2.5, pitch_mm: 0.45 },
    Thread { wide_mm: 3.0, pitch_mm: 0.5 },
    Thread { wide_mm: 4.0, pitch_mm: 0.7 },
    Thread { wide_mm: 5.0, pitch_mm: 0.8 },
    Thread { wide_mm: 6.0, pitch_mm: 1.0 },
    Thread { wide_mm: 8.0, pitch_mm: 1.25 },
    Thread { wide_mm: 10.0, pitch_mm: 1.5 },
    Thread { wide_mm: 12.0, pitch_mm: 1.75 },
];

impl Thread {
    /// At the flanks: ISO 724.
    fn flanks_mm(&self) -> f64 {
        self.wide_mm - 0.649_519 * self.pitch_mm
    }

    /// What pulls apart: ISO 898-1, 9.1.6.
    pub fn area_mm2(&self) -> f64 {
        let core = self.wide_mm - 1.226_869 * self.pitch_mm;
        std::f64::consts::PI / 4.0 * ((self.flanks_mm() + core) / 2.0).powi_(2)
    }

    /// Of the thread around it, what is sheared off when a screw so deep in it is pulled out: FED-STD-H28/2, with the
    /// nominal sizes.
    pub fn flank_mm2(&self, deep_mm: f64) -> f64 {
        let each = self.pitch_mm / 2.0 + (self.wide_mm - self.flanks_mm()) / 3f64.sqrt();
        std::f64::consts::PI * self.wide_mm * deep_mm / self.pitch_mm * each
    }
}

impl Screwed {
    pub fn thread(&self) -> Option<Thread> {
        THREADS.into_iter().find(|t| (t.wide_mm - self.wide_mm).abs() < 1e-9)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SolidSpec {
    pub name: String,
    /// What people call it, or empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brief: String,
    /// One of [`MATERIALS`], or empty.
    pub material: String,
    pub made: Made,
    pub bought: Vec<Bought>,
    pub geared: Vec<Geared>,
    /// `#rrggbb`
    pub color: String,
    /// Bought as it is, and not made.
    #[serde(default)]
    pub stock: Option<crate::assembly::Stock>,
    /// In the order in which they are made.
    pub features: Vec<Feature>,
    /// Those of the features that a sheet was bent to.
    #[serde(default)]
    pub flanges: Vec<crate::sheet::Flange>,
    /// Sides that do not move when a load acts.
    pub held: Vec<String>,
    /// Those of them that screws hold.
    #[serde(default)]
    pub screwed: Vec<Screwed>,
    pub loads: Vec<Load>,
    /// Features beside which a wall may be as thin as this, mm, because it is meant.
    #[serde(default)]
    pub thin: Vec<(String, f64)>,
    /// The way that looks at the bed of a printer: 0 for x and so on, and whether along it or against it. None: the way that takes least.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<(usize, bool)>,
    /// Holes that were written as `through`: as deep as the form that they begin in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<String>,
}

impl SolidSpec {
    pub fn new(name: &str, color: &str) -> SolidSpec {
        SolidSpec { name: name.into(), color: color.into(), ..SolidSpec::default() }
    }

    fn with(mut self, name: &str, work: Work) -> SolidSpec {
        self.features.push(Feature { name: name.into(), work, span: None });
        self
    }

    pub fn add(self, name: &str, form: Form, places: &[Pose]) -> SolidSpec {
        self.with(name, Work::Add { form, places: places.to_vec() })
    }

    /// Its form if that comes from a file.
    pub fn drawn(&self) -> Option<&Drawn> {
        self.features.iter().find_map(|f| if let Work::File(d) = &f.work { Some(d) } else { None })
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
    fn plastics_weigh_the_same_everywhere() {
        for p in crate::PLASTICS {
            assert_eq!(Material::named(p.name).map(|m| m.density), Some(p.density));
        }
    }

    #[test]
    fn faces_are_seen_from_outside() {
        for (axis, forwards, x, y) in [
            (0, true, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            (0, false, [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
            (1, true, [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            (1, false, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            (2, true, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            (2, false, [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        ] {
            let p = Pose::facing(axis, forwards);
            let mut z = [0.0; 3];
            z[axis] = if forwards { 1.0 } else { -1.0 };
            let turned = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| p.direction(v));
            assert_eq!(turned, [x, y, z], "{axis} {forwards}");
        }
        let block = Form::Box { low: [0.0; 3], high: [6.0, 4.0, 2.0] };
        let left = block.flat("left").unwrap();
        assert_eq!((left.out.at_mm, left.depth), ([0.0, 2.0, 1.0], 6.0));
        assert_eq!(Form::Cylinder { radius: 1.0, height: 2.0 }.flat("left"), None);
    }

    /// Area and length of a line of straight pieces and arcs.
    fn size(l: &Loop) -> (f64, f64) {
        let Loop::Path { start, pieces } = l else { panic!("a path") };
        let (mut area, mut length, mut from) = (0.0, 0.0, *start);
        for p in pieces {
            let chord = (p.to[0] - from[0]).hypot_(p.to[1] - from[1]);
            area += (from[0] * p.to[1] - from[1] * p.to[0]) / 2.0;
            length += chord;
            if let Some(v) = p.via {
                // The middle of the arc lies h from that of the chord.
                let h = (v[0] - (from[0] + p.to[0]) / 2.0).hypot_(v[1] - (from[1] + p.to[1]) / 2.0);
                let r = (chord * chord / 4.0 + h * h) / (2.0 * h);
                let angle = 4.0 * (2.0 * h / chord).atan_();
                // To the right of the chord it bends to the left, and encloses more.
                let left = (p.to[0] - from[0]) * (v[1] - from[1]) - (p.to[1] - from[1]) * (v[0] - from[0]);
                area -= left.signum() * r * r * (angle - angle.sin_()) / 2.0;
                length += r * angle - chord;
            }
            from = p.to;
        }
        assert_eq!(from, *start);
        (area, length)
    }

    #[test]
    fn lines_around_circles() {
        use std::f64::consts::PI;
        let close = |l: &Loop, area: f64, length: f64| {
            let (a, b) = size(l);
            assert!((a - area).abs() < 1e-9 && (b - length).abs() < 1e-9, "{a} {b} instead of {area} {length}");
        };
        // A convex line drawn r outside of a polygon: area A + L r + pi r2, length L + 2 pi r.
        let corners = [[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [0.0, 20.0], [15.0, 10.0]].map(|c| (c, 3.0));
        close(&Loop::around(&corners).unwrap(), 600.0 + 100.0 * 3.0 + 9.0 * PI, 100.0 + 6.0 * PI);
        close(&Loop::around(&corners.map(|c| (c.0, 0.0))).unwrap(), 600.0, 100.0);
        // Two different ones: the sides touch both.
        let (ra, rb, d) = (5.0_f64, 3.0, 20.0);
        let half = ((ra - rb) / d).acos_();
        let area = ra * ra * (PI - half) + rb * rb * half + (ra + rb) * d * half.sin_();
        let length = 2.0 * (ra * (PI - half) + rb * half + d * half.sin_());
        for turn in 0..12 {
            let (y, x) = (f64::from(turn) * PI / 6.0).sin_cos_();
            close(&Loop::around(&[([0.0; 2], ra), ([d * x, d * y], rb)]).unwrap(), area, length);
        }
        // Small ones on two sides of a large one, which is touched twice.
        let three = Loop::around(&[([-d, 0.0], rb), ([0.0; 2], ra), ([d, 0.0], rb)]).unwrap();
        close(&three, 2.0 * area - ra * ra * PI, 2.0 * length - 2.0 * ra * PI);
        assert_eq!(Loop::around(&[([0.0; 2], 5.0), ([1.0, 0.0], 3.0)]), Some(Loop::circle([0.0; 2], 5.0)));
        assert_eq!(Loop::around(&[]), None);
    }

    #[test]
    fn rounded_corners() {
        use std::f64::consts::PI;
        let l = [[0.0, 0.0], [20.0, 0.0], [20.0, 5.0], [5.0, 5.0], [5.0, 20.0], [0.0, 20.0]];
        let (area, length) = size(&Loop::rounded(&l.map(|c| (c, 0.0))).unwrap());
        assert_eq!((area, length), (175.0, 80.0));
        // Five corners lose what a sixth gains.
        let r = 2.0;
        let (area, length) = size(&Loop::rounded(&l.map(|c| (c, r))).unwrap());
        let corner = (1.0 - PI / 4.0) * r * r;
        assert!((area - (175.0 - 4.0 * corner)).abs() < 1e-9, "{area}");
        assert!((length - (80.0 - 6.0 * (2.0 - PI / 2.0) * r)).abs() < 1e-9);
        assert_eq!(Loop::rounded(&l.map(|c| (c, 3.0))), Err(1));
        assert!(Loop::rounded(&l.map(|c| (c, 2.5))).is_ok(), "nothing straight is left at the ends");
    }
}
