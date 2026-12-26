//! Everything happens in the order of time, and at equal times by the rule of
//! docs/ARCHITECTURE.md. The runtime records what it does; `Witness` of
//! tests/registry writes down what reaches a model; and what has to happen is
//! worked out here once more from the text of the story.

mod fake;

use fake::Random;
use nihilo_ir::{Action, Design, Expect, Expectation, Range, Scenario, Step};
use nihilo_native::session::Seen;
use nihilo_native::{RunOptions, Session};
use std::collections::BTreeMap;

/// Numbers of `nh_saw` in rt/core.h.
const CLOSE: u8 = 0;
const TURN: u8 = 1;
const STEP: u8 = 2;
const TYPE: u8 = 3;
const OFF: u8 = 4;
const ON: u8 = 5;
const EDGE: u8 = 6;
const STOP: u8 = 10;
const SDA: u8 = 11;
const WAKE: u8 = 12;
const OPEN: u8 = 13;
const LOOK: u8 = 14;

/// Four witnesses whose alarms, outputs and knobs move at the same moments.
const CROWD: &str = r#"
use test/witness, test/display, test/hands, world/bench-supply
device Crowd {
    net VDD 5V
    net GND ground
    a: Witness(1ms)
    b: Witness(0.5ms)
    c: Witness(0.25ms)
    d: Witness(1ms)
    sign: Sign
    a.VDD -- VDD
    b.VDD -- VDD
    c.VDD -- VDD
    d.VDD -- VDD
    sign.VDD -- VDD
    a.VSS -- GND
    b.VSS -- GND
    c.VSS -- GND
    d.VSS -- GND
    sign.VSS -- GND
    a.OUT -- b.X
    b.OUT -- c.X
    c.OUT -- d.X
    d.OUT -- a.X
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        hands: Hands
        hands.GND -- GND
        hands.C -- b.Y
        hands.D -- c.Y
    }
}
scenario empty for 20ms { }
"#;

/// Picoseconds after which the witnesses are on, and from which the story counts.
const ORIGIN: u64 = 1000;
/// After which a change shows in the circuit of tests/fake.
const DELAY: u64 = 1000;
const MS: u64 = 1_000_000_000;

fn ps(seconds: f64) -> u64 {
    (seconds * 1e12).round() as u64
}

/// Times fall together with alarms, with the changes they cause (1 ns later) or with
/// nothing.
fn story(d: &Design, r: &mut Random) -> Scenario {
    let part = |name: &str| d.part_by_path(name).unwrap();
    let witnesses = ["a", "b", "c", "d"].map(part);
    let mut sc = fake::scenario(d, "empty").clone();
    let time = |r: &mut Random, most: u64| r.below(most) as f64 * 0.25e-3 + r.below(3) as f64 * 1e-9;
    for _ in 0..150 {
        let part = *r.pick(&witnesses);
        let (value, over) = (r.below(21) as f64 - 10.0, r.below(5) as f64 * 0.5e-3);
        let (knob, temperature) = ("knob".to_string(), "temperature".to_string());
        let action = match r.below(16) {
            0..=4 => Action::Set { part, stimulus: knob, value, over },
            5..=8 => Action::Pulse { part, stimulus: knob, value, hold: 0.25e-3 + over },
            9 => Action::Pulse { part, stimulus: temperature, value, hold: 0.25e-3 + over },
            10 => Action::Set { part, stimulus: temperature, value, over },
            11 | 12 => Action::Ambient { celsius: value, over },
            13 => Action::Set { part: d.part_by_path("sign").unwrap(), stimulus: "lamps".into(), value: value.abs(), over },
            _ => Action::Send { part: d.part_by_path("hands").unwrap(), bytes: vec![r.below(16) as u8, r.below(16) as u8] },
        };
        sc.steps.push(Step { at: time(r, 80), node: None, action });
    }
    for at in [time(r, 39), 10e-3 + time(r, 38)] {
        let away = Action::Pulse { part: part("power"), stimulus: "volts".into(), value: 0.0, hold: 0.5e-3 };
        sc.steps.push(Step { at, node: None, action: away });
    }
    sc.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
    for i in 0..40 {
        let (one, two) = (time(r, 80), time(r, 80));
        let (from, to) = (one.min(two), one.max(two));
        if ps(from) < ps(to) {
            let (net, range) = (r.below(d.nets.len() as u64) as usize, Range::new(0.0, 5.0));
            let check = if i % 2 == 0 { Expectation::Volts { net, range, from, to } } else { Expectation::Pulses { net, range, from, to } };
            sc.expects.push(Expect { node: None, check, text: format!("{i}"), origin: None });
        }
    }
    sc
}

