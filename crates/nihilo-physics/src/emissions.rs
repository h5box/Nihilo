//! What signals radiate, three metres away: from the loop they form with their
//! return, and from cables that they or their fields drive. Upper estimates in
//! closed form; docs/PHYSICS.md says how far to trust them.

use crate::returns::{Course, MU0, Returns};
use crate::signal::{Signal, USUAL_OHMS, drivers_first, farads, signals, source_ohms};
use nihilo_geom::Point;
use nihilo_ir::{Design, EmissionReport, Layout, NetId, PartClass, PartId, PinKind, SimReport};
use std::f64::consts::{PI, SQRT_2};

/// Speed of light, m/s.
const LIGHT: f64 = 299_792_458.0;
/// Of empty space, ohms.
const WAVE_OHMS: f64 = 376.73;
const DISTANCE_M: f64 = 3.0;
/// Effective permittivity around a track with laminate below and air above.
const TRACK_PERMITTIVITY: f64 = 3.0;
/// Losses in tracks and capacitors end every resonance, however strong the driver.
const LEAST_OHMS: f64 = 5.0;
/// Bandwidth of the receiver between 30 and 1000 MHz.
const RECEIVER_HERTZ: f64 = 120e3;
const LOWEST_HERTZ: f64 = 30e6;
const HIGHEST_HERTZ: f64 = 1e9;
/// Frequencies looked at, evenly spaced on a logarithmic scale.
const STEPS: usize = 200;
/// Every connector is taken to have a cable that hangs down to the floor.
const CABLE_M: f64 = 1.0;
/// How much a quarter of a wave above a floor concentrates what it radiates.
const MONOPOLE_GAIN: f64 = 3.28;
/// Euler's constant.
const EULER: f64 = 0.5772;

