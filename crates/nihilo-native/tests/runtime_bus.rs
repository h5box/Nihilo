//! I2C targets on wires that somebody moves without any manners. What each target
//! hears and says is worked out by a second decoder, written after the words of
//! rt/nh_model.h: it keeps all bits since the START and looks at their number.

mod fake;

use fake::Random;
use nihilo_ir::{Action, Design, SimReport, Step};
use nihilo_native::RunOptions;
use nihilo_native::session::Seen;
use std::collections::BTreeMap;

const BUS: &str = r#"
use test/memory, test/display, test/hands, passive, world/bench-supply
device Bus {
    net VDD 5V
    net GND ground
    net SDA
    net SCL
    mem: Memory(100)
    slow: SlowMemory
    oled: Display
    mem.VDD -- VDD
    slow.VDD -- VDD
    oled.VDD -- VDD
    mem.VSS -- GND
    slow.VSS -- GND
    oled.VSS -- GND
    mem.SDA -- SDA
    slow.SDA -- SDA
    oled.SDA -- SDA
    mem.SCL -- SCL
    slow.SCL -- SCL
    oled.SCL -- SCL
    VDD -- rsda: Res(4.7k) -- SDA
    VDD -- rscl: Res(4.7k) -- SCL
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        hands: Hands
        hands.GND -- GND
        hands.A -- SDA
        hands.B -- SCL
    }
}
scenario empty for 10ms { }
"#;

/// Numbers of `nh_saw` in rt/core.h.
const START: u8 = 7;
const WRITE: u8 = 8;
const READ: u8 = 9;
const STOP: u8 = 10;
const GENERAL: u8 = 15;

/// Picoseconds until a change shows on a wire of tests/fake, and until a target
/// changes SDA.
const DELAY: u64 = 1000;
const HOLD: u64 = 100_000;

/// What the wires are told: from this moment on SDA and SCL are let go or not.
type Move = (u64, bool, bool);
/// What a target hears: when, which of its callbacks, and the byte.
type Heard = (u64, u8, i32);

/// The devices behind the addresses, by tests/registry.
enum Kind {
    Memory { bytes: Vec<u8>, at: usize, room: usize, expects_address: bool },
    Display,
}

impl Kind {
    fn start(&mut self, read: bool) -> bool {
        match self {
            Kind::Memory { at, room, expects_address, .. } => {
                *expects_address = !read;
                !read || *at < *room
            }
            Kind::Display => !read,
        }
    }
    fn write(&mut self, byte: u8) -> bool {
        let Kind::Memory { bytes, at, room, expects_address } = self else { return true };
        if std::mem::take(expects_address) {
            *at = byte as usize;
        } else if *at < *room {
            bytes[*at] = byte;
            *at += 1;
        } else {
            return false;
        }
        true
    }
    /// A call to all: 6 brings the slow memory back to its first byte.
    fn general(&mut self, byte: u8) -> bool {
        let Kind::Memory { at, .. } = self else { panic!("a display does not listen to a call to all") };
        if byte == 6 {
            *at = 0;
        }
        byte == 6
    }
    fn read(&mut self) -> u8 {
        let Kind::Memory { bytes, at, room, .. } = self else { panic!("a display is not read") };
        if *at >= *room {
            return 0xff;
        }
        *at += 1;
        bytes[*at - 1]
    }
}

struct Target {
    name: &'static str,
    address: u8,
    max_hertz: f64,
    fresh: fn() -> Kind,
    kind: Kind,
    /// Every bit on the wire since the START; None: not in a transfer, or sent away.
    bits: Option<Vec<bool>>,
    /// It has acknowledged its address and hears of the STOP.
    addressed: bool,
    /// It listens to address 0, and hears one now.
    listens: bool,
    called: bool,
    /// It has not taken a byte and goes after the clock that says so.
    leaves: bool,
    /// Rising edges of SCL since the START.
    rises: Vec<u64>,
    shifting: u8,
    /// It holds SDA down, and what it will do about it when.
    low: bool,
    plan: Option<(u64, bool)>,
    heard: Vec<Heard>,
    fault: Option<(u64, String)>,
    /// What the attack has reached.
    reached: BTreeMap<&'static str, usize>,
}

