//! Cables as antennas: how many volts per metre a volt makes three metres away that
//! drives them. A cable is a line on which the current is a standing wave, and the board
//! at its end a short, wide one; what they radiate is lost where the current is
//! largest. The worst length counts. docs/PHYSICS.md has the derivation.

use nihilo_ir::math::Exact as _;
use std::f64::consts::PI;

/// Speed of light, m/s.
pub(crate) const LIGHT: f64 = 299_792_458.0;
pub(crate) const DISTANCE_M: f64 = 3.0;
/// Cables hang down to the floor and are between so long and so long.
const SHORTEST_M: f64 = 0.6;
const LONGEST_M: f64 = 1.4;
/// Finer than a seventh of a quarter of a wave at 1 GHz.
const STEP_M: f64 = 0.01;
const RADIUS_M: f64 = 0.4e-3;
/// Two such wires side by side in the pitch of a header, 2.5 mm: as a line, and as thick
/// as one wire that would do as well as both.
const PAIR_OHMS: f64 = 217.0;
const PAIR_RADIUS_M: f64 = 1e-3;
/// How much antennas concentrate what they radiate: a quarter of a wave on a floor, and
/// half of one in the open.
const ROD_GAIN: f64 = 3.28;
const DIPOLE_GAIN: f64 = 1.64;
/// Capacitance of a flat plate in the open for each metre of its side, F/m.
const PLATE_FARADS: f64 = 41e-12;
/// Euler's constant.
const EULER: f64 = 0.5772;

/// A board as the end of a cable.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plate {
    /// Of the wire that would do as well: CVEL-13-045.
    metres: f64,
    /// Of the line that has its capacitance.
    ohms: f64,
}

impl Plate {
    pub fn new(w: f64, h: f64) -> Plate {
        let slender = 2.0 * w.max(h) / w.min(h);
        let metres = (1.0 + slender) / slender * w.hypot_(h);
        Plate { metres, ohms: metres / (LIGHT * PLATE_FARADS * (w * h).sqrt()) }
    }

    /// Ohms that lie between a cable and the board: those of a capacitor, and none
    /// from a quarter of a wave on.
    fn reactance(&self, f: f64) -> f64 {
        self.ohms / radians(f, self.metres).min(PI / 2.0).tan_()
    }

    /// For each volt behind `ohms` between the board and a cable that ends on the floor.
    pub fn hanging(&self, f: f64, ohms: f64) -> f64 {
        let plate = self.reactance(f);
        worst(|cable| {
            let angle = radians(f, cable);
            let ((sin, cos), wire) = (angle.sin_cos_(), wire_ohms(cable, RADIUS_M));
            let lost = radiated_ohms(angle, sin);
            // Volts that drive an ampere at the foot, in step with it and ahead of it.
            let step = (lost + ohms) * cos + plate * lost / wire * sin;
            let ahead = (wire + ohms * lost / wire) * sin - plate * cos;
            (30.0 * ROD_GAIN * lost).sqrt() / step.hypot_(ahead)
        })
    }

    /// For each volt that a driver behind `ohms` puts on a wire beside a ground wire that
    /// joins board and floor. Both are a line with an open end. Half of the voltage there
    /// drives the ground wire, and half of its current returns through the other wire: so
    /// the line sees four times the impedance of the rod at its foot.
    pub fn paired(&self, f: f64, ohms: f64) -> f64 {
        let plate = self.reactance(f);
        worst(|cable| {
            let (line, wire) = (radians(f, cable), wire_ohms(cable, PAIR_RADIUS_M));
            let top = wire.atan2_(plate);
            let (sin, cos) = (line + top).sin_cos_();
            let lost = radiated_ohms(line + top, top.cos_() - cos);
            let (real, imaginary) = (4.0 * lost, 4.0 * wire * sin * cos);
            // Siemens at the end of the line.
            let scale = sin * sin / (real * real + imaginary * imaginary);
            let (g, b) = (real * scale, imaginary * scale);
            // Volts that drive one volt there, in step with it and ahead of it.
            let (sin, cos) = line.sin_cos_();
            let step = cos * (1.0 + ohms * g) - PAIR_OHMS * b * sin;
            let ahead = PAIR_OHMS * g * sin + ohms * (b * cos + sin / PAIR_OHMS);
            (30.0 * ROD_GAIN * g).sqrt() / step.hypot_(ahead)
        })
    }
}

/// For each volt between two cables that lead away from each other, level and above a
/// floor that doubles their field.
pub(crate) fn apart(f: f64) -> f64 {
    worst(|cable| {
        let angle = radians(f, cable);
        let (sin, cos) = angle.sin_cos_();
        let lost = radiated_ohms(angle, 1.0 - cos);
        let amps = sin.abs() / (2.0 * lost.hypot_(wire_ohms(cable, RADIUS_M) * sin * cos));
        2.0 * (30.0 * DIPOLE_GAIN * 2.0 * lost).sqrt() * amps
    })
}

