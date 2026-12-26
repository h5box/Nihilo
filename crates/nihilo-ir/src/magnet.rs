//! The magnet on the end of a shaft, above a chip that tells its angle.

use crate::math::Exact as _;
use crate::{Design, Face, PartId, Range};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Sintered NdFeB with the flux density that stays without a field against it, tesla at 20 °C: from the grade tables of
/// couragemagnet.com and radialmagnet.com, 2026-12-26.
pub const GRADES: &[(&str, f64, f64)] =
    &[("N35", 1.17, 1.22), ("N42", 1.28, 1.32), ("N45", 1.32, 1.38), ("N48", 1.38, 1.42), ("N52", 1.43, 1.48)];
/// What of it goes with every kelvin: all these grades at smmagnetics.com and magnetapplications.com.
const PER_KELVIN: f64 = -0.0012;
/// Steps around the magnet. The sum converges like a power of them: ten times as many change no digit that is shown.
const AROUND: usize = 256;

/// A magnet that is magnetized across and turns above the middle of a chip: round, or a block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShaftMagnet {
    /// Of a block the side from pole to pole.
    pub across_mm: f64,
    /// The other side of a block; none of a round one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wide_mm: Option<f64>,
    pub thick_mm: f64,
    /// Of [`GRADES`].
    pub grade: String,
    pub over: PartId,
    /// From the top of the chip to the magnet, or from the outside of the enclosure.
    pub gap_mm: Range,
    pub outside: bool,
}

/// What a chip asks of the magnet above it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Felt {
    /// Millitesla.
    pub field: Range,
    /// How far below the top of the case it is measured.
    pub deep_mm: f64,
    /// Upright, on a circle with this radius; without one in the plane of the chip, on the axis.
    pub circle_mm: Option<f64>,
}

impl ShaftMagnet {
    /// Tesla at 20 °C, from the weakest to the strongest piece.
    fn remains(&self) -> Range {
        let (_, low, high) = GRADES.iter().find(|g| g.0 == self.grade).copied().unwrap_or(("", f64::NAN, f64::NAN));
        Range::new(low, high)
    }

    /// From the top of the chip to the magnet at its nearest and its farthest.
    pub fn away_mm(&self, d: &Design) -> Range {
        let own = d.body(self.over).top_mm();
        let case = d.enclosure.as_ref().filter(|_| self.outside).map_or(0.0, |e| {
            let inside = if d.is_below(self.over) { e.below_mm } else { d.stack().above_mm + e.above_mm };
            inside + e.wall_mm - own
        });
        Range::new(self.gap_mm.min + case, self.gap_mm.max + case)
    }

    /// Millitesla where the chip measures, for a piece that keeps `remains` tesla and is `away_mm` above the case.
    pub fn field(&self, felt: &Felt, remains: f64, away_mm: f64) -> f64 {
        let near = away_mm + felt.deep_mm;
        let half = self.across_mm / 2.0;
        let one = |z: f64| match (self.wide_mm, felt.circle_mm) {
            (None, Some(r)) => upright(half, r, z),
            (None, None) => across(half, z),
            (Some(wide), Some(r)) => block_upright((half, wide / 2.0), r, z),
            (Some(wide), None) => block_across((half, wide / 2.0), z),
        };
        1000.0 * remains * (one(near) - one(near + self.thick_mm)).abs()
    }

    /// The same over all pieces, distances and temperatures.
    pub fn fields(&self, felt: &Felt, away_mm: Range, celsius: Range) -> Range {
        let warm = |c: f64| 1.0 + PER_KELVIN * (c - 20.0);
        let all = self.remains();
        let field = |remains: f64, away: f64| self.field(felt, remains, away);
        Range::new(field(all.min * warm(celsius.max), away_mm.max), field(all.max * warm(celsius.min), away_mm.min))
    }

    /// `6 x 2.5 mm`, or `6 x 6 x 2.5 mm` of a block.
    pub fn size(&self) -> String {
        let wide = self.wide_mm.map_or(String::new(), |w| format!("{w} x "));
        format!("{} x {wide}{} mm", self.across_mm, self.thick_mm)
    }

    /// The side of the case that lies between.
    pub fn half(&self, d: &Design) -> Face {
        if d.is_below(self.over) { Face::Bottom } else { Face::Top }
    }
}

/// Share of what remains in the magnet that is found upright at `r` from the axis and `z` below the face of a magnet without an
/// end: the charge on its side, which goes with the cosine around it, integrated along the magnet in closed form.
fn upright(radius: f64, r: f64, z: f64) -> f64 {
    let one = |k: usize| {
        let c = (TAU * k as f64 / AROUND as f64).cos_();
        c / (radius * radius + r * r - 2.0 * radius * r * c + z * z).sqrt()
    };
    radius / (4.0 * PI) * (0..AROUND).map(one).sum::<f64>() * TAU / AROUND as f64
}

/// The same in the plane of the chip, on the axis. It grows from the face of the magnet, so the end that is farther has more.
fn across(radius: f64, z: f64) -> f64 {
    z / radius.hypot_(z) / 4.0
}