impl Target {
    fn reaches(&mut self, what: &'static str) {
        *self.reached.entry(what).or_default() += 1;
    }

    fn new(name: &'static str, address: u8, max_hertz: f64, fresh: fn() -> Kind) -> Target {
        Target {
            name,
            address,
            max_hertz,
            fresh,
            kind: fresh(),
            bits: None,
            addressed: false,
            listens: name == "slow",
            called: false,
            leaves: false,
            rises: Vec::new(),
            shifting: 0,
            low: false,
            plan: None,
            heard: Vec::new(),
            fault: None,
            reached: BTreeMap::new(),
        }
    }

    fn sda_moves(&mut self, t: u64, high: bool, scl: bool) {
        if !scl {
            return;
        }
        if self.addressed {
            let inside = self.bits.as_ref().is_some_and(|b| b.len() % 9 > 1);
            self.reaches(match (high, inside) {
                (true, true) => "STOP inside a byte",
                (false, true) => "START inside a byte",
                (true, false) => "STOP",
                (false, false) => "repeated START",
            });
            if self.plan.is_some() {
                self.reaches("START or STOP before SDA was changed");
            }
        }
        // A change of SDA while SCL is high ends whatever was going on.
        self.plan = None;
        self.rises.clear();
        self.bits = (!high).then(Vec::new);
        if high && self.addressed {
            self.heard.push((t, STOP, 0));
        }
        (self.addressed, self.called, self.leaves) = (false, false, false);
    }

    fn scl_rises(&mut self, t: u64, sda: bool) {
        let Some(bits) = &mut self.bits else { return };
        bits.push(sda);
        self.rises.push(t);
        if self.addressed || self.called {
            self.too_fast(t);
        }
    }

    fn too_fast(&mut self, t: u64) {
        // One short period alone does not count.
        let two = |w: &[u64]| (w[1] - w[0]).max(w[2] - w[1]);
        let Some(shortest) = self.rises.windows(3).map(two).min() else { return };
        let period = shortest as f64 * 1e-12;
        if period < 0.95 / self.max_hertz && self.fault.is_none() {
            self.reached.insert("too fast", 1);
            let (is, most) = (1e-3 / period, self.max_hertz * 1e-3);
            self.fault = Some((t, format!("SCL runs at {is:.0} kHz; this part takes no more than {most:.0} kHz")));
        }
    }

    fn scl_falls(&mut self, t: u64) {
        if self.plan.is_some() {
            self.reaches("SCL fell again before SDA was changed");
        }
        let low = self.pulls(t);
        self.plan = (low != self.low).then_some((t + HOLD, low));
    }

    /// Whether it holds SDA down for the bit that comes now.
    fn pulls(&mut self, t: u64) -> bool {
        if self.leaves {
            self.bits = None;
        }
        let Some(bits) = &self.bits else { return false };
        let (byte, bit) = (bits.len() / 9, bits.len() % 9);
        let value = |i: usize| bits[9 * i..9 * i + 8].iter().fold(0u8, |v, b| v << 1 | *b as u8);
        let reads = bits.len() >= 8 && bits[7];
        let yes = match (byte, bit) {
            // The address is complete.
            (0, 8) if value(0) == 0 && self.listens => {
                self.too_fast(t);
                self.called = true;
                self.reaches("call to all");
                true
            }
            (0, 8) => {
                if value(0) >> 1 != self.address || self.address == 0 {
                    self.bits = None;
                    return false;
                }
                self.too_fast(t);
                self.heard.push((t, START, reads as i32));
                self.addressed = self.kind.start(reads);
                self.reaches(match (reads, self.addressed) {
                    (_, false) => "address refused",
                    (true, _) => "read",
                    (false, _) => "write",
                });
                self.addressed
            }
            (0, _) => return false,
            // A byte is complete; whoever reads acknowledges it himself.
            (i, 8) if !reads => {
                let v = value(i);
                self.heard.push((t, if self.called { GENERAL } else { WRITE }, v as i32));
                let taken = if self.called { self.kind.general(v) } else { self.kind.write(v) };
                self.reaches(match (self.called, taken) {
                    (true, true) => "call taken",
                    (true, false) => "call refused",
                    (_, true) => "byte taken",
                    (_, false) => "byte refused",
                });
                self.leaves = !taken;
                return taken;
            }
            (_, 8) => return false,
            // The first bit of a byte that is read, unless the last was enough.
            (i, 0) if reads => {
                if i > 1 && bits[9 * i - 1] {
                    self.bits = None;
                    self.reaches("told to go away");
                    return false;
                }
                self.heard.push((t, READ, 0));
                self.reaches("byte given");
                self.shifting = self.kind.read();
                return self.shifting & 0x80 == 0;
            }
            (_, bit) => return reads && self.shifting & 0x80 >> bit == 0,
        };
        if !yes {
            self.bits = None;
        }
        yes
    }

