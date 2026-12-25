//! Vectors, rotations and masses in space.

use nihilo_ir::math::Exact as _;
use nihilo_ir::{machine, solid};
use serde::{Deserialize, Serialize};
use std::array::from_fn;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    from_fn(|i| a[i] + b[i])
}
pub fn sub(a: V3, b: V3) -> V3 {
    from_fn(|i| a[i] - b[i])
}
pub fn scale(a: V3, s: f64) -> V3 {
    a.map(|x| x * s)
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
/// `None` for what has no direction.
pub fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    (n > 1e-10 && n.is_finite()).then(|| scale(a, 1.0 / n))
}

/// A unit quaternion, w x y z.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn(pub [f64; 4]);

impl Turn {
    pub const NONE: Turn = Turn([1.0, 0.0, 0.0, 0.0]);

    /// Of any length but 0.
    pub fn new(q: [f64; 4]) -> Option<Turn> {
        let n = q.iter().map(|x| x * x).sum::<f64>().sqrt();
        (n > 1e-10 && n.is_finite()).then(|| Turn(q.map(|x| x / n)))
    }
    /// About a unit vector.
    pub fn about(axis: V3, angle: f64) -> Turn {
        let (s, c) = (angle / 2.0).sin_cos_();
        Turn([c, s * axis[0], s * axis[1], s * axis[2]])
    }
    /// `inner` within this one, seen from outside.
    pub fn carry(self, inner: Turn) -> Turn {
        let ([aw, ax, ay, az], [bw, bx, by, bz]) = (self.0, inner.0);
        let q = [
            aw * bw - ax * bx - ay * by - az * bz,
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
        ];
        Turn::new(q).unwrap_or(Turn::NONE)
    }
    pub fn back(self) -> Turn {
        let [w, x, y, z] = self.0;
        Turn([w, -x, -y, -z])
    }
    /// The axes that it gives, as rows of a matrix.
    pub fn matrix(self) -> [V3; 3] {
        let [w, x, y, z] = self.0;
        [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
            [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
            [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
        ]
    }
    /// From the images of the three axes, as columns.
    pub fn from_columns(x: V3, y: V3, z: V3) -> Turn {
        // The largest of the four stands below the root, for the sake of accuracy.
        let w = 1.0 + x[0] + y[1] + z[2];
        let q = if w > 1.0 {
            [w, y[2] - z[1], z[0] - x[2], x[1] - y[0]]
        } else if x[0] >= y[1] && x[0] >= z[2] {
            [y[2] - z[1], 1.0 + x[0] - y[1] - z[2], x[1] + y[0], z[0] + x[2]]
        } else if y[1] >= z[2] {
            [z[0] - x[2], x[1] + y[0], 1.0 - x[0] + y[1] - z[2], y[2] + z[1]]
        } else {
            [x[1] - y[0], z[0] + x[2], y[2] + z[1], 1.0 - x[0] - y[1] + z[2]]
        };
        Turn::new(q).unwrap_or(Turn::NONE)
    }
    /// The shortest way that brings z to `to`, a unit vector.
    pub fn z_to(to: V3) -> Turn {
        match unit(cross([0.0, 0.0, 1.0], to)) {
            Some(axis) => Turn::about(axis, norm(cross([0.0, 0.0, 1.0], to)).atan2_(to[2])),
            None if to[2] < 0.0 => Turn([0.0, 1.0, 0.0, 0.0]),
            None => Turn::NONE,
        }
    }
    pub fn apply(self, v: V3) -> V3 {
        self.matrix().map(|row| dot(row, v))
    }
    /// Roll, pitch and yaw about the fixed axes x, y, z, as in URDF.
    pub fn roll_pitch_yaw(self) -> V3 {
        let m = self.matrix();
        let pitch = (-m[2][0]).atan2_(m[2][1].hypot_(m[2][2]));
        if m[2][1].hypot_(m[2][2]) < 1e-9 {
            // Roll and yaw turn about the same axis: all of it is yaw.
            return [0.0, pitch, (-m[0][1]).atan2_(m[1][1])];
        }
        [m[2][1].atan2_(m[2][2]), pitch, m[1][0].atan2_(m[0][0])]
    }
    pub fn from_roll_pitch_yaw([r, p, y]: V3) -> Turn {
        let [x_axis, y_axis, z_axis] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        Turn::about(z_axis, y).carry(Turn::about(y_axis, p)).carry(Turn::about(x_axis, r))
    }
}

/// Where something stands in something else, in metres. Outside of this crate places are [`solid::Pose`], in
/// millimetres; `From` is the only way from one to the other.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub at: V3,
    pub turn: Turn,
}

impl Pose {
    pub const NONE: Pose = Pose { at: [0.0; 3], turn: Turn::NONE };

