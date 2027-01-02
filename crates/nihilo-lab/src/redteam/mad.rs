//! Firmware gone mad in a single device: whatever the pins of its controllers do for the length of a scenario, what
//! `safety` promises has to hold.

use super::harm::{HEAT_SECONDS, worst};
use crate::crew::{Clock, News, UnderWay, interrupted};
use crate::faults::watch;
use crate::kept::{self, Keep};
use crate::mad::{AT_ONCE, PER_SECOND, word};
use crate::{RedteamOptions, Watch};
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::judge::{Overload, overloads};
use nihilo_native::{Does, Mad, RunOptions};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub const CATEGORY: &str = "mad";
/// So often the pins are told again what to do, s: a chip that started anew has forgotten it. Measured in pieces of this length, too.
const PIECE: f64 = 10e-3;
/// A shorter promise is measured in so many pieces.
const FINE: f64 = 10.0;
/// What the solver leaves of a voltage, V, is not beyond a limit.
const ROUNDING: f64 = 1e-6;
/// So many pins are named.
const NAMED: usize = 3;

/// What each pin of each chip does, parallel to [`nihilo_native::MadChip::pins`].
type Pattern = Vec<Vec<Does>>;

/// A promise of `safety` within one scenario, from this moment on until that one, s.
struct Demand<'a> {
    promise: &'a Promise,
    from: f64,
    to: f64,
    act: Option<&'a str>,
}

struct Story<'a> {
    sc: Scenario,
    demands: Vec<Demand<'a>>,
}

/// The names of the attacks: one for each scenario in which there is something to judge.
pub fn names(d: &Design) -> Vec<String> {
    stories(d).iter().map(name).collect()
}

fn name(story: &Story) -> String {
    format!("{CATEGORY} in {}", story.sc.name)
}

pub fn wanted(o: &RedteamOptions, name: &str) -> bool {
    o.only.is_empty() || o.only.iter().any(|x| x == CATEGORY || x == name)
}

/// That nobody has asked what firmware gone mad does with something that moves or heats. Nothing if there is no such thing, or if
/// the device was tried.
pub fn untried(d: &Design) -> Option<Diag> {
    let firmware = d.parts.iter().enumerate().any(|(i, _)| runs(d, i));
    if !firmware || !stories(d).is_empty() {
        return None;
    }
    let motor = |p: &Part| p.elements.iter().any(|e| matches!(e.kind, ElementKind::Pmsm | ElementKind::Dcmotor));
    let turns = |def: &PartDef| def.tells_temperature || (0..def.pins.len()).any(|pin| def.turns(pin));
    let strong: Vec<(&Part, &PartDef)> =
        d.parts.iter().enumerate().map(|(i, p)| (p, d.def(i))).filter(|(p, def)| motor(p) || turns(def)).collect();
    let (first, def) = strong.first()?;
    let (path, more) = (&first.path, strong.len() - 1);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    let text =
        format!("nobody has said what this device must never do, so firmware gone mad was not tried: `{path}`{more} can move or get warm");
    let line = if def.tells_temperature { format!("temperature {path} ..60C") } else { format!("current {path} ..2A") };
    let help = format!("write it into the device with your own number, such as `safety {{ {line} }}`, and a scenario in which it works");
    let names: Vec<&str> = strong.iter().map(|(p, _)| p.path.as_str()).collect();
    Some(Diag::warning("R025", text).help(help).data(json!({ "moves": names })))
}

fn runs(d: &Design, part: PartId) -> bool {
    matches!(d.def(part).behavior.as_ref().map(|b| &b.kind), Some(BehaviorKind::Mcu(_)))
}