fn record(d: &Design, image: &nihilo_native::Image, sc: &Scenario) -> (Session, Vec<Seen>) {
    let mut s = fake::witnessed(image, d, sc);
    s.run_until(ORIGIN as f64 * 1e-12).unwrap();
    s.begin(d, sc, &RunOptions { waves: vec![], frames_every: Some(0.5e-3), ..RunOptions::default() }).unwrap();
    s.run_until(ORIGIN as f64 * 1e-12 + sc.duration).unwrap();
    let seen = s.seen().unwrap().remove(0);
    (s, seen)
}

type Place = (u8, u8, u16, i32);

/// Where the rule puts an event among those of the same moment. `last` is the place
/// of the one before it at this moment: what a step turns or types, what a part
/// reads as it comes on, and what a bit on the bus means belong to their cause.
fn place(e: &Seen, last: Option<Place>) -> Place {
    let part = e.part;
    match (e.what, last) {
        (CLOSE, _) => (0, 0, 0, e.detail),
        (TURN | TYPE, Some((1, 1, 0, step))) => (1, 1, 0, step),
        (TURN, _) => (1, 0, part, e.detail),
        (STEP, _) => (1, 1, 0, e.detail),
        (TYPE, _) => (1, 2, 0, 0),
        (OFF, _) => (2, 0, part, 0),
        (ON, _) => (2, 1, part, 0),
        (EDGE, Some((2, 1, on, _))) if on == part => (2, 1, part, 1 + e.detail / 2),
        (EDGE, _) => (2, 2, part, e.detail / 2),
        (SDA, _) => (3, 0, part, 0),
        (WAKE, _) => (3, 0, part, 1),
        (OPEN, _) => (4, 0, 0, e.detail),
        (LOOK, _) => (4, 1, 0, 0),
        // START to STOP.
        (_, last) => last.filter(|l| l.0 == 2 && l.2 == part).expect("something on the bus without an edge"),
    }
}

/// Every event comes at its place. How many shared their moment with another?
fn ordered(seen: &[Seen]) -> usize {
    let mut last: Option<(u64, Place)> = None;
    let mut together = 0;
    for (i, e) in seen.iter().enumerate() {
        let near = &seen[i.saturating_sub(3)..=i];
        let before = last.filter(|l| l.0 == e.at).map(|l| l.1);
        assert!(last.is_none_or(|l| l.0 <= e.at), "time runs backwards: {near:?}");
        let here = place(e, before);
        assert!(before.is_none_or(|b| b <= here), "in the wrong order: {near:?}");
        together += before.is_some() as usize;
        last = Some((e.at, here));
    }
    together
}

/// The models have heard what the record says, at the times it says.
fn heard(d: &Design, s: &mut Session, seen: &[Seen]) -> Vec<(u16, u64, String)> {
    // Everything was on when the story began.
    let mut on = vec![true; d.parts.len()];
    let mut told = Vec::new();
    for e in seen {
        let part = e.part as usize;
        let text = match e.what {
            ON | OFF => format!("power {}", (e.what == ON) as u8),
            EDGE => format!("edge {} {}", e.detail / 2, e.detail % 2),
            WAKE => "wake".to_string(),
            TURN if on[part] => format!("stimulus {}", e.detail),
            _ => continue,
        };
        if matches!(e.what, ON | OFF) {
            on[part] = e.what == ON;
        }
        if d.def(part).name == "Witness" {
            told.push((e.part, e.at, text));
        }
    }
    let log = &s.report().unwrap()[0].log;
    assert_eq!(log.len(), told.len());
    let mut lines = Vec::new();
    for ((part, at, text), line) in told.iter().zip(log) {
        assert_eq!(d.parts[*part as usize].path, line.part);
        let (said, time) = line.text.split_once(" @").unwrap();
        assert_eq!(time.parse::<u64>().unwrap(), *at, "{line:?}");
        assert!(said.starts_with(text.as_str()), "{text}: {line:?}");
        lines.push((*part, *at, said.to_string()));
    }
    lines
}

/// From one value to another in a straight line.
#[derive(Clone, Copy)]
struct Line {
    from: f64,
    to: f64,
    start: u64,
    length: u64,
}

impl Line {
    fn at(&self, t: u64) -> f64 {
        if t >= self.start + self.length {
            return self.to;
        }
        self.from + (self.to - self.from) * (t - self.start) as f64 / self.length as f64
    }
}

