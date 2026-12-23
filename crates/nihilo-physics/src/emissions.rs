//! What signals radiate, three metres away: from the loop they form with their
//! return, and from cables that they or their fields drive. Upper estimates in
//! closed form; docs/PHYSICS.md says how far to trust them.

use crate::returns::{Course, MU0, Returns};
use crate::signal::{Signal, drivers_first, farads, signals, source_ohms};
use nihilo_ir::{Design, EmissionReport, Layout, NetId, PartClass, PartId, PinKind, SimReport};
use std::f64::consts::{PI, SQRT_2};

/// Speed of light, m/s.
const LIGHT: f64 = 299_792_458.0;
/// Of empty space, ohms.
const WAVE_OHMS: f64 = 376.73;
const DISTANCE_M: f64 = 3.0;
/// Bandwidth of the receiver between 30 and 1000 MHz.
const RECEIVER_HERTZ: f64 = 120e3;
const LOWEST_HERTZ: f64 = 30e6;
const HIGHEST_HERTZ: f64 = 1e9;
/// Frequencies looked at, evenly spaced on a logarithmic scale.
const STEPS: usize = 200;
/// Every connector is taken to have a cable that hangs down to the floor.
const CABLE_M: f64 = 1.0;
/// Input resistance of a resonant quarter-wave monopole.
const MONOPOLE_OHMS: f64 = 37.0;
/// Between two loose wires of a cable.
const PAIR_OHMS: f64 = 120.0;
/// A signal and a ground wire side by side carry this share of the signal's
/// voltage against the board as a whole.
const UNBALANCE: f64 = 0.5;