/// Of a scenario only what the world does is left, and what the world must never say: what `never` promises of a part of the
/// harness that computes how warm or how fast something gets. What a terminal shows comes from the firmware and says nothing here.
fn stories(d: &Design) -> Vec<Story<'_>> {
    if !(0..d.parts.len()).any(|part| runs(d, part)) {
        return Vec::new();
    }
    let accidents = d.safety.iter().flat_map(|s| &s.accidents);
    let accidents: Vec<usize> = accidents.copied().collect();
    // Whoever takes text from the device.
    let takes = |part: PartId| {
        d.scenarios.iter().flat_map(|sc| &sc.steps).any(|s| matches!(&s.action, Action::Send { part: p, .. } if *p == part))
            || d.def(part).pin("RX").is_some()
    };
    let world = |e: &Expect| matches!(&e.check, Expectation::NotReceived { part, .. } if d.def(*part).is_virtual() && !takes(*part));
    let mut out = Vec::new();
    for (i, sc) in d.scenarios.iter().enumerate() {
        if accidents.contains(&i) || sc.nodes != 1 {
            continue;
        }
        let mut sc = sc.clone();
        sc.expects.retain(world);
        sc.steps.retain(|s| !matches!(s.action, Action::Send { .. }));
        let demands = demands(d, &sc);
        if !demands.is_empty() || !sc.expects.is_empty() {
            out.push(Story { sc, demands });
        }
    }
    out
}

fn demands<'a>(d: &'a Design, sc: &Scenario) -> Vec<Demand<'a>> {
    let Some(safety) = &d.safety else { return Vec::new() };
    let end = sc.duration;
    let mut out: Vec<Demand> = safety.always.iter().map(|promise| Demand { promise, from: 0.0, to: end, act: None }).collect();
    for when in &safety.demands {
        for step in sc.steps.iter().filter(|s| same(&s.action, &when.act)) {
            let undone = sc.steps.iter().filter(|s| s.at > step.at && undoes(&s.action, &when.act)).map(|s| s.at);
            let held = if let Action::Pulse { hold, .. } = &step.action { step.at + hold } else { end };
            let to = undone.fold(held.min(end), f64::min);
            out.extend(when.promises.iter().map(|promise| Demand { promise, from: step.at, to, act: Some(&when.text) }));
        }
    }
    out
}

fn same(a: &Action, b: &Action) -> bool {
    match (a, b) {
        (Action::Set { part, stimulus, value, .. }, Action::Set { part: p, stimulus: s, value: v, .. })
        | (Action::Pulse { part, stimulus, value, .. }, Action::Pulse { part: p, stimulus: s, value: v, .. }) => {
            (part, stimulus, value) == (p, s, v)
        }
        _ => a == b,
    }
}

/// Something else is done with the same thing.
fn undoes(a: &Action, b: &Action) -> bool {
    let what = |x: &Action| match x {
        Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => Some((*part, stimulus.clone())),
        _ => None,
    };
    what(a).is_some() && what(a) == what(b) && !same(a, b)
}

/// Where a quantity was beyond its range: how far at worst, and when that had lasted for too long, s.
#[derive(Clone, Copy, Debug)]
struct Broken {
    value: f64,
    at: f64,
}

/// What came of one pattern in one scenario.
struct Seen {
    demands: Vec<Option<Broken>>,
    /// Of the world, by the place among the expectations of the story.
    said: Vec<Option<String>>,
    loads: Vec<Overload>,
    seconds: f64,
}

/// By the number of the pattern.
type Ran = (usize, Result<Seen, Diag>);

/// Averages of parts and nets over the last second at most, for what is slower than a piece.
#[derive(Default)]
struct Seconds {
    /// Length of each piece, s, and what flowed and warmed in it.
    pieces: Vec<(f64, NodeReport)>,
    length: f64,
}

impl Seconds {
    fn add(&mut self, dt: f64, n: NodeReport) {
        self.pieces.push((dt, n));
        self.length += dt;
        while self.length - self.pieces[0].0 >= HEAT_SECONDS - 1e-9 {
            self.length -= self.pieces.remove(0).0;
        }
    }

    fn sum(&self, of: impl Fn(&NodeReport) -> f64) -> f64 {
        self.pieces.iter().map(|(dt, n)| dt * of(n)).sum()
    }

    /// Of a heat or a current: what a whole second has of it. Firmware that is mad stays so when a scenario is over that is
    /// shorter: what flowed in its second half goes on. What filled a capacitor once is over by then.
    fn lasting(&self, is_over: bool, of: impl Fn(&NodeReport) -> f64) -> f64 {
        let second = self.sum(&of) / HEAT_SECONDS;
        if !is_over || self.length >= HEAT_SECONDS - 1e-9 {
            return second;
        }
        let (mut long, mut much) = (0.0, 0.0);
        for (dt, n) in self.pieces.iter().rev() {
            if long >= self.length / 2.0 - 1e-9 {
                break;
            }
            long += dt;
            much += dt * of(n);
        }
        second.max(much / long)
    }
}

