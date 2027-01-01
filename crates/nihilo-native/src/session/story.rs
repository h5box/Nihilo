//! A scenario as the runtime gets it, and what became of its expectations.

use super::wire::{Reader, Writer};
use super::{Known, picoseconds, wrong};
use crate::RunOptions;
use crate::body::Moves;
use nihilo_ir::{
    Action, CheckResult, Colors, Design, Diag, Expect, Expectation, NodeReport, Picture, Promised, Range, Rgb, Scenario, Unit, format_si,
};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// Windows of voltages one device can watch at a time; `NH_WINDOWS`.
const WINDOWS: usize = 64;

/// The largest picture of a model; `NH_FRAME_BYTES`.
const FRAME_BYTES: usize = 320 * 240 * 3;

/// Kinds of steps in `rt/core.h`.
const SET: u8 = 0;
const PULSE: u8 = 1;
const AMBIENT: u8 = 2;
const SEND: u8 = 3;
pub const PARAM: u8 = 4;
const HANG: u8 = 5;

/// Kinds of expectations there.
const RECEIVED: u8 = 0;
const NEVER_RECEIVED: u8 = 1;
const VOLTS: u8 = 2;
const AMPS: u8 = 3;
const EDGES: u8 = 4;
const LIT: u8 = 5;
const LIT_THROUGHOUT: u8 = 6;
const COLOR: u8 = 7;
const COLOR_THROUGHOUT: u8 = 8;
const WARMTH: u8 = 9;
const BUSY: u8 = 10;
const STAYS: u8 = 11;
const BLINKS: u8 = 12;
const SHOWS: u8 = 13;
const SHOWS_THROUGHOUT: u8 = 14;

/// What happens to a device, without its time.
pub struct Step<'a> {
    pub act: u8,
    /// Stimulus, part or element parameter.
    pub index: usize,
    pub value: f64,
    /// Length of a ramp or a pulse.
    pub span: u64,
    pub bytes: &'a [u8],
}

impl Step<'_> {
    pub fn write(&self, w: &mut Writer) {
        w.u8(self.act);
        w.u32(self.index);
        w.f64(self.value);
        w.u64(self.span);
        w.text(self.bytes);
    }
}

