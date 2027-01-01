//! One device in which something breaks, from a moment of a story on.

use super::image::Act;
use super::list::Chip;
use super::told::{Senses, Told};
use super::watch::{Breach, INSTANT, Line, Subject, Watcher, scale};
use crate::crew::hurry;
use crate::redteam::bench::{Bench, Run};
use crate::redteam::device::untouched;
use nihilo_ir::*;
use nihilo_native::{Broken, Injection, RunOptions, Snapshot, overloads};
use std::collections::{BTreeMap, BTreeSet};

/// The clock of a story goes on so long behind its end.
const AFTER: f64 = 2000.0;
/// Nobody waits longer for a quantity to come to rest, seconds; and once a promise is broken not
/// longer than this to see how bad it gets.
const PATIENCE: f64 = 600.0;
const WORSE: f64 = 120.0;
/// Nor longer than this much work, in the unit of [`Session::pace`](nihilo_native::Session::pace): about half an hour of a processor. It is
/// counted and not timed, so every machine gives up at the same point.
const PATIENT_WORK: f64 = 5e11;
/// A circuit with the switches of a fault may take so many times the work of the sound one for each second when it is broken.
const BROKEN: f64 = 4.0;
/// It rests when it moves by less than this share of its way to the limit in 10 s, or of the limit.
const RESTS: f64 = 0.01;
const RESTS_OF_ALL: f64 = 0.002;
/// Seconds in which somebody waits for what is promised to come to rest.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stretch {
    /// Lowest and highest of every promised quantity.
    span: Vec<(Subject, (f64, f64))>,
    /// Lowest, highest and mean of every net, in volts, and of every part that tells how warm it is.
    nets: Vec<[f64; 3]>,
    warm: Vec<[f64; 3]>,
}

impl Stretch {
    fn add(&mut self, share: f64, n: &NodeReport) {
        fn one(all: &mut Vec<[f64; 3]>, share: f64, now: impl Iterator<Item = [f64; 3]>) {
            for (i, [low, high, mean]) in now.enumerate() {
                match all.get_mut(i) {
                    Some(x) => *x = [x[0].min(low), x[1].max(high), x[2] + share * mean],
                    None => all.push([low, high, share * mean]),
                }
            }
        }
        one(&mut self.nets, share, n.nets.iter().map(|n| [n.min_volts, n.max_volts, n.avg_volts]));
        one(&mut self.warm, share, n.warmth.iter().map(|w| [w.min_c, w.max_c, w.now_c]));
    }

    fn of(&self, s: &Subject) -> Option<(f64, f64)> {
        self.span.iter().find(|x| x.0 == *s).map(|x| x.1)
    }
}

/// How something comes to rest, one stretch after the other.
pub type Creep = Vec<Stretch>;

/// Whether nothing on the board goes another way than in the sound device: a capacitor that nobody fills any more, a part that grows too
/// hot. What is promised may look the same until one of them is there. `ours` and `theirs` are the same two stretches. `ends`: the nets of
/// which the loose ends in this image are a part as long as nobody cuts them.
fn all_as_ever(ours: [&Stretch; 2], theirs: [&Stretch; 2], ends: &[NetId], window: f64) -> bool {
    // By how much all three went the same way: what only blinks at another beat goes nowhere.
    let went = |a: &[f64; 3], b: &[f64; 3], c: &[f64; 3], d: &[f64; 3]| {
        let by = [0, 1, 2].map(|k| (b[k] - a[k]) - (d[k] - c[k]));
        let one_way = by.iter().all(|x| *x > 0.0) || by.iter().all(|x| *x < 0.0);
        if one_way { by.into_iter().map(f64::abs).fold(f64::INFINITY, f64::min) } else { 0.0 }
    };
    let still = |of: fn(&Stretch) -> &Vec<[f64; 3]>, ends: &[NetId], least: f64| {
        let [a, b, c, d] = [ours[0], ours[1], theirs[0], theirs[1]].map(of);
        let like = |i: usize, c: &[f64; 3], d: &[f64; 3]| {
            let size = [&a[i], &b[i], c, d].into_iter().flatten().fold(least, |m, v| m.max(v.abs()));
            went(&a[i], &b[i], c, d) * (10.0 / window) <= CREEPS * size
        };
        (0..b.len()).all(|i| match c.get(i).zip(d.get(i)) {
            Some((c, d)) => like(i, c, d),
            // The loose end of what may be cut is a net of its own, behind those of the sound device. It goes as the rest of its net does there, or
            // stands still.
            None => {
                let whole = ends.get(i - c.len()).and_then(|net| c.get(*net).zip(d.get(*net)));
                like(i, &b[i], &b[i]) || whole.is_some_and(|(c, d)| like(i, c, d))
            }
        })
    };
    still(|s| &s.nets, ends, 1.0) && still(|s| &s.warm, &[], 25.0)
}