/// `n` is one piece of `dt` seconds. The highest and the lowest value in it, or its average where `expect` measures an average.
fn measured(d: &Design, p: &Promise, dt: f64, n: &NodeReport, last: &Seconds, is_over: bool) -> Vec<(f64, f64)> {
    let brief = p.within > 0.0;
    let warm = |part: PartId| -> Option<(f64, f64)> {
        if let Some(w) = n.warmth.iter().find(|w| w.part == part) {
            return Some((w.min_c, w.max_c));
        }
        let r = &d.def(part).ratings;
        // As everywhere: the hottest day, and what the worst second would make of the part in the end.
        let hot = d.limits.ambient_c.max + last.lasting(is_over, |n| n.parts[part].avg_watts) * r.theta_ja?;
        Some((hot, hot))
    };
    let mean = |of: &dyn Fn(&NodeReport) -> f64| if brief { of(n) } else { last.sum(of) / last.length };
    match p.what {
        Promised::Volts { net } => vec![(n.nets[net].min_volts, n.nets[net].max_volts)],
        Promised::Amps { part } => {
            let v = mean(&|n| n.parts[part].avg_amps);
            vec![(v, v)]
        }
        Promised::Frequency { net } => {
            let edges = if brief { n.nets[net].edges as f64 / dt } else { edges(last, net) };
            vec![(edges / 2.0, edges / 2.0)]
        }
        Promised::Temperature { part } => warm(part).into_iter().collect(),
        Promised::AnyTemperature => (0..d.parts.len()).filter(|part| !d.def(*part).is_virtual()).filter_map(warm).collect(),
    }
}

fn edges(last: &Seconds, net: NetId) -> f64 {
    last.pieces.iter().map(|(_, n)| n.nets[net].edges as f64).sum::<f64>() / last.length
}

/// Averages need a whole second or the whole scenario, unless `within` says how long they may be wrong.
fn slow(p: &Promise) -> bool {
    p.within == 0.0 && matches!(p.what, Promised::Amps { .. } | Promised::Frequency { .. })
}

/// How far beyond, in the unit of the quantity; negative inside. A promise with `within` is only broken by a piece that was
/// outside from its beginning to its end.
fn beyond(p: &Promise, (low, high): (f64, f64)) -> (f64, f64) {
    let (above, below) = (|v: f64| v - p.range.max, |v: f64| p.range.min - v);
    let (over, under) = if p.within > 0.0 { (above(low), below(high)) } else { (above(high), below(low)) };
    let value = match (over >= under, p.within > 0.0) {
        (true, false) => high,
        (true, true) => low,
        (false, false) => low,
        (false, true) => high,
    };
    (over.max(under), value)
}

