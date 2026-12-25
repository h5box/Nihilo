//! Circuits put together at random, from all element kinds.

use crate::bench::*;
use crate::compare::Case;
use crate::script::*;
use nihilo_ir::ElementKind::*;
use nihilo_ir::{PartId, PinKind, Range, Threshold};

/// Numbers that look random and are the same every time (splitmix64).
pub struct Dice {
    state: u64,
    /// Every fourth decade() may be a thousand times outside of its range.
    pub wild: bool,
}

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice { state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15), wild: false }
    }
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// From 0 up to 1.
    pub fn share(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.share()
    }
    /// Every decade is as likely as any other. Three digits.
    pub fn decade(&mut self, low: f64, high: f64) -> f64 {
        let (low, high) = if self.wild && self.chance(0.25) { (low * 1e-3, high * 1e3) } else { (low, high) };
        let v = low * (high / low).powf(self.share());
        let unit = 10f64.powi(v.log10().floor() as i32 - 2);
        (v / unit).round() * unit
    }
    pub fn chance(&mut self, share: f64) -> bool {
        self.share() < share
    }
    pub fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

/// The circuits to try: the usual ones, or those of a campaign, `NIHILO_SEEDS=0..300`.
pub fn seeds(usual: &[u64]) -> Vec<u64> {
    let Ok(chosen) = std::env::var("NIHILO_SEEDS") else { return usual.to_vec() };
    let (from, to) = chosen.split_once("..").expect("NIHILO_SEEDS is a range");
    (from.parse().unwrap()..to.parse().unwrap()).collect()
}

const SIGNALS: [&str; 7] = ["S1", "S2", "S3", "S4", "S5", "S6", "S7"];

/// The circuit under construction: 5 V, 3.3 V made from it or not, some signal
/// nets, a chip.
struct Maker {
    d: Dice,
    b: Bench,
    s: Script,
    signals: &'static [&'static str],
    /// Smallest and largest capacitor on a supply.
    bulk: (f64, f64),
    /// A third supply hangs behind the second.
    chain: bool,
    seconds: f64,
    made: usize,
}

/// From 1000 on with supplies that next to nothing holds, from 2000 on with one more
/// that hangs behind one of them, from 3000 on with values that nobody would build.
pub fn circuit(seed: u64) -> Case {
    let bulk = if seed < 1000 { (1e-6, 22e-6) } else { (20e-12, 1e-6) };
    let mut d = Dice::new(seed);
    let signals = &SIGNALS[..2 + d.below(6)];
    let seconds = d.decade(20e-6, 1e-3);
    d.wild = seed >= 3000;
    let mut m = Maker { d, b: Bench::new(), s: Script::default(), signals, bulk, chain: seed >= 2000, seconds, made: 0 };
    m.supplies();
    if m.chain {
        m.chained();
    }
    for _ in 0..3 + m.d.below(9) {
        m.element();
    }
    m.chip();
    for _ in 0..m.d.below(3) {
        m.injection();
    }
    let celsius = if m.d.chance(0.3) { m.d.between(-20.0, 85.0).round() } else { 25.0 };
    if m.d.chance(0.1) {
        let (from, until, to) = (m.moment(), m.moment(), m.d.between(0.0, 85.0).round());
        m.s.at(from, Change::Ambient { celsius: to, until });
    }
    // What the contract grants to edges.
    Case { celsius, slack: 20e-9, ..Case::new(m.b, m.s, seconds) }
}

/// Nothing in it lifts anything: no coil, and every capacitor stands on the ground. So all of it
/// stays between the lowest and the highest of its sources, which are returned as well. Its chip
/// falls asleep and wakes up, so that its supplies come to rest again and again.
pub fn level_circuit(seed: u64) -> (Case, Range) {
    let mut d = Dice::new(seed);
    let signals = &SIGNALS[..1 + d.below(5)];
    let seconds = d.decade(1e-3, 50e-3);
    let mut m = Maker { d, b: Bench::new(), s: Script::default(), signals, bulk: (100e-9, 22e-6), chain: false, seconds, made: 0 };
    m.supplies();
    for _ in 0..1 + m.d.below(8) {
        m.level_element();
    }
    let chip = m.chip();
    let supply = m.b.numbers().first_pin(chip);
    let (asleep, awake) = (m.d.decade(1e-6, 1e-3), m.d.decade(1e-3, 50e-3));
    let count = 3 + m.d.below(60);
    let share = m.d.between(0.05, 0.6);
    for i in 0..count {
        let start = (i as f64 + 0.5) * seconds / count as f64;
        m.s.at(start, Change::Load(supply, awake));
        m.s.at(start + share * seconds / count as f64, Change::Load(supply, asleep));
    }
    let given = m.b.design.parts.iter().flat_map(|p| &p.elements).filter(|e| e.kind == Supply).map(|e| e.params["volts"]);
    let host = m.b.design.part_by_path("host").unwrap();
    let volts = m.number(host, "volts");
    let set = m.s.changes.iter().filter_map(|(_, c)| match c {
        Change::Param { param, value, .. } if *param == volts => Some(*value),
        _ => None,
    });
    let all = given.chain(set).chain([0.0]);
    let range = all.fold(Range { min: 0.0, max: 0.0 }, |r, v| Range { min: r.min.min(v), max: r.max.max(v) });
    (Case::new(m.b, m.s, seconds), range)
}

