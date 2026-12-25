//! Keeps the books by hand: from nothing but the voltages at many moments, from what
//! was changed when, and from the definitions in `rt/analog.md`.

use super::compare::Case;
use super::device::{Device, Event, Run, ps};
use super::script::{Change, Injected, Out};
use nihilo_ir::{Element, ElementKind, NetKind, Node, PartDef, PartId, PinDef, PinKind, PinRef};
use nihilo_native::number::all_values;
use std::fmt::Write;

const VT: f64 = 25.69e-3;
const LEAST_OHMS: f64 = 1e-3;
/// V by which any voltage may be off.
const NOBODY_KNOWS: f64 = 1e-5;
/// Time constant of the low-pass for peaks, s.
const LAG: f64 = 1e-6;
/// Time is counted in these, s.
const SHORTEST: f64 = 1e-12;

/// A current or a power over time.
#[derive(Clone, Default)]
struct Flow {
    sum: f64,
    magnitude: f64,
    low: f64,
    peak: f64,
    most: f64,
    /// By which it may be wrong, after the low-pass, and the integral and peak of that.
    doubt: f64,
    doubt_sum: f64,
    doubt_peak: f64,
}

impl Flow {
    /// It goes in a straight line from a to b within h seconds, or on another one that
    /// is as likely. Nobody sees what happens within the shortest time there is.
    fn goes(&mut self, a: f64, b: f64, h: f64, lag: f64, other: [f64; 2]) {
        let hidden = if h < 1.5 * SHORTEST { (b - a).abs() } else { 0.0 };
        let doubt = ((other[0] - a).abs() + (other[1] - b).abs() + hidden) / 2.0;
        self.doubt = doubt + (self.doubt - doubt) * (-h / lag).exp();
        self.doubt_sum += doubt * h;
        self.doubt_peak = self.doubt_peak.max(self.doubt);
        self.sum += (a + b) / 2.0 * h;
        self.magnitude += if a * b < 0.0 { (a * a + b * b) / (2.0 * (a - b).abs()) } else { (a + b).abs() / 2.0 } * h;
        let mean = (a + b) / 2.0;
        self.low = mean + (self.low - mean) * (-h / lag).exp();
        self.peak = self.peak.max(self.low.abs());
        self.most = self.most.max(a.abs()).max(b.abs());
    }
}

/// A value that may be on its way to another.
#[derive(Clone, Copy)]
struct Ramp {
    from: f64,
    to: f64,
    start: f64,
    end: f64,
}

impl Ramp {
    fn constant(v: f64) -> Ramp {
        Ramp { from: v, to: v, start: 0.0, end: 0.0 }
    }
    fn at(&self, t: f64) -> f64 {
        if t >= self.end { self.to } else { self.from + (self.to - self.from) * (t - self.start) / (self.end - self.start) }
    }
    fn go(&mut self, t: f64, to: f64, end: f64) {
        *self = Ramp { from: self.at(t), to, start: t, end };
    }
}

/// What is at work in the circuit.
struct World {
    on: Vec<bool>,
    drive: Vec<Out>,
    pull: Vec<Out>,
    load: Vec<f64>,
    params: Vec<Ramp>,
    celsius: Ramp,
    injected: Vec<Injected>,
}

/// One line of the comparison.
pub struct Entry {
    pub what: String,
    pub circuit: f64,
    pub books: f64,
    pub allowed: f64,
}

impl Entry {
    pub fn share(&self) -> f64 {
        (self.circuit - self.books).abs() / self.allowed
    }
}

struct Books<'a> {
    device: &'a Device,
    case: &'a Case,
    fast: bool,
    world: World,
    /// Voltage inside of each capacitor, current of each coil: by part.
    inner: Vec<f64>,
    amps: Vec<Flow>,
    watts: Vec<Flow>,
    /// The highest, and by how much that may be wrong.
    volts: Vec<(f64, f64)>,
    stage: Vec<Flow>,
    clamp: Vec<Flow>,
    over: Vec<f64>,
    sources: Flow,
    power: Flow,
}

fn softplus(u: f64) -> f64 {
    u.max(0.0) + (-u.abs()).exp().ln_1p()
}