/// The value of a stimulus once `steps` have happened, by the words of the
/// documentation: a base, a pulse on top, and a temperature that follows the
/// ambient until something sets it.
fn stimulus_at(steps: &[Step], part: usize, name: &str, t: u64) -> f64 {
    let mut base = Line { from: 0.0, to: 0.0, start: 0, length: 0 };
    let mut air = Line { from: 25.0, to: 25.0, start: 0, length: 0 };
    let mut follows = name == "temperature";
    let mut pulse: Option<(f64, u64)> = None;
    for step in steps {
        let start = ORIGIN + ps(step.at);
        match &step.action {
            Action::Ambient { celsius, over } => air = Line { from: air.at(start), to: *celsius, start, length: ps(*over) },
            Action::Set { part: p, stimulus, value, over } if *p == part && stimulus == name => {
                let from = if follows { air.at(start) } else { base.at(start) };
                base = Line { from, to: *value, start, length: ps(*over) };
                follows = false;
            }
            Action::Pulse { part: p, stimulus, value, hold } if *p == part && stimulus == name => {
                pulse = Some((*value, start + ps(*hold)));
            }
            _ => {}
        }
    }
    match pulse {
        Some((value, end)) if t < end => value,
        _ if follows => air.at(t),
        _ => base.at(t),
    }
}

/// Models hear of the right values: whenever a stimulus jumps or bends, and every
/// millisecond while it moves.
fn turned(d: &Design, sc: &Scenario, seen: &[Seen], heard: &[(u16, u64, String)]) {
    let mut said: BTreeMap<(u16, u64), Vec<&str>> = BTreeMap::new();
    for (part, at, text) in heard.iter().filter(|h| h.2.starts_with("stimulus")) {
        said.entry((*part, *at)).or_default().push(text);
    }
    let mut done = 0;
    let mut turns: BTreeMap<(u16, i32), Vec<(u64, usize)>> = BTreeMap::new();
    for e in seen {
        if e.what == STEP {
            done = e.detail as usize + 1;
        }
        if e.what == TURN && d.def(e.part as usize).name == "Witness" {
            turns.entry((e.part, e.detail)).or_default().push((e.at, done));
        }
    }
    let end = ORIGIN + ps(sc.duration);
    for ((part, index), times) in turns {
        let name = ["knob", "temperature"][index as usize];
        let value = |done: usize, t: u64| stimulus_at(&sc.steps[..done], part as usize, name, t);
        for (at, done) in &times {
            let v = value(*done, *at);
            for text in said.get(&(part, *at)).into_iter().flatten().filter(|s| s.starts_with(&format!("stimulus {index} "))) {
                let numbers: Vec<f64> = text.split(' ').skip(2).map(|n| n.parse().unwrap()).collect();
                assert_eq!(numbers[0], numbers[1], "{text}");
                // Several at one moment: each is right after its own step.
                let candidates = times.iter().filter(|t| t.0 == *at).map(|t| value(t.1, *at));
                assert!(candidates.into_iter().any(|c| (c - numbers[0]).abs() < 1e-6), "{text}, not {v}, at {at}");
            }
        }
        let next = times.iter().skip(1).map(|t| t.0).chain([end]);
        for ((from, _), to) in times.iter().zip(next) {
            // Steps at the very end of the interval have not happened within it.
            let done = sc.steps.iter().filter(|s| ORIGIN + ps(s.at) <= *from).count();
            let within = |quarter: u64| value(done, from + (to - from) * quarter / 4);
            let (a, b, c) = (within(1), within(2), within(3));
            assert!((a + c - 2.0 * b).abs() < 1e-5, "part {part}, {name}: something happened unheard between {from} and {to}");
            assert!(a == c || to - from <= MS, "part {part}, {name}: moves unheard from {from} to {to}");
        }
    }
}