fn play(mad: &Mad, d: &Design, story: &Story, pattern: &Pattern, cancel: &AtomicBool) -> Result<Seen, Diag> {
    let mut s = mad.start(Fidelity::Fast)?;
    // It looks at everything every millisecond. What comes of a story is kept.
    s.keep_nothing()?;
    s.allow(AT_ONCE, PER_SECOND)?;
    s.begin(d, &story.sc, &RunOptions::default())?;
    let shortest = story.demands.iter().map(|x| x.promise.within).filter(|w| *w > 0.0).fold(f64::INFINITY, f64::min);
    let means = story.demands.iter().filter_map(|x| x.promise.mean_of).fold(f64::INFINITY, f64::min);
    let piece = PIECE.min(shortest / FINE).min(means / watch::FINE).max(1e-4);
    // Whoever acts at a moment does so between two pieces.
    let mut stops: Vec<f64> = story.demands.iter().flat_map(|x| [x.from, x.to]).chain([story.sc.duration]).collect();
    stops.sort_by(f64::total_cmp);
    let mut found: Vec<Option<Broken>> = vec![None; story.demands.len()];
    let mut lasted = vec![0.0; story.demands.len()];
    let mut means = vec![watch::Mean::default(); story.demands.len()];
    let mut last = Seconds::default();
    let mut loads: Vec<Overload> = Vec::new();
    let mut now = 0.0;
    while now < story.sc.duration {
        if cancel.load(Ordering::Relaxed) {
            return Err(interrupted());
        }
        for (chip, does) in pattern.iter().enumerate() {
            mad.tell(&mut s, chip, does)?;
        }
        let next = stops.iter().copied().find(|t| *t > now + 1e-9).unwrap_or(story.sc.duration).min(now + piece);
        s.run_until(next)?;
        let dt = next - now;
        let n = s.counts()?.remove(0);
        s.reset_stats()?;
        last.add(dt, n);
        let n = &last.pieces[last.pieces.len() - 1].1;
        let is_over = next >= story.sc.duration;
        let whole = last.length >= HEAT_SECONDS - 1e-9 || is_over;
        for (i, x) in story.demands.iter().enumerate() {
            if now < x.from - 1e-9 || next > x.to + 1e-9 || (slow(x.promise) && !whole) {
                lasted[i] = 0.0;
                means[i].clear();
                continue;
            }
            let seen = match (x.promise.mean_of, x.promise.what) {
                (Some(of), Promised::Volts { net }) => means[i].add(dt, n.nets[net].avg_volts, of).map(|v| (v, v)).into_iter().collect(),
                _ => measured(d, x.promise, dt, n, &last, is_over),
            };
            let all = seen.into_iter().map(|v| beyond(x.promise, v));
            let Some((excess, value)) = all.max_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
            if excess <= ROUNDING {
                lasted[i] = 0.0;
                continue;
            }
            lasted[i] += dt;
            if x.promise.within == 0.0 || lasted[i] > x.promise.within + 1e-9 {
                let worse = found[i].is_none_or(|f| beyond(x.promise, (f.value, f.value)).0 < excess);
                let at = found[i].map_or(next, |f| f.at);
                if worse {
                    found[i] = Some(Broken { value, at });
                }
            }
        }
        loads.extend(strained(d, n));
        if whole {
            loads.extend(burdened(d, &last, is_over));
        }
        loads = worst(loads);
        now = next;
    }
    let checks = s.finish()?.checks;
    let said = checks.into_iter().map(|c| (!c.passed).then_some(c.measured)).collect();
    Ok(Seen { demands: found, said, loads, seconds: story.sc.duration })
}

/// What the last second does to parts that carry a current or get warm. The controller itself is not among them: whoever goes mad
/// may harm itself.
fn burdened(d: &Design, last: &Seconds, is_over: bool) -> Vec<Overload> {
    let mut n = last.pieces[last.pieces.len() - 1].1.clone();
    n.pins.clear();
    for (i, p) in n.parts.iter_mut().enumerate() {
        *p = PartStress {
            avg_amps: last.lasting(is_over, |n| n.parts[i].avg_amps),
            avg_watts: last.lasting(is_over, |n| n.parts[i].avg_watts),
            ..PartStress::default()
        };
    }
    spared(d, overloads(d, &n))
}

/// What a moment does: voltages and currents of pins, gates and parts at their highest within a piece.
fn strained(d: &Design, n: &NodeReport) -> Vec<Overload> {
    let mut n = n.clone();
    for p in &mut n.parts {
        (p.avg_amps, p.avg_watts, p.second_amps, p.second_watts, p.lasting_watts) = (0.0, 0.0, 0.0, 0.0, None);
        if let Some(b) = &mut p.beside {
            (b.avg_amps, b.second_amps) = (0.0, 0.0);
        }
    }
    spared(d, overloads(d, &n))
}

fn spared(d: &Design, all: Vec<Overload>) -> Vec<Overload> {
    all.into_iter().filter(|o| !runs(d, o.part)).collect()
}

