//! The circuit against the referee, at every net and at many points in time.

use crate::bench::Bench;
use crate::device::{Device, Event, ps};
use crate::script::{Change, Script};
use crate::spice::{Trial, Waves, is_there, judge};
use nihilo_ir::{PinRef, Threshold};
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// How long a part stays off at least when it has lost its supply, ps, and for how long it has
/// to be on so that this does not grow.
pub const PAUSE: u64 = 10_000_000;
pub const LASTING: u64 = 1_000_000_000;

/// From when to when a part stays off whatever its supply does, by the times at which it came on
/// and went off.
pub fn pauses(turns: &[(u64, bool)]) -> Vec<(u64, u64)> {
    let (mut since, mut pause, mut all) = (0, 0, Vec::new());
    for (at, on) in turns {
        if *on {
            since = *at;
            continue;
        }
        pause = if pause == 0 || at - since >= LASTING { PAUSE } else { LASTING.min(2 * pause) };
        all.push((*at, at + pause));
    }
    all
}

pub struct Case {
    pub bench: Bench,
    pub celsius: f64,
    pub script: Script,
    pub seconds: f64,
    /// Longest step of the referee.
    pub step: f64,
    /// How far an edge may be off, s.
    pub slack: f64,
    /// Nets on which a coil rings freely against picofarads are judged by their mean
    /// over this time, s, and by their extremes. The phase drifts and `Fast` damps the
    /// ring, because its steps cannot follow a tenth of a volt at a megahertz for a
    /// hundred periods.
    pub ringing: (f64, Vec<&'static str>),
}

impl Case {
    pub fn new(bench: Bench, script: Script, seconds: f64) -> Case {
        Case { bench, celsius: 25.0, script, seconds, step: seconds / 1000.0, slack: 5e-9, ringing: (0.0, Vec::new()) }
    }
    /// Number of a pin, `part.name`.
    pub fn pin(&self, path: &str) -> usize {
        let (part, name) = path.rsplit_once('.').unwrap();
        let design = &self.bench.design;
        let part = design.part_by_path(part).unwrap();
        self.bench.numbers().pin(PinRef { part, pin: design.def(part).pin(name).unwrap() })
    }
    pub fn ringing(self, seconds: f64, nets: &[&'static str]) -> Case {
        Case { ringing: (seconds, nets.to_vec()), ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fidelity {
    Fast,
    Exact,
}

impl Fidelity {
    pub fn argument(self) -> &'static str {
        match self {
            Fidelity::Fast => "fast",
            Fidelity::Exact => "exact",
        }
    }
    /// What the voltages of a net that moves by this much may be off.
    pub fn tolerance(self, swing: f64) -> f64 {
        match self {
            Fidelity::Fast => (0.02 * swing).max(15e-3),
            Fidelity::Exact => (0.01 * swing).max(5e-3),
        }
    }
}

/// The worst point of one net, input or supply. The time is -1 for an extreme.
#[derive(Clone, Debug)]
pub struct Worst {
    pub what: String,
    pub at: f64,
    pub ours: f64,
    pub theirs: f64,
    pub off: f64,
    pub allowed: f64,
}

impl Worst {
    fn see(&mut self, at: f64, ours: f64, theirs: f64, off: f64) {
        if off > self.off || off.is_nan() {
            *self = Worst { what: std::mem::take(&mut self.what), at, ours, theirs, off, allowed: self.allowed };
        }
    }
}

pub struct Comparison {
    pub rows: Vec<Worst>,
    pub points: usize,
    pub program: PathBuf,
    /// How precise the referee had to be.
    pub reltol: f64,
}

impl Comparison {
    /// The largest error as a share of what is allowed.
    pub fn worst(&self) -> &Worst {
        self.rows.iter().max_by(|a, b| (a.off / a.allowed).total_cmp(&(b.off / b.allowed))).unwrap()
    }
    pub fn share(&self) -> f64 {
        self.worst().off / self.worst().allowed
    }
    /// Never when a number is none.
    pub fn agrees(&self) -> bool {
        self.share() <= 1.0
    }
    /// The worst point of each net, and the program, beside which its script lies.
    pub fn table(&self) -> String {
        let mut out = String::new();
        for w in &self.rows {
            let _ = writeln!(
                out,
                "{:>14}: off by {:9.3} mV of {:8.3} mV at {:.9} s (ours {:.6} V, referee {:.6} V)",
                w.what,
                w.off * 1e3,
                w.allowed * 1e3,
                w.at,
                w.ours,
                w.theirs
            );
        }
        let _ = writeln!(out, "{:>14}  {}", "", self.program.display());
        out
    }
}

/// Whether the referee has a point between any two changes. It joins what follows
/// within a small part of its largest step, and may then miss a pulse altogether.
fn saw_everything(waves: &Waves, changes: &[u64]) -> bool {
    changes.windows(2).filter(|w| w[1] - w[0] >= 50).all(|w| {
        let after = waves.times.partition_point(|t| t * 1e12 <= w[0] as f64 + 10.0);
        waves.times.get(after).is_none_or(|t| t * 1e12 <= w[1] as f64 + 10.0)
    })
}

/// Points of the referee at which both are looked at: as many as asked for, dense
/// where it had to take small steps.
fn choose(waves: &Waves, most: usize) -> Vec<usize> {
    let every = waves.times.len().div_ceil(most);
    let mut last = 0;
    let mut chosen = Vec::new();
    for i in (0..waves.times.len()).step_by(every) {
        let t = (waves.times[i] * 1e12).round() as u64;
        if t > last {
            chosen.push(i);
            last = t;
        }
    }
    chosen
}

fn extremes(volts: &[f64]) -> (f64, f64) {
    volts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(*v), hi.max(*v)))
}

/// Lowest and highest value of a wave around time t.
fn window(times: &[f64], volts: &[f64], t: f64, slack: f64) -> (f64, f64) {
    let at = |t: f64| {
        let i = times.partition_point(|x| *x < t).clamp(1, times.len() - 1);
        let (a, b) = (times[i - 1], times[i]);
        let share = if b > a { ((t - a) / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
        volts[i - 1] + (volts[i] - volts[i - 1]) * share
    };
    let (from, to) = (at(t - slack), at(t + slack));
    let inside = times.partition_point(|x| *x < t - slack)..times.partition_point(|x| *x <= t + slack);
    let (lo, hi) = extremes(&volts[inside]);
    (lo.min(from).min(to), hi.max(from).max(to))
}

/// Means over a window around each point.
fn means(times: &[f64], volts: &[f64], width: f64) -> Vec<f64> {
    let mut area = vec![0.0];
    for i in 1..times.len() {
        area.push(area[i - 1] + (volts[i] + volts[i - 1]) / 2.0 * (times[i] - times[i - 1]));
    }
    let until = |t: f64| {
        let i = times.partition_point(|x| *x < t).clamp(1, times.len() - 1);
        let share = ((t - times[i - 1]) / (times[i] - times[i - 1])).clamp(0.0, 1.0);
        let v = volts[i - 1] + (volts[i] - volts[i - 1]) * share;
        area[i - 1] + (volts[i - 1] + v) / 2.0 * share * (times[i] - times[i - 1])
    };
    let (first, last) = (times[0], times[times.len() - 1]);
    times
        .iter()
        .map(|t| {
            let (from, to) = ((t - width / 2.0).max(first), (t + width / 2.0).min(last));
            (until(to) - until(from)) / (to - from)
        })
        .collect()
}

/// Something with two states that switches where a voltage passes one of two levels:
/// the supply of a part, or an input.
struct Watch {
    what: String,
    /// The referee's voltage above the level that switches it on, and off.
    above_on: Vec<f64>,
    above_off: Vec<f64>,
    /// When we saw it switch. The flag tells whether a level was passed: an input
    /// also takes the level of its net when its part comes on, and that comes on when
    /// it has paused.
    turns: Vec<(u64, bool, bool)>,
    /// While it was awake, ps.
    awake: Vec<(u64, u64)>,
    /// While it stays off whatever its supply does, ps.
    pauses: Vec<(u64, u64)>,
}

impl Watch {
    /// Where we saw it switch the referee is at the level, and between two of these
    /// moments it is not beyond.
    fn judge(&self, times: &[f64], case: &Case, fidelity: Fidelity) -> Worst {
        let (low, high) = extremes(&self.above_on);
        let mut worst =
            Worst { what: self.what.clone(), at: 0.0, ours: 0.0, theirs: 0.0, off: 0.0, allowed: fidelity.tolerance(high - low) };
        for (at, on, passed) in self.turns.iter().filter(|t| t.2) {
            debug_assert!(passed);
            let t = *at as f64 * 1e-12;
            let (low, high) = window(times, if *on { &self.above_on } else { &self.above_off }, t, case.slack);
            worst.see(t, 0.0, (low + high) / 2.0, low.max(-high).max(0.0));
        }
        for (from, to) in &self.awake {
            let inside = times.partition_point(|t| t * 1e12 < *from as f64)..times.partition_point(|t| t * 1e12 < *to as f64);
            for i in inside {
                if self.pauses.iter().any(|(from, to)| (*from as f64..*to as f64).contains(&(times[i] * 1e12))) {
                    continue;
                }
                let on = self.turns.iter().rfind(|(at, _, _)| *at as f64 <= times[i] * 1e12).is_some_and(|t| t.1);
                let (low, _) = window(times, &self.above_on, times[i], case.slack);
                let (_, high) = window(times, &self.above_off, times[i], case.slack);
                worst.see(times[i], 0.0, if on { high } else { low }, if on { -high } else { low }.max(0.0));
            }
        }
        worst
    }
}

fn watches(device: &Device, waves: &Waves, events: &[Event]) -> Vec<Watch> {
    let design = &device.design;
    let mut all = Vec::new();
    for (id, part) in design.parts.iter().enumerate() {
        let def = &design.defs[part.def];
        let Some(b) = &def.behavior else { continue };
        let first = device.numbers.first_pin(id);
        let wave = |pin: usize| &waves.volts[device.numbers.net(PinRef { part: id, pin })];
        let mut awake = vec![(0, u64::MAX)];
        if let Some(supply) = b.supply {
            let mine: Vec<_> = events.iter().filter(|e| e.power && e.index == id).collect();
            let pauses = pauses(&mine.iter().map(|e| (e.at, e.high)).collect::<Vec<_>>());
            let turns: Vec<_> = mine.iter().map(|e| (e.at, e.high, pauses.iter().all(|p| e.at != p.1))).collect();
            awake = turns.chunks(2).map(|t| (t[0].0, t.get(1).map_or(u64::MAX, |off| off.0))).collect();
            let above = |level: f64| wave(supply).iter().map(|v| v - level).collect();
            let (above_on, above_off) = (above(b.supply_on), above(b.supply_off));
            all.push(Watch { what: format!("{} on", part.path), above_on, above_off, turns, awake: vec![(0, u64::MAX)], pauses });
        }
        for (i, pin) in def.pins.iter().enumerate().filter(|(_, p)| p.kind.has_input()) {
            let fed = pin.supply.as_ref().and_then(|s| def.pins.iter().position(|p| p.name == *s));
            let above = |level: Threshold| {
                let volts = wave(i).iter().enumerate();
                volts.map(|(k, v)| v - level.offset - fed.map_or(0.0, |s| level.ratio * wave(s)[k])).collect()
            };
            let high = pin.vih.unwrap_or(Threshold { ratio: 0.7, offset: 0.0 });
            let low = pin.vil.unwrap_or(Threshold { ratio: 0.3, offset: 0.0 });
            let mut turns: Vec<_> = awake.iter().map(|(from, _)| (*from, false, false)).collect();
            let mine = events.iter().filter(|e| !e.power && e.index == first + i);
            turns.extend(mine.map(|e| (e.at, e.high, awake.iter().all(|(from, _)| e.at != *from))));
            turns.sort_by_key(|t| t.0);
            let what = format!("{}.{} high", part.path, pin.name);
            all.push(Watch { what, above_on: above(high), above_off: above(low), turns, awake: awake.clone(), pauses: Vec::new() });
        }
    }
    all
}

/// Whether there is a referee. Says so when there is none.
pub fn referee() -> bool {
    let there = is_there();
    if !there {
        println!("ngspice is not installed: nothing is compared");
    }
    there
}

/// Tolerances of the referee and his longest step as a share of the usual one. His own
/// errors add up as well, in a ring of a dozen periods to a third of a nanosecond. And his
/// switches may close too early, when only a step that he takes back was beyond the level.
/// Last, how long his switches take, s: a load that turns its own part off lasts for two
/// picoseconds, of which slow ones see little.
const STRICTER: [(f64, f64, f64); 3] = [(1e-4, 1.0, 20e-12), (1e-5, 0.1, 0.2e-12), (1e-6, 0.01, 0.2e-12)];

/// When the two do not agree the referee is asked again, for a better answer. The error
/// tells why there is nothing to compare.
pub fn compare(name: &str, case: &Case, fidelity: Fidelity) -> Result<Comparison, String> {
    let ours = Ours::of(case, fidelity)?;
    let mut last = Err(String::new());
    for (reltol, share, edge) in STRICTER {
        match ours.against(name, case, fidelity, (reltol, share * case.step, edge)) {
            Ok(c) if c.agrees() => return Ok(c),
            // A referee who gives up when he has to be stricter does not count.
            Err(_) if last.is_ok() => {}
            other => last = other,
        }
        if last.is_err() {
            break;
        }
    }
    last
}

/// What the program does by itself.
struct Ours {
    device: Device,
    events: Vec<Event>,
    course: Vec<(u64, Change)>,
}

impl Ours {
    fn of(case: &Case, fidelity: Fidelity) -> Result<Ours, String> {
        let device = Device::at(&case.bench, case.celsius);
        let run = device.try_run(&format!("{}{} end\n", case.script.text(), ps(case.seconds)), &[fidelity.argument()])?;
        if let Some(e) = run.error() {
            return Err(e.into());
        }
        let events = run.events();
        let parts = device.design.parts.iter().enumerate().map(|(id, part)| {
            let first = device.numbers.first_pin(id);
            let fed = device.design.defs[part.def].behavior.as_ref().is_some_and(|b| b.supply.is_some());
            (first..first + part.pins.len(), fed)
        });
        let course = case.script.course(&events, &parts.collect::<Vec<_>>());
        Ok(Ours { device, events, course })
    }

    fn against(&self, name: &str, case: &Case, fidelity: Fidelity, (reltol, step, edge): (f64, f64, f64)) -> Result<Comparison, String> {
        let changes: Vec<u64> = self.course.iter().map(|(t, _)| *t).collect();
        let mut trial = Trial {
            design: &case.bench.design,
            celsius: case.celsius,
            course: self.course.clone(),
            seconds: case.seconds,
            step,
            reltol,
            edge,
        };
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("spice").join(name);
        let mut waves = judge(&trial, &dir).map_err(|e| format!("the referee gave up: {e}"))?;
        while !saw_everything(&waves, &changes) {
            trial.step /= 4.0;
            if trial.step < 1e-9 {
                return Err("the referee gave up: it steps over changes".into());
            }
            waves = judge(&trial, &dir).map_err(|e| format!("the referee gave up: {e}"))?;
        }
        self.look_at(case, fidelity, &waves, reltol)
    }

    fn look_at(&self, case: &Case, fidelity: Fidelity, waves: &Waves, reltol: f64) -> Result<Comparison, String> {
        let device = &self.device;
        // A mean needs all points.
        let chosen = choose(waves, if case.ringing.1.is_empty() { 4000 } else { usize::MAX });
        let nets: Vec<usize> = (0..device.numbers.net_count()).filter(|n| *n != device.design.ground).collect();
        let list = nets.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        let mut script = case.script.text();
        for i in &chosen {
            let _ = writeln!(script, "{} volts {list}", (waves.times[*i] * 1e12).round() as u64);
        }
        let _ = write!(script, "{0} stats\n{0} end\n", ps(case.seconds));
        let run = device.try_run(&script, &[fidelity.argument()])?;
        if let Some(e) = run.error() {
            return Err(e.into());
        }
        let ours = run.volts();
        assert_eq!(ours.len(), chosen.len());

        let times: Vec<f64> = chosen.iter().map(|i| waves.times[*i]).collect();
        let settled: Vec<bool> = times.iter().map(|t| !self.just_changed(*t)).collect();
        let mut rows = Vec::new();
        for (column, net) in nets.iter().enumerate() {
            let theirs = &waves.volts[*net];
            let (low, high) = extremes(theirs);
            let what = device.design.nets.get(*net).map_or_else(|| format!("net {net}"), |n| n.name.clone());
            let rings = case.ringing.1.contains(&what.as_str());
            let mut worst = Worst { what, at: 0.0, ours: 0.0, theirs: 0.0, off: 0.0, allowed: fidelity.tolerance(high - low) };
            let mine: Vec<f64> = ours.iter().map(|(_, v)| v[column]).collect();
            if rings {
                let his: Vec<f64> = chosen.iter().map(|i| theirs[*i]).collect();
                let (a, b) = (means(&times, &mine, case.ringing.0), means(&times, &his, case.ringing.0));
                for (i, t) in times.iter().enumerate() {
                    worst.see(*t, a[i], b[i], (a[i] - b[i]).abs());
                }
                let seen = run.net(*net);
                worst.see(-1.0, seen.min, low, (seen.min - low).abs());
                worst.see(-1.0, seen.max, high, (seen.max - high).abs());
            } else {
                for (i, t) in times.iter().enumerate().filter(|(i, _)| settled[*i]) {
                    let (low, high) = window(&waves.times, theirs, *t, case.slack);
                    worst.see(*t, mine[i], theirs[chosen[i]], (low - mine[i]).max(mine[i] - high).max(0.0));
                }
            }
            rows.push(worst);
        }
        rows.extend(watches(device, waves, &run.events()).iter().map(|w| w.judge(&waves.times, case, fidelity)));
        Ok(Comparison { rows, points: chosen.len(), program: device.program().into(), reltol })
    }

    /// The referee takes a moment to switch what we switch at once, and what a part does
    /// by itself comes to a nanosecond.
    fn just_changed(&self, t: f64) -> bool {
        let i = self.course.partition_point(|(c, _)| *c as f64 <= t * 1e12 + 500.0);
        i > 0 && t * 1e12 - (self.course[i - 1].0 as f64) < 700.0
    }
}