/// Alarms, supplies, windows and steps come exactly when they have to, and an
/// output reaches the next input.
fn complete(d: &Design, sc: &Scenario, seen: &[Seen]) {
    let end = ORIGIN + ps(sc.duration);
    let times = |what: u8, part: usize| seen.iter().filter(|e| e.what == what && e.part as usize == part).map(|e| e.at).collect::<Vec<_>>();
    let numbered = |what: u8| seen.iter().filter(|e| e.what == what).map(|e| (e.detail as usize, e.at)).collect::<Vec<_>>();
    let steps: Vec<_> = sc.steps.iter().enumerate().map(|(i, s)| (i, ORIGIN + ps(s.at))).collect();
    assert_eq!(numbered(STEP), steps);

    let windows = |closes: bool| {
        let time = |e: &Expect| match e.check {
            Expectation::Volts { from, to, .. } | Expectation::Pulses { from, to, .. } => ORIGIN + ps(if closes { to } else { from }),
            _ => unreachable!("the story has only these two"),
        };
        let mut all: Vec<_> = sc.expects.iter().enumerate().map(|(i, e)| (i, time(e))).collect();
        all.sort_by_key(|w| (w.1, w.0));
        all
    };
    assert_eq!(numbered(OPEN), windows(false));
    assert_eq!(numbered(CLOSE), windows(true));

    // The supply is away twice.
    let power = d.part_by_path("power").unwrap();
    let away = |s: &&Step| matches!(s.action, Action::Pulse { part, .. } if part == power);
    let off: Vec<u64> = sc.steps.iter().filter(away).map(|s| ORIGIN + ps(s.at) + DELAY).collect();
    let on: Vec<u64> = off.iter().map(|t| t + MS / 2).collect();
    let mut level = vec![None; d.nets.len()];
    for (name, period) in [("a", MS), ("b", MS / 2), ("c", MS / 4), ("d", MS)] {
        let part = d.part_by_path(name).unwrap();
        assert_eq!((times(OFF, part), times(ON, part)), (off.clone(), on.clone()));
        let mut wakes = Vec::new();
        let starts = [ORIGIN].into_iter().chain(on.iter().copied());
        for (start, stop) in starts.zip(off.iter().copied().chain([end + 1])) {
            wakes.extend((1..).map(|k| start + k * period).take_while(|t| *t < stop));
        }
        assert_eq!(times(WAKE, part), wakes, "{name}");
        // A witness turns its output over at each alarm, from high on.
        let out = d.parts[part].pins[d.def(part).pin("OUT").unwrap()].unwrap();
        let reads: Vec<(usize, i32)> = d.nets[out].pins.iter().filter(|p| p.part != part).map(|p| (p.part, p.pin as i32)).collect();
        let mut count = 0;
        for e in seen.iter().filter(|e| e.part as usize == part) {
            count = if e.what == ON { 0 } else { count + (e.what == WAKE) as i32 };
            if e.what == ON {
                level[out] = None;
            }
            if e.what != WAKE || e.at + DELAY > end {
                continue;
            }
            let high = count % 2;
            let gone = off.iter().zip(&on).any(|(off, on)| (*off..=*on).contains(&(e.at + DELAY)));
            for (reader, pin) in &reads {
                let edge = |x: &&Seen| x.what == EDGE && x.part as usize == *reader && x.detail / 2 == *pin && x.at == e.at + DELAY;
                let edges: Vec<i32> = seen.iter().filter(edge).map(|x| x.detail % 2).collect();
                if !gone && level[out].is_some_and(|l| l != high) {
                    assert_eq!(edges, [high], "{name} at {}", e.at);
                }
            }
            level[out] = Some(high);
        }
        // Nothing else moves this wire, unless a supply goes or comes.
        for e in seen.iter().filter(|e| e.what == EDGE && reads.contains(&(e.part as usize, e.detail / 2))) {
            let caused = wakes.binary_search(&(e.at - DELAY)).is_ok() || on.contains(&e.at);
            assert!(caused, "{} hears of a change nobody made: {e:?}", d.parts[e.part as usize].path);
        }
    }
}

#[test]
fn a_crowd_of_events() {
    let (d, image) = fake::bench(CROWD, None);
    let mut r = Random(0xc40d);
    let (mut all, mut together) = (0, 0);
    for _ in 0..fake::rounds(25) {
        let sc = story(&d, &mut r);
        let (mut s, seen) = record(&d, &image, &sc);
        all += seen.len();
        together += ordered(&seen);
        complete(&d, &sc, &seen);
        let heard = heard(&d, &mut s, &seen);
        turned(&d, &sc, &seen, &heard);
    }
    println!("{all} events, {together} at the same time as the one before");
    assert!(together * 4 > all, "too few coincidences: {together} of {all}");
}

#[test]
fn a_busy_device() {
    let (d, image) = fake::bench(fake::EVERYTHING, Some(fake::program("chaos", &[])));
    for name in ["everything", "chain"] {
        let sc = fake::scenario(&d, name);
        let mut s = fake::witnessed(&image, &d, sc);
        s.begin(&d, sc, &RunOptions { waves: vec![], frames_every: Some(0.5e-3), ..RunOptions::default() }).unwrap();
        s.run_until(sc.duration).unwrap();
        for seen in s.seen().unwrap() {
            assert!(seen.iter().any(|e| e.what == STOP), "nothing on the bus");
            assert!(seen.iter().any(|e| e.what == SDA), "no target spoke");
            println!("{name}: {} events, {} at the same time as the one before", seen.len(), ordered(&seen));
        }
    }
}
