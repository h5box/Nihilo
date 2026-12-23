//! The circuit against the referee, at every net and at many points in time.

use crate::bench::Bench;
use crate::device::{Device, Run};
use crate::script::Script;
use crate::spice::{Trial, Waves, is_there, judge};
use std::fmt::Write;
use std::path::Path;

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

/// The worst point of one net. The time is -1 for an extreme.
#[derive(Clone, Debug)]
pub struct Worst {
    pub net: String,
    pub at: f64,
    pub ours: f64,
    pub theirs: f64,
    pub off: f64,
    pub allowed: f64,
}

pub struct Comparison {
    pub nets: Vec<Worst>,
    pub points: usize,
    pub waves: Waves,
    pub run: Run,
    pub device: Device,
}

impl Comparison {
    /// The largest error as a share of what is allowed.
    pub fn worst(&self) -> &Worst {
        self.nets.iter().max_by(|a, b| (a.off / a.allowed).total_cmp(&(b.off / b.allowed))).unwrap()
    }
    pub fn share(&self) -> f64 {
        self.worst().off / self.worst().allowed
    }
    pub fn table(&self) -> String {
        let mut out = String::new();
        for w in &self.nets {
            let _ = writeln!(
                out,
                "{:>14}: off by {:9.3} mV of {:8.3} mV at {:.9} s (ours {:.6} V, referee {:.6} V)",
                w.net,
                w.off * 1e3,
                w.allowed * 1e3,
                w.at,
                w.ours,
                w.theirs
            );
        }
        out
    }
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

/// Whether there is a referee. Says so when there is none.
pub fn referee() -> bool {
    let there = is_there();
    if !there {
        println!("ngspice is not installed: nothing is compared");
    }
    there
}

/// The error tells why there is nothing to compare.
pub fn compare(name: &str, case: &Case, fidelity: Fidelity) -> Result<Comparison, String> {
    let device = Device::at(&case.bench, case.celsius);
    let end = format!("{} end\n", (case.seconds * 1e12) as u64);
    let argument = [fidelity.argument()];
    let events = if case.script.reactions.is_empty() {
        Vec::new()
    } else {
        let run = device.try_run(&(case.script.text() + &end), &argument)?;
        if let Some(e) = run.error() {
            return Err(e.into());
        }
        run.events()
    };
    let course = case.script.course(&events, |part| {
        let first = device.numbers.first_pin(part);
        (first..first + device.design.parts[part].pins.len()).collect()
    });
    let changes: Vec<u64> = course.iter().map(|(t, _)| *t).collect();
    let trial = Trial { design: &case.bench.design, celsius: case.celsius, course, seconds: case.seconds, step: case.step, reltol: 1e-4 };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("spice").join(name);
    let waves = judge(&trial, &dir).map_err(|e| format!("the referee gave up: {e}"))?;

    // A mean needs all points.
    let chosen = choose(&waves, if case.ringing.1.is_empty() { 4000 } else { usize::MAX });
    let nets: Vec<usize> = (0..device.numbers.net_count()).filter(|n| *n != device.design.ground).collect();
    let list = nets.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
    let mut script = case.script.text();
    for i in &chosen {
        let _ = writeln!(script, "{} volts {list}", (waves.times[*i] * 1e12).round() as u64);
    }
    let _ = write!(script, "{0} stats\n{end}", (case.seconds * 1e12) as u64);
    let run = device.try_run(&script, &argument)?;
    if let Some(e) = run.error() {
        return Err(e.into());
    }
    let ours = run.volts();
    assert_eq!(ours.len(), chosen.len(), "{name}");

    let times: Vec<f64> = chosen.iter().map(|i| waves.times[*i]).collect();
    // The referee takes a moment to switch what we switch at once.
    let fresh = |t: f64| changes.iter().rfind(|c| **c as f64 <= t * 1e12).is_some_and(|c| t * 1e12 - (*c as f64) < 200.0);
    let settled: Vec<bool> = times.iter().map(|t| !fresh(*t)).collect();
    let mut found = Vec::new();
    for (column, net) in nets.iter().enumerate() {
        let theirs = &waves.volts[*net];
        let (low, high) = extremes(theirs);
        let named = device.design.nets.get(*net).map_or_else(|| format!("net {net}"), |n| n.name.clone());
        let mut worst = Worst { net: named.clone(), at: 0.0, ours: 0.0, theirs: 0.0, off: 0.0, allowed: fidelity.tolerance(high - low) };
        let mut see = |at: f64, ours: f64, theirs: f64, off: f64| {
            if off > worst.off || off.is_nan() {
                worst = Worst { at, ours, theirs, off, ..worst.clone() };
            }
        };
        let mine: Vec<f64> = ours.iter().map(|(_, v)| v[column]).collect();
        if case.ringing.1.contains(&named.as_str()) {
            let his: Vec<f64> = chosen.iter().map(|i| theirs[*i]).collect();
            let (a, b) = (means(&times, &mine, case.ringing.0), means(&times, &his, case.ringing.0));
            for (i, t) in times.iter().enumerate() {
                see(*t, a[i], b[i], (a[i] - b[i]).abs());
            }
            let seen = run.net(*net);
            see(-1.0, seen.min, low, (seen.min - low).abs());
            see(-1.0, seen.max, high, (seen.max - high).abs());
        } else {
            for (i, t) in times.iter().enumerate().filter(|(i, _)| settled[*i]) {
                let (low, high) = window(&waves.times, theirs, *t, case.slack);
                see(*t, mine[i], theirs[chosen[i]], (low - mine[i]).max(mine[i] - high).max(0.0));
            }
        }
        found.push(worst);
    }
    Ok(Comparison { nets: found, points: chosen.len(), waves, run, device })
}
