//! What signals radiate, three metres away: from the loop they form with their
//! return, and from cables that they or their fields drive. Upper estimates in
//! closed form; docs/PHYSICS.md says how far to trust them.

use crate::antenna::{DISTANCE_M, LIGHT, Plate, apart};
use crate::returns::{Course, MU0, Returns};
use crate::signal::{Signal, USUAL_OHMS, drivers_first, farads, signals, source_ohms};
use nihilo_geom::Point;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Design, EmissionReport, Layout, NetId, PartClass, PartId, PinKind, SimReport};
use std::f64::consts::{PI, SQRT_2};

/// Of empty space, ohms.
const WAVE_OHMS: f64 = 376.73;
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

/// Every signal that switches, at the frequency where it comes closest to the
/// limit or exceeds it most.
pub fn emissions(d: &Design, l: &Layout, runs: &[SimReport]) -> Vec<EmissionReport> {
    let sources = sources(d, l, &signals(d, runs));
    let Some(plate) = sources.first().map(Source::plate) else { return Vec::new() };
    let hertz = |i: usize| LOWEST_HERTZ * (HIGHEST_HERTZ / LOWEST_HERTZ).powf_(i as f64 / STEPS as f64);
    let steps: Vec<Step> = (0..=STEPS).map(|i| Step::new(hertz(i), plate)).collect();
    sources.iter().map(|s| s.report(&steps)).collect()
}

/// A frequency, and how many volts per metre cables make there of a volt between one
/// of them and the board, and of a volt between two.
struct Step {
    hertz: f64,
    hanging: f64,
    apart: f64,
}

impl Step {
    fn new(hertz: f64, plate: Plate) -> Step {
        Step { hertz, hanging: plate.hanging(hertz, 0.0), apart: apart(hertz) }
    }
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
                board: (d.board.width_mm * 1e-3, d.board.height_mm * 1e-3),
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
    board: (f64, f64),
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
    fn plate(&self) -> Plate {
        Plate::new(self.board.0, self.board.1)
    }

    fn report(&self, steps: &[Step]) -> EmissionReport {
        let at = |step: &Step| {
            let dbuv_per_m = 20.0 * (self.field(step).max(1e-12) * 1e6).log10_();
            EmissionReport { net: self.signal.net, hertz: step.hertz, dbuv_per_m, limit_dbuv_per_m: limit(step.hertz) }
        };
        let over = |r: &EmissionReport| r.dbuv_per_m - r.limit_dbuv_per_m;
        steps.iter().map(at).reduce(|worst, r| if over(&r) > over(&worst) { r } else { worst }).expect("there are steps")
    }

    /// Volts per metre. The phase between the parts is unknown, so they add as squares.
    fn field(&self, step: &Step) -> f64 {
        let f = step.hertz;
        let volts = self.line(self.signal.volts, f);
        // Loads take their share of the current for as long as a level lasts, pins
        // and tracks take theirs during the edges.
        let load = self.line(self.signal.amps, f);
        let wave = self.along(f);
        let amps = load + volts * wave.amps;
        let c = &self.course;
        // Currents along a track longer than a sixth of a wave are no longer in step.
        let area = c.area * (LIGHT / f / 6.0 / c.length.max(1e-6)).min(1.0);
        let ohms = self.ohms.max(LEAST_OHMS);
        let cable = match self.leaves {
            Some(Wire::Paired) => self.plate().paired(f, ohms) * volts,
            Some(Wire::Alone) => self.plate().hanging(f, ohms) * volts,
            None => self.coupled(step, volts * wave.mean, volts * wave.drop + 2.0 * PI * f * self.henry() * load),
        };
        loop_field(f, area, amps).hypot_(cable)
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
        let volts = |angle: f64| angle.cos_() - ohms * siemens * angle.sin_();
        let amps = |angle: f64| (siemens * angle.cos_() + angle.sin_() / ohms).abs();
        let (whole, driver) = (omega * length / speed, self.ohms.max(LEAST_OHMS));
        let scale = 1f64.hypot_(driver * siemens) / volts(whole).hypot_(driver * amps(whole));
        let mean = (whole.sin_() - ohms * siemens * (1.0 - whole.cos_())) / whole;
        let most = (0..=PLACES).map(|i| amps(whole * i as f64 / PLACES as f64)).fold(0.0, f64::max);
        Wave { mean: mean.abs() * scale, drop: (volts(whole) - 1.0).abs() * scale, amps: most * scale }
    }

    /// Effective value of what a receiver sees at `f` of a signal that alternates
    /// between two levels `size` apart: the envelope of a trapezoid's spectrum.
    fn line(&self, size: f64, f: f64) -> f64 {
        let s = &self.signal;
        size * s.edges.max(RECEIVER_HERTZ) / (SQRT_2 * PI * f) * (1.0 / (PI * f * s.ramp)).min(1.0) * weight(s.edges)
    }