impl Maker {
    fn level_element(&mut self) {
        let kind = *self.d.pick(&[Resistor, Resistor, Resistor, Capacitor, Diode, Diode, Nmos, Pmos, Switch, Supply, Load, Load]);
        let name = self.name(kind.name());
        let [a, b] = self.two();
        match kind {
            Capacitor => {
                let signal = self.signal();
                let farads = self.d.decade(10e-12, 1e-6);
                let esr = if self.d.chance(0.5) { self.d.decade(1e-3, 10.0) } else { 0.0 };
                self.b.element(&name, kind, &[signal, "GND"], &[("farads", farads), ("esr", esr)]);
            }
            Diode => {
                let params = [("is", self.d.decade(1e-14, 1e-7)), ("n", 1.05), ("rs", self.d.decade(0.05, 10.0))];
                self.b.element(&name, kind, &[a, b], &params);
            }
            Nmos | Pmos => {
                let params = [("vto", 1.2), ("kp", self.d.decade(0.1, 100.0)), ("lambda", 0.02), ("rds", self.d.decade(0.01, 1.0))];
                let body = [("cgs", 0.0), ("cgd", 0.0), ("cds", 0.0), ("body_is", 1e-10), ("body_n", 1.2), ("body_rs", 0.05)];
                let gate = self.net();
                self.b.element(&name, kind, &[a, gate, b], &params.into_iter().chain(body).collect::<Vec<_>>());
            }
            Load => {
                let (amps, least) = (self.d.decade(1e-5, 10e-3), self.d.between(0.1, 1.0));
                let (from, to) = (*self.d.pick(&["V5", "V3V3", a]), *self.d.pick(&["V3V3", "GND", b]));
                let to = if from == to { "GND" } else { to };
                let from = if from == "GND" { "V5" } else { from };
                let part = self.b.element(&name, kind, &[from, to], &[("amps", amps), ("volts_min", least)]);
                let param = self.number(part, "amps");
                for _ in 0..self.d.below(4) {
                    // Early, too: supplies that come up are the hardest.
                    let at = if self.d.chance(0.5) { self.d.decade(1e-6, 1e-3) } else { self.moment() };
                    let value = self.d.decade(1e-5, 10e-3);
                    self.s.at(at, Change::Param { param, value, until: 0.0, tuned: false });
                }
            }
            Resistor => {
                let ohms = self.d.decade(10.0, 1e6);
                self.b.resistor(&name, a, b, ohms);
            }
            Switch => {
                let (ron, closed) = (self.d.decade(0.01, 100.0), self.d.below(2) as f64);
                let part = self.b.element(&name, kind, &[a, b], &[("ron", ron), ("roff", 1e9), ("closed", closed)]);
                let param = self.number(part, "closed");
                for i in 0..self.d.below(4) {
                    let at = self.moment();
                    self.s.at(at, Change::Param { param, value: (i % 2) as f64, until: 0.0, tuned: false });
                }
            }
            _ => {
                let (volts, ohms) = (self.d.between(-1.0, 5.0), self.d.decade(1.0, 10e3));
                let signal = self.signal();
                self.b.element(&name, Supply, &[signal, "GND"], &[("volts", volts), ("ohms", ohms)]);
            }
        }
    }