/// That of a story, and of what follows when somebody does the act of a `when` behind it.
pub type Creeps = Vec<(Phase, Creep)>;

/// Of a quantity that has come nearer to its limit from one stretch to the next.
#[derive(Clone, Copy, Debug)]
struct Pace {
    /// By how much.
    change: f64,
    /// How far it still has to go.
    way: f64,
    /// Seconds from the one to the other.
    window: f64,
    /// Of its limits, see [`scale`].
    scale: f64,
}

impl Pace {
    /// `sound`: by how much the sound device came nearer between the same two stretches, and by how much more until it came to rest.
    fn rests(&self, sound: Option<(f64, f64)>) -> bool {
        let slow = |change: f64, way: f64| change * (10.0 / self.window) <= RESTS * way.max(RESTS_OF_ALL / RESTS * self.scale);
        if slow(self.change, self.way) {
            return true;
        }
        // It creeps as it does when all is well. That alone proves nothing: a heater whose sensor is broken begins like one that is about to
        // switch itself off. So it counts only where the limit is too far away to be reached before nobody waits any longer.
        let far = self.change * (PATIENCE / self.window) < self.way;
        far && sound.is_some_and(|(change, more)| more.max(0.0) < self.way && slow(self.change - change.max(0.0), self.way - more.max(0.0)))
    }
}

/// A net or a part goes another way than in the sound device when it does so by more than this share of its voltage or temperature in 10 s.
const CREEPS: f64 = 0.01;
/// Behind the act of a `when`, and behind the end of a story, seconds at least.
const TAIL: f64 = 2.0;
/// A controller that restarts: held for so long, so often, seconds.
const HELD: f64 = 1e-3;
const EVERY: f64 = 50e-3;
const PICTURES: f64 = 0.1;

/// A scenario as it is played here.
pub struct Story {
    /// It goes on behind its end.
    pub sc: Scenario,
    pub end: f64,
    pub accident: bool,
    /// When the act of each `when` comes in it, and until when it counts.
    pub acts: Vec<Vec<(f64, f64)>>,
}

impl Story {
    pub fn new(d: &Design, s: &Safety, place: usize) -> Story {
        let mut sc = d.scenarios[place].clone();
        let end = sc.duration;
        sc.duration += AFTER;
        for e in &mut sc.expects {
            let look = (end - 0.01).max(0.0);
            let same = match &e.check {
                Expectation::Lit { part, range, by: None, .. } => {
                    Expectation::LitThroughout { part: *part, range: *range, from: look, to: end }
                }
                Expectation::Color { part, range, by: None, .. } => {
                    Expectation::ColorThroughout { part: *part, range: *range, from: look, to: end }
                }
                Expectation::Shows { part, picture, differ, by: None, .. } => {
                    Expectation::ShowsThroughout { part: *part, picture: picture.clone(), differ: *differ, from: look, to: end }
                }
                _ => continue,
            };
            e.check = same;
        }
        let acts = s.demands.iter().map(|w| acts(&sc, &w.act)).collect();
        Story { sc, end, accident: s.accidents.contains(&place), acts }
    }

    fn ambient(&self, at: f64) -> f64 {
        let mut now = self.sc.ambient_c;
        let mut last = (0.0, 0.0, now, now);
        let value = |(from, over, a, b): (f64, f64, f64, f64), t: f64| if t >= from + over { b } else { a + (b - a) * (t - from) / over };
        for s in self.sc.steps.iter().filter(|s| s.at <= at) {
            if let Action::Ambient { celsius, over } = s.action {
                now = value(last, s.at);
                last = (s.at, over, now, celsius);
            }
        }
        value(last, at)
    }