/// Every signal that switches, at the frequency where it comes closest to the
/// limit or exceeds it most.
pub fn emissions(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<EmissionReport> {
    sources(d, l, &signals(d, runs)).iter().map(Source::report).collect()
}

fn sources(d: &Design, l: &Layout, signals: &[Signal]) -> Vec<Source> {
    if signals.is_empty() || l.placements.is_empty() {
        return Vec::new();
    }
    let (returns, ohms) = (Returns::new(d, l), source_ohms(d));
    let cables: Vec<PartId> = d.real_parts().map(|(p, _)| p).filter(|&p| is_socket(d, p) && l.placement(p).is_some()).collect();
    let places: Vec<Point> = cables.iter().filter_map(|&p| l.placement(p)).map(|at| (at.x_mm, at.y_mm)).collect();
    signals
        .iter()
        .map(|s| {
            let pins = drivers_first(d, s.net);
            let leaves = pins.iter().find(|r| cables.contains(&r.part)).map(|r| r.part);
            let driven = ohms[s.net].is_finite();
            let course = returns.of(s.net, &pins);
            Source {
                signal: *s,
                farads: farads(d, s.net),
                ohms: if driven { ohms[s.net] } else { USUAL_OHMS },
                course,
                track_mm: track_width(l, s.net),
                leaves: leaves.filter(|_| driven).map(|p| if has_ground(d, p) { Wire::Paired } else { Wire::Alone }),
                shares: shares((d.board.width_mm, d.board.height_mm), course.ends, &places),
                board: (d.board.width_mm * 1e-3, d.board.height_mm * 1e-3, d.board.thickness_mm * 1e-3),
            }
        })
        .collect()
}

/// Which share of the voltage along a return appears between a cable and the board as a
/// whole, and between two cables: the largest of each. None without a cable. The
/// voltage lies between the two `ends`; what is beside them or beyond has that of the
/// nearest place on the way.
fn shares(board: (f64, f64), (from, to): (Point, Point), cables: &[Point]) -> Option<(f64, f64)> {
    const PLACES: usize = 24;
    let way = (to.0 - from.0, to.1 - from.1);
    let square = (way.0 * way.0 + way.1 * way.1).max(1e-9);
    let at = |p: Point| (((p.0 - from.0) * way.0 + (p.1 - from.1) * way.1) / square).clamp(0.0, 1.0);
    let place = |i: usize, size: f64| (i as f64 + 0.5) / PLACES as f64 * size;
    let all = (0..PLACES * PLACES).map(|i| at((place(i % PLACES, board.0), place(i / PLACES, board.1))));
    let mean = all.sum::<f64>() / (PLACES * PLACES) as f64;
    let low = cables.iter().map(|p| at(*p)).reduce(f64::min)?;
    let high = cables.iter().map(|p| at(*p)).reduce(f64::max)?;
    Some(((high - mean).max(mean - low), high - low))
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

/// How a signal goes out into a cable.
#[derive(Clone, Copy, Debug)]
enum Wire {
    /// With a ground wire next to it.
    Paired,
    Alone,
}

struct Source {
    signal: Signal,
    farads: f64,
    /// Of the driver, and of resistors between it and the net.
    ohms: f64,
    course: Course,
    track_mm: f64,
    leaves: Option<Wire>,
    /// See [`shares`].
    shares: Option<(f64, f64)>,
    /// Metres.
    board: (f64, f64, f64),
}

/// A signal along its track, per volt that its pins would have if the track had no
/// inductance.
struct Wave {
    /// Mean of the voltage, and its difference between the ends.
    mean: f64,
    drop: f64,
    /// Largest current.
    amps: f64,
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

    /// Volts per metre.
    fn field(&self, f: f64) -> f64 {
        let volts = self.line(self.signal.volts, f);
        // Loads take their share of the current for as long as a level lasts, pins
        // and tracks take theirs during the edges.
        let load = self.line(self.signal.amps, f);
        let wave = self.along(f);
        let amps = load + volts * wave.amps;
        let c = &self.course;
        // Currents along a track longer than a sixth of a wave are no longer in step.
        let area = c.area * (LIGHT / f / 6.0 / c.length.max(1e-6)).min(1.0);
        let cable = match self.leaves {
            Some(wire) => self.driven(f, wire) * volts,
            None => self.coupled(f, volts * wave.mean, volts * wave.drop + 2.0 * PI * f * self.henry() * load),
        };
        loop_field(f, area, amps).hypot(cable)
    }

    /// The track is a line with the driver's resistance at one end and the
    /// capacitance of the net at the other. Simulation knows of no inductance.
    fn along(&self, f: f64) -> Wave {
        const PLACES: usize = 16;
        let (omega, length) = (2.0 * PI * f, self.course.length);
        let siemens = omega * self.farads;
        if length <= 0.0 {
            return Wave { mean: 1.0, drop: 0.0, amps: siemens };
        }
        let speed = LIGHT / TRACK_PERMITTIVITY.sqrt();
        let ohms = self.henry() / length * speed;
        // What a volt at the far end takes so many radians before it. The current is
        // a quarter of a period ahead of the voltage.
        let volts = |angle: f64| angle.cos() - ohms * siemens * angle.sin();
        let amps = |angle: f64| (siemens * angle.cos() + angle.sin() / ohms).abs();
        let (whole, driver) = (omega * length / speed, self.ohms.max(LEAST_OHMS));
        let scale = 1f64.hypot(driver * siemens) / volts(whole).hypot(driver * amps(whole));
        let mean = (whole.sin() - ohms * siemens * (1.0 - whole.cos())) / whole;
        let most = (0..=PLACES).map(|i| amps(whole * i as f64 / PLACES as f64)).fold(0.0, f64::max);
        Wave { mean: mean.abs() * scale, drop: (volts(whole) - 1.0).abs() * scale, amps: most * scale }
    }

    /// Effective value of what a receiver sees at `f` of a signal that alternates
    /// between two levels `size` apart: the envelope of a trapezoid's spectrum.
    fn line(&self, size: f64, f: f64) -> f64 {
        let s = &self.signal;
        size * s.edges.max(RECEIVER_HERTZ) / (SQRT_2 * PI * f) * (1.0 / (PI * f * s.ramp)).min(1.0) * weight(s.edges)
    }

    /// Volts per metre for each volt of a signal that goes out into a cable.
    fn driven(&self, f: f64, wire: Wire) -> f64 {
        let ohms = self.ohms.max(LEAST_OHMS);
        // Whatever the cable does, the driver delivers no more than U^2 / 4R.
        let most = (30.0 * MONOPOLE_GAIN / (4.0 * ohms)).sqrt() / DISTANCE_M;
        match wire {
            // Two wires whose far end is open are in resonance at some length and pass
            // on almost all of it.
            Wire::Paired => most,
            Wire::Alone => most.min(cable_field(f) / (ohms + resonant_ohms(f) / (self.half(f) * reach(f, CABLE_M)))),
        }
    }

    /// How well the board serves as the other half of the antenna: CVEL-13-045.
    fn half(&self, f: f64) -> f64 {
        let (w, h, _) = self.board;
        let slender = 2.0 * w.max(h) / w.min(h);
        reach(f, (1.0 + slender) / slender * w.hypot(h))
    }

    /// Volts per metre of the cables that a signal on the board drives through its
    /// fields, from its mean voltage and from what the way there and back loses.
    fn coupled(&self, f: f64, mean: f64, drop: f64) -> f64 {
        let Some((single, pair)) = self.shares.filter(|_| self.course.length > 0.0) else { return 0.0 };
        let (c, (w, h, _)) = (&self.course, self.board);
        // The charge of the track faces the same amount on the board, which lifts the
        // whole board by the voltage that a charged plate has between it and the track.
        let electric = MU0 / 4.0 * c.lift / (w * h) * c.length / self.henry() * mean;
        // The ground's part of what is lost lies between one side of the board and the
        // other.
        let magnetic = c.henry / self.henry() * drop;
        let (board, cable) = (self.half(f), reach(f, CABLE_M));
        let volts = board * electric + magnetic * (board * single).max(cable * pair);
        volts * cable / resonant_ohms(f) * cable_field(f)
    }

    /// Inductance of the way there and back. The track's part is that above a wide
    /// ground on the other side.
    fn henry(&self) -> f64 {
        let x = self.board.2 / (self.track_mm * 1e-3);
        MU0 / (2.0 * PI) * (8.0 * x + 0.25 / x).ln() * self.course.length + self.course.henry
    }
}

/// How well a conductor of this length serves as one half of an antenna: fully from
/// a quarter of a wave on.
fn reach(f: f64, metres: f64) -> f64 {
    (2.0 * PI * (metres * f / LIGHT).min(0.25)).sin()
}

/// Field of a small loop above a floor that reflects.
fn loop_field(f: f64, square_metres: f64, amps: f64) -> f64 {
    2.0 * WAVE_OHMS * PI * (f / LIGHT).powi(2) * square_metres * amps / DISTANCE_M
}

/// Volts per metre for each ampere of the largest current on a cable that ends on the
/// floor. Up to half a wave: CVEL-13-045, equation 30. The lobes of long ones pass above
/// an antenna that is never higher than four metres; what reaches it is no more than
/// 60 I / r.
fn cable_field(f: f64) -> f64 {
    let waves = CABLE_M * f / LIGHT;
    (120.0 / SQRT_2.sin() * (0.5 / waves).min(1.0)).max(60.0) / DISTANCE_M
}

/// Resistance that a cable above a floor has in resonance, at its largest current: that
/// of a quarter of a wave, or of as many quarters as fit.
fn resonant_ohms(f: f64) -> f64 {
    let quarters = (4.0 * CABLE_M * f / LIGHT).max(1.0);
    15.0 * (EULER + (2.0 * PI * quarters).ln())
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
    use crate::support::{design, lug, net, put, rectangle};
    use nihilo_ir::{Layer, Pour, Track};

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
    /// the given heights: Hertz's dipoles, near field included, and their images. The
    /// current is largest at the lower end, or anywhere: as many places are tried as
    /// `peaks` says.
    fn upright_wire(f: f64, (foot, peaks): (f64, usize), distance: f64, heights: impl Iterator<Item = f64>) -> f64 {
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
            for phase in (0..peaks).map(|i| i as f64 * PI / peaks as f64) {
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
            let beam = |a: f64| (f64::from(quarters) * PI / 2.0 * a.cos()).cos().powi(2) / a.sin();
            let exact = 60.0 * (0..STEPS).map(|i| beam(angle(i))).sum::<f64>() * PI / 2.0 / STEPS as f64;
            close(resonant_ohms(f64::from(quarters) * LIGHT / 4.0), exact, 0.02);
        }
    }

    /// What the estimate takes per ampere lies above the field of a wire that ends on
    /// the floor, where its current is largest, with the antenna at 1 to 4 m as the
    /// standards want it.
    #[test]
    fn cable_above_a_floor() {
        for mhz in (30..=1000).step_by(10) {
            let f = f64::from(mhz) * 1e6;
            let exact = upright_wire(f, (0.0, 1), DISTANCE_M, (0..=20).map(|i| 1.0 + 0.15 * f64::from(i)));
            let over = 20.0 * (cable_field(f) / exact).log10();
            assert!((0.0..15.0).contains(&over), "{mhz} MHz: {over:.1} dB");
        }
    }

    /// How much the estimate may lie below an exact solution, and above it, dB.
    const HONEST: std::ops::Range<f64> = -6.0..20.0;

    /// A board of the given size with ground on its lower side, a track from a driver to
    /// a load on the upper one, and sockets for cables.
    fn board((w, h): (f64, f64), (from, to): (Point, Point), cables: &[Point], ground: &[nihilo_ir::Polygon]) -> Source {
        let gate = |name: &str, kind: &str| {
            format!(
                "part {name} {{ class logic; pin 1 S {kind}; pin 2 G ground; body 1mm x 1mm x 1mm leads 3mm
                    footprint \"{name}\" {{ pad 1 rect 0.3mm x 0.3mm at 0mm 0mm
                        pad 2 tht circle 0.8mm x 0.8mm at 0mm 0.8mm drill 0.4mm }} }}\n"
            )
        };
        let wires: String = (0..cables.len()).map(|i| format!("w{i}: Lug; w{i}.P -- GND\n")).collect();
        let (driver, load, plug) = (gate("From", "output"), gate("To", "input vih 2V vil 0.8V"), lug("Lug", 1.0, 1.0));
        let nets = "net GND ground; net S; a: From; b: To; a.S -- S; b.S -- S; a.G -- GND; b.G -- GND";
        let mut d = design(&format!("{driver}{load}{plug}device T {{ {nets}\n{wires} }}"));
        (d.board.width_mm, d.board.height_mm, d.board.corner_mm) = (w, h, 0.0);
        let mut l = Layout::default();
        let sockets = ["w0", "w1"].into_iter().zip(cables).map(|(name, p)| (name, p.0, p.1, 0.0));
        put(&d, &mut l, &[("a", from.0, from.1, 0.0), ("b", to.0, to.1, 0.0)].into_iter().chain(sockets).collect::<Vec<_>>());
        let net = net(&d, "S");
        l.tracks.push(Track { net, layer: Layer::Top, width_mm: 0.25, from, to });
        l.pours.push(Pour { net: d.ground, layer: Layer::Bottom, polygons: ground.to_vec() });
        let signal = Signal { net, volts: 1.0, amps: 0.0, edges: 1e6, ramp: 1e-9 };
        sources(&d, &l, &[signal]).remove(0)
    }

    /// Volts per metre for a volt behind the driver's resistance; the estimate starts
    /// from a volt at the pins.
    fn per_volt(s: &Source, mhz: f64) -> f64 {
        let f = mhz * 1e6;
        s.field(f) / s.line(1.0, f) / (2.0 * PI * f * s.ohms * s.farads).hypot(1.0)
    }

    fn judge(what: &str, mhz: f64, estimate: f64, exact: f64) -> f64 {
        let over = 20.0 * (estimate / exact).log10();
        println!("{what}, {mhz} MHz: {estimate:.2} mV/m instead of {exact}, {over:+.1} dB");
        assert!(HONEST.contains(&over), "{what}");
        over
    }

    /// NEC2, a full-wave program for wires, tests/antenna.py: a volt behind 25 ohms that
    /// leaves boards of 60 x 40, 100 x 60 and 150 x 100 mm on a single wire, and a volt
    /// behind 25 and 100 ohms that leaves the first with a ground wire beside it and
    /// nothing at the far end. MHz, and mV/m three metres away with the worst cable
    /// of 0.6 to 1.4 m.
    #[test]
    fn cables_of_an_antenna_program() {
        const FIELDS: [(f64, [f64; 5]); 12] = [
            (40.0, [29.0, 81.0, 185.0, 107.0, 50.0]),
            (50.0, [104.0, 157.0, 215.0, 125.0, 67.0]),
            (65.0, [131.0, 191.0, 244.0, 159.0, 67.0]),
            (80.0, [158.0, 215.0, 105.0, 159.0, 64.0]),
            (130.0, [40.0, 119.0, 193.0, 159.0, 54.0]),
            (170.0, [163.0, 191.0, 197.0, 129.0, 46.0]),
            (230.0, [175.0, 191.0, 179.0, 135.0, 46.0]),
            (300.0, [197.0, 160.0, 160.0, 139.0, 79.0]),
            (400.0, [168.0, 150.0, 187.0, 121.0, 106.0]),
            (550.0, [170.0, 184.0, 256.0, 111.0, 102.0]),
            (700.0, [142.0, 235.0, 266.0, 130.0, 94.0]),
            (1000.0, [179.0, 263.0, 223.0, 105.0, 94.0]),
        ];
        let cases = [
            ((60.0, 40.0), 25.0, Wire::Alone),
            ((100.0, 60.0), 25.0, Wire::Alone),
            ((150.0, 100.0), 25.0, Wire::Alone),
            ((60.0, 40.0), 25.0, Wire::Paired),
            ((60.0, 40.0), 100.0, Wire::Paired),
        ];
        let mut s = board((60.0, 40.0), ((10.0, 20.0), (50.0, 20.0)), &[(0.0, 20.0)], &[rectangle(0.0, 0.0, 60.0, 40.0)]);
        for (mhz, exact) in FIELDS {
            for (((w, h), ohms, wire), exact) in cases.into_iter().zip(exact) {
                (s.board, s.ohms) = ((w * 1e-3, h * 1e-3, 1.6e-3), ohms);
                judge(&format!("{w} x {h} mm, {ohms} ohms, {wire:?}"), mhz, s.driven(mhz * 1e6, wire) * 1e3, exact);
            }
        }
    }

    /// The same program: random tracks above boards with one cable or with two that
    /// lead away from each other, at frequencies at which the cables radiate best.
    #[test]
    fn tracks_of_an_antenna_program() {
        let mut over = Vec::new();
        for line in include_str!("../tests/support/antenna.txt").lines() {
            let v: Vec<f64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
            let cables = [(v[7], v[8]), (v[9], v[10])];
            let cables = &cables[..if v[9] < 0.0 { 1 } else { 2 }];
            let mut s = board((v[0], v[1]), ((v[3], v[4]), (v[5], v[6])), cables, &[rectangle(0.0, 0.0, v[0], v[1])]);
            (s.ohms, s.farads) = (v[11], v[12] * 1e-12);
            over.push(judge(line, v[2], per_volt(&s, v[2]) * 1e3, v[13]));
        }
        let count = over.len() as f64;
        let mean = over.iter().sum::<f64>() / count;
        let spread = (over.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / count).sqrt();
        println!("{count} tracks: {mean:+.1} dB on average, with a standard deviation of {spread:.1} dB");
        assert!((4.0..8.0).contains(&mean) && spread < 5.0);
        // More than this above the limit is called an error.
        let beyond = over.iter().filter(|x| **x > crate::judge::EMISSION_ERROR_DB).count();
        assert!(beyond as f64 <= 0.02 * count, "{beyond}");
    }

    /// The same program: a track of 40 mm along the middle of a board of 60 x 40 mm, a
    /// volt behind 25 ohms and 10 pF at its end, with and without a slot of 19 x 2 mm
    /// across its way in the ground below. At 190 MHz the two ways into the cable
    /// cancel each other; the estimate does not count on it.
    #[test]
    fn slot_of_an_antenna_program() {
        const FIELDS: [(f64, f64, f64); 7] = [
            (61.0, 1.31, 1.35),
            (190.0, 0.91, 2.49),
            (330.0, 4.89, 2.17),
            (478.0, 3.08, 1.99),
            (611.0, 4.30, 2.72),
            (758.0, 4.45, 3.04),
            (912.0, 3.78, 2.62),
        ];
        let whole = [rectangle(0.0, 0.0, 60.0, 40.0)];
        let slotted = nihilo_geom::subtract(&whole, &[rectangle(32.0, 10.5, 2.0, 19.0)]);
        let [slot, plain] = [&slotted[..], &whole[..]].map(|ground| {
            let mut s = board((60.0, 40.0), ((12.0, 20.0), (52.0, 20.0)), &[(0.0, 20.0)], ground);
            (s.ohms, s.farads) = (25.0, 10e-12);
            s
        });
        for (mhz, with_slot, without) in FIELDS {
            judge("slot", mhz, per_volt(&slot, mhz) * 1e3, with_slot);
            judge("no slot", mhz, per_volt(&plain, mhz) * 1e3, without);
        }
    }

    /// Lines of a symmetrical trapezoid, by their integral.
    #[test]
    fn envelope_of_a_trapezoid() {
        let (hertz, ramp) = (10e6, 5e-9);
        let signal = Signal { net: 0, volts: 3.3, amps: 0.0, edges: 2.0 * hertz, ramp };
        let course = Course { area: 0.0, length: 0.05, henry: 0.0, lift: 0.0, ends: ((0.0, 0.0), (0.0, 0.0)) };
        let board = (0.05, 0.04, 0.0016);
        let source = Source { signal, farads: 0.0, ohms: USUAL_OHMS, course, track_mm: 0.25, leaves: None, shares: None, board };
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