    fn moment(&mut self) -> f64 {
        self.seconds * self.d.between(0.05, 0.95)
    }
    fn name(&mut self, kind: &str) -> String {
        self.made += 1;
        format!("{kind}{}", self.made)
    }
    fn signal(&mut self) -> &'static str {
        self.d.pick(self.signals)
    }
    fn net(&mut self) -> &'static str {
        match self.d.below(20) {
            0..12 => self.signal(),
            12..15 if self.chain && self.d.chance(0.5) => "VSW",
            12..15 => "V3V3",
            15 => "V5",
            _ => "GND",
        }
    }
    /// Two different nets, the first a signal.
    fn two(&mut self) -> [&'static str; 2] {
        let a = self.signal();
        loop {
            let b = self.net();
            if a != b {
                return if self.d.chance(0.5) { [a, b] } else { [b, a] };
            }
        }
    }
    fn number(&self, part: usize, name: &str) -> usize {
        self.b.numbers().param(&self.b.design, part, "e", name).unwrap()
    }

    fn supplies(&mut self) {
        self.b.supply("V5", 5.0).supply("V3V3", 3.3);
        let ohms = self.d.decade(0.05, 1.0);
        let host = self.b.source("host", "V5", 5.0, ohms);
        let farads = self.d.decade(self.bulk.0, self.bulk.1);
        self.b.capacitor("bulk", "V5", "GND", farads);
        if self.d.chance(0.5) {
            let ldo = [("volts", 3.3), ("dropout_ohms", 0.43), ("limit", 0.4), ("iq", 50e-6), ("out_ohms", 0.01), ("line", 1e-3)];
            let more = [("short", *self.d.pick(&[0.0, 0.07])), ("soft_start", *self.d.pick(&[0.0, 20e-6]))];
            let enabled = self.d.chance(0.3);
            let enable = if enabled { self.signal() } else { "V5" };
            let all: Vec<_> = ldo.into_iter().chain(more).chain([("en_volts", if enabled { 1.2 } else { 0.0 })]).collect();
            self.b.element("ldo", Ldo, &["V5", "V3V3", "GND", enable], &all);
        } else {
            self.b.source("bench", "V3V3", 3.3, 0.1);
        }
        let (farads, esr) = (self.d.decade(self.bulk.0, self.bulk.1), self.d.decade(1e-3, 0.1));
        self.b.element("c33", Capacitor, &["V3V3", "GND"], &[("farads", farads), ("esr", esr), ("v_half", 8.0)]);
        if self.d.chance(0.3) {
            let volts = self.number(host, "volts");
            let (at, value) = (self.moment(), self.d.between(3.0, 5.5));
            let until = if self.d.chance(0.5) { 0.0 } else { self.moment() };
            self.s.at(at, Change::Param { param: volts, value, until, tuned: false });
        }
    }

    /// A supply behind a shunt and something that conducts, most of the time.
    fn chained(&mut self) {
        let volts = *self.d.pick(&[3.3, 5.0]);
        let from = if volts == 5.0 { "V5" } else { "V3V3" };
        self.b.supply("VSW", volts);
        let farads = self.d.decade(self.bulk.0, self.bulk.1);
        let esr = if self.d.chance(0.5) { self.d.decade(1e-3, 0.1) } else { 0.0 };
        self.b.element("csw", Capacitor, &["VSW", "GND"], &[("farads", farads), ("esr", esr)]);
        let shunt = self.d.decade(1e-3, 1.0);
        self.b.resistor("shunt", from, "SENSE", shunt);
        match self.d.below(5) {
            0 => {
                let ohms = self.d.decade(1e-3, 10.0);
                self.b.resistor("wire", "SENSE", "VSW", ohms);
            }
            1 => {
                let (henries, dcr) = (self.d.decade(1e-7, 1e-5), self.d.decade(0.05, 1.0));
                self.b.element("bead", Inductor, &["SENSE", "VSW"], &[("henries", henries), ("dcr", dcr)]);
                self.b.resistor("bead.r", "SENSE", "VSW", 100.0);
            }
            2 => {
                let params = [("is", 2e-7), ("n", 1.05), ("rs", 0.1), ("cj", 100e-12)];
                self.b.element("or", Diode, &["SENSE", "VSW"], &params);
            }
            3 => {
                let (ron, closed) = (self.d.decade(1e-3, 1.0), self.d.below(2) as f64);
                let part = self.b.element("link", Switch, &["SENSE", "VSW"], &[("ron", ron), ("roff", 1e9), ("closed", closed)]);
                let param = self.number(part, "closed");
                for i in 0..self.d.below(4) {
                    let at = self.moment();
                    self.s.at(at, Change::Param { param, value: (i % 2) as f64, until: 0.0, tuned: false });
                }
            }
            _ => {
                let params = [("vto", 1.2), ("kp", 40.0), ("lambda", 0.05), ("rds", 0.03), ("cgs", 800e-12), ("cgd", 90e-12)];
                let body = [("cds", 40e-12), ("body_is", 1e-10), ("body_n", 1.2), ("body_rs", 0.05)];
                let gate = self.signal();
                self.b.element("rail", Pmos, &["VSW", gate, "SENSE"], &params.into_iter().chain(body).collect::<Vec<_>>());
                self.b.resistor("rail.g", gate, "SENSE", 10e3);
            }
        }
    }

    fn element(&mut self) {
        let kind = [Resistor, Resistor, Resistor, Capacitor, Capacitor, Inductor, Diode, Diode, Nmos, Nmos, Pmos, Switch, Supply, Load];
        let kind = *self.d.pick(&kind);
        let name = self.name(kind.name());
        let [a, b] = self.two();
        match kind {
            Resistor => {
                let ohms = self.d.decade(10.0, 1e6);
                let tc = if self.d.chance(0.3) { 3.9e-3 } else { 0.0 };
                self.b.element(&name, kind, &[a, b], &[("ohms", ohms), ("tc", tc)]);
            }
            Capacitor => {
                let farads = self.d.decade(10e-12, 1e-6);
                let esr = if self.d.chance(0.5) { self.d.decade(1e-3, 10.0) } else { 0.0 };
                let half = if self.d.chance(0.4) { self.d.between(2.0, 50.0) } else { 0.0 };
                // Makers' curves: 0 to 0.09.
                let floor = if half > 26.0 { 0.05 } else { 0.0 };
                self.b.element(&name, kind, &[a, b], &[("farads", farads), ("esr", esr), ("v_half", half), ("floor", floor)]);
            }
            Inductor => {
                // With a resistor that calms it against the picofarads around.
                let henries = self.d.decade(1e-6, 1e-3);
                let dcr = self.d.decade(0.1, 50.0);
                self.b.element(&name, kind, &[a, b], &[("henries", henries), ("dcr", dcr)]);
                self.b.resistor(&format!("{name}.r"), a, b, (henries / 40e-12).sqrt());
            }
            Diode => {
                let kinds: [&[(&str, f64)]; 4] = [
                    &[("is", 1.06e-8), ("n", 1.997), ("rs", 1.076), ("cj", 0.78e-12), ("bv", 75.0), ("rbv", 1.0), ("tc_v", -1.4e-3)],
                    &[("is", 2e-7), ("n", 1.05), ("rs", 0.4), ("cj", 10e-12), ("bv", 30.0), ("rbv", 1.0), ("tc_v", -1.2e-3)],
                    &[("is", 2.9e-10), ("n", 6.0), ("rs", 14.7), ("cj", 20e-12)],
                    &[("is", 1e-14), ("n", 1.1), ("rs", 2.0), ("cj", 60e-12), ("bv", 3.9), ("rbv", 4.0), ("tc_v", -1.7e-3)],
                ];
                let params = *self.d.pick(&kinds);
                self.b.element(&name, kind, &[a, b], params);
            }
            Nmos | Pmos => {
                let small = [("vto", 1.6), ("kp", 0.4), ("lambda", 0.02), ("rds", 1.0), ("cgs", 40e-12), ("cgd", 5e-12), ("cds", 10e-12)];
                let large =
                    [("vto", 1.2), ("kp", 40.0), ("lambda", 0.05), ("rds", 0.03), ("cgs", 800e-12), ("cgd", 90e-12), ("cds", 40e-12)];
                let body = [("body_is", 1e-10), ("body_n", 1.2), ("body_rs", 0.05)];
                let params: Vec<_> = self.d.pick(&[small, large]).iter().copied().chain(body).collect();
                let gate = self.signal();
                self.b.element(&name, kind, &[a, gate, b], &params);
            }
            Switch => {
                let (ron, closed) = (self.d.decade(0.01, 100.0), self.d.below(2) as f64);
                let part = self.b.element(&name, kind, &[a, b], &[("ron", ron), ("roff", 1e9), ("closed", closed)]);
                let param = self.number(part, "closed");
                for i in 0..self.d.below(4) {
                    let at = self.moment();
                    self.s.at(at, Change::Param { param, value: (i % 2) as f64, until: 0.0, tuned: false });
                }
            }
            Supply => {
                let (volts, ohms) = (self.d.between(-1.0, 5.0), self.d.decade(1.0, 10e3));
                let signal = self.signal();
                self.b.element(&name, kind, &[signal, "GND"], &[("volts", volts), ("ohms", ohms)]);
            }
            Load => {
                let (amps, least) = (self.d.decade(1e-4, 0.2), self.d.between(0.3, 2.0));
                let net = *self.d.pick(&["V3V3", if self.chain { "VSW" } else { "V3V3" }, "V5", a]);
                let part =
                    self.b.element(&name, kind, &[if net == "GND" { b } else { net }, "GND"], &[("amps", amps), ("volts_min", least)]);
                let param = self.number(part, "amps");
                for _ in 0..self.d.below(4) {
                    let (at, value) = (self.moment(), self.d.decade(1e-4, 0.2));
                    let until = if self.d.chance(0.5) { 0.0 } else { self.moment() };
                    self.s.at(at, Change::Param { param, value, until, tuned: false });
                }
            }
            Ldo => unreachable!("the only one is among the supplies"),
            _ => unreachable!("not among those above"),
        }
    }

    fn chip(&mut self) -> PartId {
        let mut pins = vec![(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
        for i in 0..2 + self.d.below(5) {
            let net = if self.d.chance(0.9) { Some(self.signal()) } else { None };
            let kind = *self.d.pick(&[PinKind::Bidir, PinKind::Bidir, PinKind::Input, PinKind::Output, PinKind::Analog]);
            let mut it = io(&format!("P{i}"), kind);
            if self.d.chance(0.3) {
                it.absolute = Some(Range { min: -0.3, max: 5.5 });
                it.absolute_over_supply = if self.d.chance(0.5) { Some(0.3) } else { None };
            }
            if self.d.chance(0.3) {
                it.drive_ohms = Some(self.d.decade(10.0, 300.0));
            }
            if self.d.chance(0.3) {
                it.vih = Some(Threshold { ratio: 0.0, offset: 1.4 });
                it.vil = Some(Threshold { ratio: 0.0, offset: 0.8 });
            }
            pins.push((it, net));
        }
        let (on, off) = *self.d.pick(&[(2.5, 2.4), (1.0, 0.9), (2.9, 2.0)]);
        let chip = self.b.chip("u1", Some("VDD"), on, off, &pins);
        let first = self.b.numbers().first_pin(chip);
        for (i, (p, _)) in pins.iter().enumerate().skip(2) {
            let moves = |d: &mut Dice| *d.pick(&[Out::Low, Out::High, Out::Z, Out::Low, Out::High]);
            if matches!(p.kind, PinKind::Bidir | PinKind::Output) {
                let out = moves(&mut self.d);
                self.s.when_on(chip, Change::Drive(first + i, out));
                for _ in 0..self.d.below(5) {
                    let (at, out) = (self.moment(), moves(&mut self.d));
                    self.s.at(at, Change::Drive(first + i, out));
                }
            }
            if matches!(p.kind, PinKind::Bidir | PinKind::Input) && self.d.chance(0.5) {
                let out = moves(&mut self.d);
                self.s.when_on(chip, Change::Pull(first + i, out));
            }
        }
        for _ in 0..self.d.below(4) {
            let (at, amps) = (self.moment(), self.d.decade(1e-5, 0.1));
            self.s.at(at, Change::Load(first, amps));
        }
        chip
    }

    fn injection(&mut self) {
        let signal = self.signal();
        let net = self.b.net(signal);
        let guarded = self.b.design.nets[net].pins.iter().any(|p| self.b.design.parts[p.part].path == "u1");
        let what = match self.d.below(5) {
            0 | 1 => Injected::Source { volts: self.d.between(-2.0, 8.0), ohms: self.d.decade(30.0, 1e5) },
            2 | 3 => {
                let hertz = self.d.decade(1.0, 20.0) / self.seconds;
                let (volts, amplitude) = (self.d.between(0.0, 3.0), self.d.between(0.1, 3.0));
                Injected::Sine { volts, amplitude, hertz, ohms: self.d.decade(30.0, 1e5) }
            }
            _ if guarded => {
                let volts = self.d.between(1e3, 4e3) * if self.d.chance(0.5) { 1.0 } else { -1.0 };
                Injected::Discharge { volts, farads: 100e-12, ohms: 1500.0 }
            }
            _ => Injected::None,
        };
        let at = self.moment();
        self.s.at(at, Change::Inject(net, what));
        if self.d.chance(0.5) {
            let at = self.moment();
            self.s.at(at, Change::Inject(net, Injected::None));
        }
    }
}