    /// What a stimulus is at a moment of the story.
    pub fn stimulus(&self, d: &Design, part: PartId, name: &str, at: f64) -> f64 {
        let start = untouched(d, part, name);
        let mut last = (0.0, 0.0, start, start);
        let value = |(from, over, a, b): (f64, f64, f64, f64), t: f64| if t >= from + over { b } else { a + (b - a) * (t - from) / over };
        let mut pulse: Option<(f64, f64)> = None;
        for s in self.sc.steps.iter().filter(|s| s.at <= at) {
            match &s.action {
                Action::Set { part: p, stimulus, value: to, over } if *p == part && stimulus == name => {
                    last = (s.at, *over, value(last, s.at), *to);
                }
                Action::Pulse { part: p, stimulus, value, hold } if *p == part && stimulus == name => pulse = Some((s.at + hold, *value)),
                _ => {}
            }
        }
        pulse.filter(|(until, _)| at < *until).map_or(value(last, at), |(_, v)| v)
    }
}

/// When a scenario does this act, however long it takes, and when it does something else to the
/// same thing.
fn acts(sc: &Scenario, act: &Action) -> Vec<(f64, f64)> {
    let target = |a: &Action| match a {
        Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => Some((*part, stimulus.clone())),
        _ => None,
    };
    let same = |a: &Action| match (a, act) {
        (Action::Set { value: x, .. }, Action::Set { value: y, .. }) | (Action::Pulse { value: x, .. }, Action::Pulse { value: y, .. }) => {
            target(a) == target(act) && x == y
        }
        (Action::Send { part: p, bytes: x }, Action::Send { part: q, bytes: y }) => p == q && x == y,
        _ => false,
    };
    let mut out: Vec<(f64, f64)> = Vec::new();
    for s in &sc.steps {
        // The end of a pulse does not undo what it asked for.
        let again = target(&s.action).is_some() && target(&s.action) == target(act);
        if (again || same(&s.action))
            && let Some(open) = out.last_mut().filter(|w| w.1 == f64::INFINITY)
        {
            open.1 = s.at;
        }
        if same(&s.action) {
            out.push((s.at, f64::INFINITY));
        }
    }
    out
}

/// Stretches of a run that are compared with the sound device each by itself: the story, and what
/// follows after it when somebody does the act of a `when`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    Story,
    Demand(usize),
}

/// What is known of a stretch.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    /// End of each step, seconds since the story began.
    pub ends: Vec<f64>,
    /// Lowest, highest and mean voltage of every net in each step.
    pub nets: Vec<Vec<[f64; 3]>>,
    /// Current of every lamp.
    pub lamps: Vec<Vec<f64>>,
}

impl Trace {
    /// Lowest, highest and mean of a net from a moment on.
    fn net(&self, net: NetId, from: f64) -> Option<[f64; 3]> {
        let begin = self.ends.partition_point(|e| *e <= from + INSTANT);
        let mut start = if begin == 0 { from } else { self.ends[begin - 1].max(from) };
        let (mut low, mut high, mut sum, first) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, start);
        for (end, nets) in self.ends[begin..].iter().zip(&self.nets[begin..]) {
            let [a, b, mean] = nets[net];
            (low, high) = (low.min(a), high.max(b));
            sum += mean * (end - start);
            start = *end;
        }
        (start > first).then(|| [low, high, sum / (start - first)])
    }
}

/// The sound device in one story.
pub struct Sound {
    pub phases: BTreeMap<Phase, (Trace, SimReport)>,
    /// Loads that it bears as well: names of the overloads.
    pub overloads: BTreeSet<(String, &'static str)>,
    pub broken: Vec<Breach>,
    /// How near each promise came to its limit, and when.
    pub nearest: BTreeMap<Subject, (f64, f64)>,
    /// Lines of a `when` that were not true while nobody had asked for them.
    pub before: BTreeSet<usize>,
    /// How it came to rest behind each stretch, if somebody had the patience to see it.
    pub creeps: BTreeMap<Phase, Creep>,
    /// Of which nets the loose ends in this image are a part.
    pub ends: Vec<NetId>,
}

/// What happens to the device.
pub struct Script<'a> {
    pub story: &'a Story,
    pub acts: &'a [Act],
    /// What breaks when this part is overloaded, one after the other.
    pub then: &'a [(PartId, Vec<Act>)],
}

/// The net that differs most from the sound device.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Moved {
    pub net: NetId,
    pub sound: f64,
    pub seen: f64,
}