/// Current of a junction behind a resistance, found by halving.
fn junction(v: f64, is: f64, n: f64, rs: f64) -> f64 {
    let (volts, rs) = (n * VT, rs.max(LEAST_OHMS));
    if v <= 0.0 && is * rs < 1e-9 {
        return is * (v / volts).exp_m1();
    }
    let (mut low, mut high) = (v.min(0.0), v.max(0.0));
    for _ in 0..60 {
        let mid = (low + high) / 2.0;
        if mid + rs * is * (mid / volts).exp_m1() > v { high = mid } else { low = mid }
    }
    is * (low / volts).exp_m1()
}

/// The lone element of a part, of which the values are known.
pub struct Values<'v>(pub &'v dyn Fn(&str) -> f64);

impl Values<'_> {
    /// Current that flows at these voltages, from the first terminal on.
    pub fn conducts(&self, kind: ElementKind, v: &[f64], celsius: f64) -> f64 {
        let p = self.0;
        let across = v[0] - v[v.len() - 1];
        match kind {
            ElementKind::Resistor => across / (p("ohms") * (1.0 + p("tc") * (celsius - 25.0))).max(LEAST_OHMS),
            ElementKind::Switch => across / if p("closed") >= 0.5 { p("ron") } else { p("roff") }.max(LEAST_OHMS),
            ElementKind::Supply => (across - p("volts")) / p("ohms").max(LEAST_OHMS),
            ElementKind::Load => p("amps") * (2.0 * across / p("volts_min") - 1.0).clamp(0.0, 1.0),
            ElementKind::Diode => {
                let is = p("is") * (-p("tc_v") * (celsius - 25.0) / (p("n") * VT)).exp();
                let back = if p("bv") > 0.0 { 0.05 / p("rbv").max(LEAST_OHMS) * softplus((-across - p("bv")) / 0.05) } else { 0.0 };
                junction(across, is, p("n"), p("rs")) - back
            }
            ElementKind::Nmos => self.channel(v[0], v[1], v[2]) - junction(-across, p("body_is"), p("body_n"), p("body_rs")),
            ElementKind::Pmos => junction(across, p("body_is"), p("body_n"), p("body_rs")) - self.channel(-v[0], -v[1], -v[2]),
            other => unreachable!("{other:?} remembers something"),
        }
    }

    fn channel(&self, d: f64, g: f64, s: f64) -> f64 {
        if d < s {
            return -self.channel(s, g, d);
        }
        let p = self.0;
        let (vds, nu) = (d - s, 39e-3);
        let vov = 2.0 * nu * softplus((g - s - p("vto")) / (2.0 * nu));
        let wide = 1.0 + p("lambda") * vds;
        let g = if vds < vov { p("kp") * (vov - vds / 2.0) * wide } else { p("kp") / 2.0 * vov * vov * wide / vds };
        g * vds / (1.0 + p("rds") * g)
    }
}

/// The pins with an input cell, a stage or protection.
fn cells(def: &PartDef) -> impl Iterator<Item = (usize, &PinDef)> {
    def.pins.iter().enumerate().filter(|(_, q)| q.kind.is_digital() || q.kind == PinKind::Analog)
}