    fn loses_supply(&mut self) {
        if self.addressed {
            self.reaches("supply lost under way");
        }
        if self.plan.is_some() {
            self.reaches("supply lost before SDA was changed");
        }
        self.kind = (self.fresh)();
        (self.bits, self.addressed, self.called, self.leaves, self.low, self.plan) = (None, false, false, false, false, None);
        self.rises.clear();
    }
}

fn targets() -> [Target; 3] {
    [
        Target::new("mem", 0x50, 1e6, || Kind::Memory { bytes: vec![0; 100], at: 0, room: 100, expects_address: false }),
        Target::new("slow", 0x51, 1e5, || Kind::Memory { bytes: vec![0; 16], at: 0, room: 16, expects_address: false }),
        Target::new("oled", 0x3c, 1e6, || Kind::Display),
    ]
}

/// What happens to the wires at one moment, in the order of the rule.
enum Event {
    Wires,
    Plans,
}

/// Runs the targets on the moves of the hands. `off`: when the supply is away.
/// Returns the course of SDA: when it changed, and to what.
fn referee(targets: &mut [Target; 3], moves: &[Move], off: &[(u64, u64)], end: u64) -> Vec<(u64, bool)> {
    let (mut hand_sda, mut hand_scl, mut on) = (true, true, false);
    let (mut sda, mut scl) = (false, false);
    let mut course = Vec::new();
    // Changes on their way to the wires.
    let mut coming: BTreeMap<u64, Vec<(usize, bool)>> = BTreeMap::new();
    let mut moves = moves.iter().peekable();
    let mut pulls = [false; 3];
    let powers: BTreeMap<u64, bool> = [(DELAY, true)].into_iter().chain(off.iter().flat_map(|o| [(o.0, false), (o.1, true)])).collect();
    let mut now = 0;
    loop {
        let next = [
            moves.peek().map(|m| m.0 + DELAY),
            coming.keys().next().copied(),
            powers.range(now + 1..).next().map(|p| *p.0),
            targets.iter().filter_map(|t| t.plan).map(|p| p.0).min(),
        ];
        let Some(t) = next.into_iter().flatten().min().filter(|t| *t <= end) else { return course };
        now = t;
        for event in [Event::Wires, Event::Plans] {
            if let Event::Plans = event {
                for (i, target) in targets.iter_mut().enumerate() {
                    if let Some((_, low)) = target.plan.take_if(|p| p.0 == t) {
                        target.low = low;
                        coming.entry(t + DELAY).or_default().push((i, low));
                    }
                }
                continue;
            }
            while let Some(m) = moves.next_if(|m| m.0 + DELAY == t) {
                (hand_sda, hand_scl) = (m.1, m.2);
            }
            for (i, low) in coming.remove(&t).unwrap_or_default() {
                pulls[i] = low && on;
            }
            let turned = powers.get(&t).copied().filter(|p| *p != on);
            on = turned.unwrap_or(on);
            if turned == Some(false) {
                targets.iter_mut().for_each(Target::loses_supply);
                coming.clear();
                pulls = [false; 3];
            }
            let was = (sda, scl);
            sda = on && hand_sda && !pulls.contains(&true);
            scl = on && hand_scl;
            if was.0 != sda {
                course.push((t, sda));
            }
            if turned.is_some() || !on {
                continue;
            }
            // Each target, SDA before SCL.
            for target in targets.iter_mut() {
                if was.0 != sda {
                    target.sda_moves(t, sda, was.1);
                }
                match (was.1, scl) {
                    (false, true) => target.scl_rises(t, sda),
                    (true, false) => target.scl_falls(t),
                    _ => {}
                }
            }
        }
    }
}