impl Known {
    pub fn step<'a>(&self, action: &'a Action) -> Result<Step<'a>, Diag> {
        let span = |s: f64| picoseconds(s).ok_or_else(|| wrong(format!("{s} s is no length of time")));
        let step = |act, index, value, over| Ok(Step { act, index, value, span: span(over)?, bytes: &[] });
        match action {
            Action::Set { part, stimulus, value, over } => step(SET, self.stimulus(*part, stimulus, *value)?, *value, *over),
            Action::Pulse { part, stimulus, value, hold } => step(PULSE, self.stimulus(*part, stimulus, *value)?, *value, *hold),
            Action::Ambient { celsius, over } => step(AMBIENT, 0, self.celsius(*celsius)?, *over),
            Action::Hang { part } => step(HANG, self.part(*part)?, 0.0, 0.0),
            Action::Send { part, bytes } => Ok(Step { act: SEND, index: self.reader(*part)?, value: 0.0, span: 0, bytes }),
        }
    }

    /// The request that begins a scenario.
    pub fn scenario(&self, sc: &Scenario, o: &RunOptions, look_every: u64, moves: &Moves) -> Result<Writer, Diag> {
        if let Some(c) = sc.cuts.first() {
            // Whoever plays it has to take `Design::torn_apart`.
            return Err(wrong(format!("a pin comes off at {} s, and this program has no switch for that", c.at)));
        }
        let mut w = Writer::default();
        w.u64(picoseconds(sc.duration).ok_or_else(|| wrong(format!("a scenario of {} s", sc.duration)))?);
        w.f64(self.celsius(sc.ambient_c)?);
        w.u64(look_every);
        w.u8(o.readings.into());
        w.u8((o.beside.signum() + 1) as u8);
        w.u32(o.within.len());
        for of in &o.within {
            w.u32(self.net(of.net)?);
            [of.low, of.high, of.amps].iter().for_each(|v| w.f64(*v));
        }
        let mut nets: Vec<usize> = Vec::new();
        for net in &o.waves {
            if !nets.contains(net) {
                nets.push(self.net(*net)?);
            }
        }
        w.u32(nets.len());
        nets.iter().for_each(|net| w.u32(*net));
        let eyed: BTreeSet<usize> = nets.into_iter().chain(self.looked_at(sc)).collect();
        w.u32(eyed.len());
        eyed.iter().for_each(|net| w.u32(*net));

        let mut steps = Vec::new();
        for s in &sc.steps {
            let at = picoseconds(s.at).ok_or_else(|| wrong(format!("a step at {} s", s.at)))?;
            steps.push((at, self.node(s.node)?, self.step(&s.action)?));
        }
        steps.sort_by_key(|s| s.0);
        w.u32(steps.len());
        for (at, node, step) in &steps {
            w.index(*node);
            w.u64(*at);
            step.write(&mut w);
        }
        self.expectations(sc, &mut w)?;
        moves.write(&mut w);
        Ok(w)
    }

    /// Nets of which the scenario or a promise of the device wants to know something. A pulse train that nobody hears is
    /// left out on all others.
    fn looked_at(&self, sc: &Scenario) -> impl Iterator<Item = usize> {
        let expected = sc.expects.iter().filter_map(|e| match e.check {
            Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => Some(net),
            _ => None,
        });
        let safety = self.design.safety.iter();
        let promises = safety.flat_map(|s| s.always.iter().chain(s.demands.iter().flat_map(|w| &w.promises)));
        expected.chain(promises.filter_map(|p| match p.what {
            Promised::Volts { net } | Promised::Frequency { net } => Some(net),
            _ => None,
        }))
    }

    fn expectations(&self, sc: &Scenario, w: &mut Writer) -> Result<(), Diag> {
        let mut windows = Vec::new();
        // Faults stand in the log, where expected_faults() looks for them.
        let to_watch = || sc.expects.iter().enumerate().filter(|(_, e)| !matches!(e.check, Expectation::Fault { .. }));
        w.u32(to_watch().count());
        for (source, e) in to_watch() {
            let about = |d: Diag| d.at_opt(e.origin.as_ref());
            let c = self.check(e, sc).map_err(about)?;
            let node = self.node(e.node).map_err(about)?;
            if c.kind == VOLTS {
                windows.push((node, c.from, c.to));
            }
            w.index(node);
            w.u32(source);
            w.u8(c.kind);
            w.u32(c.index);
            w.u64(c.from);
            w.u64(c.to);
            w.f64(c.low);
            w.f64(c.high);
            w.text(&c.text);
        }
        match (0..self.nodes).map(|node| most_at_once(&windows, node)).max() {
            Some(most) if most > WINDOWS => Err(wrong(format!("{most} voltages are watched at a time; {WINDOWS} are possible"))),
            _ => Ok(()),
        }
    }

    fn check<'a>(&self, e: &'a Expect, sc: &Scenario) -> Result<Check<'a>, Diag> {
        let duration = sc.duration;
        let time = |s: f64| picoseconds(s).filter(|_| s <= duration).ok_or_else(|| wrong(format!("{s} s is not within the scenario")));
        let window = |kind, index, from: f64, to: f64| {
            let (from, to) = (time(from)?, time(to)?);
            let w = Check { kind, index, from, to, low: 0.0, high: 0.0, text: Cow::Borrowed(&[]) };
            if from < to { Ok(w) } else { Err(wrong(format!("the window of `{}` is empty", e.text))) }
        };
        let text = |kind, part, text: &'a str, from, to| {
            let index = self.console(part)?;
            let c = Check { kind, index, from: time(from)?, to: time(to)?, low: 0.0, high: 0.0, text: text.as_bytes().into() };
            if text.is_empty() { Err(wrong("an empty text is always there")) } else { Ok(c) }
        };
        // At the end, or until some moment.
        let looks = |kind, index, from: f64, by: Option<f64>, (low, high)| {
            let to = time(by.unwrap_or(duration))?;
            Ok(Check { kind, index, from: if by.is_some() { time(from)? } else { to }, to, low, high, text: Cow::Borrowed(&[]) })
        };
        let codes = |r: &Colors| (r.min.code().into(), r.max.code().into());
        match &e.check {
            Expectation::Received { part, text: t, from, by } => text(RECEIVED, *part, t, *from, *by),
            Expectation::NotReceived { part, text: t, from, to } => text(NEVER_RECEIVED, *part, t, *from, *to),
            Expectation::Stays { part, text: t, from, to } => text(STAYS, *part, t, *from, *to),
            Expectation::Blinks { part, from, to, .. } => window(BLINKS, self.display(*part)?, *from, *to),
            Expectation::Fault { .. } => Err(wrong("a fault is not watched by the runtime")),
            Expectation::Volts { net, from, to, .. } => window(VOLTS, self.net(*net)?, *from, *to),
            Expectation::Amps { part, from, to, .. } => window(AMPS, self.part(*part)?, *from, *to),
            Expectation::Busy { part, from, to, .. } => window(BUSY, self.part(*part)?, *from, *to),
            Expectation::Temperature { part, from, to, .. } => {
                let theta = self.design.def(self.part(*part)?).ratings.theta_ja.unwrap_or(-1.0);
                Ok(Check { low: sc.warmest_c(), high: theta, ..window(WARMTH, *part, *from, *to)? })
            }
            Expectation::Frequency { net, from, to, .. } | Expectation::Pulses { net, from, to, .. } => {
                window(EDGES, self.net(*net)?, *from, *to)
            }
            Expectation::Lit { part, range, from, by } => looks(LIT, self.display(*part)?, *from, *by, (range.min, range.max)),
            Expectation::LitThroughout { part, range, from, to } => {
                Ok(Check { low: range.min, high: range.max, ..window(LIT_THROUGHOUT, self.display(*part)?, *from, *to)? })
            }
            Expectation::Color { part, range, from, by } => looks(COLOR, self.display(*part)?, *from, *by, codes(range)),
            Expectation::ColorThroughout { part, range, from, to } => {
                let (low, high) = codes(range);
                Ok(Check { low, high, ..window(COLOR_THROUGHOUT, self.display(*part)?, *from, *to)? })
            }
            Expectation::Shows { part, picture, differ, from, by } => {
                let c = looks(SHOWS, self.display(*part)?, *from, *by, (differ.min, differ.max))?;
                Ok(Check { text: points(picture)?.into(), ..c })
            }
            Expectation::ShowsThroughout { part, picture, differ, from, to } => {
                let c = window(SHOWS_THROUGHOUT, self.display(*part)?, *from, *to)?;
                Ok(Check { low: differ.min, high: differ.max, text: points(picture)?.into(), ..c })
            }
        }
    }
}