impl Books<'_> {
    fn part(&self, id: PartId) -> (&nihilo_ir::Part, &PartDef) {
        let part = &self.device.design.parts[id];
        (part, &self.device.design.defs[part.def])
    }
    /// Parts whose current is all that enters their supply pin.
    fn is_chip(&self, id: PartId) -> bool {
        self.part(id).1.behavior.as_ref().is_some_and(|b| b.supply.is_some())
    }
    fn at(&self, v: &[f64], part: PartId, pin: usize) -> f64 {
        v[self.device.numbers.net(PinRef { part, pin })]
    }
    fn is_supply(&self, part: PartId, pin: usize) -> bool {
        let net = self.device.numbers.net(PinRef { part, pin });
        self.device.design.nets.get(net).is_some_and(|n| n.kind == NetKind::Power)
    }
    fn number(&self, part: PartId, pin: usize) -> usize {
        self.device.numbers.first_pin(part) + pin
    }

    fn change(&mut self, change: &Change, t: f64) {
        let able = |pin: usize| {
            let owner = (0..self.on_count()).rfind(|p| self.device.numbers.first_pin(*p) <= pin).unwrap();
            !self.is_chip(owner) || self.world.on[owner]
        };
        match *change {
            Change::Drive(pin, out) if able(pin) => self.world.drive[pin] = out,
            Change::Pull(pin, out) if able(pin) => self.world.pull[pin] = out,
            Change::Load(pin, amps) if able(pin) => self.world.load[pin] = amps,
            Change::Drive(..) | Change::Pull(..) | Change::Load(..) => {}
            Change::Param { param, value, until, tuned } => {
                assert!(!tuned);
                self.world.params[param].go(t, value, until);
            }
            Change::Ambient { celsius, until } => self.world.celsius.go(t, celsius, until),
            Change::Inject(net, what) => self.world.injected[net] = what,
            Change::Turn { .. } => unimplemented!("these books know no motors"),
        }
    }
    fn on_count(&self) -> usize {
        self.world.on.len()
    }

    fn power(&mut self, event: &Event, t: f64) {
        self.world.on[event.index] = event.high;
        if !event.high {
            for pin in 0..self.part(event.index).0.pins.len() {
                let pin = self.number(event.index, pin);
                (self.world.drive[pin], self.world.pull[pin], self.world.load[pin]) = (Out::Z, Out::Z, 0.0);
            }
        }
        let case = self.case;
        for (part, on, change) in &case.script.reactions {
            if (*part, *on) == (event.index, event.high) {
                self.change(change, t);
            }
        }
    }

    /// V by which signals may see a supply elsewhere than it is.
    fn band(&self) -> f64 {
        if self.fast { 1e-3 } else { 1e-4 }
    }

    /// Voltages that are as likely as v: signals see a supply up to two bands away, which is
    /// what `rt/analog.md` grants to supply voltages under "Clusters", and a picosecond
    /// later, and nothing is known better than to 10 uV. `sign` is 1 or -1.
    fn shifted(&self, v: &[f64], sign: f64, later: &[f64]) -> Vec<f64> {
        let design = &self.device.design;
        let is_signal = |n: usize| design.nets.get(n).is_none_or(|n| n.kind == NetKind::Signal);
        let off = |n: usize| if is_signal(n) { 2.0 * self.band() + later[n] } else { 0.0 } + NOBODY_KNOWS * (1 + n % 3) as f64;
        v.iter().enumerate().map(|(n, v)| if n == design.ground { *v } else { v + sign * off(n) }).collect()
    }

    /// Everything goes on from the voltages a at time t to the voltages b.
    fn interval(&mut self, a: &[f64], b: &[f64], t: f64, end: f64) {
        let h = end - t;
        let later: Vec<f64> = a.iter().zip(b).map(|(a, b)| (b - a).abs() * SHORTEST / h).collect();
        let around = [a, b, &self.shifted(a, 1.0, &later)[..], &self.shifted(b, -1.0, &later)[..]];
        let (mut sources, mut power) = ([0.0; 4], [0.0; 4]);
        for id in 0..self.device.design.parts.len() {
            if self.is_chip(id) {
                self.chip(id, around, h);
            } else if let [e] = &self.part(id).0.elements[..]
                && e.kind != ElementKind::Ldo
            {
                let e = e.clone();
                let amps = self.element(id, &e, around, t, h);
                if e.kind == ElementKind::Supply && self.part(id).1.class == nihilo_ir::PartClass::Harness {
                    let volts = self.world.params[self.device.numbers.param(&self.device.design, id, &e.name, "volts").unwrap()];
                    for (i, at) in [t, end, t, end].into_iter().enumerate() {
                        sources[i] -= amps[i];
                        power[i] -= amps[i] * volts.at(at);
                    }
                }
            }
        }
        for (net, what) in self.world.injected.iter().enumerate() {
            if let Injected::Source { volts, ohms } = *what {
                for (i, v) in around.iter().map(|v| v[net]).enumerate() {
                    let amps = (volts - v) / ohms.max(LEAST_OHMS);
                    sources[i] += amps;
                    power[i] += amps * v;
                }
            }
        }
        self.sources.goes(sources[0], sources[1], h, LAG, [sources[2], sources[3]]);
        self.power.goes(power[0], power[1], h, LAG, [power[2], power[3]]);
    }

    /// Current and heat of an element that remembers nothing.
    fn conducts(&self, id: PartId, e: &Element, v: &[f64], t: f64) -> [f64; 2] {
        let value = |name: &str| self.world.params[self.device.numbers.param(&self.device.design, id, &e.name, name).unwrap()].at(t);
        let amps = Values(&value).conducts(e.kind, v, self.world.celsius.at(t));
        let volts = v[0] - v[v.len() - 1] - if e.kind == ElementKind::Supply { value("volts") } else { 0.0 };
        [amps, amps * volts]
    }

    /// Returns the current at the beginning and at the end, and what is as likely.
    fn element(&mut self, id: PartId, e: &Element, around: [&[f64]; 4], t: f64, h: f64) -> [f64; 4] {
        let ends = |v: &[f64]| -> Vec<f64> {
            let node = |n: &Node| if let Node::Pin(pin) = n { self.at(v, id, *pin) } else { unreachable!("no node inside") };
            e.nodes.iter().map(node).collect()
        };
        let mut at = around.map(ends);
        if matches!(e.kind, ElementKind::Diode | ElementKind::Nmos | ElementKind::Pmos) {
            // An exponential current: what a step may be off matters.
            for (i, v) in at[2..].iter_mut().flat_map(|v| v.iter_mut().enumerate()) {
                *v += self.band() * i as f64;
            }
        }
        let across = |v: &[f64]| v[0] - v[v.len() - 1];
        let (first, last) = (across(&at[0]), across(&at[1]));
        let value = |name: &str| self.world.params[self.device.numbers.param(&self.device.design, id, &e.name, name).unwrap()].at(t);
        let [from, to, other_from, other_to] = match e.kind {
            ElementKind::Capacitor => {
                let (farads, esr, half, floor) = (value("farads"), value("esr"), value("v_half"), value("floor"));
                let was = self.inner[id];
                let charge = |v: f64| if half > 0.0 { farads * (floor * v + (1.0 - floor) * half * (v / half).atan()) } else { farads * v };
                let (mut now, mut heat) = (last, 0.0);
                if esr > 0.0 {
                    // Across the resistance there are lags + jumps e^(-t / tau).
                    let tau =
                        esr.max(1e-9) * if half > 0.0 { farads * (floor + (1.0 - floor) / (1.0 + (was / half).powi(2))) } else { farads };
                    let lags = (last - first) / h * tau;
                    let (jumps, gone) = (first - was - lags, -(-h / tau).exp_m1());
                    now = last - lags - jumps * (1.0 - gone);
                    let twice = -(-2.0 * h / tau).exp_m1();
                    heat = (lags * lags * h + 2.0 * lags * jumps * tau * gone + jumps * jumps * tau / 2.0 * twice) / esr.max(1e-9) / h;
                }
                let amps = (charge(now) - charge(was)) / h;
                self.inner[id] = now;
                // What the others take from a supply is settled a band at a time.
                let on_supply = e.nodes.iter().any(|n| matches!(n, Node::Pin(pin) if self.is_supply(id, *pin)));
                let off = if on_supply { self.band() / (esr + h / farads) } else { 0.0 };
                let hidden = if h < 1.5 * SHORTEST { heat } else { 0.0 };
                let (at_least, at_most) = ([amps, heat], [amps + off, heat + hidden + esr * off * (2.0 * amps.abs() + off)]);
                [at_least, at_least, at_most, at_most]
            }
            ElementKind::Inductor => {
                let (henries, dcr, was) = (value("henries").max(1e-12), value("dcr"), self.inner[id]);
                let now = was + ((first + last) / 2.0 - dcr * was) * h / henries / (1.0 + dcr * h / henries / 2.0);
                self.inner[id] = now;
                let off = self.band() / 10.0 / dcr.max(1e-3);
                [was, now, was + off, now + off].map(|amps| [amps, dcr * amps * amps])
            }
            _ => [0, 1, 2, 3].map(|i| self.conducts(id, e, &at[i], t + if i % 2 == 0 { 0.0 } else { h })),
        };
        self.amps[id].goes(from[0], to[0], h, LAG, [other_from[0], other_to[0]]);
        self.watts[id].goes(from[1], to[1], h, LAG, [other_from[1], other_to[1]]);
        // Who sees a supply learns of a jump a picosecond later.
        let jump = if h < 1.5 * SHORTEST { (last - first).abs() } else { 0.0 };
        self.volts[id].0 = self.volts[id].0.max(first.abs()).max(last.abs());
        self.volts[id].1 = self.volts[id].1.max(jump);
        [from[0], to[0], other_from[0], other_to[0]]
    }

    /// What enters a chip with a supply pin and pins with the usual stages, pulls and
    /// protection, and its heat; then the currents of stage and protection of each pin.
    fn draws(&self, id: PartId, v: &[f64]) -> (f64, f64, Vec<[f64; 2]>) {
        let def = self.part(id).1;
        let supply = def.behavior.as_ref().unwrap().supply.unwrap();
        let ground = (0..def.pins.len()).find(|p| def.pins[*p].kind == PinKind::Ground).unwrap();
        let (high, low) = (self.at(v, id, supply), self.at(v, id, ground));
        let mut entering = self.world.load[self.number(id, supply)] * (2.0 * (high - low) - 1.0).clamp(0.0, 1.0);
        let mut heat = entering * (high - low);
        let mut pins = vec![[0.0; 2]; def.pins.len()];
        for (pin, q) in cells(def) {
            let (number, net) = (self.number(id, pin), self.at(v, id, pin));
            for (out, ohms, is_stage) in
                [(self.world.drive[number], q.drive_ohms.unwrap_or(40.0), true), (self.world.pull[number], 45e3, false)]
            {
                let far = match out {
                    Out::High => high,
                    Out::Low => low,
                    Out::Z => continue,
                };
                let amps = (far - net) / ohms;
                heat += amps * (far - net);
                if out == Out::High {
                    entering += amps;
                }
                if is_stage {
                    pins[pin][0] += amps;
                }
            }
            let below = (low - 0.65 - net).max(0.0) / 2.0;
            // Matches guard() in plan.rs: above 1 V (our choice, above a ~0.65 V diode drop), no diode to supply.
            let to_supply = q.supply.is_some()
                && (q.absolute_over_supply.is_some_and(|over| over <= 1.0) || (q.absolute.is_none() && q.absolute_over_supply.is_none()));
            let (ceiling, far) = match q.absolute {
                _ if to_supply => (high + 0.65, high),
                Some(a) if a.max.is_finite() => (low + a.max + 3.0, low),
                _ => (f64::INFINITY, 0.0),
            };
            let above = (net - ceiling).max(0.0) / 2.0;
            heat += below * (low - net) + if above > 0.0 { above * (net - far) } else { 0.0 };
            if to_supply {
                entering -= above;
            }
            pins[pin][1] = below + above;
        }
        (entering, heat, pins)
    }

    fn chip(&mut self, id: PartId, around: [&[f64]; 4], h: f64) {
        let def = &self.device.design.defs[self.device.design.parts[id].def];
        let supply = def.behavior.as_ref().unwrap().supply.unwrap();
        let ground = (0..def.pins.len()).find(|p| def.pins[*p].kind == PinKind::Ground).unwrap();
        let [from, to, other_from, other_to] = around.map(|v| self.draws(id, v));
        self.amps[id].goes(from.0, to.0, h, LAG, [other_from.0, other_to.0]);
        self.watts[id].goes(from.1, to.1, h, LAG, [other_from.1, other_to.1]);
        for v in &around[..2] {
            let high = self.at(v, id, supply);
            self.volts[id].0 = self.volts[id].0.max((high - self.at(v, id, ground)).abs());
            for (pin, _) in cells(def) {
                let number = self.number(id, pin);
                self.over[number] = self.over[number].max(self.at(v, id, pin) - high);
            }
        }
        for (pin, _) in cells(def) {
            let number = self.number(id, pin);
            let of = |i: usize| [from.2[pin][i], to.2[pin][i], other_from.2[pin][i], other_to.2[pin][i]];
            let (stage, clamp) = (of(0), of(1));
            self.stage[number].goes(stage[0], stage[1], h, LAG, [stage[2], stage[3]]);
            self.clamp[number].goes(clamp[0], clamp[1], h, 1e-3, [clamp[2], clamp[3]]);
        }
    }

    /// The statistics of the run beside those of the books, with what they may differ.
    fn compare(&self, run: &Run, times: &[u64], volts: &[Vec<f64>]) -> Vec<Entry> {
        let mut all = Vec::new();
        let (device, seconds) = (self.device, self.case.seconds);
        let mut enter = |what: String, circuit: f64, books: f64, floor: f64| {
            all.push(Entry { what, circuit, books, allowed: 0.02 * books.abs() + floor });
        };
        for net in (0..device.numbers.net_count()).filter(|n| *n != device.design.ground) {
            let seen = run.net(net);
            let of = |f: fn(f64, f64) -> f64| volts.iter().map(|v| v[net]).reduce(f).unwrap();
            let sum: f64 =
                (1..times.len()).map(|i| (volts[i][net] + volts[i - 1][net]) / 2.0 * (times[i] - times[i - 1]) as f64 * 1e-12).sum();
            let name = device.design.nets.get(net).map_or_else(|| format!("net {net}"), |n| n.name.clone());
            enter(format!("{name} min"), seen.min, of(f64::min), 2e-3);
            enter(format!("{name} max"), seen.max, of(f64::max), 2e-3);
            enter(format!("{name} integral"), seen.volt_seconds, sum, 1e-3 * seconds);
            enter(format!("{name} last"), seen.last, volts[volts.len() - 1][net], 1e-6);
        }
        for (id, part) in device.design.parts.iter().enumerate() {
            let (seen, amps, watts) = (run.part(id), &self.amps[id], &self.watts[id]);
            if part.elements.is_empty() && !self.is_chip(id) {
                continue;
            }
            if part.elements.first().is_some_and(|e| e.kind == ElementKind::Ldo) {
                continue;
            }
            let charge = if self.is_chip(id) { amps.sum } else { amps.magnitude };
            enter(format!("{} charge", part.path), seen.coulombs, charge, 1e-3 * amps.magnitude + 1e-13 + amps.doubt_sum);
            enter(format!("{} amps", part.path), seen.peak_amps, amps.peak, 1e-7 + amps.doubt_peak);
            enter(format!("{} volts", part.path), seen.peak_volts, self.volts[id].0, 2e-3 + self.volts[id].1);
            enter(format!("{} heat", part.path), seen.joules, watts.sum, 1e-13 + watts.doubt_sum);
            enter(format!("{} watts", part.path), seen.peak_watts, watts.peak, 1e-7 + watts.doubt_peak);
        }
        for (id, part) in device.design.parts.iter().enumerate().filter(|(id, _)| self.is_chip(*id)) {
            for (pin, q) in cells(self.part(id).1) {
                let number = self.number(id, pin);
                let (seen, name) = (run.pin(number), format!("{}.{}", part.path, q.name));
                let (stage, clamp) = (&self.stage[number], &self.clamp[number]);
                enter(format!("{name} over supply"), seen.over_supply, self.over[number], 2e-3);
                enter(format!("{name} stage"), seen.drive_amps, stage.peak, 1e-7 + stage.doubt_peak);
                enter(format!("{name} clamp"), seen.clamp_amps, clamp.most, 1e-3);
                enter(format!("{name} clamp for long"), seen.clamp_sustained_amps, clamp.peak, 1e-7 + clamp.doubt_peak);
                enter(format!("{name} clamp charge"), seen.clamp_coulombs, clamp.magnitude, 1e-12 + clamp.doubt_sum);
            }
        }
        let [coulombs, peak, joules, _] = run.supply();
        let (sources, power) = (&self.sources, &self.power);
        enter("sources charge".into(), coulombs, sources.sum, 1e-3 * sources.magnitude + 1e-13 + sources.doubt_sum);
        enter("sources amps".into(), peak, sources.peak, 1e-7 + sources.doubt_peak);
        enter("sources energy".into(), joules, power.sum, 1e-3 * power.magnitude + 1e-13 + power.doubt_sum);
        all
    }
}