/// What became of it.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Seen {
    /// In which of its ways the first fault was there.
    pub way: usize,
    pub breach: Option<Breach>,
    /// Still on its way after all patience.
    pub open: Option<Breach>,
    pub told: Option<Told>,
    pub moved: Option<Moved>,
    /// The part that is furthest beyond its rating.
    pub overload: Option<Beyond>,
    /// Why nobody can tell.
    pub failed: Option<Diag>,
    pub simulated: f64,
}

/// A device that was started with a broken part, at a moment of its story.
pub struct State {
    snapshot: Snapshot,
    held: Vec<(PartId, String, f64)>,
    restarts: bool,
}

pub struct Player<'a> {
    pub d: &'a Design,
    pub safety: &'a Safety,
    pub lines: &'a [Line<'a>],
    pub step: f64,
    pub senses: &'a Senses,
}

/// A device that is being played.
struct Stage<'a, 'r, 's> {
    p: &'a Player<'a>,
    run: &'r mut Run<'s>,
    story: &'a Story,
    /// When the fault came, seconds of the story.
    since: f64,
    watcher: Watcher<'a>,
    held: Vec<(PartId, String, f64)>,
    restarts: bool,
    then: &'a [(PartId, Vec<Act>)],
    sound: Option<&'a Sound>,
    beyond: BTreeSet<(String, &'static str)>,
    overload: Option<Beyond>,
    trace: Trace,
    records: bool,
    /// While nothing is recorded.
    stretch: Stretch,
}

/// A part that has to bear more than it can, which the sound device never asks of it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Beyond {
    pub at: f64,
    /// So many times its rating.
    pub excess: f64,
    pub part: PartId,
    /// Path of the part, or of the pin which alone is overloaded.
    pub subject: String,
    /// `u.PC2: driven current of 90mA, the limit is 25mA`
    pub text: String,
}