/// Volts per metre with the worst cable, from volts at a metre.
fn worst(volts: impl Fn(f64) -> f64) -> f64 {
    let steps = ((LONGEST_M - SHORTEST_M) / STEP_M).round() as i32;
    (0..=steps).map(|i| volts(SHORTEST_M + STEP_M * f64::from(i))).fold(0.0, f64::max) / DISTANCE_M
}

fn radians(f: f64, metres: f64) -> f64 {
    2.0 * PI * f / LIGHT * metres
}

/// Of a wire as a line: the mean over its length.
fn wire_ohms(length: f64, radius: f64) -> f64 {
    60.0 * ((2.0 * length / radius).ln_() - 1.0)
}

/// Resistance that stands for what a wire above a floor radiates, at the largest current
/// of its wave. Up to a quarter of a wave, `moment` is what it has of the current times
/// length of a whole one.
fn radiated_ohms(angle: f64, moment: f64) -> f64 {
    let share = if angle < PI / 2.0 { moment * moment } else { 1.0 };
    15.0 * (EULER + (4.0 * angle.max(PI / 2.0)).ln_()) * share
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{decibels, spread};

    const LENGTH_M: f64 = 1.0;

    fn close(a: f64, b: f64, share: f64) {
        assert!((a / b - 1.0).abs() < share, "{a} instead of {b}");
    }

    /// Largest field of a standing wave of one ampere on an upright wire of a metre
    /// whose lower end is `foot` metres above a floor, seen `distance` metres away at
    /// the given heights: Hertz's dipoles, near field included, and their images. The
    /// current is largest at the lower end, or anywhere: as many places are tried as
    /// `peaks` says.
    fn upright_wire(f: f64, (foot, peaks): (f64, usize), distance: f64, heights: impl Iterator<Item = f64>) -> f64 {
        const PARTS: usize = 100;
        let (k, step) = (2.0 * PI * f / LIGHT, LENGTH_M / PARTS as f64);
        // Upward field of a dipole of one ampere metre, as real and imaginary part.
        let dipole = |up: f64| {
            let r = distance.hypot_(up);
            let (cos, sin, x) = (up / r, distance / r, k * r);
            let radial = (2.0 * cos / (x * x), -2.0 * cos / (x * x * x));
            let across = (sin / (x * x), sin / x - sin / (x * x * x));
            let (re, im) = (radial.0 * cos - across.0 * sin, radial.1 * cos - across.1 * sin);
            let (s, c) = (-x).sin_cos_();
            let size = 376.73 * k * k / (4.0 * PI);
            (size * (re * c - im * s), size * (re * s + im * c))
        };
        let mut most = 0.0f64;
        for height in heights {
            let fields: Vec<(f64, (f64, f64))> = (0..PARTS)
                .map(|i| {
                    let z = (i as f64 + 0.5) * step;
                    let (a, b) = (dipole(height - foot - z), dipole(height + foot + z));
                    (z, (a.0 + b.0, a.1 + b.1))
                })
                .collect();
            for phase in (0..peaks).map(|i| i as f64 * PI / peaks as f64) {
                let (mut re, mut im, mut peak) = (0.0, 0.0, 0.0f64);
                for (z, field) in &fields {
                    let amps = (k * z + phase).cos_();
                    (re, im, peak) = (re + amps * field.0 * step, im + amps * field.1 * step, peak.max(amps.abs()));
                }
                most = most.max(re.hypot_(im) / peak);
            }
        }
        most
    }

    /// C. R. Paul's cable: 7.96 uA in each of two wires, a metre long, make 100 uV/m
    /// at 3 m and 30 MHz in free space, far field only. At 30 m the near field is
    /// gone, and a floor far below does nothing.
    #[test]
    fn wire_of_the_textbook() {
        let height = 1e4;
        let field = upright_wire(30e6, (height, 18), 30.0, std::iter::once(height + 0.5));
        close(field * 2.0 * 7.96e-6, 10e-6, 0.03);
    }

    /// The power that an upright wire of whole quarter waves sends into the half space
    /// above a floor, by the integral of its far field.
    #[test]
    fn resistance_of_long_wires() {
        for quarters in [1, 3, 5, 9, 13] {
            const STEPS: usize = 100_000;
            let angle = |i: usize| (i as f64 + 0.5) / STEPS as f64 * PI / 2.0;
            let beam = |a: f64| (f64::from(quarters) * PI / 2.0 * a.cos_()).cos_().powi_(2) / a.sin_();
            let exact = 60.0 * (0..STEPS).map(|i| beam(angle(i))).sum::<f64>() * PI / 2.0 / STEPS as f64;
            close(radiated_ohms(f64::from(quarters) * PI / 2.0, 1.0), exact, 0.02);
        }
    }

    /// What the estimate takes for each ampere at the foot of a wire on a floor lies above
    /// its field, with the antenna at 1 to 4 m as the standards want it.
    #[test]
    fn rod_on_a_floor() {
        for mhz in (30..=1000).step_by(10) {
            let f = f64::from(mhz) * 1e6;
            let exact = upright_wire(f, (0.0, 1), DISTANCE_M, (0..=20).map(|i| 1.0 + 0.15 * f64::from(i)));
            let angle = radians(f, LENGTH_M);
            let ours = (30.0 * ROD_GAIN * radiated_ohms(angle, angle.sin_())).sqrt() / DISTANCE_M;
            let over = 20.0 * (ours / exact).log10_();
            assert!((0.0..10.0).contains(&over), "{mhz} MHz: {over:.1} dB");
        }
    }

    /// Nothing gets more than U^2 / 4R out of a driver. In resonance a pair comes close
    /// to it, and a single wire to a half of the field that this would make.
    #[test]
    fn no_more_than_the_driver_gives() {
        for board in [Plate::new(0.05, 0.04), Plate::new(0.15, 0.1)] {
            for ohms in [5.0, 25.0, 100.0, 500.0] {
                let most = (30.0 * ROD_GAIN / (4.0 * ohms)).sqrt() / DISTANCE_M;
                let shares =
                    |field: &dyn Fn(f64) -> f64| (0..200).map(|i| field(30e6 * (1.0 + 0.16 * f64::from(i))) / most).fold(0.0, f64::max);
                let (alone, pair) = (shares(&|f| board.hanging(f, ohms)), shares(&|f| board.paired(f, ohms)));
                assert!(alone < 1.0 + 1e-9 && pair < 1.0 + 1e-9, "{ohms} ohms: {alone} {pair}");
                assert!(pair > 0.9 && alone > 0.5, "{ohms} ohms: {alone} {pair}");
            }
        }
    }

    /// NEC2, a full-wave program for wires, tests/antenna.py: a volt that leaves boards on
    /// a single wire, and on a wire beside a ground wire. MHz, and mV/m three metres away
    /// with the worst cable of 0.6 to 1.4 m.
    #[test]
    fn cables_of_an_antenna_program() {
        // Millimetres, ohms of the driver, and whether there is a ground wire.
        const CASES: [((f64, f64), f64, bool); 8] = [
            ((60.0, 40.0), 25.0, false),
            ((100.0, 60.0), 25.0, false),
            ((150.0, 100.0), 25.0, false),
            ((60.0, 40.0), 25.0, true),
            ((60.0, 40.0), 100.0, true),
            ((60.0, 40.0), 500.0, true),
            ((60.0, 40.0), 2000.0, true),
            ((100.0, 60.0), 500.0, true),
        ];
        const FIELDS: [(f64, [f64; 8]); 14] = [
            (30.0, [5.3, 9.8, 20.7, 25.8, 21.1, 6.9, 1.8, 8.3]),
            (35.0, [9.8, 20.3, 57.8, 84.8, 49.9, 12.3, 3.1, 16.4]),
            (40.0, [20.9, 56.9, 150.5, 247.0, 101.0, 24.7, 6.4, 39.1]),
            (50.0, [79.8, 123.9, 178.3, 257.9, 114.0, 56.3, 20.3, 56.7]),
            (65.0, [102.5, 152.8, 210.5, 265.1, 120.7, 57.7, 21.0, 57.8]),
            (80.0, [120.1, 178.1, 94.4, 265.4, 125.4, 58.1, 21.1, 59.0]),
            (110.0, [55.3, 45.3, 39.8, 258.9, 97.1, 33.8, 25.9, 31.4]),
            (150.0, [125.4, 157.9, 171.1, 188.6, 104.7, 44.9, 26.6, 44.9]),
            (230.0, [157.6, 166.4, 166.0, 218.2, 92.5, 44.6, 27.7, 41.4]),
            (300.0, [158.8, 148.5, 139.4, 220.7, 79.1, 38.0, 28.2, 37.7]),
            (400.0, [154.1, 128.1, 162.6, 184.3, 75.1, 43.2, 29.8, 43.1]),
            (550.0, [151.6, 159.4, 215.2, 164.6, 64.6, 40.0, 24.2, 39.0]),
            (700.0, [125.6, 201.3, 220.4, 184.0, 76.1, 39.9, 25.7, 39.1]),
            (1000.0, [155.3, 218.1, 193.5, 161.9, 68.9, 45.1, 27.7, 45.4]),
        ];
        let (mut single, mut pairs) = (Vec::new(), Vec::new());
        for (mhz, exact) in FIELDS {
            for (((w, h), ohms, pair), exact) in CASES.into_iter().zip(exact) {
                let board = Plate::new(w * 1e-3, h * 1e-3);
                let field = if pair { board.paired(mhz * 1e6, ohms) } else { board.hanging(mhz * 1e6, ohms) };
                let what = format!("{w} x {h} mm, {ohms} ohms, pair {pair}, {mhz} MHz");
                if pair { &mut pairs } else { &mut single }.push(decibels(&what, field * 1e3, exact));
            }
        }
        let (mean, deviation) = spread("single wires", &single);
        assert!((3.0..7.0).contains(&mean) && deviation < 3.0);
        let (mean, deviation) = spread("wires beside a ground wire", &pairs);
        assert!((1.0..5.0).contains(&mean) && deviation < 2.5);
    }
}