/// A controller that mostly knows what it does.
struct Controller<'r> {
    r: &'r mut Random,
    moves: Vec<Move>,
    t: u64,
    sda: bool,
    scl: bool,
    /// Picoseconds; a bit has four of them.
    quarter: u64,
    /// One bit in so many goes wrong.
    care: u64,
}

impl Controller<'_> {
    fn set(&mut self, sda: bool, scl: bool) {
        (self.sda, self.scl) = (sda, scl);
        self.moves.push((self.t, sda, scl));
        self.t += self.quarter;
        // Sometimes a change falls on the moment a target acts, or next to it.
        if self.r.below(12) == 0 && self.quarter < HOLD {
            self.t = self.t - self.quarter + HOLD - 1000 + 1000 * self.r.below(3);
        }
    }
    fn start(&mut self) {
        self.set(true, self.scl);
        self.set(true, true);
        self.set(false, true);
        self.set(false, false);
    }
    fn stop(&mut self) {
        self.set(false, false);
        self.set(false, true);
        self.set(true, true);
    }
    fn bit(&mut self, high: bool) {
        self.set(high, false);
        self.set(high, true);
        if self.r.below(self.care) == 0 {
            self.mishap();
        }
        self.t += self.quarter;
        self.set(high, false);
    }
    fn byte(&mut self, byte: u8, acknowledge: bool) {
        (0..8).for_each(|i| self.bit(byte << i & 0x80 != 0));
        self.bit(!acknowledge);
    }
    fn mishap(&mut self) {
        match self.r.below(5) {
            0 => self.set(!self.sda, self.scl),
            1 => self.set(!self.sda, !self.scl),
            2 => (0..self.r.below(12)).for_each(|_| {
                let both = self.r.below(4);
                self.set(both & 1 == 0, both & 2 == 0);
            }),
            3 => self.stop(),
            _ => self.start(),
        }
    }
    fn transfer(&mut self) {
        // 100 kHz and 1 MHz, 5 % more and a little more than that; and far too fast.
        const SPEEDS: [u64; 11] = [2_500_000, 2_640_000, 2_375_000, 2_374_000, 625_000, 250_000, 237_500, 237_000, 40_000, 20_000, 9_000];
        self.quarter = *self.r.pick(&SPEEDS);
        self.start();
        let address = *self.r.pick(&[0x50, 0x50, 0x50, 0x51, 0x51, 0x3c, 0x3c, 0x00, 0x00, 0x52, 0x28]);
        let reads = self.r.below(3) == 0;
        self.byte(address << 1 | reads as u8, false);
        for _ in 0..self.r.below(7) {
            // Addresses in the memories that are often near the end of their room.
            let byte = *self.r.pick(&[0, 3, 6, 14, 15, 16, 98, 99, 100, 0xff, 0x5a]) ^ (self.r.below(4) == 0) as u8;
            let last = self.r.below(6) == 0;
            self.byte(if reads { 0xff } else { byte }, reads && !last);
        }
        match self.r.below(8) {
            0 => {}
            1 => self.mishap(),
            _ => self.stop(),
        }
        self.t += self.r.below(5_000_000);
    }
}

type Reached = BTreeMap<&'static str, usize>;