    /// Where `inner`, which stands in this one, is seen from outside. [`solid::Pose::then`] goes the other way round:
    /// from the inside out.
    pub fn carry(self, inner: Pose) -> Pose {
        Pose { at: self.apply(inner.at), turn: self.turn.carry(inner.turn) }
    }
    pub fn apply(self, point: V3) -> V3 {
        add(self.at, self.turn.apply(point))
    }
    pub fn back(self) -> Pose {
        let turn = self.turn.back();
        Pose { at: scale(turn.apply(self.at), -1.0), turn }
    }
    pub fn moved(self, by: V3) -> Pose {
        Pose { at: add(self.at, by), ..self }
    }
}

impl From<solid::Pose> for Pose {
    fn from(p: solid::Pose) -> Pose {
        Pose { at: scale(p.at_mm, 1e-3), turn: Turn::new(p.quat).unwrap_or(Turn::NONE) }
    }
}

impl From<machine::Mass> for Mass {
    fn from(m: machine::Mass) -> Mass {
        Mass { kg: m.kg, centre: scale(m.centre_mm, 1e-3), inertia: m.inertia }
    }
}

/// How something rigid resists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mass {
    pub kg: f64,
    pub centre: V3,
    /// kg m2 about the centre along the axes of the frame: xx yy zz xy xz yz.
    pub inertia: [f64; 6],
}

