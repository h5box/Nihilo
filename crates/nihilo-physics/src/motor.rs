//! A motor as two bodies, its winding and its housing: how warm both get, at rest and after
//! seconds of stall.
//!
//! The resistance of copper grows in proportion to its temperature, so the equations stay linear
//! and are solved exactly; a winding that heats itself faster than it cools runs away in them as
//! it does on the bench.

use crate::copper::{RESISTIVITY_PER_KELVIN, warmer};
use nihilo_ir::math::Exact as _;

/// The numbers that a datasheet of a motor states.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    /// Winding to housing and housing to air, K/W.
    pub winding_k_w: f64,
    pub housing_k_w: f64,
    /// Time constants, seconds: of the winding against a housing that stays as warm as it is, and
    /// of the housing against the air.
    pub winding_s: f64,
    pub housing_s: f64,
}

/// What heats it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    /// In the winding if it had 20 C.
    pub copper_watts: f64,
    /// In iron and bearings, given to the housing; also from a board that is fixed to it.
    pub other_watts: f64,
    pub air_c: f64,
}

/// Temperatures, °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warm {
    pub winding_c: f64,
    pub housing_c: f64,
}

/// Of three phases with sinusoidal currents at 20 C, from the resistance between two of the
/// terminals as it was measured at `at_c`. `amps_rms` in each wire. The sum is the same for star
/// and triangle.
pub fn three_phase_watts(amps_rms: f64, terminal_ohms: f64, at_c: f64) -> f64 {
    1.5 * amps_rms * amps_rms * terminal_ohms / warmer(at_c)
}

impl Motor {
    /// Change of both temperatures per second, as `m x + b`, `x` being kelvin above the air.
    fn rates(&self, l: &Load) -> ([[f64; 2]; 2], [f64; 2]) {
        // Joules per kelvin.
        let (winding, housing) = (self.winding_s / self.winding_k_w, self.housing_s / self.housing_k_w);
        let (across, away) = (1.0 / self.winding_k_w, 1.0 / self.housing_k_w);
        let m = [
            [(l.copper_watts * RESISTIVITY_PER_KELVIN - across) / winding, across / winding],
            [across / housing, -(across + away) / housing],
        ];
        (m, [l.copper_watts * warmer(l.air_c) / winding, l.other_watts / housing])
    }

    /// Where both temperatures come to rest. None if the winding runs away.
    pub fn rest(&self, l: &Load) -> Option<Warm> {
        let (m, b) = self.rates(l);
        let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        // The sum of the two rates of decay is negative and their product positive.
        if !(m[0][0] + m[1][1] < 0.0 && det > 0.0) {
            return None;
        }
        let x = [(m[0][1] * b[1] - m[1][1] * b[0]) / det, (m[1][0] * b[0] - m[0][0] * b[1]) / det];
        Some(Warm { winding_c: l.air_c + x[0], housing_c: l.air_c + x[1] })
    }

    pub fn after(&self, l: &Load, from: Warm, seconds: f64) -> Warm {
        let (m, b) = self.rates(l);
        let x = [from.winding_c - l.air_c, from.housing_c - l.air_c];
        // m x + b, the speed at the start, has the same modes as the way from there.
        let v = [m[0][0] * x[0] + m[0][1] * x[1] + b[0], m[1][0] * x[0] + m[1][1] * x[1] + b[1]];
        let mean = (m[0][0] + m[1][1]) / 2.0;
        // Both exchange heat in the same measure, so the root is real and never 0.
        let half = (((m[0][0] - m[1][1]) / 2.0).powi_(2) + m[0][1] * m[1][0]).sqrt();
        // Integral of exp(rate t), finite for a winding that has long since melted.
        let grown = |rate: f64| if (rate * seconds).abs() < 1e-12 { seconds } else { (rate * seconds).min(600.0).exp_m1_() / rate };
        let (fast, slow) = (mean - half, mean + half);
        let (f, s) = (grown(fast), grown(slow));
        // Sylvester's formula for a function of a matrix of two rows.
        let moved = |i: usize| {
            let mv = m[i][0] * v[0] + m[i][1] * v[1];
            ((mv - fast * v[i]) * s - (mv - slow * v[i]) * f) / (slow - fast)
        };
        Warm { winding_c: from.winding_c + moved(0), housing_c: from.housing_c + moved(1) }
    }

    /// Seconds until the winding gets to `limit_c`. None if it takes longer than `longest`.
    pub fn lasts(&self, l: &Load, from: Warm, limit_c: f64, longest: f64) -> Option<f64> {
        let hot = |t: f64| self.after(l, from, t).winding_c >= limit_c;
        if hot(0.0) {
            return Some(0.0);
        }
        // The winding turns round at most once, so steps a fraction of its own time long miss nothing
        // that lasts.
        let step = self.winding_s.min(longest) / 50.0;
        let (mut before, mut t) = (0.0, step);
        while !hot(t) {
            if t >= longest {
                return None;
            }
            (before, t) = (t, (t * 1.05).max(t + step).min(longest));
        }
        for _ in 0..60 {
            let middle = (before + t) / 2.0;
            if hot(middle) { t = middle } else { before = middle }
        }
        Some(t)
    }

    /// The most heat in the copper, as at 20 C, that leaves the winding at `limit_c` for good.
    /// Nothing if the rest alone is too much.
    pub fn copper_for_good(&self, other_watts: f64, air_c: f64, limit_c: f64) -> f64 {
        let left = limit_c - air_c - other_watts * self.housing_k_w;
        (left / (self.winding_k_w + self.housing_k_w) / warmer(limit_c)).max(0.0)
    }
}
