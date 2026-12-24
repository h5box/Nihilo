//! Whether the promises of a safety block hold, step by step.

use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Heat is what a part had to bear in the last second, and a frequency what came in a tenth of one.
const HEATS: f64 = 1.0;
const COUNTS: f64 = 0.1;
/// Of a moment: the clock counts picoseconds and the numbers here are sums.
pub const INSTANT: f64 = 1e-9;

/// What a promise is about: a line of the block, and the part where the line is about every part.
pub type Subject = (usize, Option<PartId>);

/// A promise and since when it holds in the story that runs.
#[derive(Clone, Debug)]
pub struct Line<'a> {
    pub promise: &'a Promise,
    /// Which `when` it belongs to.
    pub demand: Option<usize>,
}

/// All lines of a block: those that hold always, then those of each `when`.
pub fn lines(s: &Safety) -> Vec<Line<'_>> {
    let always = s.always.iter().map(|promise| Line { promise, demand: None });
    let asked = s.demands.iter().enumerate().flat_map(|(i, w)| w.promises.iter().map(move |promise| Line { promise, demand: Some(i) }));
    always.chain(asked).collect()
}

/// Steps in which every line can be judged, seconds.
pub fn step(lines: &[Line]) -> f64 {
    let one = |l: &Line| match (l.promise.what, l.promise.within) {
        // Of a current only the mean over a step is known.
        (Promised::Amps { .. }, _) => 0.01,
        (_, within) if within > 0.0 && l.demand.is_none() => (within / 4.0).clamp(1e-3, 0.05),
        _ => 0.05,
    };
    lines.iter().map(one).fold(0.05, f64::min)
}

/// A quantity during one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub min: f64,
    pub max: f64,
    pub mean: f64,
}

impl Reading {
    fn steady(v: f64) -> Reading {
        Reading { min: v, max: v, mean: v }
    }
}

/// A promise that was not kept.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Breach {
    pub line: usize,
    pub part: Option<PartId>,
    /// Seconds since the story began.
    pub at: f64,
    /// The worst that was seen, then or later.
    pub seen: f64,
    pub limit: f64,
}

/// The last second of a device.
#[derive(Clone, Debug, Default)]
struct Past {
    /// Seconds, current and heat of every part, edges of every net.
    steps: Vec<(f64, Vec<[f64; 2]>, Vec<u64>)>,
}

impl Past {
    fn add(&mut self, seconds: f64, n: &NodeReport) {
        self.steps.push((seconds, n.parts.iter().map(|p| [p.avg_amps, p.avg_watts]).collect(), n.nets.iter().map(|n| n.edges).collect()));
        let mut rest: f64 = self.steps.iter().map(|s| s.0).sum();
        while self.steps.first().is_some_and(|s| rest - s.0 >= HEATS - INSTANT) {
            rest -= self.steps.remove(0).0;
        }
    }

    /// Mean current and heat. Before the first step there was none.
    fn load(&self, part: PartId) -> [f64; 2] {
        let whole = self.steps.iter().map(|s| s.0).sum::<f64>().max(HEATS);
        [0, 1].map(|k| self.steps.iter().map(|(t, load, _)| t * load[part][k]).sum::<f64>() / whole)
    }

    fn hertz(&self, net: NetId) -> Option<f64> {
        let (mut seconds, mut edges) = (0.0, 0);
        for (t, _, e) in self.steps.iter().rev() {
            if seconds >= COUNTS - INSTANT {
                break;
            }
            seconds += t;
            edges += e[net];
        }
        (seconds >= COUNTS - INSTANT).then(|| edges as f64 / 2.0 / seconds)
    }
}

pub struct Watcher<'a> {
    d: &'a Design,
    lines: &'a [Line<'a>],
    past: Past,
    /// Seconds for which it has been outside at a stretch.
    outside: BTreeMap<Subject, f64>,
    pub broken: BTreeMap<Subject, Breach>,
    /// How near each came to its limit, as a share of the way: 0 is there. And when.
    pub nearest: BTreeMap<Subject, (f64, f64)>,
    /// Lowest and highest means since somebody took them.
    pub span: BTreeMap<Subject, (f64, f64)>,
    /// Lines of a `when` that were not true while nobody had asked for them.
    pub before: BTreeSet<usize>,
}