/// Moments at which to look: where the voltages bend, as their traces show, after
/// everything that happens at growing distances, and a few more in between.
fn moments(case: &Case, run: &Run, nets: usize) -> Vec<u64> {
    let (end, grid) = (ps(case.seconds), ps(case.seconds) / 1000);
    let mut marks: Vec<u64> = (0..=1000).map(|i| grid * i).chain([end]).collect();
    for net in 0..nets {
        marks.extend(run.traces(net).into_iter().map(|p| p.0));
    }
    for t in case.script.changes.iter().map(|c| c.0).chain(run.events().iter().map(|e| e.at)) {
        marks.extend([t.saturating_sub(1), t]);
        marks.extend((0..60).map(|i| 1.3f64.powi(i) as u64).take_while(|after| *after < 4 * grid).map(|after| t + after));
    }
    marks.retain(|t| *t <= end);
    marks.sort_unstable();
    marks.dedup();
    let mut all: Vec<u64> = marks.windows(2).flat_map(|w| (0..4).map(|i| w[0] + (w[1] - w[0]) * i / 4)).chain([end]).collect();
    all.dedup();
    all
}

/// Runs a case and compares what the circuit says it measured with what can be
/// computed from its voltages. The error tells why it ended early.
pub fn check(case: &Case, fidelity: &str) -> Result<Vec<Entry>, String> {
    keep(case, fidelity, |books, run, times, volts| books.compare(run, times, volts))
}