struct Check<'a> {
    kind: u8,
    /// Net or part.
    index: usize,
    from: u64,
    to: u64,
    /// Numbers of lit pixels that will do, or colours as `0xrrggbb`; of a temperature the ambient and the K/W to it.
    low: f64,
    high: f64,
    text: Cow<'a, [u8]>,
}

/// Width and height, then 3 bytes for each point.
fn points(p: &Picture) -> Result<Vec<u8>, Diag> {
    let size = [p.width, p.height].map(|n| u16::try_from(n).ok().filter(|n| (1..8192).contains(n)));
    let count = p.width as usize * p.height as usize;
    let [Some(width), Some(height)] = size else {
        return Err(wrong(format!("no display has {} x {} points", p.width, p.height)));
    };
    if count > FRAME_BYTES {
        return Err(wrong(format!("no display has {width} x {height} points")));
    }
    let pixels = nihilo_ir::base64::decode(&p.pixels).filter(|pixels| pixels.len() == 3 * count);
    let pixels = pixels.ok_or_else(|| wrong(format!("{} is a picture of the wrong length", p.file)))?;
    Ok([&width.to_le_bytes()[..], &height.to_le_bytes(), &pixels].concat())
}

/// Of windows that only touch, one closes before the other opens.
fn most_at_once(windows: &[(Option<usize>, u64, u64)], node: usize) -> usize {
    let mine = windows.iter().filter(|w| w.0.is_none_or(|n| n == node));
    let starts: Vec<u64> = mine.clone().map(|w| w.1).collect();
    starts.iter().map(|t| mine.clone().filter(|w| w.1 <= *t && *t < w.2).count()).max().unwrap_or(0)
}