impl<'a> Watcher<'a> {
    pub fn new(d: &'a Design, lines: &'a [Line<'a>]) -> Watcher<'a> {
        let (outside, broken, nearest, span, before) = Default::default();
        Watcher { d, lines, past: Past::default(), outside, broken, nearest, span, before }
    }

    /// Another stretch begins, in which nothing has been outside yet.
    pub fn afresh(&mut self) {
        self.outside.clear();
    }

    /// Takes the numbers of the step that ended at `now`. `on`: whether a line holds during it.
    pub fn step(&mut self, now: f64, seconds: f64, ambient: f64, n: &NodeReport, on: impl Fn(&Line) -> bool) {
        self.past.add(seconds, n);
        for (i, line) in self.lines.iter().enumerate() {
            let holds = on(line);
            for (part, r) in self.readings(line.promise, ambient, n) {
                let subject = (i, part);
                let span = self.span.entry(subject).or_insert((r.mean, r.mean));
                *span = (span.0.min(r.mean), span.1.max(r.mean));
                if !holds {
                    if r.min < line.promise.range.min || r.max > line.promise.range.max {
                        self.before.insert(i);
                    }
                    self.outside.remove(&subject);
                    continue;
                }
                self.judge(subject, line, now, seconds, r);
            }
        }
    }

    fn judge(&mut self, subject: Subject, line: &Line, now: f64, seconds: f64, r: Reading) {
        let range = line.promise.range;
        let patient = line.demand.is_none() && line.promise.within > 0.0;
        // For a moment it may be outside, if it comes back in time.
        let out = if patient { r.max < range.min || r.min > range.max } else { r.min < range.min || r.max > range.max };
        let near = (range.max - r.max).min(r.min - range.min) / scale(range);
        let nearest = self.nearest.entry(subject).or_insert((near, now));
        if near < nearest.0 {
            *nearest = (near, now);
        }
        if !out {
            self.outside.remove(&subject);
            return;
        }
        let stretch = self.outside.entry(subject).or_insert(0.0);
        *stretch += seconds;
        if patient && *stretch <= line.promise.within + INSTANT {
            return;
        }
        let above = r.max > range.max;
        let seen = match (patient, above) {
            (true, _) => r.mean,
            (false, true) => r.max,
            (false, false) => r.min,
        };
        let limit = if above { range.max } else { range.min };
        let b = self.broken.entry(subject).or_insert(Breach { line: subject.0, part: subject.1, at: now, seen, limit });
        if limit == b.limit && (seen - limit).abs() > (b.seen - limit).abs() {
            b.seen = seen;
        }
    }

    fn readings(&self, p: &Promise, ambient: f64, n: &NodeReport) -> Vec<(Option<PartId>, Reading)> {
        match p.what {
            Promised::Volts { net } => {
                let s = &n.nets[net];
                vec![(None, Reading { min: s.min_volts, max: s.max_volts, mean: s.avg_volts })]
            }
            Promised::Amps { part } => vec![(None, Reading::steady(n.parts[part].avg_amps))],
            Promised::Frequency { net } => self.past.hertz(net).map(|f| (None, Reading::steady(f))).into_iter().collect(),
            Promised::Temperature { part } => self.warmth(part, ambient, n).map(|r| (None, r)).into_iter().collect(),
            Promised::AnyTemperature => {
                (0..self.d.parts.len()).filter_map(|part| Some((Some(part), self.warmth(part, ambient, n)?))).collect()
            }
        }
    }

    /// What its model tells, else what its heat comes to.
    fn warmth(&self, part: PartId, ambient: f64, n: &NodeReport) -> Option<Reading> {
        if let Some(w) = n.warmth.iter().find(|w| w.part == part) {
            return Some(Reading { min: w.min_c, max: w.max_c, mean: w.now_c });
        }
        let theta = self.d.def(part).ratings.theta_ja?;
        Some(Reading::steady(ambient + theta * self.past.load(part)[1]))
    }

    /// Numbers of the last second in the place of those of a step, as ratings are meant. What a
    /// part bears for a moment is no overload.
    pub fn over_a_second(&self, n: &NodeReport) -> NodeReport {
        let mut n = n.clone();
        for (part, p) in n.parts.iter_mut().enumerate() {
            [p.avg_amps, p.avg_watts] = self.past.load(part);
        }
        n
    }
}

/// What a range is measured by: its width, or, where it has one end, the size of that.
pub fn scale(r: Range) -> f64 {
    let width = r.max - r.min;
    let size =
        if width.is_finite() { width } else { [r.min, r.max].into_iter().filter(|v| v.is_finite()).map(f64::abs).fold(0.0, f64::max) };
    if size > 0.0 { size } else { 1.0 }
}
