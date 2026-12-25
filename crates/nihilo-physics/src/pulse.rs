//! How warm copper gets while a current lasts: a stalled motor, a short circuit until a fuse
//! or a switch ends it. docs/PHYSICS.md, "Pulses", has the equations and the errors.

use crate::copper::{RESISTIVITY, RESISTIVITY_PER_KELVIN, warmer};
use crate::heat::{LAMINATE_ACROSS, LAMINATE_ALONG};
use nihilo_ir::math::Exact as _;
use std::f64::consts::PI;

/// Joules per cubic metre and kelvin: 8960 kg/m3 of 385 J/kgK.
pub(crate) const COPPER_CAPACITY: f64 = 3.45e6;
/// 1900 kg/m3 of about 1000 J/kgK. Datasheets of laminates seldom say it: an estimate, good to
/// some 15 %, which are 8 % of a rise.
pub(crate) const LAMINATE_CAPACITY: f64 = 1.9e6;
/// Copper melts.
pub const MELTS_C: f64 = 1085.0;
/// Laminate decomposes, and lets go of the copper that it has cooled until then. Datasheets of
/// FR-4 have 300 to 350 C for 5 % of the mass gone within minutes: an estimate for seconds.
pub const CHARS_C: f64 = 300.0;

/// Copper on an outer face of a board, long against its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub width_mm: f64,
    pub copper_um: f64,
    pub board_mm: f64,
}

/// Seconds after which `amps_per_mm2` have warmed copper that gives nothing away.
pub fn alone_seconds(amps_per_mm2: f64, from_c: f64, to_c: f64) -> f64 {
    let squared = (amps_per_mm2 * 1e6).powi_(2);
    COPPER_CAPACITY / (RESISTIVITY * RESISTIVITY_PER_KELVIN * squared) * (warmer(to_c) / warmer(from_c)).ln_()
}

impl Strip {
    /// Its temperature when `amps` have flowed for `seconds`, all of it at `start_c` before. No
    /// more than [`MELTS_C`].
    pub fn after(&self, amps: f64, seconds: f64, start_c: f64) -> f64 {
        self.follow(amps, seconds, start_c, MELTS_C).1
    }

    /// Seconds until it is as warm as `limit_c`. None if `longest` does not suffice.
    pub fn lasts(&self, amps: f64, start_c: f64, limit_c: f64, longest: f64) -> Option<f64> {
        let (seconds, celsius) = self.follow(amps, longest, start_c, limit_c);
        (celsius >= limit_c).then_some(seconds)
    }

    /// Goes on until time or temperature is reached, whichever comes first.
    fn follow(&self, amps: f64, seconds: f64, start_c: f64, limit_c: f64) -> (f64, f64) {
        let body = Slices::new(self, amps, start_c);
        let mut rise = vec![0.0; body.farther.len()];
        let (mut now, mut step) = (0.0, 1e-3 * alone_seconds(amps / (self.width_mm * self.copper_um * 1e-3), start_c, start_c + 1.0));
        while now < seconds && start_c + rise[0] < limit_c {
            let last = step >= seconds - now;
            let tried = if last { seconds - now } else { step };
            // One step and two of half its length: what they differ by is what is still missing.
            let next = body.advance(&rise, tried).zip(body.advance(&rise, tried / 2.0).and_then(|r| body.advance(&r, tried / 2.0)));
            let Some((whole, halves)) = next.filter(|(_, h)| h[0] - rise[0] < 0.5 + 0.02 * rise[0]) else {
                step = tried / 2.0;
                continue;
            };
            let next: Vec<f64> = whole.iter().zip(&halves).map(|(w, h)| 2.0 * h - w).collect();
            if start_c + next[0] >= limit_c {
                let share = (limit_c - start_c - rise[0]) / (next[0] - rise[0]);
                return (now + share * tried, limit_c);
            }
            now = if last { seconds } else { now + tried };
            rise = next;
            step = 1.3 * tried;
        }
        (now, start_c + rise[0])
    }
}

/// The copper and what lies around it, slice by slice farther away, per metre of its length.
struct Slices {
    /// Joules per kelvin.
    capacity: Vec<f64>,
    /// Watts per kelvin to the next slice; nothing beyond the last one.
    farther: Vec<f64>,
    /// Watts at the beginning, and what each kelvin adds.
    heat: (f64, f64),
}

impl Slices {
    /// In lengths across the board, in which laminate conducts alike in all directions, heat
    /// passes a strip at once and a wire of a quarter of its width from far away: at a distance
    /// `z` through `pi (width / 4 + z)`. Beyond the thickness of the board it runs along it to
    /// both sides.
    fn new(s: &Strip, amps: f64, start_c: f64) -> Slices {
        const SLICES_PER_STEP: f64 = 1.12;
        let section = s.width_mm * s.copper_um * 1e-9;
        let stretch = (LAMINATE_ACROSS / LAMINATE_ALONG).sqrt();
        let (wide, thick) = (s.width_mm * 1e-3 * stretch, s.board_mm * 1e-3);
        let across = |z: f64| if z < thick { PI * (wide / 4.0 + z) } else { 2.0 * thick };
        let mut capacity = vec![section * COPPER_CAPACITY];
        let mut farther = Vec::new();
        // Each slice is thin against the distance and against the foil's own depth of heat.
        let (mut z, mut thin, mut half) = (0.0, 0.2 * s.copper_um * 1e-6, 0.0);
        while z < REACH_M {
            let area = across(z + thin / 2.0) / stretch;
            capacity.push(area * thin * LAMINATE_CAPACITY);
            let to_middle = thin / 2.0 / (LAMINATE_ACROSS * area);
            farther.push(1.0 / (half + to_middle));
            (z, half, thin) = (z + thin, to_middle, thin * SLICES_PER_STEP);
        }
        farther.push(0.0);
        let watts = amps * amps * RESISTIVITY / section;
        Slices { capacity, farther, heat: (watts * warmer(start_c), watts * RESISTIVITY_PER_KELVIN) }
    }

    /// One implicit step. None where the copper would run away within it.
    fn advance(&self, rise: &[f64], step: f64) -> Option<Vec<f64>> {
        let n = rise.len();
        let mut diagonal: Vec<f64> =
            (0..n).map(|i| self.capacity[i] / step + self.farther[i] + if i > 0 { self.farther[i - 1] } else { -self.heat.1 }).collect();
        let mut out: Vec<f64> = (0..n).map(|i| self.capacity[i] / step * rise[i] + if i == 0 { self.heat.0 } else { 0.0 }).collect();
        // From the outside in, so that the copper comes last.
        for i in (1..n).rev() {
            let share = self.farther[i - 1] / diagonal[i];
            diagonal[i - 1] -= share * self.farther[i - 1];
            out[i - 1] += share * out[i];
        }
        if diagonal[0] <= 0.0 {
            return None;
        }
        out[0] /= diagonal[0];
        for i in 1..n {
            out[i] = (out[i] + self.farther[i - 1] * out[i - 1]) / diagonal[i];
        }
        Some(out)
    }
}

/// Heat does not get farther than this in minutes, metres.
const REACH_M: f64 = 0.1;