/// How an expectation stands in one device.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting,
    Watching,
    Decided,
}

pub struct Outcome {
    pub source: usize,
    state: State,
    /// The pixels were right.
    held: bool,
    from: u64,
    /// When it was decided.
    at: u64,
    /// What was seen: volts; coulombs; rises and falls; pixels; colours; degrees; when a text came
    /// too early; ps without a rest, and whether there was one; points that differ from a picture, and the box around them.
    a: f64,
    b: f64,
}

/// What became of the faults that a scenario expects of device `node`. One that is expected becomes a remark.
pub fn expected_faults(d: &Design, expects: &[Expect], node: usize, n: &mut NodeReport) -> Vec<(usize, CheckResult)> {
    let mut out = Vec::new();
    let mut excused = vec![false; n.log.len()];
    for (source, e) in expects.iter().enumerate().filter(|(_, e)| e.node.is_none_or(|x| x == node)) {
        let Expectation::Fault { part, text, from, by } = &e.check else { continue };
        let path = &d.parts[*part].path;
        let mut first = None;
        for (l, excused) in n.log.iter().zip(&mut excused) {
            if l.fault && l.part == *path && l.text.contains(text.as_str()) {
                first.get_or_insert(l.at);
                *excused |= l.at >= *from;
            }
        }
        // A model says the same only once, so the first one decides.
        let passed = first.is_some_and(|at| (*from..=*by).contains(&at));
        let measured = match first {
            Some(at) if passed => format!("reported at {}", moment(at)),
            Some(at) => format!("only at {}", moment(at)),
            None => "no such fault".into(),
        };
        out.push((source, CheckResult { text: e.text.clone(), node, passed, measured, at: first.or(Some(*by)), span: e.origin.clone() }));
    }
    for (l, _) in n.log.iter_mut().zip(excused).filter(|(_, excused)| *excused) {
        l.fault = false;
    }
    out
}

impl Outcome {
    pub fn read(r: &mut Reader) -> Option<Outcome> {
        let source = r.u32()? as usize;
        let state = match r.u32()? {
            0 => State::Waiting,
            1 => State::Watching,
            2 => State::Decided,
            _ => return None,
        };
        Some(Outcome { source, state, held: r.u32()? != 0, from: r.u64()?, at: r.u64()?, a: r.f64()?, b: r.f64()? })
    }

    /// The mean in the window of a current, which has begun.
    pub fn amps(&self, now: u64) -> f64 {
        self.a / self.seconds(now)
    }
    fn seconds(&self, now: u64) -> f64 {
        (if self.state == State::Decided { self.at } else { now }).saturating_sub(self.from) as f64 / 1e12
    }