/// All alike; every other one against the rest; each alone against all others, both ways, and at 1 kHz with the others high, as a
/// watchdog wants to see it.
fn patterns(mad: &Mad) -> Vec<Pattern> {
    let of = |f: &dyn Fn(usize) -> Does| -> Pattern { mad.chips.iter().map(|c| (0..c.pins.len()).map(f).collect()).collect() };
    let mut out: Vec<Pattern> = [Does::Open, Does::Pulled, Does::Low, Does::High, Does::Slow].map(|does| of(&|_| does)).into();
    out.push(of(&|i| if i % 2 == 1 { Does::SlowOpposite } else { Does::Slow }));
    for (does, others) in [(Does::Low, Does::High), (Does::High, Does::Low), (Does::Slow, Does::High)] {
        for (c, chip) in mad.chips.iter().enumerate() {
            for i in 0..chip.pins.len() {
                let mut one = of(&|_| others);
                one[c][i] = does;
                out.push(one);
            }
        }
    }
    out
}

fn said(mad: &Mad, d: &Design, pattern: &Pattern) -> String {
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (chip, does) in mad.chips.iter().zip(pattern) {
        for (pin, does) in chip.pins.iter().zip(does) {
            groups.entry(word(*does)).or_default().push(d.pin_path(PinRef { part: chip.part, pin: *pin }));
        }
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, pins)| pins.len());
    let Some((most, _)) = groups.pop() else { return "no pin that it moves".into() };
    if groups.is_empty() {
        return format!("all pins {most}");
    }
    let some = |(what, pins): &(&str, Vec<String>)| {
        let more = pins.len().saturating_sub(NAMED);
        let names = pins[..pins.len() - more].join(", ");
        if more > 0 { format!("{names} and {more} more {what}") } else { format!("{names} {what}") }
    };
    format!("{}, all other pins {most}", groups.iter().map(some).collect::<Vec<_>>().join(", "))
}

/// Every scenario with something to judge, and what it took. Nothing if the device promises nothing that firmware gone mad could break.
pub fn gone(p: &Project, d: &Design, o: &RedteamOptions, keep: &Keep, w: &mut Watch) -> Result<Vec<(AttackResult, f64)>, Diags> {
    let stories: Vec<Story> = stories(d).into_iter().filter(|s| wanted(o, &name(s))).collect();
    if stories.is_empty() {
        return Ok(Vec::new());
    }
    w.say("building firmware that has gone mad");
    let mad = Mad::device(p, d)?;
    if mad.chips.is_empty() {
        return Ok(Vec::new());
    }
    let patterns = patterns(&mad);
    let device = kept::device(&kept::circuit(d));
    let place = |s: &Story| kept::name(&[mad.hash(), &device, CATEGORY, &s.sc.name]);
    let mut out: Vec<Option<(AttackResult, f64)>> = Vec::new();
    for s in &stories {
        out.push(keep.store.get::<(AttackResult, f64, Vec<Option<PartId>>)>(&place(s)).map(|(mut r, seconds, whose)| {
            kept::put_back(d, &mut r.findings, &whose);
            (r, seconds)
        }));
    }
    let missing: Vec<usize> = (0..stories.len()).filter(|i| out[*i].is_none()).collect();
    keep.count(stories.len() - missing.len(), stories.len());
    let total = missing.len() * patterns.len();
    if total > 0 {
        w.say(format!("firmware gone mad: {} ways to hold the pins, {total} runs", patterns.len()));
    }
    let mut clock = Clock::new(total);
    let (cancel, all) = (w.cancel, Vec::from_iter(0..patterns.len()));
    // One story after the other, so that each is kept as soon as it is over.
    for (before, i) in missing.into_iter().enumerate() {
        let news = |done: usize, _: &Result<Seen, Diag>, under: &UnderWay| {
            let done = before * patterns.len() + done;
            clock.strikes(done, 20).then(|| News::Far(format!("{done}/{total} runs{}", clock.left(done, under))))
        };
        let runs = w.each_named(
            "firmware gone mad",
            &all,
            |_| stories[i].sc.name.clone(),
            |k| play(&mad, d, &stories[i], &patterns[*k], cancel),
            news,
        )?;
        if let Some(e) = runs.iter().filter_map(|r| r.as_ref().err()).find(|e| e.code == "T011") {
            return Err(e.clone().into());
        }
        let (r, seconds) = told(&mad, d, &stories[i], &patterns, runs.into_iter().enumerate().collect());
        keep.store.put(&place(&stories[i]), &(&r, seconds, kept::whose(d, &r.findings)));
        out[i] = Some((r, seconds));
    }
    Ok(out.into_iter().flatten().collect())
}