/// Every signal that switches, at the frequency where it comes closest to the
/// limit or exceeds it most.
pub fn emissions(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<EmissionReport> {
    let signals = signals(d, runs);
    if signals.is_empty() || l.placements.is_empty() {
        return Vec::new();
    }
    let (returns, ohms) = (Returns::new(d, l), source_ohms(d));
    let cables: Vec<PartId> = d.real_parts().map(|(p, _)| p).filter(|&p| is_socket(d, p) && l.placement(p).is_some()).collect();
    signals
        .iter()
        .map(|s| {
            let pins = drivers_first(d, s.net);
            let leaves = pins.iter().find(|r| cables.contains(&r.part)).map(|r| r.part);
            let source = Source {
                signal: *s,
                farads: farads(d, s.net),
                course: returns.of(s.net, &pins),
                track_mm: track_width(l, s.net),
                driven: leaves.filter(|_| ohms[s.net].is_finite()).map(|p| Driven { ohms: ohms[s.net], paired: has_ground(d, p) }),
                cables: cables.len(),
                board: (d.board.width_mm * 1e-3, d.board.height_mm * 1e-3, d.board.thickness_mm * 1e-3),
            };
            source.report()
        })
        .collect()
}

fn is_socket(d: &Design, part: PartId) -> bool {
    d.def(part).class == PartClass::Connector
}

fn has_ground(d: &Design, part: PartId) -> bool {
    (0..d.def(part).pins.len()).any(|i| d.parts[part].pins[i] == Some(d.ground) || d.def(part).pins[i].kind == PinKind::Ground)
}

fn track_width(l: &Layout, net: NetId) -> f64 {
    l.tracks.iter().filter(|t| t.net == net).map(|t| t.width_mm).reduce(f64::min).unwrap_or(0.25)
}

/// A signal that goes out into a cable.
#[derive(Clone, Copy)]
struct Driven {
    /// Between the driver and the cable.
    ohms: f64,
    /// With a ground wire next to it.
    paired: bool,
}

struct Source {
    signal: Signal,
    farads: f64,
    course: Course,
    track_mm: f64,
    driven: Option<Driven>,
    /// How many cables the board has.
    cables: usize,
    /// Metres.
    board: (f64, f64, f64),
}

impl Source {
    fn report(&self) -> EmissionReport {
        let hertz = |i: usize| LOWEST_HERTZ * (HIGHEST_HERTZ / LOWEST_HERTZ).powf(i as f64 / STEPS as f64);
        let at = |i: usize| {
            let f = hertz(i);
            let dbuv_per_m = 20.0 * (self.field(f).max(1e-12) * 1e6).log10();
            EmissionReport { net: self.signal.net, hertz: f, dbuv_per_m, limit_dbuv_per_m: limit(f) }
        };
        let over = |r: &EmissionReport| r.dbuv_per_m - r.limit_dbuv_per_m;
        let all = (0..=STEPS).map(at);
        all.reduce(|worst, r| if over(&r) > over(&worst) { r } else { worst }).expect("there are steps")
    }

    /// Volts per metre. The parts are added as if they arrived in step.
    fn field(&self, f: f64) -> f64 {
        let volts = self.line(self.signal.volts, f);
        // Loads take their share of the current for as long as a level lasts, pins
        // and tracks take theirs during the edges.
        let amps = self.line(self.signal.amps, f) + volts * 2.0 * PI * f * self.farads;
        let c = &self.course;
        // Currents along a track longer than a sixth of a wave are no longer in step.
        let area = c.area * (LIGHT / f / 6.0 / c.length.max(1e-6)).min(1.0);
        loop_field(f, area, amps) + self.cable_amps(f, volts, amps) * cable_field(f)
    }

    /// Effective value of what a receiver sees at `f` of a signal that alternates
    /// between two levels `size` apart: the envelope of a trapezoid's spectrum.
    fn line(&self, size: f64, f: f64) -> f64 {
        let s = &self.signal;
        size * s.edges.max(RECEIVER_HERTZ) / (SQRT_2 * PI * f) * (1.0 / (PI * f * s.ramp)).min(1.0) * weight(s.edges)
    }

    /// Amperes that run along the cables in one direction.
    fn cable_amps(&self, f: f64, volts: f64, amps: f64) -> f64 {
        if self.cables == 0 {
            return 0.0;
        }
        let reach = |metres: f64| (2.0 * PI * (metres * f / LIGHT).min(0.25)).sin();
        let (w, h, thickness) = self.board;
        let diagonal = w.hypot(h);
        if let Some(out) = self.driven {
            // The longer side over half the shorter one, as in CVEL-13-045.
            let slender = 2.0 * w.max(h) / w.min(h);
            let antenna = MONOPOLE_OHMS / (reach((1.0 + slender) / slender * diagonal) * reach(CABLE_M));
            return match out.paired {
                true => UNBALANCE * volts * PAIR_OHMS / (PAIR_OHMS + out.ohms) / antenna,
                false => volts / (out.ohms + antenna),
            };
        }
        let c = &self.course;
        // Two cables are driven against each other.
        let several = self.cables > 1;
        let electric = self.unbalance(thickness) * volts * reach(c.length * if several { 2.0 } else { 1.0 });
        let magnetic = 2.0 * PI * f * c.henry * amps * if several { 1.0 } else { reach(diagonal) };
        (electric + magnetic) * reach(CABLE_M) / MONOPOLE_OHMS
    }

    /// Share of a track's voltage that appears between parts of the board: what the
    /// ground contributes to the inductance of the pair.
    fn unbalance(&self, thickness: f64) -> f64 {
        let x = thickness / (self.track_mm * 1e-3);
        let track = MU0 / (2.0 * PI) * (8.0 * x + 0.25 / x).ln() * self.course.length;
        if self.course.henry > 0.0 { self.course.henry / (self.course.henry + track) } else { 0.0 }
    }
}

/// Field of a small loop above a floor that reflects.
fn loop_field(f: f64, square_metres: f64, amps: f64) -> f64 {
    2.0 * WAVE_OHMS * PI * (f / LIGHT).powi(2) * square_metres * amps / DISTANCE_M
}

/// Volts per metre and ampere of the largest current on a cable that hangs down
/// from a table a metre high, three metres away: CVEL-13-045, equation 30.
fn cable_field(f: f64) -> f64 {
    let waves = f * CABLE_M / LIGHT;
    60.0 / DISTANCE_M * 2.0 / if waves <= 0.5 { SQRT_2.sin() } else { (1.0 / waves).sqrt().sin() }
}

/// How much less than the peak a quasi-peak receiver shows of pulses that come
/// `rate` times a second: CISPR 16-1-1, 30 to 1000 MHz.
fn weight(rate: f64) -> f64 {
    const TABLE: [(f64, f64); 6] = [(1.0, -41.1), (2.0, -38.6), (10.0, -26.6), (100.0, -12.6), (1e3, -4.6), (1e4, 0.0)];
    let x = rate.clamp(TABLE[0].0, TABLE[5].0);
    let i = TABLE.partition_point(|t| t.0 < x).clamp(1, 5);
    let ((x0, y0), (x1, y1)) = (TABLE[i - 1], TABLE[i]);
    10f64.powf((y0 + (y1 - y0) * (x / x0).ln() / (x1 / x0).ln()) / 20.0)
}

/// Class B, for homes, at 3 m: the stricter one of CISPR 32 and 47 CFR 15.109.
fn limit(f: f64) -> f64 {
    match f {
        ..230e6 => 40.0,
        ..960e6 => 46.0,
        _ => 47.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, share: f64) {
        assert!((a / b - 1.0).abs() < share, "{a} instead of {b}");
    }

    /// C. R. Paul, Introduction to Electromagnetic Compatibility: 19.95 mA at
    /// 30 MHz around a loop of a metre by 1.27 mm make 100 uV/m at 3 m in free
    /// space; the floor doubles them.
    #[test]
    fn loop_of_the_textbook() {
        close(loop_field(30e6, 1.0 * 1.27e-3, 19.95e-3), 200e-6, 0.005);
    }

    /// Largest field of a standing wave of one ampere on an upright wire of a metre
    /// whose lower end is `foot` metres above a floor, seen `distance` metres away at
    /// the given heights: Hertz's dipoles, near field included, and their images.
    fn upright_wire(f: f64, foot: f64, distance: f64, heights: impl Iterator<Item = f64>) -> f64 {
        const PARTS: usize = 100;
        let (k, step) = (2.0 * PI * f / LIGHT, CABLE_M / PARTS as f64);
        // Upward field of a dipole of one ampere metre, as real and imaginary part.
        let dipole = |up: f64| {
            let r = distance.hypot(up);
            let (cos, sin, x) = (up / r, distance / r, k * r);
            let radial = (2.0 * cos / (x * x), -2.0 * cos / (x * x * x));
            let across = (sin / (x * x), sin / x - sin / (x * x * x));
            let (re, im) = (radial.0 * cos - across.0 * sin, radial.1 * cos - across.1 * sin);
            let (s, c) = (-x).sin_cos();
            let size = WAVE_OHMS * k * k / (4.0 * PI);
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
            for phase in (0..18).map(|i| i as f64 * PI / 18.0) {
                let (mut re, mut im, mut peak) = (0.0, 0.0, 0.0f64);
                for (z, field) in &fields {
                    let amps = (k * z + phase).cos();
                    (re, im, peak) = (re + amps * field.0 * step, im + amps * field.1 * step, peak.max(amps.abs()));
                }
                most = most.max(re.hypot(im) / peak);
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
        let field = upright_wire(30e6, height, 30.0, std::iter::once(height + 0.5));
        close(field * 2.0 * 7.96e-6, 10e-6, 0.03);
    }

    /// The estimate for a cable lies above the field of such a wire that ends on the
    /// floor, with the antenna at 1 to 4 m as the standards want it.
    #[test]
    fn cable_above_a_floor() {
        for mhz in (30..=1000).step_by(10) {
            let f = f64::from(mhz) * 1e6;
            let exact = upright_wire(f, 0.0, DISTANCE_M, (0..=20).map(|i| 1.0 + 0.15 * f64::from(i)));
            let over = 20.0 * (cable_field(f) / exact).log10();
            assert!((1.0..14.0).contains(&over), "{mhz} MHz: {over:.1} dB");
        }
    }

    /// Lines of a symmetrical trapezoid, by their integral.
    #[test]
    fn envelope_of_a_trapezoid() {
        let (hertz, ramp) = (10e6, 5e-9);
        let signal = Signal { net: 0, volts: 3.3, amps: 0.0, edges: 2.0 * hertz, ramp };
        let course = Course { area: 0.0, length: 0.05, henry: 0.0 };
        let source = Source { signal, farads: 0.0, course, track_mm: 0.25, driven: None, cables: 0, board: (0.05, 0.04, 0.0016) };
        let wave = |t: f64| {
            let t = t.rem_euclid(1.0 / hertz);
            let up = (t / ramp).min(1.0);
            let down = ((t - 0.5 / hertz) / ramp).clamp(0.0, 1.0);
            3.3 * (up - down)
        };
        for n in [3, 5, 7, 9, 11, 15, 25, 41] {
            let steps = 20_000;
            let (mut a, mut b) = (0.0, 0.0);
            for i in 0..steps {
                let x = (i as f64 + 0.5) / steps as f64;
                let (sin, cos) = (2.0 * PI * n as f64 * x).sin_cos();
                (a, b) = (a + wave(x / hertz) * cos, b + wave(x / hertz) * sin);
            }
            let exact = 2.0 / steps as f64 * a.hypot(b) / SQRT_2;
            let envelope = source.line(3.3, n as f64 * hertz);
            println!("{n}: {:.2} mV, envelope {:.2} mV", exact * 1e3, envelope * 1e3);
            assert!(envelope > 0.999 * exact);
        }
    }
}