    /// Volts per metre of the cables that a signal on the board drives through its
    /// fields, from its mean voltage and from what the way there and back loses.
    fn coupled(&self, step: &Step, mean: f64, drop: f64) -> f64 {
        let Some((single, pair)) = self.shares.filter(|_| self.course.length > 0.0) else { return 0.0 };
        let (c, (w, h)) = (&self.course, self.board);
        // The charge of the track faces the same amount on the board, which lifts the
        // whole board by the voltage that a charged plate has between it and the track.
        let electric = MU0 / 4.0 * c.lift / (w * h) * c.length / self.henry() * mean;
        // The ground's part of what is lost lies between one side of the board and the
        // other.
        let magnetic = c.henry / self.henry() * drop;
        // Two cables that lead away from each other take the board's voltage alike,
        // and what one of them radiates of it the other takes back.
        (step.hanging * electric.hypot_(magnetic * single)).max(step.apart * magnetic * pair)
    }

    /// Inductance of the way there and back. The track's part is that above a wide
    /// ground in the nearest layer that has any.
    fn henry(&self) -> f64 {
        let x = self.course.height / self.track_mm;
        MU0 / (2.0 * PI) * (8.0 * x + 0.25 / x).ln_() * self.course.length + self.course.henry
    }
}

/// Field of a small loop above a floor that reflects.
fn loop_field(f: f64, square_metres: f64, amps: f64) -> f64 {
    2.0 * WAVE_OHMS * PI * (f / LIGHT).powi_(2) * square_metres * amps / DISTANCE_M
}