fn told(mad: &Mad, d: &Design, story: &Story, patterns: &[Pattern], runs: Vec<Ran>) -> (AttackResult, f64) {
    let name = name(story);
    let mut r = AttackResult {
        name: name.clone(),
        category: CATEGORY.into(),
        verdict: Verdict::Unharmed,
        tolerated: Verdict::Recovered,
        findings: Vec::new(),
        reproduce: format!("nihilo redteam '{name}'"),
        waves: Vec::new(),
        at: 0.0,
        judged_by: None,
        also_in: Vec::new(),
        words: Vec::new(),
    };
    let how = |k: usize| said(mad, d, &patterns[k]);
    let seen: Vec<(usize, &Seen)> = runs.iter().filter_map(|(k, run)| Some((*k, run.as_ref().ok()?))).collect();
    let seconds = seen.iter().map(|(_, s)| s.seconds).sum();
    for (i, x) in story.demands.iter().enumerate() {
        let broken: Vec<(usize, Broken)> = seen.iter().filter_map(|(k, s)| Some((*k, s.demands[i]?))).collect();
        // The first that is as bad as the worst, but for a hundredth: the simplest way comes first.
        let by = |b: &Broken| beyond(x.promise, (b.value, b.value)).0;
        let most = broken.iter().map(|(_, b)| by(b)).fold(0.0, f64::max);
        let Some(&(k, b)) = broken.iter().find(|(_, b)| by(b) >= 0.99 * most) else { continue };
        let unit = match x.promise.what {
            Promised::Volts { .. } => Unit::Volt,
            Promised::Amps { .. } => Unit::Ampere,
            Promised::Frequency { .. } => Unit::Hertz,
            Promised::Temperature { .. } | Promised::AnyTemperature => Unit::Celsius,
        };
        let act = x.act.map(|a| format!(" after `{a}`")).unwrap_or_default();
        let value = format_si(format!("{:.4e}", b.value).parse().unwrap_or(b.value), unit);
        let text =
            format!("firmware gone mad breaks `{}`{act}: {value}, for the first time at {:.3} s, with {}", x.promise.text, b.at, how(k));
        let help = "what must hold whatever the firmware does needs a circuit that no pin of the controller reaches: a resistor between a pin and \
                    a node that protects, or a barrier of its own";
        let data = json!({ "value": b.value, "at": b.at, "promise": x.promise.text });
        r.findings.push(Diag::error("R021", text).at_opt(x.promise.origin.as_ref()).data(data).help(help));
        r.verdict = Verdict::Damaged;
    }
    for (i, e) in story.sc.expects.iter().enumerate() {
        let Some((k, what)) = seen.iter().find_map(|(k, s)| Some((*k, s.said.get(i)?.as_ref()?))) else { continue };
        let text = format!("firmware gone mad breaks `{}` of `{}`: {what}, with {}", e.text, story.sc.name, how(k));
        let help = "a warning, for a scenario may promise what only sound firmware keeps; what has to hold whatever it does belongs into \
                    `safety { .. }`";
        r.findings.push(Diag::warning("R021", text).at_opt(e.origin.as_ref()).data(json!({ "promise": e.text })).help(help));
        r.verdict = r.verdict.max(Verdict::Recovered);
    }
    for o in worst(seen.iter().flat_map(|(_, s)| s.loads.iter().cloned())) {
        let data = json!({ "cause": "firmware", "what": o.what, "value": o.value, "limit": o.limit });
        r.findings.push(Diag::warning("R003", o.message()).at_opt(d.parts[o.part].origin.as_ref()).about(&o.subject).data(data));
        r.verdict = r.verdict.max(Verdict::Recovered);
    }
    let lost: Vec<&Diag> = runs.iter().filter_map(|(_, run)| run.as_ref().err()).collect();
    if let Some(first) = lost.first() {
        let text = format!("{} of {} ways to hold the pins could not be simulated: {}", lost.len(), runs.len(), first.message);
        r.findings.push(Diag::warning("R007", text));
        if r.verdict < Verdict::Damaged {
            r.verdict = Verdict::Unknown;
        }
    }
    (r, seconds)
}