    /// `origin`: when the scenario began. A window that is still open counts as far
    /// as it has come.
    pub fn verdict(&self, e: &Expect, node: usize, origin: u64, now: u64) -> CheckResult {
        let seconds = |t: u64| t.saturating_sub(origin) as f64 / 1e12;
        let decided = self.state == State::Decided;
        let length = self.seconds(now);
        let range = |r: &Range, low, high, unit| (r.contains(low) && r.contains(high), show(r, low, high, unit));
        let when = format!("at {}", moment(seconds(self.at)));
        let mut at = decided.then(|| seconds(self.at));
        let (passed, measured) = match &e.check {
            Expectation::Received { by, .. } => {
                let limit = origin + picoseconds(*by).unwrap_or(0);
                let passed = decided && self.at <= limit;
                if !passed {
                    at = (now >= limit).then_some(*by);
                }
                let early = || format!("only at {}", moment((self.a - origin as f64) * 1e-12));
                let measured = if self.a > 0.0 { early() } else { "not received".into() };
                (passed, if decided { when } else { measured })
            }
            Expectation::Fault { .. } => (false, "not looked for".into()),
            Expectation::NotReceived { .. } => (!decided, if decided { when } else { "not received".into() }),
            Expectation::Stays { .. } if decided => (false, format!("not there {when}")),
            Expectation::Stays { .. } if self.held => (true, "always there".into()),
            Expectation::Stays { .. } => (false, "not reached".into()),
            Expectation::Blinks { .. } if self.b == 0.0 => (false, "not reached".into()),
            Expectation::Blinks { range: r, .. } => (r.contains(self.a), self.a.to_string()),
            // It tells when the first right picture was seen, or the first wrong one of a window.
            Expectation::Lit { by, .. } | Expectation::Color { by, .. } => {
                (self.held, self.seen(&e.check) + &if by.is_some() && self.held && decided { format!(" {when}") } else { String::new() })
            }
            // Nobody has looked yet.
            Expectation::LitThroughout { .. } | Expectation::ColorThroughout { .. } if self.a > self.b => (false, "not reached".into()),
            Expectation::LitThroughout { .. } | Expectation::ColorThroughout { .. } => {
                (self.held, self.seen(&e.check) + &if self.held { String::new() } else { format!(" {when}") })
            }
            Expectation::Shows { .. } | Expectation::ShowsThroughout { .. } if self.a > self.b => (false, "not reached".into()),
            Expectation::Shows { picture, by, .. } => (
                self.held,
                self.differences(picture) + &if by.is_some() && self.held && decided { format!(" {when}") } else { String::new() },
            ),
            Expectation::ShowsThroughout { picture, .. } => {
                (self.held, self.differences(picture) + &if self.held { String::new() } else { format!(" {when}") })
            }
            _ if self.state == State::Waiting || length == 0.0 => (false, "not reached".into()),
            Expectation::Volts { range: r, .. } => {
                let room = Range::new(r.min - beside(r.min), r.max + beside(r.max));
                (room.contains(self.a) && room.contains(self.b), show(r, self.a, self.b, Unit::Volt))
            }
            Expectation::Amps { range: r, .. } => range(r, self.amps(now), self.amps(now), Unit::Ampere),
            Expectation::Busy { .. } if self.b == 0.0 => (false, "it never rests".into()),
            Expectation::Busy { range: r, .. } => range(r, self.a * 1e-12, self.a * 1e-12, Unit::Second),
            Expectation::Temperature { .. } if self.a > self.b => (false, "its model has told no temperature".into()),
            Expectation::Temperature { range: r, .. } => range(r, self.a, self.b, Unit::Celsius),
            Expectation::Frequency { range: r, .. } => {
                let hertz = (self.a + self.b) / 2.0 / length;
                range(r, hertz, hertz, Unit::Hertz)
            }
            Expectation::Pulses { range: r, .. } => (r.contains(self.a), self.a.to_string()),
        };
        CheckResult { text: e.text.clone(), node, passed, measured, at, span: e.origin.clone() }
    }

    /// How far what a display shows is from a picture.
    fn differences(&self, wanted: &Picture) -> String {
        // As `packed` in rt/story.c puts them together.
        let [left, top, right, bottom] = [3, 2, 1, 0].map(|i| (self.b as u64 >> (13 * i)) % (1 << 13));
        match self.a {
            0.0 => "no point differs".into(),
            a if a < 0.0 && self.b == 0.0 => "it was never on".into(),
            a if a < 0.0 => format!("it has {right} x {bottom} points, {} {} x {}", wanted.file, wanted.width, wanted.height),
            1.0 => format!("1 point differs, the one {left} from the left and {top} from the top"),
            n => format!("{n} points differ, all in {} x {} from {left} {top}", right - left, bottom - top),
        }
    }

    /// Pixels or colours.
    fn seen(&self, e: &Expectation) -> String {
        match e {
            Expectation::Color { .. } | Expectation::ColorThroughout { .. } => {
                let [min, max] = [self.a, self.b].map(|code| Rgb::from_code(code as u32));
                Colors { min, max }.to_string()
            }
            _ => pixels(self.a, self.b),
        }
    }
}

fn pixels(fewest: f64, most: f64) -> String {
    if fewest < most { format!("{fewest}..{most} pixels") } else { format!("{most} pixels") }
}