impl Mass {
    /// The same thing seen from outside of a frame that stands at `pose`.
    pub fn at(self, pose: Pose) -> Mass {
        let r = pose.turn.matrix();
        let [xx, yy, zz, xy, xz, yz] = self.inertia;
        let i = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]];
        // (R I) R', and I is symmetric
        let ri = r.map(|row| i.map(|column| dot(row, column)));
        let of = |a: usize, b: usize| dot(ri[a], r[b]);
        Mass { kg: self.kg, centre: pose.apply(self.centre), inertia: [of(0, 0), of(1, 1), of(2, 2), of(0, 1), of(0, 2), of(1, 2)] }
    }
    pub fn plus(self, other: Mass) -> Mass {
        let kg = self.kg + other.kg;
        if kg <= 0.0 {
            return Mass { kg: 0.0, ..self };
        }
        let centre = scale(add(scale(self.centre, self.kg), scale(other.centre, other.kg)), 1.0 / kg);
        let [a, b] = [self.about(centre), other.about(centre)];
        Mass { kg, centre, inertia: from_fn(|i| a[i] + b[i]) }
    }
    /// Inertia about another point.
    pub fn about(self, point: V3) -> [f64; 6] {
        let [x, y, z] = sub(self.centre, point);
        let more = [y * y + z * z, x * x + z * z, x * x + y * y, -x * y, -x * z, -y * z];
        from_fn(|i| self.inertia[i] + self.kg * more[i])
    }
    /// Inertia about a line through a point, along a unit vector.
    pub fn around(self, point: V3, axis: V3) -> f64 {
        let [xx, yy, zz, xy, xz, yz] = self.about(point);
        let [x, y, z] = axis;
        xx * x * x + yy * y * y + zz * z * z + 2.0 * (xy * x * y + xz * x * z + yz * y * z)
    }
    /// Whether something can weigh like this: no principal moment is negative or larger than the
    /// two others together, but for rounding in the file it comes from.
    pub fn possible(self) -> bool {
        let [xx, yy, zz, xy, xz, yz] = self.inertia;
        let half = (xx + yy + zz) / 2.0;
        // The moments of the mass itself, half - I, may have no negative eigenvalue.
        let (a, b, c, d, e, f) = (half - xx, half - yy, half - zz, -xy, -xz, -yz);
        let slack = 1e-3 * half.abs();
        let minors = [a * b - d * d, a * c - e * e, b * c - f * f];
        let all = a * (b * c - f * f) - d * (d * c - f * e) + e * (d * f - b * e);
        self.kg >= 0.0
            && self.inertia.iter().chain(&self.centre).all(|x| x.is_finite())
            && [a, b, c].iter().all(|&x| x >= -slack)
            && minors.iter().all(|&x| x >= -slack * half)
            && all >= -slack * half * half
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[f64], b: &[f64]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12)
    }

    #[test]
    fn turns() {
        let x = Turn::about([1.0, 0.0, 0.0], 0.3);
        let z = Turn::about([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2);
        assert!(near(&z.apply([1.0, 0.0, 0.0]), &[0.0, 1.0, 0.0]));
        let both = z.carry(x);
        assert!(near(&both.apply([0.1, 0.2, 0.3]), &z.apply(x.apply([0.1, 0.2, 0.3]))));
        assert!(near(&both.carry(both.back()).0, &Turn::NONE.0));
        for t in [x, z, both, Turn([0.0, 1.0, 0.0, 0.0]), Turn([0.0, 0.0, 1.0, 0.0]), Turn([0.0, 0.0, 0.0, 1.0])] {
            let m = t.matrix();
            let column = |i: usize| [m[0][i], m[1][i], m[2][i]];
            for other in [Turn::from_columns(column(0), column(1), column(2)), Turn::from_roll_pitch_yaw(t.roll_pitch_yaw())] {
                assert!(other.matrix().iter().zip(m).all(|(a, b)| near(a, &b)), "{t:?} {other:?}");
            }
        }
        let steep = Turn::from_roll_pitch_yaw([0.4, std::f64::consts::FRAC_PI_2, 0.1]);
        let again = Turn::from_roll_pitch_yaw(steep.roll_pitch_yaw());
        assert!(again.matrix().iter().zip(steep.matrix()).all(|(a, b)| near(a, &b)));
        for to in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.6, 0.0, 0.8], [0.0, -0.6, -0.8]] {
            assert!(near(&Turn::z_to(to).apply([0.0, 0.0, 1.0]), &to));
        }
    }

    /// The two kinds of poses are put together in opposite order; whoever mixes them up stands somewhere else.
    #[test]
    fn a_pose_in_millimetres_is_the_same_place() {
        let outer = solid::Pose::at(100.0, 20.0, -5.0).turned([1.0, 2.0, 0.5], 70.0);
        let inner = solid::Pose::at(-30.0, 0.0, 250.0).turned([0.0, 1.0, 1.0], -130.0);
        let (o, i) = (Pose::from(outer), Pose::from(inner));
        let both = inner.then(&outer);
        let p = [12.0, -7.0, 3.0];
        let there = scale(both.point(p), 1e-3);
        assert!(near(&o.carry(i).apply(scale(p, 1e-3)), &there));
        assert!(near(&Pose::from(both).apply(scale(p, 1e-3)), &there));
        assert!(!near(&i.carry(o).apply(scale(p, 1e-3)), &there));
    }

    /// A rod out of two halves weighs like the whole one: m l2 / 12.
    #[test]
    fn masses_add_up() {
        let half = Mass { kg: 1.0, centre: [0.0; 3], inertia: [0.0, 1.0 / 12.0, 1.0 / 12.0, 0.0, 0.0, 0.0] };
        let rod = half.at(Pose::NONE.moved([0.5, 0.0, 0.0])).plus(half.at(Pose::NONE.moved([1.5, 0.0, 0.0])));
        assert!(near(&rod.centre, &[1.0, 0.0, 0.0]));
        assert!(near(&rod.inertia, &[0.0, 8.0 / 12.0, 8.0 / 12.0, 0.0, 0.0, 0.0]));
        assert!((rod.around([0.0; 3], [0.0, 0.0, 1.0]) - 8.0 / 3.0).abs() < 1e-12);
        let turned = rod.at(Pose { at: [0.0; 3], turn: Turn::about([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2) });
        assert!(near(&turned.centre, &[0.0, 1.0, 0.0]) && near(&turned.inertia, &[8.0 / 12.0, 0.0, 8.0 / 12.0, 0.0, 0.0, 0.0]));
        assert!(rod.possible() && !Mass { inertia: [1.0, 1.0, 3.0, 0.0, 0.0, 0.0], ..rod }.possible());
    }
}
