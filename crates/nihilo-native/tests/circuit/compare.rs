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
}

impl Case {
    pub fn new(bench: Bench, script: Script, seconds: f64) -> Case {
        Case { bench, celsius: 25.0, script, seconds, step: seconds / 1000.0, slack: 5e-9 }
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

/// The worst point of one net.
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

/// Points of the referee at which both are compared: all of them, or as many as
/// asked for, dense where it had to take small steps.
fn choose(waves: &Waves, changes: &[u64], most: usize) -> Vec<usize> {
    let every = waves.times.len().div_ceil(most);
    let mut last = 0;
    let mut chosen = Vec::new();
    let mut next = 0;
    for i in (0..waves.times.len()).step_by(every) {
        let t = (waves.times[i] * 1e12).round() as u64;
        while next < changes.len() && changes[next] <= t {
            next += 1;
        }
        // The referee takes a moment to switch what we switch at once.
        let fresh = next > 0 && t - changes[next - 1] < 200;
        if t > last && !fresh {
            chosen.push(i);
            last = t;
        }
    }
    chosen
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
    let all = volts[inside].iter().copied().chain([from, to]);
    all.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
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

    let chosen = choose(&waves, &changes, 4000);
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

    let mut found = Vec::new();
    for (column, net) in nets.iter().enumerate() {
        let theirs = &waves.volts[*net];
        let swing = theirs.iter().copied().fold(f64::NEG_INFINITY, f64::max) - theirs.iter().copied().fold(f64::INFINITY, f64::min);
        let named = device.design.nets.get(*net).map_or_else(|| format!("net {net}"), |n| n.name.clone());
        let mut worst = Worst { net: named, at: 0.0, ours: 0.0, theirs: 0.0, off: 0.0, allowed: fidelity.tolerance(swing) };
        for (i, (_, volts)) in chosen.iter().zip(&ours) {
            let (t, v) = (waves.times[*i], volts[column]);
            let (low, high) = window(&waves.times, theirs, t, case.slack);
            let off = (low - v).max(v - high).max(0.0);
            if off > worst.off || off.is_nan() {
                worst = Worst { at: t, ours: v, theirs: theirs[*i], off, ..worst };
            }
        }
        found.push(worst);
    }
    Ok(Comparison { nets: found, points: chosen.len(), waves, run, device })
}