fn attack(d: &Design, image: &nihilo_native::Image, r: &mut Random, transfers: usize, all: &mut [Reached; 3]) {
    let mut c = Controller { r, moves: Vec::new(), t: 10_000_000, sda: true, scl: true, quarter: 0, care: 40 };
    let mut off = Vec::new();
    for _ in 0..transfers {
        let first = c.moves.len();
        c.transfer();
        if c.r.below(15) == 0 {
            let start = DELAY + c.r.pick(&c.moves[first..]).0 + c.r.below(HOLD);
            // Often back before a target would have changed SDA.
            let length = if c.r.below(3) == 0 { 3_000_000 + c.r.below(20_000_000) } else { 2_000 + c.r.below(HOLD) };
            off.push((start, start + length));
            c.t = c.t.max(start + length);
        }
    }
    let (moves, end) = (c.moves, c.t + 1_000_000);

    let mut sc = fake::scenario(d, "empty").clone();
    let part = |name: &str| d.part_by_path(name).unwrap();
    let at = |t: u64| t as f64 * 1e-12;
    let type_it = |m: &Move| Step {
        at: at(m.0),
        node: None,
        action: Action::Send { part: part("hands"), bytes: vec![m.1 as u8 | (m.2 as u8) << 1] },
    };
    sc.steps = moves.iter().map(type_it).collect();
    for (from, to) in &off {
        let action = Action::Pulse { part: part("power"), stimulus: "volts".into(), value: 0.0, hold: at(to - from) };
        sc.steps.push(Step { at: at(from - DELAY), node: None, action });
    }
    sc.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
    sc.duration = at(end);

    let mut s = fake::witnessed(image, d, &sc);
    let sda = d.nets.iter().position(|n| n.name == "SDA").unwrap();
    s.begin(d, &sc, &RunOptions { waves: vec![sda], frames_every: None, ..RunOptions::default() }).unwrap();
    s.run_until(sc.duration).unwrap();
    let seen = s.seen().unwrap().remove(0);
    let report = s.finish().unwrap();

    let mut targets = targets();
    let course = referee(&mut targets, &moves, &off, end);
    for (target, all) in targets.iter().zip(all) {
        let me = part(target.name) as u16;
        let bus = |e: &&Seen| e.part == me && ((START..=STOP).contains(&e.what) || e.what == GENERAL);
        let heard: Vec<Heard> = seen.iter().filter(bus).map(|e| (e.at, e.what, e.detail)).collect();
        let differs = heard.iter().zip(&target.heard).position(|(a, b)| a != b);
        assert!(heard == target.heard, "{}: {differs:?} of {} and {}", target.name, heard.len(), target.heard.len());
        let faults: Vec<(f64, &str)> = faults_of(&report, target.name);
        let expected: Vec<(f64, &str)> = target.fault.iter().map(|(t, text)| (at(*t), text.as_str())).collect();
        assert_eq!(faults.len(), expected.len(), "{}", target.name);
        for (a, b) in faults.iter().zip(&expected) {
            assert!((a.0 - b.0).abs() < 1e-13 && a.1 == b.1, "{a:?}, not {b:?}");
        }
        target.reached.iter().for_each(|(what, n)| *all.entry(what).or_default() += n);
    }
    assert_eq!(levels(&report, sda), course);
}

fn faults_of<'a>(r: &'a SimReport, part: &str) -> Vec<(f64, &'a str)> {
    r.nodes[0].log.iter().filter(|l| l.fault && l.part == part).map(|l| (l.at, l.text.as_str())).collect()
}

/// When a wire changed, out of its curve.
fn levels(r: &SimReport, net: usize) -> Vec<(u64, bool)> {
    let wave = r.nodes[0].waves.iter().find(|w| w.net == net).unwrap();
    let mut out: Vec<(u64, bool)> = Vec::new();
    for (t, volts) in &wave.points {
        let high = *volts > 2.5;
        if out.last().map_or(high, |l| l.1 != high) {
            out.push(((t * 1e12).round() as u64, high));
        }
    }
    out
}