/// The same of a block, with half its sides, at `r` from the axis towards a pole, where it is strongest: two faces with opposite
/// charge.
fn block_upright((half, side): (f64, f64), r: f64, z: f64) -> f64 {
    let face = |dx: f64| (side / dx.hypot_(z)).asinh_();
    (face(r - half) - face(r + half)) / TAU
}

fn block_across((half, side): (f64, f64), z: f64) -> f64 {
    (side * z / (half * (half * half + side * side + z * z).sqrt())).atan_() / PI
}

#[cfg(test)]
mod tests {
    use super::*;

    fn magnet(across_mm: f64, thick_mm: f64) -> ShaftMagnet {
        let gap_mm = Range::new(1.0, 1.0);
        ShaftMagnet { across_mm, wide_mm: None, thick_mm, grade: "N35".into(), over: 0, gap_mm, outside: false }
    }

    /// All charge of the magnet as points, with Coulomb's law for each: tesla across and upright at (r, 0), z below.
    fn points(m: &ShaftMagnet, r: f64, z: f64) -> (f64, f64) {
        const N: usize = 400;
        let radius = m.across_mm / 2.0;
        let (mut x, mut up) = (0.0, 0.0);
        for i in 0..N {
            let (s, c) = (TAU * (i as f64 + 0.5) / N as f64).sin_cos_();
            for k in 0..N {
                let high = z + m.thick_mm * (k as f64 + 0.5) / N as f64;
                let (dx, dy) = (r - radius * c, -radius * s);
                let far = (dx * dx + dy * dy + high * high).sqrt();
                let charge = c * radius * (TAU / N as f64) * (m.thick_mm / N as f64) / (4.0 * PI);
                x += charge * dx / (far * far * far);
                up += charge * high / (far * far * far);
            }
        }
        (x.abs(), up.abs())
    }

    #[test]
    fn as_every_charge_alone() {
        for (d, h, r, z) in [(6.0, 2.5, 1.1, 0.8), (6.0, 2.5, 1.1, 2.3), (10.0, 5.0, 1.0, 5.8), (4.0, 2.0, 1.0, 0.5)] {
            let m = magnet(d, h);
            let (x, up) = points(&m, r, z);
            let felt = |circle_mm| Felt { field: Range::new(0.0, 1.0), deep_mm: 0.0, circle_mm };
            let own = m.field(&felt(Some(r)), 1.0, z) / 1000.0;
            assert!((own / up - 1.0).abs() < 1e-3, "{own} {up}");
            let own = m.field(&felt(None), 1.0, z) / 1000.0;
            let (on_axis, _) = points(&m, 0.0, z);
            assert!((own / on_axis - 1.0).abs() < 1e-3 && x > 0.0, "{own} {on_axis}");
        }
    }

    #[test]
    fn a_block_as_every_charge_alone() {
        const N: usize = 300;
        for (a, b, h, r, z) in [(6.0, 6.0, 2.5, 1.1, 0.8), (6.0, 6.0, 2.5, 1.1, 2.3), (8.0, 4.0, 3.0, 1.0, 1.5), (4.0, 10.0, 2.0, 3.0, 0.7)]
        {
            let (mut up, mut on_axis) = (0.0, 0.0);
            for i in 0..N {
                let dy = b * ((i as f64 + 0.5) / N as f64 - 0.5);
                for k in 0..N {
                    let high = z + h * (k as f64 + 0.5) / N as f64;
                    let charge = (b / N as f64) * (h / N as f64) / (4.0 * PI);
                    for pole in [1.0, -1.0] {
                        let far = |dx: f64| (dx * dx + dy * dy + high * high).sqrt().powi_(3);
                        up += pole * charge * high / far(r - pole * a / 2.0);
                        on_axis += charge * a / 2.0 / far(a / 2.0);
                    }
                }
            }
            let m = ShaftMagnet { wide_mm: Some(b), ..magnet(a, h) };
            let felt = |circle_mm| Felt { field: Range::new(0.0, 1.0), deep_mm: 0.0, circle_mm };
            let own = [m.field(&felt(Some(r)), 1.0, z), m.field(&felt(None), 1.0, z)].map(|x| x / 1000.0);
            assert!((own[0] / up - 1.0).abs() < 1e-3 && (own[1] / on_axis - 1.0).abs() < 1e-3, "{own:?} {up} {on_axis}");
        }
    }

    /// From afar a magnet is a dipole: B = Br V / (4 pi z^3), beside its axis.
    #[test]
    fn from_afar_a_dipole() {
        let m = magnet(6.0, 2.0);
        let felt = Felt { field: Range::new(0.0, 1.0), deep_mm: 0.0, circle_mm: None };
        let dipole = 1000.0 * 1.2 * (PI * 9.0 * 2.0) / (4.0 * PI * 301f64.powi_(3));
        assert!((m.field(&felt, 1.2, 300.0) / dipole - 1.0).abs() < 1e-3);
    }
}