impl Stage<'_, '_, '_> {
    fn now(&self) -> f64 {
        self.run.s.now()
    }

    /// Since when each line holds at a moment, if it does.
    fn holds(&self, l: &Line, at: f64, asked: Option<(usize, f64)>) -> bool {
        let Some(i) = l.demand else { return true };
        let within = l.promise.within;
        // Who breaks while the promise holds has the same time as after the act.
        let from = |act: f64| act.max(self.since) + within;
        let in_story = self.story.acts[i].iter().any(|(act, until)| at > from(*act) - INSTANT && at < until - INSTANT);
        in_story || asked.is_some_and(|(j, act)| i == j && at > from(act) - INSTANT)
    }

    /// Moments at which a step has to end.
    fn next(&self, now: f64, until: f64, asked: Option<(usize, f64)>) -> f64 {
        let grid = ((now + INSTANT) / self.p.step).floor() * self.p.step + self.p.step;
        let mut next = grid.min(until);
        let mut at = |t: f64| {
            if t > now + INSTANT && t < next {
                next = t;
            }
        };
        for (i, windows) in self.story.acts.iter().enumerate() {
            let within = self.p.lines.iter().filter(|l| l.demand == Some(i)).map(|l| l.promise.within);
            let begins: Vec<f64> = windows.iter().map(|w| w.0).chain(asked.filter(|a| a.0 == i).map(|a| a.1)).collect();
            for w in within {
                begins.iter().for_each(|b| at(b.max(self.since) + w));
            }
            windows.iter().for_each(|w| at(w.1));
        }
        if !self.held.is_empty() {
            self.story.sc.steps.iter().for_each(|s| at(s.at));
        }
        next
    }

    fn until(&mut self, until: f64, asked: Option<(usize, f64)>) -> Result<(), Diag> {
        while self.now() < until - INSTANT {
            let now = self.now();
            let next = self.next(now, until, asked);
            self.go(next)?;
            let n = self.run.s.counts()?.swap_remove(0);
            self.run.s.reset_stats()?;
            let middle = (now + next) / 2.0;
            let on: Vec<bool> = self.p.lines.iter().map(|l| self.holds(l, middle, asked)).collect();
            let lines = self.p.lines;
            let place = |l: &Line| lines.iter().position(|x| std::ptr::eq(x, l)).is_some_and(|i| on[i]);
            self.watcher.step(next, next - now, self.story.ambient(next), &n, place);
            self.look(&n)?;
            if self.records {
                self.trace.ends.push(next);
                self.trace.nets.push(n.nets.iter().map(|n| [n.min_volts, n.max_volts, n.avg_volts]).collect());
                self.trace.lamps.push(self.p.senses.lamps.iter().map(|l| n.parts[*l].avg_amps.abs()).collect());
            } else {
                self.stretch.add(next - now, &n);
            }
            for (part, stimulus, value) in self.held.clone() {
                if self.story.sc.steps.iter().any(|s| (s.at - next).abs() <= INSTANT) {
                    self.run.s.stimulus(None, part, &stimulus, value, 0.0)?;
                }
            }
        }
        Ok(())
    }

    /// To the end of a step, over all resets of a controller that cannot stay awake.
    fn go(&mut self, next: f64) -> Result<(), Diag> {
        while self.restarts && self.now() < next - INSTANT {
            let turn = ((self.now() - self.since + INSTANT) / EVERY).floor() * EVERY + self.since;
            let released = turn + HELD;
            if self.now() < released - INSTANT {
                self.run.s.hold_core(None, true)?;
                self.run.until(released.min(next))?;
            }
            if self.now() >= released - INSTANT {
                self.run.s.hold_core(None, false)?;
                self.run.until(next.min(turn + EVERY))?;
            }
        }
        self.run.until(next)
    }

    /// Whether a part has to bear more than it can, and what comes of it.
    fn look(&mut self, n: &NodeReport) -> Result<(), Diag> {
        for o in overloads(self.p.d, &self.watcher.over_a_second(n)) {
            let name = (o.subject.clone(), o.what);
            let excess = (o.value / o.limit).abs();
            self.beyond.insert(name.clone());
            let new = self.sound.is_some_and(|s| !s.overloads.contains(&name));
            // The one that is furthest beyond at the first look at which there is any.
            if new && self.overload.as_ref().is_none_or(|x| x.at == self.now() && excess > x.excess) {
                self.overload = Some(Beyond { at: self.now(), excess, part: o.part, subject: o.subject.clone(), text: o.message() });
            }
            if new
                && let [(part, acts), rest @ ..] = self.then
                && *part == o.part
            {
                self.then = rest;
                self.overload = None;
                self.insert(acts)?;
                return Ok(());
            }
        }
        Ok(())
    }

    fn insert(&mut self, acts: &[Act]) -> Result<(), Diag> {
        let now = self.now();
        for a in acts {
            let s = &mut self.run.s;
            match a {
                Act::Param { part, element, param, value } => s.param(None, *part, element, param, *value)?,
                Act::Inject(net, volts, ohms) => s.inject(None, *net, Injection::Source { volts: *volts, ohms: *ohms })?,
                Act::Chip(part, how) => match how {
                    Chip::Off => s.break_part(None, *part, Broken::Off)?,
                    Chip::Hangs | Chip::StandsStill => {
                        let broken = if *how == Chip::Hangs { Broken::Hangs } else { Broken::StandsStill };
                        // Without supply there is no program that could stop, and with it a new one begins.
                        s.break_part(None, *part, broken).map_err(|e| Diag { code: NOT_NOW.into(), ..e })?;
                    }
                    Chip::Restarts => self.restarts = true,
                    Chip::Slow | Chip::Fast => return Err(Diag::error(NOT_PLAYED, "the clock of a controller cannot be made wrong yet")),
                },
                Act::Held { part, stimulus, value } => {
                    let value = value.unwrap_or_else(|| self.story.stimulus(self.p.d, *part, stimulus, now));
                    s.stimulus(None, *part, stimulus, value, 0.0)?;
                    self.held.push((*part, stimulus.clone(), value));
                }
            }
        }
        Ok(())
    }

    /// Goes on until every promise is broken or its quantity rests. What is still on its way then, and what was seen.
    fn patience(&mut self, phase: Phase, asked: Option<(usize, f64)>, most: f64) -> Result<(Option<Breach>, Creep), Diag> {
        let start = self.now();
        let mut seen: Creep = Vec::new();
        let mut window = 0.5;
        self.records = false;
        let begun = self.run.s.worked()?.0;
        let end = loop {
            self.watcher.span.clear();
            self.until(self.now() + window, asked)?;
            let mut stretch = std::mem::take(&mut self.stretch);
            stretch.nets.iter_mut().chain(&mut stretch.warm).for_each(|x| x[2] /= window);
            stretch.span = std::mem::take(&mut self.watcher.span).into_iter().collect();
            seen.push(stretch);
            let twice = seen.len() > 1;
            let moving = twice.then(|| self.moving(&seen, window, phase, asked)).flatten();
            let rests = twice && moving.is_none();
            let broken = !self.watcher.broken.is_empty();
            if rests || broken && self.now() - start >= WORSE.min(most) {
                break None;
            }
            let tired = twice && self.run.s.worked()?.0 - begun >= PATIENT_WORK;
            if tired || self.now() - start >= most - INSTANT {
                break moving;
            }
            // Twice as long only once there was one to compare with.
            window = if twice { f64::min(window * 2.0, 10.0) } else { window };
        };
        self.records = true;
        Ok((end, seen))
    }

    /// The first promise whose quantity still comes nearer to its limit.
    fn moving(&self, seen: &Creep, window: f64, phase: Phase, asked: Option<(usize, f64)>) -> Option<Breach> {
        let [.., before, now] = seen.as_slice() else { return None };
        // The sound device in the same two stretches, and in its last.
        let ends = self.sound.map_or(&[][..], |x| &x.ends);
        let sound = self.sound.and_then(|x| x.creeps.get(&phase)).and_then(|c| {
            let k = seen.len() - 1;
            Some([c.get(k - 1)?, c.get(k)?, c.last()?])
        });
        let sound = sound.filter(|[a, b, _]| all_as_ever([before, now], [a, b], ends, window));
        for (s, (low, high)) in &now.span {
            let line = &self.p.lines[s.0];
            if !self.holds(line, self.now(), asked) {
                continue;
            }
            let (Some((low0, high0)), range) = (before.of(s), line.promise.range) else { continue };
            let theirs = sound.and_then(|[a, b, last]| Some([a.of(s)?, b.of(s)?, last.of(s)?]));
            let up = theirs.map(|[a, b, last]| (b.1 - a.1, last.1 - b.1));
            let down = theirs.map(|[a, b, last]| (a.0 - b.0, b.0 - last.0));
            for (limit, seen, change, sound) in [(range.max, *high, high - high0, up), (range.min, *low, low0 - low, down)] {
                if limit.is_finite() && !(Pace { change, way: (limit - seen).abs(), window, scale: scale(range) }).rests(sound) {
                    return Some(Breach { line: s.0, part: s.1, at: self.now(), seen, limit });
                }
            }
        }
        None
    }

    fn worst(&self) -> Option<Breach> {
        self.watcher.broken.values().min_by(|a, b| a.at.total_cmp(&b.at).then(a.line.cmp(&b.line))).cloned()
    }
}