/// Voltage inside of each capacitor and current of each coil at the end, by part.
pub fn inner(case: &Case, fidelity: &str) -> Result<Vec<f64>, String> {
    keep(case, fidelity, |books, _, _, _| books.inner.clone())
}

/// Keeps the books of a whole case, and lets somebody look at them at the end.
fn keep<T>(case: &Case, fidelity: &str, look: impl FnOnce(&Books, &Run, &[u64], &[Vec<f64>]) -> T) -> Result<T, String> {
    let device = Device::at(&case.bench, case.celsius);
    let (end, nets) = (ps(case.seconds), device.numbers.net_count());
    let traced: String = (0..nets).map(|n| format!("0 trace {n} 1\n")).collect();
    let run = device.try_run(&format!("{}{traced}{end} end\n", case.script.text()), &[fidelity])?;
    if let Some(e) = run.error() {
        return Err(e.into());
    }
    let events = run.events();
    let times = moments(case, &run, nets);
    let list = (0..nets).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
    let mut text = case.script.text();
    for t in &times {
        let _ = writeln!(text, "{t} volts {list}");
    }
    let run = device.try_run(&format!("{text}{end} stats\n{end} end\n"), &[fidelity])?;
    let volts: Vec<Vec<f64>> = run.volts().into_iter().map(|(_, v)| v).collect();
    assert_eq!(volts.len(), times.len());

    let (pins, parts) = (device.numbers.pin_count(), device.design.parts.len());
    let world = World {
        on: vec![false; parts],
        drive: vec![Out::Z; pins],
        pull: vec![Out::Z; pins],
        load: vec![0.0; pins],
        params: all_values(&device.design).into_iter().map(Ramp::constant).collect(),
        celsius: Ramp::constant(case.celsius),
        injected: vec![Injected::None; nets],
    };
    let mut books = Books {
        device: &device,
        case,
        fast: fidelity == "fast",
        world,
        inner: vec![0.0; parts],
        amps: vec![Flow::default(); parts],
        watts: vec![Flow::default(); parts],
        volts: vec![(0.0, 0.0); parts],
        stage: vec![Flow::default(); pins],
        clamp: vec![Flow::default(); pins],
        over: vec![f64::NEG_INFINITY; pins],
        sources: Flow::default(),
        power: Flow::default(),
    };
    let mut changes = case.script.changes.clone();
    changes.sort_by_key(|c| c.0);
    let (mut next_event, mut next_change) = (events.iter().filter(|e| e.power).peekable(), changes.iter().peekable());
    for i in 0..times.len() {
        let t = times[i] as f64 * 1e-12;
        if i > 0 {
            books.interval(&volts[i - 1], &volts[i], times[i - 1] as f64 * 1e-12, t);
        }
        while let Some(e) = next_event.next_if(|e| e.at <= times[i]) {
            books.power(e, t);
        }
        while let Some((_, change)) = next_change.next_if(|c| c.0 <= times[i]) {
            books.change(change, t);
        }
    }
    if std::env::var("NIHILO_SHOW").is_ok() {
        println!("{} {fidelity}\n{}{end} end", device.program().display(), case.script.text());
    }
    Ok(look(&books, &run, &times, &volts))
}