#[test]
fn targets_under_attack() {
    let (d, image) = fake::bench(BUS, None);
    let mut r = Random(0x12c);
    let mut all: [Reached; 3] = Default::default();
    for _ in 0..fake::rounds(6) {
        attack(&d, &image, &mut r, 400, &mut all);
    }
    println!("{all:#?}");
    // Everything there is happened to the memory, more than once.
    let ways = [
        "STOP",
        "STOP inside a byte",
        "repeated START",
        "START inside a byte",
        "START or STOP before SDA was changed",
        "SCL fell again before SDA was changed",
        "address refused",
        "read",
        "write",
        "byte taken",
        "byte refused",
        "byte given",
        "told to go away",
        "too fast",
        "supply lost under way",
        "supply lost before SDA was changed",
    ];
    for way in ways {
        assert!(all[0].get(way).is_some_and(|n| *n > 1), "never reached: {way}");
    }
    for way in ["call to all", "call taken", "call refused"] {
        assert!(all[1].get(way).is_some_and(|n| *n > 1), "never reached: {way}");
    }
}

const BANGED: &str = r#"
use test/chip, test/memory, test/terminal, passive, world/bench-supply
device Banged {
    net VDD 5V
    net GND ground
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    mem: Memory
    slow: SlowMemory
    mem.VDD -- VDD
    slow.VDD -- VDD
    mem.VSS -- GND
    slow.VSS -- GND
    mem.SDA -- chip.P4
    slow.SDA -- chip.P4
    mem.SCL -- chip.P5
    slow.SCL -- chip.P5
    VDD -- rsda: Res(4.7k) -- chip.P4
    VDD -- rscl: Res(4.7k) -- chip.P5
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        term: Terminal
        term.GND -- GND
        term.RX -- chip.P2
        term.TX -- chip.P3
    }
}
scenario talk for 10ms { }
"#;

/// A controller made of instructions that move two pins: what it hears from
/// `target`, and what the bus complains about.
fn banged(target: u64, pace: u64) -> (String, Vec<String>) {
    let (d, image) = fake::bench(BANGED, Some(fake::program("bitbang", &[("TARGET", target), ("PACE", pace)])));
    let r = fake::run(&image, &d, "talk");
    (r.nodes[0].consoles["term"].clone(), fake::faults(&r.nodes[0]))
}

#[test]
fn a_controller_made_of_instructions() {
    assert_eq!(banged(0x50, 1), ("xy\n".into(), vec![]));
    // Nobody there: no acknowledge for any of seven bytes, and nothing pulls SDA low,
    // so that it reads 0xff, which is not text.
    assert_eq!(banged(0x52, 1), ("!!!!!!!\u{fffd}\u{fffd}\n".into(), vec![]));
    // The slow one says so when it is clocked too fast, and works all the same;
    // 16 is behind its last byte.
    let (said, faults) = banged(0x51, 1);
    assert_eq!(said, "!!!\u{fffd}\u{fffd}\n");
    // A bit that is 0 takes 68 cycles of 125 ns from one rising edge to the next.
    let kilohertz = (1e6_f64 / (68.0 * 125.0)).round();
    assert_eq!(faults, [format!("slow: SCL runs at {kilohertz} kHz; this part takes no more than 100 kHz")]);
    assert_eq!(banged(0x51, 20).1, Vec::<String>::new());
}

/// Address 0 calls everybody. A part that claims it for itself does not get it, nor does one
/// whose model does not listen.
#[test]
fn nobody_has_address_0() {
    // The slow memory listens.
    let alone: Vec<&str> = BANGED.lines().filter(|l| !l.contains("slow")).collect();
    let p = fake::project(&alone.join("\n"));
    let mut d = fake::compile(&p);
    let memory = d.parts[d.part_by_path("mem").unwrap()].def;
    d.defs[memory].ports[0].address = Some(0);
    let image = fake::build(&p, &d, Some(fake::program("bitbang", &[("TARGET", 0), ("PACE", 1)])));
    let r = fake::run(&image, &d, "talk");
    assert_eq!(r.nodes[0].consoles["term"], "!!!!!!!\u{fffd}\u{fffd}\n");
}
