//! When a part breaks: a few moments of the stories that differ in what the device is doing.

use super::play::{Phase, Sound, Story, Trace};
use super::watch::INSTANT;
use crate::redteam::bench::Bench;
use crate::redteam::device::Surface;
use crate::redteam::moments::hurts;
use nihilo_ir::*;
use nihilo_native::RunOptions;
use std::collections::BTreeMap;

/// So many for each circuit.
const MOMENTS: usize = 8;
/// More of them for a controller that stops in the middle of a pulse.
const STILL: usize = 4;
/// Before the act of a `when`, seconds.
const BEFORE: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// Its place among the stories that are played.
    pub story: usize,
    pub at: f64,
    /// `just before `set estop.out 0``
    pub why: String,
    /// Only for a controller that stands still.
    pub still: bool,
    /// What the controllers say then.
    pub levels: Vec<Level>,
}

/// Nets on which a controller can say something.
pub fn outputs(d: &Design) -> Vec<NetId> {
    let mut out: Vec<NetId> = Vec::new();
    for (part, p) in d.parts.iter().enumerate().filter(|(id, _)| d.is_mcu(*id)) {
        out.extend(p.pins.iter().zip(&d.def(part).pins).filter(|(_, def)| def.kind.is_digital()).filter_map(|(net, _)| *net));
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The story once more with the curves of these nets and of all buses.
pub fn waves(bench: &Bench, story: &Story, outputs: &[NetId], surface: &Surface) -> Result<Vec<Wave>, Diag> {
    let mut nets: Vec<NetId> = outputs.iter().copied().chain(surface.buses.iter().flat_map(|b| [b.sda, b.scl])).collect();
    nets.sort_unstable();
    nets.dedup();
    bench.fresh(Fidelity::Fast, |run| {
        run.s.begin(&bench.d, &story.sc, &RunOptions { waves: nets, frames_every: None, ..RunOptions::default() })?;
        run.until(story.end)?;
        Ok(run.s.report()?.swap_remove(0).waves)
    })
}

/// Of a net during a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Low,
    High,
    Pulses,
}

/// What the outputs of the controllers and the hands of the user do for a while.
type Pose = (Vec<Level>, Vec<u64>);

pub fn moments(
    d: &Design,
    safety: &Safety,
    stories: &[Story],
    runs: &[(Sound, Vec<Wave>)],
    outputs: &[NetId],
    surface: &Surface,
    highest: &[f64],
) -> Vec<Moment> {
    // The shortest first: of two that show the same it costs less.
    let mut order: Vec<usize> = (0..stories.len()).filter(|i| !stories[*i].accident).collect();
    order.sort_by(|a, b| stories[*a].end.total_cmp(&stories[*b].end));
    let mut all: Vec<Moment> = Vec::new();
    let mut add = |story: usize, at: f64, why: String, still: bool| {
        let same = |m: &Moment| m.story == story && (m.at - at).abs() < 1e-3 && (still || !m.still);
        let room = all.iter().filter(|m| m.still == still).count() < if still { STILL } else { MOMENTS };
        if room && !all.iter().any(same) {
            all.push(Moment { story, at, why, still, levels: Vec::new() });
        }
    };
    // Before the acts: those first before which the device has been running.
    let mut asked: Vec<(bool, usize, f64, usize)> = Vec::new();
    for (i, _) in safety.demands.iter().enumerate() {
        let before = asked.len();
        for (rank, s) in order.iter().enumerate() {
            asked.extend(stories[*s].acts[i].iter().map(|(at, _)| (*at < BEFORE, rank, (at - BEFORE).max(0.0), i)));
        }
        if asked.len() == before
            && let Some(s) = order.first()
        {
            asked.push((false, 0, (stories[*s].end - BEFORE).max(0.0), i));
        }
    }
    asked.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2)));
    for (_, rank, at, i) in asked {
        add(order[rank], at, format!("just before `{}`", safety.demands[i].text), false);
    }
    let mut nearest: BTreeMap<_, (f64, usize, f64)> = BTreeMap::new();
    for s in &order {
        for (subject, (near, at)) in runs[*s].0.nearest.iter().filter(|(_, (_, at))| *at <= stories[*s].end) {
            let e = nearest.entry(*subject).or_insert((*near, *s, *at));
            if near < &e.0 {
                *e = (*near, *s, *at);
            }
        }
    }
    let mut nearest: Vec<_> = nearest.into_iter().collect();
    nearest.sort_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.0.cmp(&b.0)));
    for ((line, _), (_, s, at)) in nearest {
        let text = safety.always.iter().chain(safety.demands.iter().flat_map(|w| &w.promises)).nth(line).map_or("", |p| &p.text);
        add(s, at, format!("where `{text}` is nearest to its limit"), false);
    }
    if let Some(s) = order.first() {
        add(*s, 0.0, "before the start".into(), false);
    }
    let said = |s: usize| driven(d, runs, s, outputs);
    let mut nets: Vec<NetId> = order.iter().flat_map(|s| said(*s)).collect();
    nets.sort_unstable();
    nets.dedup();
    let mut seen: BTreeMap<Pose, (usize, f64, f64)> = BTreeMap::new();
    let mut said_at: Vec<(usize, f64, f64, Vec<Level>)> = Vec::new();
    for s in &order {
        let Some((trace, _)) = runs[*s].0.phases.get(&Phase::Story) else { continue };
        for (pose, from, to) in poses(d, &stories[*s], trace, &nets, highest) {
            said_at.push((*s, from, to, pose.0.clone()));
            let e = seen.entry(pose).or_insert((*s, from, to));
            if e.0 == *s && to - from > e.2 - e.1 {
                *e = (*s, from, to);
            }
        }
    }
    let mut seen: Vec<_> = seen.into_iter().collect();
    seen.sort_by(|a, b| (b.1.2 - b.1.1).total_cmp(&(a.1.2 - a.1.1)).then(a.0.cmp(&b.0)));
    for ((levels, _), (s, from, to)) in &seen {
        add(*s, (from + to) / 2.0, describe(d, &nets, levels), false);
        let wave = |net| runs[*s].1.iter().find(|w| w.net == net);
        for (net, _) in nets.iter().zip(levels).filter(|(_, l)| **l == Level::Pulses) {
            let Some(w) = wave(*net) else { continue };
            for (high, word) in [(true, "high"), (false, "low")] {
                if let Some(at) = held_at(w, highest[*net] / 2.0, high, (from + to) / 2.0, *to) {
                    add(*s, at, format!("while {} is {word} in a pulse", d.nets[*net].name), true);
                }
            }
        }
    }
    for bus in &surface.buses {
        let found = order.iter().find_map(|s| {
            let m = hurts(bus, &runs[*s].1).into_iter().find(|m| m.phase == "data" && m.at <= stories[*s].end)?;
            Some((*s, m))
        });
        if let Some((s, m)) = found {
            add(s, m.at, format!("amid a transfer on {}, {}", bus.name, m.what), false);
        }
    }
    for m in &mut all {
        let then = said_at.iter().find(|(s, from, to, _)| *s == m.story && (*from..*to).contains(&m.at));
        m.levels = then.map_or(Vec::new(), |t| t.3.clone());
    }
    all
}

