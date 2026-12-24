//! What happens to a circuit from outside, for the driver and for the referee.

use super::device::{Event, ps};
use nihilo_ir::{NetId, PartId};
use std::fmt::Write;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    Z,
    Low,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Injected {
    None,
    Source { volts: f64, ohms: f64 },
    Sine { volts: f64, amplitude: f64, hertz: f64, ohms: f64 },
    Discharge { volts: f64, farads: f64, ohms: f64 },
}

/// Pins, nets and parameters by number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Drive(usize, Out),
    Pull(usize, Out),
    Load(usize, f64),
    /// Towards `value`, reached at `until` seconds; at once when that is not later.
    Param {
        param: usize,
        value: f64,
        until: f64,
        tuned: bool,
    },
    Ambient {
        celsius: f64,
        until: f64,
    },
    Inject(NetId, Injected),
    /// How the shaft of the motor that this parameter belongs to turns from now on, rad and rad/s.
    Turn {
        param: usize,
        angle: f64,
        speed: f64,
    },
}

/// Changes at given times, and what parts do when their supply comes or goes.
#[derive(Clone, Debug, Default)]
pub struct Script {
    pub changes: Vec<(u64, Change)>,
    pub reactions: Vec<(PartId, bool, Change)>,
}

impl Script {
    pub fn at(&mut self, seconds: f64, change: Change) -> &mut Script {
        self.changes.push((ps(seconds), change));
        self
    }
    pub fn when_on(&mut self, part: PartId, change: Change) -> &mut Script {
        self.reactions.push((part, true, change));
        self
    }
    /// Square wave on a pin, starting low. `share` is high.
    pub fn square(&mut self, pin: usize, from: f64, until: f64, hertz: f64, share: f64) -> &mut Script {
        let count = ((until - from) * hertz) as usize;
        for i in 0..count {
            let start = from + i as f64 / hertz;
            self.at(start, Change::Drive(pin, Out::High));
            self.at(start + share / hertz, Change::Drive(pin, Out::Low));
        }
        self
    }

    /// For the driver.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (part, on, change) in &self.reactions {
            let _ = writeln!(out, "{} {part} {}", if *on { "on" } else { "off" }, words(change));
        }
        for (at, change) in &self.changes {
            let _ = writeln!(out, "{at} {}", words(change));
        }
        out
    }

    /// Everything that changes, in order, once it is known when the parts came on
    /// and went off. What a part does by itself ends with its supply, and what it is
    /// told to do while it is off has no effect. `parts` gives the pins of each and
    /// whether it depends on a supply.
    pub fn course(&self, events: &[Event], parts: &[(Range<usize>, bool)]) -> Vec<(u64, Change)> {
        let is_on = |at: u64, change: &Change| {
            let (Change::Drive(pin, _) | Change::Pull(pin, _) | Change::Load(pin, _)) = change else { return true };
            let part = parts.iter().position(|(pins, _)| pins.contains(pin)).unwrap();
            let last = events.iter().rfind(|e| e.power && e.index == part && e.at <= at);
            !parts[part].1 || last.is_some_and(|e| e.high)
        };
        let mut all: Vec<_> = self.changes.iter().filter(|(at, change)| is_on(*at, change)).copied().collect();
        for e in events.iter().filter(|e| e.power) {
            let others = events.iter().filter(|o| o.power && o.index == e.index).map(|o| o.at);
            let at = roughly(e.at, others.chain(self.changes.iter().map(|(at, _)| *at)));
            all.extend(self.reactions.iter().filter(|r| r.0 == e.index && r.1 == e.high).map(|r| (at, r.2)));
            if !e.high {
                for pin in parts[e.index].0.clone() {
                    all.extend([Change::Drive(pin, Out::Z), Change::Pull(pin, Out::Z), Change::Load(pin, 0.0)].map(|c| (at, c)));
                }
            }
        }
        all.sort_by_key(|(at, _)| *at);
        all
    }
}

/// A moment to a nanosecond, so that the referee is not asked anew for each
/// picosecond, or finer where the others are close: a supply that falls because of what
/// has just been changed goes on falling until its part is off.
fn roughly(at: u64, others: impl Iterator<Item = u64>) -> u64 {
    let gap = others.filter(|t| *t != at).map(|t| t.abs_diff(at)).min().unwrap_or(u64::MAX);
    let grain = [1000, 100, 10].into_iter().find(|g| g * 50 <= gap).unwrap_or(1);
    (at + grain / 2) / grain * grain
}

fn level(out: Out) -> &'static str {
    match out {
        Out::Z => "z",
        Out::Low => "l",
        Out::High => "h",
    }
}

fn words(change: &Change) -> String {
    match *change {
        Change::Drive(pin, out) => format!("drive {pin} {}", level(out)),
        Change::Pull(pin, out) => format!("pull {pin} {}", level(out)),
        Change::Load(pin, amps) => format!("load {pin} {amps:?}"),
        Change::Param { param, value, until, tuned } => format!("param {param} {value:?} {} {}", ps(until), tuned as u8),
        Change::Ambient { celsius, until } => format!("ambient {celsius:?} {}", ps(until)),
        Change::Turn { param, angle, speed } => format!("turn {param} {angle:?} {speed:?}"),
        Change::Inject(net, what) => match what {
            Injected::None => format!("inject {net} none"),
            Injected::Source { volts, ohms } => format!("inject {net} source {volts:?} {ohms:?}"),
            Injected::Sine { volts, amplitude, hertz, ohms } => format!("inject {net} sine {volts:?} {amplitude:?} {hertz:?} {ohms:?}"),
            Injected::Discharge { volts, farads, ohms } => format!("inject {net} discharge {volts:?} {farads:?} {ohms:?}"),
        },
    }
}