/// A controller that has no supply cannot stop.
pub const NOT_NOW: &str = "not now";
/// Not everything that breaks can be played.
pub const NOT_PLAYED: &str = "H010";

impl<'a> Player<'a> {
    fn options(&self) -> RunOptions {
        RunOptions { waves: Vec::new(), frames_every: self.senses.pictures.then_some(PICTURES), ..RunOptions::default() }
    }

    fn stage<'r, 's>(&'a self, run: &'r mut Run<'s>, story: &'a Story, since: f64, sound: Option<&'a Sound>) -> Stage<'a, 'r, 's> {
        Stage {
            p: self,
            run,
            story,
            since,
            watcher: Watcher::new(self.d, self.lines),
            held: Vec::new(),
            restarts: false,
            then: &[],
            sound,
            beyond: BTreeSet::new(),
            overload: None,
            trace: Trace::default(),
            records: true,
            stretch: Stretch::default(),
        }
    }

    /// Whether a story never does the act of a `when`, so that it comes at its end.
    fn asked_after(&self, story: &Story) -> Vec<usize> {
        (0..self.safety.demands.len()).filter(|i| story.acts[*i].is_empty()).collect()
    }

    fn within(&self, demand: usize) -> f64 {
        self.lines.iter().filter(|l| l.demand == Some(demand)).map(|l| l.promise.within).fold(0.0, f64::max)
    }

    /// The sound device in a whole story, and its state at some moments of it.
    /// `limit`: the pace of the device by itself, and how much work there may be at once besides, for one in which there are switches for
    /// faults. They may make it so slow that nobody waits for it (`S023`).
    pub fn sound(
        &'a self,
        bench: &Bench,
        story: &'a Story,
        moments: &[f64],
        limit: Option<(f64, f64)>,
    ) -> Result<(Sound, Vec<Snapshot>), Diag> {
        bench.fresh(Fidelity::Fast, |run| {
            if let Some((pace, at_once)) = limit {
                hurry(run.s, pace, at_once)?;
            }
            run.s.begin(&bench.d, &story.sc, &self.options())?;
            let mut stage = self.stage(run, story, 0.0, None);
            let mut kept = Vec::new();
            for at in moments {
                stage.until(*at, None)?;
                kept.push(stage.run.s.snapshot()?);
            }
            stage.until(story.end, None)?;
            let mut phases = BTreeMap::new();
            let end = stage.run.s.snapshot()?;
            phases.insert(Phase::Story, (std::mem::take(&mut stage.trace), stage.run.s.finish()?));
            let (mut work, mut seconds) = stage.run.s.worked()?;
            for i in self.asked_after(story) {
                stage.run.s.restore(&end)?;
                self.asked(&mut stage, i)?;
                phases.insert(Phase::Demand(i), (std::mem::take(&mut stage.trace), stage.run.s.finish()?));
                let more = stage.run.s.worked()?;
                (work, seconds) = (work + more.0, seconds + more.1);
            }
            match limit {
                // What is broken has the pace of the device, and what the switches cost besides.
                Some((pace, _)) => {
                    bench.was_busy(pace);
                    bench.give(BROKEN * work);
                }
                None => bench.was_busy(if seconds > 0.0 { work / seconds } else { 0.0 }),
            }
            let broken = stage.watcher.broken.values().cloned().collect();
            Ok((
                Sound {
                    phases,
                    overloads: stage.beyond,
                    broken,
                    nearest: stage.watcher.nearest,
                    before: stage.watcher.before,
                    creeps: BTreeMap::new(),
                    ends: Vec::new(),
                },
                kept,
            ))
        })
    }

    /// How the sound device comes to rest behind the end of a story, and behind each act that is done there. What does not is left out.
    pub fn creeps(&'a self, bench: &Bench, story: &'a Story) -> Result<Creeps, Diag> {
        bench.fresh(Fidelity::Fast, |run| {
            run.s.begin(&bench.d, &story.sc, &self.options())?;
            let mut stage = self.stage(run, story, 0.0, None);
            stage.until(story.end, None)?;
            let end = stage.run.s.snapshot()?;
            let most = if self.lines.is_empty() { 0.0 } else { PATIENCE };
            let mut out = vec![(Phase::Story, stage.patience(Phase::Story, None, most)?)];
            for i in self.asked_after(story) {
                stage.run.s.restore(&end)?;
                stage.watcher.afresh();
                let asked = self.asked(&mut stage, i)?;
                out.push((Phase::Demand(i), stage.patience(Phase::Demand(i), Some(asked), PATIENCE)?));
            }
            Ok(out.into_iter().filter(|(_, (open, _))| open.is_none()).map(|(phase, (_, creep))| (phase, creep)).collect())
        })
    }

    /// The act of a `when` now, and what follows.
    fn asked(&self, stage: &mut Stage, demand: usize) -> Result<(usize, f64), Diag> {
        let asked = (demand, stage.now());
        stage.run.s.act(None, &self.safety.demands[demand].act)?;
        for (part, stimulus, value) in stage.held.clone() {
            stage.run.s.stimulus(None, part, &stimulus, value, 0.0)?;
        }
        stage.until(asked.1 + self.within(demand) + TAIL, Some(asked))?;
        Ok(asked)
    }

    /// Something breaks at a moment of a story, of which `from` is the state.
    pub fn play(&'a self, bench: &Bench, script: &Script<'a>, from: &Snapshot, sound: &'a Sound) -> Seen {
        let mut seen = Seen::default();
        let done = bench.on(from, |run| {
            let since = run.s.now();
            let mut stage = self.stage(run, script.story, since, Some(sound));
            stage.then = script.then;
            let done = stage.insert(script.acts).and_then(|()| self.follow(&mut stage, sound, &mut seen));
            seen.simulated = stage.run.simulated;
            done
        });
        seen.failed = done.err();
        seen
    }

    /// From where a stage stands to the end of its story, and what follows then.
    fn follow(&self, stage: &mut Stage, sound: &Sound, seen: &mut Seen) -> Result<(), Diag> {
        let story = stage.story;
        stage.run.s.reset_stats()?;
        stage.until(story.end, None)?;
        let end = stage.run.s.snapshot()?;
        self.compare(stage, Phase::Story, sound, seen)?;
        let most = if self.lines.is_empty() { 0.0 } else { PATIENCE };
        seen.open = stage.patience(Phase::Story, None, most)?.0;
        for i in self.asked_after(story) {
            if !stage.watcher.broken.is_empty() {
                break;
            }
            stage.run.s.restore(&end)?;
            stage.watcher.afresh();
            stage.trace = Trace::default();
            let asked = self.asked(stage, i)?;
            self.compare(stage, Phase::Demand(i), sound, seen)?;
            let open = stage.patience(Phase::Demand(i), Some(asked), PATIENCE)?.0;
            seen.open = seen.open.take().or(open);
        }
        seen.breach = stage.worst();
        if seen.breach.is_some() {
            seen.open = None;
        }
        seen.overload = stage.overload.take();
        Ok(())
    }

    fn compare(&self, stage: &mut Stage, phase: Phase, sound: &Sound, seen: &mut Seen) -> Result<(), Diag> {
        let report = stage.run.s.finish()?;
        let Some((trace, good)) = sound.phases.get(&phase) else { return Ok(()) };
        if seen.told.is_none() {
            seen.told = self.senses.told(self.d, stage.since, (&stage.trace, &report), (trace, good));
        }
        for net in 0..self.d.nets.len() {
            let Some((a, b)) = trace.net(net, stage.since).zip(stage.trace.net(net, stage.since)) else { continue };
            for (sound, now) in a.into_iter().zip(b) {
                let by = (now - sound).abs();
                let most = seen.moved.as_ref().map_or(0.0, |m| (m.seen - m.sound).abs());
                if by > 1e-3 && by > 1e-3 * sound.abs() && by > most {
                    seen.moved = Some(Moved { net, sound, seen: now });
                }
            }
        }
        Ok(())
    }

    /// The next start with something broken since the last one: everything has lost its charge, and
    /// what a chip has written into its memory in earlier runs is not there either, as for the sound
    /// device. The states at these moments, the first of them first, come as well.
    pub fn next_start(&'a self, bench: &Bench, script: &Script<'a>, sound: &'a Sound, until: &[f64]) -> (Seen, Vec<State>) {
        let (mut seen, mut states) = (Seen::default(), Vec::new());
        let done = bench.fresh(Fidelity::Fast, |run| {
            bench.hurries(run)?;
            run.s.begin(&bench.d, &script.story.sc, &self.options())?;
            let mut stage = self.stage(run, script.story, 0.0, Some(sound));
            stage.insert(script.acts)?;
            for at in until {
                stage.until(*at, None)?;
                let (held, restarts) = (stage.held.clone(), stage.restarts);
                states.push(State { snapshot: stage.run.s.snapshot()?, held, restarts });
            }
            let done = self.follow(&mut stage, sound, &mut seen);
            seen.simulated = stage.run.simulated;
            done
        });
        seen.failed = done.err();
        (seen, states)
    }

    /// A second part breaks in a device that was started with the first one broken.
    pub fn second(&'a self, bench: &Bench, state: &State, script: &Script<'a>, sound: &'a Sound) -> Seen {
        let mut seen = Seen::default();
        let done = bench.on(&state.snapshot, |run| {
            let since = run.s.now();
            let mut stage = self.stage(run, script.story, since, Some(sound));
            (stage.held, stage.restarts, stage.then) = (state.held.clone(), state.restarts, script.then);
            let done = stage.insert(script.acts).and_then(|()| self.follow(&mut stage, sound, &mut seen));
            seen.simulated = stage.run.simulated;
            done
        });
        seen.failed = done.err();
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::Pace;

    #[test]
    fn what_creeps_like_the_sound_one_rests() {
        // A hundredth of the way in 10 s, and a little more.
        let pace = |change| Pace { change, way: 2.0, window: 10.0, scale: 3.0 };
        assert!(pace(0.0199).rests(None));
        assert!(!pace(0.0201).rests(None));
        // The sound one does the same, comes to rest somewhere before the limit, and the limit is more than 600 s away.
        assert!(pace(0.028).rests(Some((0.028, 0.1))));
        // It creeps away from what the sound one does, or that one stands still or goes back.
        assert!(!pace(0.028).rests(Some((0.005, 0.1))));
        assert!(!pace(0.028).rests(Some((-0.028, -0.1))));
        // Where the sound one still went it would be beyond the limit.
        assert!(!pace(0.028).rests(Some((0.028, 2.5))));
        // A heater that does not know how warm it is: the first minutes are like those of the sound one, and it is there within 200 s.
        assert!(!pace(0.1).rests(Some((0.1, 0.5))));
    }
}