/// Nets which a controller drove in a story.
fn driven(d: &Design, runs: &[(Sound, Vec<Wave>)], story: usize, outputs: &[NetId]) -> Vec<NetId> {
    let Some((_, r)) = runs[story].0.phases.get(&Phase::Story) else { return Vec::new() };
    let held = r.nodes.iter().flat_map(|n| &n.pins).filter(|p| p.held && d.is_mcu(p.pin.part));
    held.filter_map(|p| d.parts[p.pin.part].pins[p.pin.pin]).filter(|n| outputs.contains(n)).collect()
}

/// Stretches in which all that is said stays the same. One edge is no pulse.
fn poses(d: &Design, story: &Story, t: &Trace, nets: &[NetId], highest: &[f64]) -> Vec<(Pose, f64, f64)> {
    let mut hands: Vec<(PartId, &str)> = Vec::new();
    for s in &story.sc.steps {
        if let Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } = &s.action
            && d.def(*part).class == PartClass::Switch
            && !hands.contains(&(*part, stimulus.as_str()))
        {
            hands.push((*part, stimulus));
        }
    }
    let mut out: Vec<(Pose, f64, f64, usize)> = Vec::new();
    let mut start = 0.0;
    for (end, volts) in t.ends.iter().zip(&t.nets).filter(|(end, _)| **end <= story.end + INSTANT) {
        let level = |net: &NetId| {
            let [low, high, _] = volts[*net];
            let middle = highest[*net] / 2.0;
            if high < middle || highest[*net] < 0.5 {
                Level::Low
            } else if low >= middle {
                Level::High
            } else {
                Level::Pulses
            }
        };
        let levels: Vec<Level> = nets.iter().map(level).collect();
        let hands = hands.iter().map(|(p, s)| story.stimulus(d, *p, s, (start + end) / 2.0).to_bits()).collect();
        let pose = (levels, hands);
        match out.last_mut() {
            Some(last) if last.0 == pose => (last.2, last.3) = (*end, last.3 + 1),
            _ => out.push((pose, start, *end, 1)),
        }
        start = *end;
    }
    let lasts = |p: &(Pose, f64, f64, usize)| p.3 > 1 || !p.0.0.contains(&Level::Pulses);
    out.into_iter().filter(lasts).map(|(pose, from, to, _)| (pose, from, to)).collect()
}

fn describe(d: &Design, nets: &[NetId], levels: &[Level]) -> String {
    let of = |wanted: Level| -> Vec<&str> {
        nets.iter().zip(levels).filter(|(_, l)| **l == wanted).map(|(n, _)| d.nets[*n].name.as_str()).collect()
    };
    let (high, pulses) = (of(Level::High), of(Level::Pulses));
    let part = |names: &[&str], word: &str| match names {
        [] => None,
        [one] => Some(format!("{one} {} {word}", if word == "high" { "is" } else { "gives" })),
        [one, rest @ ..] if rest.len() > 2 => {
            Some(format!("{one} and {} others {} {word}", rest.len(), if word == "high" { "are" } else { "give" }))
        }
        many => Some(format!("{} {} {word}", many.join(", "), if word == "high" { "are" } else { "give" })),
    };
    let said: Vec<String> = [part(&high, "high"), part(&pulses, "pulses")].into_iter().flatten().collect();
    if said.is_empty() { "while all outputs are low".into() } else { format!("while {}", said.join(" and ")) }
}

/// A moment from `from` on at which a pulse is at this level, in its middle.
fn held_at(w: &Wave, middle: f64, high: bool, from: f64, to: f64) -> Option<f64> {
    let mut start: Option<f64> = None;
    for piece in w.pieces().map(|(_, p)| p) {
        for p in piece.iter().filter(|p| p.0 >= from && p.0 <= to) {
            match ((p.1 >= middle) == high, start) {
                (true, None) => start = Some(p.0),
                (false, Some(s)) if p.0 > s => return Some((s + p.0) / 2.0),
                (false, _) => start = None,
                _ => {}
            }
        }
        start = None;
    }
    None
}