/// A net counts as solved when it moves by no more than ten times this, `NH_STILL` in `rt/circuit_tables.h`; one that is
/// held at 0 V rests a few nanovolts beside it. How exact voltages are otherwise stands in `rt/analog.md`.
const ROUNDING_VOLTS: f64 = 1e-6;

/// How far beside this limit a voltage still counts as inside. Next to a limit of microvolts a microvolt is the signal.
fn beside(limit: f64) -> f64 {
    if limit == 0.0 { ROUNDING_VOLTS } else { ROUNDING_VOLTS.min(limit.abs() / 1000.0) }
}

/// To the microsecond: `1.020345s`, `30.25ms`, `7us`.
fn moment(seconds: f64) -> String {
    match (seconds * 1e6).round() {
        0.0 => "0s".into(),
        us if us < 1e3 => format!("{us}us"),
        us if us < 1e6 => format!("{}ms", us / 1e3),
        us => format!("{}s", us / 1e6),
    }
}

/// Four digits, as anywhere else, unless they would hide on which side of a limit
/// a value lies.
fn show(limits: &Range, low: f64, high: f64, unit: Unit) -> String {
    let one = |v: f64| {
        let text = format_si(v, unit);
        let read = nihilo_ir::Quantity::parse(&text).map_or(f64::NAN, |q| q.value);
        if limits.contains(read) == limits.contains(v) { text } else { format!("{v}{}", unit.symbol()) }
    };
    let (low, high) = (one(low), one(high));
    if low == high { low } else { format!("{low}..{high}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Room beside a limit is for what the simulation rounds, not for what somebody measures.
    #[test]
    fn room_beside_limits() {
        assert_eq!([5.0, -3.3, 1e-3, 0.0].map(beside), [1e-6; 4]);
        assert!((beside(20e-6) - 20e-9).abs() < 1e-15 && beside(f64::INFINITY) == 1e-6);
    }

    #[test]
    fn moments() {
        let written = [
            (0.0, "0s"),
            (4e-7, "0s"),
            (7.2e-6, "7us"),
            (0.03, "30ms"),
            (0.030_250_3, "30.25ms"),
            (0.999_999_7, "1s"),
            (1.020_345, "1.020345s"),
            (100.0, "100s"),
        ];
        for (seconds, text) in written {
            assert_eq!(moment(seconds), text);
        }
    }

    #[test]
    fn values_near_a_limit() {
        let limits = Range::new(3.2, 3.4);
        assert_eq!(show(&limits, 3.2, 3.4, Unit::Volt), "3.2V..3.4V");
        assert_eq!(show(&limits, 3.3, 3.3, Unit::Volt), "3.3V");
        assert_eq!(show(&limits, 3.300_01, 3.399_99, Unit::Volt), "3.3V..3.4V");
        // Rounding would put these two on the other side.
        assert_eq!(show(&limits, 3.199_99, 3.400_01, Unit::Volt), "3.19999V..3.40001V");
    }

    #[test]
    fn a_limit_of_zero_volts() {
        let e = |low, high| {
            let e = Expect {
                text: String::new(),
                node: None,
                check: Expectation::Volts { net: 0, range: Range::new(low, high), from: 0.0, to: 1.0 },
                origin: None,
            };
            move |a, b| {
                Outcome { source: 0, state: State::Decided, held: false, from: 0, at: 1_000_000, a, b }.verdict(&e, 0, 0, 1_000_000).passed
            }
        };
        let (low, high) = (e(0.0, 1.0), e(-1.0, 0.0));
        assert!(low(-0.99e-6, 0.5) && low(0.0, 1.0) && high(-0.5, 0.99e-6));
        assert!(!low(-10e-6, 0.5) && !low(0.0, 1.000_01) && !high(-0.5, 10e-6));
    }

    #[test]
    fn windows_that_touch_are_not_open_together() {
        assert_eq!(most_at_once(&[(None, 0, 5), (None, 5, 9), (Some(1), 5, 6)], 0), 1);
        assert_eq!(most_at_once(&[(None, 0, 5), (None, 5, 9), (Some(1), 5, 6)], 1), 2);
        assert_eq!(most_at_once(&[], 0), 0);
    }
}