/// How much less than the peak a quasi-peak receiver shows of pulses that come
/// `rate` times a second: CISPR 16-1-1, 30 to 1000 MHz.
fn weight(rate: f64) -> f64 {
    const TABLE: [(f64, f64); 6] = [(1.0, -41.1), (2.0, -38.6), (10.0, -26.6), (100.0, -12.6), (1e3, -4.6), (1e4, 0.0)];
    let x = rate.clamp(TABLE[0].0, TABLE[5].0);
    let i = TABLE.partition_point(|t| t.0 < x).clamp(1, 5);
    let ((x0, y0), (x1, y1)) = (TABLE[i - 1], TABLE[i]);
    10f64.powf_((y0 + (y1 - y0) * (x / x0).ln_() / (x1 / x0).ln_()) / 20.0)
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
    use crate::support::{decibels, design, lug, net, put, rectangle, spread};
    use nihilo_ir::{Copper, PinRef, Pour, Track, Via};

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
        l.tracks.push(Track { net, layer: Copper(0), width_mm: 0.25, from, to });
        l.pours.push(Pour { net: d.ground, layer: Copper(1), polygons: ground.to_vec() });
        let signal = Signal { net, volts: 1.0, amps: 0.0, edges: 1e6, ramp: 1e-9 };
        sources(&d, &l, &[signal]).remove(0)
    }

    /// Volts per metre for a volt behind the driver's resistance; the estimate starts
    /// from a volt at the pins.
    fn per_volt(s: &Source, mhz: f64) -> f64 {
        let f = mhz * 1e6;
        s.field(&Step::new(f, s.plate())) / s.line(1.0, f) / (2.0 * PI * f * s.ohms * s.farads).hypot_(1.0)
    }

    /// A track on the solder side is found there, however many layers the board has.
    #[test]
    fn the_last_layer_is_the_solder_side() {
        let field = |layers: u8| {
            let mut d = design("use passive\ndevice T { net GND ground; net S; a: Res(1k); b: Res(1k); S -- a -- GND; S -- b -- GND }");
            d.board.layers = layers;
            // As far apart as the outer layers of the build with four are.
            d.board.thickness_mm = 0.2104 + 1.065 + 0.2104;
            let mut l = Layout::default();
            put(&d, &mut l, &[("a", 10.0, 20.0, 0.0), ("b", 40.0, 20.0, 0.0)]);
            let net = net(&d, "S");
            l.tracks.push(Track { net, layer: Copper(layers - 1), width_mm: 0.25, from: (10.0, 20.0), to: (40.0, 20.0) });
            let ends: Vec<_> = d.pins_on(net).map(|(r, _)| r).collect();
            format!("{:?}", Returns::new(&d, &l).of(net, &ends))
        };
        assert_eq!(field(2), field(4));
    }

    /// A track 60 mm long above the middle of a plane: the loop is as high as the laminate between
    /// them, 0.2104 mm to the first layer inside, and what the plane adds is M. Leone's formula.
    #[test]
    fn a_plane_inside_is_the_way_back() {
        for (layers, plane, gap) in [(2, 1, 1.6), (4, 1, 0.2104), (4, 2, 1.2754)] {
            let mut d = design("use passive\ndevice T { net GND ground; net S; a: Res(1k); b: Res(1k); S -- a -- GND; S -- b -- GND }");
            (d.board.layers, d.board.width_mm, d.board.height_mm) = (layers, 100.0, 60.0);
            let mut l = Layout::default();
            put(&d, &mut l, &[("a", 20.0, 30.0, 0.0), ("b", 80.0, 30.0, 0.0)]);
            let s = net(&d, "S");
            let ends: Vec<_> = d.pins_on(s).map(|(r, _)| r).collect();
            let placed = l.clone();
            let at = |r: &PinRef, pin| {
                let part = placed.placement(r.part).unwrap();
                let pad = d.footprint(r.part).pads.iter().find(|p| d.pad_pin(r.part, p) == Some(PinRef { pin, ..*r })).unwrap();
                let b = nihilo_geom::place::pad(part, pad).bounds();
                ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0)
            };
            let [from, to] = [&ends[0], &ends[1]].map(|r| at(r, r.pin));
            // Both ground pads go down to the plane.
            for r in &ends {
                let (x_mm, y_mm) = at(r, 1 - r.pin);
                l.vias.push(Via { net: d.ground, x_mm, y_mm, drill_mm: 0.3, diameter_mm: 0.6 });
            }
            l.tracks.push(Track { net: s, layer: Copper(0), width_mm: 0.25, from, to });
            l.pours.push(Pour { net: d.ground, layer: Copper(plane), polygons: vec![rectangle(0.0, 0.0, 100.0, 60.0)] });
            let c = Returns::new(&d, &l).of(s, &ends);
            let long = (to.0 - from.0).abs() * 1e-3;
            let henry = MU0 / PI * gap * 1e-3 * long / 60e-3;
            println!("{layers} {plane}: {c:?}, {:.3e} m2, {henry:.3e} H", gap * 1e-3 * long);
            // The rings of the two vias are ground, too, in the layer between.
            assert!((c.height / gap - 1.0).abs() < 0.02);
            for (ours, exact) in [(c.area, gap * 1e-3 * long), (c.lift, gap * 1e-3 * long), (c.henry, henry)] {
                assert!((ours / exact - 1.0).abs() < 0.08, "{ours:e} {exact:e}");
            }
        }
    }

    /// NEC2, a full-wave program for wires, tests/antenna.py: random tracks above boards
    /// with one cable or with two that lead away from each other, at frequencies at
    /// which the cables radiate best, and below 50 MHz, where slow signals are loudest.
    #[test]
    fn tracks_of_an_antenna_program() {
        let (mut low, mut resonant) = (Vec::new(), Vec::new());
        for line in include_str!("../tests/support/antenna.txt").lines() {
            let v: Vec<f64> = line.split(' ').map(|w| w.parse().unwrap()).collect();
            let cables = [(v[7], v[8]), (v[9], v[10])];
            let cables = &cables[..if v[9] < 0.0 { 1 } else { 2 }];
            let mut s = board((v[0], v[1]), ((v[3], v[4]), (v[5], v[6])), cables, &[rectangle(0.0, 0.0, v[0], v[1])]);
            (s.ohms, s.farads) = (v[11], v[12] * 1e-12);
            let over = decibels(line, per_volt(&s, v[2]) * 1e3, v[13]);
            if v[2] < 50.0 { &mut low } else { &mut resonant }.push(over);
        }
        let (mean, deviation) = spread("tracks in resonance", &resonant);
        assert!((4.0..8.0).contains(&mean) && deviation < 5.0);
        let (mean, deviation) = spread("tracks below 50 MHz", &low);
        assert!((2.0..7.0).contains(&mean) && deviation < 4.0);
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
            decibels(&format!("slot, {mhz} MHz"), per_volt(&slot, mhz) * 1e3, with_slot);
            decibels(&format!("no slot, {mhz} MHz"), per_volt(&plain, mhz) * 1e3, without);
        }
    }

    /// Lines of a symmetrical trapezoid, by their integral.
    #[test]
    fn envelope_of_a_trapezoid() {
        let (hertz, ramp) = (10e6, 5e-9);
        let signal = Signal { net: 0, volts: 3.3, amps: 0.0, edges: 2.0 * hertz, ramp };
        let course = Course { area: 0.0, length: 0.05, henry: 0.0, lift: 0.0, height: 1.6, ends: ((0.0, 0.0), (0.0, 0.0)) };
        let board = (0.05, 0.04);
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
                let (sin, cos) = (2.0 * PI * n as f64 * x).sin_cos_();
                (a, b) = (a + wave(x / hertz) * cos, b + wave(x / hertz) * sin);
            }
            let exact = 2.0 / steps as f64 * a.hypot_(b) / SQRT_2;
            let envelope = source.line(3.3, n as f64 * hertz);
            println!("{n}: {:.2} mV, envelope {:.2} mV", exact * 1e3, envelope * 1e3);
            assert!(envelope > 0.999 * exact);
        }
    }
}
