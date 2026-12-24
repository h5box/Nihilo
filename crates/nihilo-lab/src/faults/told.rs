//! Whether anybody who uses the device could notice that something is wrong with it.

use super::play::Trace;
use super::watch::INSTANT;
use crate::redteam::proof::says;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// From here on a lamp is seen and a sounder heard, ampere; and for so long, seconds.
const SHINES: f64 = 50e-6;
const NOTICED: f64 = 0.05;

/// What speaks, shines or sounds.
pub struct Senses {
    /// Lamps and sounders without a chip in them: a current says that they are on.
    pub lamps: Vec<PartId>,
    /// Whether there is anything that shows a picture or a colour.
    pub pictures: bool,
    /// Of all that only these count.
    only: Vec<PartId>,
}

/// How somebody was told.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Told {
    /// Path of a part, or an expectation as it is written.
    pub by: String,
    pub what: String,
    /// Seconds after the fault.
    pub after: f64,
}

impl Senses {
    pub fn of(d: &Design, only: &[PartId]) -> Senses {
        let shows = |p: &PartId| matches!(d.def(*p).class, PartClass::Led | PartClass::Sounder | PartClass::Display);
        let plain = |p: &PartId| d.def(*p).behavior.is_none();
        let all: Vec<PartId> = (0..d.parts.len()).filter(shows).collect();
        Senses { lamps: all.iter().copied().filter(plain).collect(), pictures: all.iter().any(|p| !plain(p)), only: only.to_vec() }
    }

    fn counts(&self, part: PartId) -> bool {
        self.only.is_empty() || self.only.contains(&part)
    }

    /// The first thing that the sound device did not do in the same story. `since`: when the
    /// fault came.
    pub fn told(&self, d: &Design, since: f64, (trace, r): (&Trace, &SimReport), (good, sound): (&Trace, &SimReport)) -> Option<Told> {
        let (n, s) = (r.nodes.first()?, sound.nodes.first()?);
        let all = [self.lines(d, n, s), self.lamps(d, since, trace, good), self.pictures(d, since, n, s), missing(d, r, sound)];
        let mut told: Vec<Told> = all.into_iter().flatten().collect();
        told.iter_mut().for_each(|t| t.after = (t.after - since).max(0.0));
        told.sort_by(|a, b| a.after.total_cmp(&b.after));
        told.into_iter().next()
    }

    fn lines(&self, d: &Design, n: &NodeReport, s: &NodeReport) -> Option<Told> {
        let part = |path: &str| d.parts.iter().position(|p| p.path == path);
        let mut out: Vec<Told> = Vec::new();
        for (path, text) in &n.consoles {
            if !part(path).is_some_and(|p| self.counts(p)) {
                continue;
            }
            let usual: BTreeSet<&str> = s.consoles.get(path).map_or("", |t| t).lines().collect();
            let times = n.lines.get(path).map_or(&[][..], |t| t);
            let new = |line: &str| !line.trim().is_empty() && !usual.iter().any(|u| says(u, line.trim(), f64::INFINITY));
            if let Some((i, line)) = text.lines().enumerate().find(|(_, l)| new(l)) {
                out.push(Told { by: path.clone(), what: format!("\"{}\"", line.trim()), after: times.get(i).copied().unwrap_or(0.0) });
            }
        }
        out.into_iter().min_by(|a, b| a.after.total_cmp(&b.after))
    }

    fn lamps(&self, d: &Design, since: f64, trace: &Trace, good: &Trace) -> Option<Told> {
        let on = |t: &Trace, lamp: usize| Lamp::of(t, lamp, since);
        let news = |(i, part): (usize, &PartId)| {
            let (now, usual) = (on(trace, i), on(good, i));
            let word = match (usual.lit > INSTANT, usual.turns, now.turns) {
                (false, _, _) if now.lit >= NOTICED => "on",
                (true, 0, 2..) => "blinks",
                _ => return None,
            };
            Some(Told { by: d.parts[*part].path.clone(), what: word.into(), after: now.first })
        };
        let all = self.lamps.iter().enumerate().filter(|(_, p)| self.counts(**p)).filter_map(news);
        all.min_by(|a, b| a.after.total_cmp(&b.after))
    }

    fn pictures(&self, d: &Design, since: f64, n: &NodeReport, s: &NodeReport) -> Option<Told> {
        let dark = |f: &Frame| f.bytes().is_none_or(|b| b.iter().all(|v| *v == 0));
        for f in n.frames.iter().filter(|f| f.at >= since && self.counts(f.part) && !dark(f)) {
            // The one that stood there when the fault came counts as well.
            let before = s.frames.iter().rfind(|x| x.part == f.part && x.at < since);
            let mut usual: Vec<&Frame> = s.frames.iter().filter(|x| x.part == f.part && x.at >= since).chain(before).collect();
            usual.dedup_by(|a, b| a.pixels == b.pixels);
            let still = usual.iter().all(|x| x.pixels == usual[0].pixels);
            if still && usual.iter().all(|x| x.pixels != f.pixels) {
                return Some(Told { by: d.parts[f.part].path.clone(), what: "shows something else".into(), after: f.at });
            }
        }
        None
    }
}

struct Lamp {
    lit: f64,
    turns: usize,
    first: f64,
}

impl Lamp {
    fn of(t: &Trace, lamp: usize, since: f64) -> Lamp {
        let mut out = Lamp { lit: 0.0, turns: 0, first: f64::INFINITY };
        let (mut start, mut was) = (0.0, None);
        for (end, amps) in t.ends.iter().zip(&t.lamps) {
            let begin: f64 = f64::max(start, since);
            start = *end;
            if *end <= since + INSTANT {
                continue;
            }
            let on = amps[lamp] > SHINES;
            if on {
                out.lit += end - begin;
                out.first = out.first.min(begin);
            }
            out.turns += usize::from(was.replace(on).is_some_and(|w| w != on));
        }
        out
    }
}

/// An expectation about something that one sees, hears or feels, which the sound device meets and
/// this one does not: the device that visibly stops.
fn missing(d: &Design, r: &SimReport, sound: &SimReport) -> Option<Told> {
    let sc = d.scenarios.iter().find(|sc| sc.name == r.scenario)?;
    let felt = |net: NetId| d.pins_on(net).any(|(r, _)| !d.def(r.part).on_board());
    let perceived = |e: &Expectation| match e {
        Expectation::Received { .. } | Expectation::NotReceived { .. } => true,
        Expectation::Lit { .. } | Expectation::LitThroughout { .. } => true,
        Expectation::Color { .. } | Expectation::ColorThroughout { .. } => true,
        Expectation::Amps { part, .. } => !d.def(*part).on_board(),
        Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => felt(*net),
        Expectation::Fault { .. } => false,
    };
    let kept = |c: &CheckResult| sound.checks.iter().any(|s| s.text == c.text && s.span == c.span && s.passed);
    let known = |c: &CheckResult| sc.expects.iter().any(|e| e.text == c.text && e.origin == c.span && perceived(&e.check));
    let failed = r.checks.iter().filter(|c| !c.passed && kept(c) && known(c));
    failed
        .map(|c| Told { by: c.text.clone(), what: format!("measured {}", c.measured), after: c.at.unwrap_or(0.0) })
        .min_by(|a, b| a.after.total_cmp(&b.after))
}
