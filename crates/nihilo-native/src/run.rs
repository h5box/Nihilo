//! Whole scenarios.

use crate::body::Moves;
use crate::session::{RunOptions, Session};
use nihilo_ir::{BatteryUse, Design, Diag, End, NodeReport, PartId, Scenario, SimReport};

/// A battery: its part, what a full one holds, A s, and how full it is.
type Cell = (PartId, f64, f64);

/// The load on every part second by second, so that a short overload does not hide in a long
/// scenario.
#[derive(Default)]
pub struct Seconds {
    counted: u64,
    /// By device and part: ampere-seconds and joules until then, and the most within a second.
    parts: Vec<Vec<[f64; 6]>>,
    busy: Vec<Busy>,
    /// By device: ampere-seconds of its supply until then, and the most within a second.
    supply: Vec<[f64; 2]>,
    /// Whether some part bears a surge or may die of one: only then the heat of short times is of interest.
    surges: bool,
    bursts: u64,
    /// By device and part: joules until the last look, those since the one before, and the most in two times
    /// that follow each other, for a pulse may lie in both.
    joules: Vec<Vec<[f64; 3]>>,
    windows: Windows,
    /// When the end begins, and the averages until then.
    end: Option<f64>,
    before: Vec<NodeReport>,
    /// By device: the batteries when the end begins, and at last.
    batteries: [Vec<Vec<Cell>>; 2],
}

/// The heat of capacitors in stretches of a run, for what they bear is a current that goes on.
#[derive(Default)]
struct Windows {
    /// Length, s; 0: nobody looks.
    each: f64,
    /// Those before it hold what fills the device at its start.
    first: u64,
    done: u64,
    /// By device and part: joules until the last look, those of the two stretches before, and the most that each of three in
    /// a row had.
    joules: Vec<Vec<[f64; 4]>>,
}

impl Windows {
    /// So many make up a run, but none is longer than a second.
    const PARTS: f64 = 8.0;

    /// Of a run of less than two seconds only the second half tells.
    fn of(d: &Design, seconds: f64) -> Self {
        let any = d.real_parts().any(|(part, _)| d.def(part).ratings.amps.is_some() && crate::judge::ripple_ohms(d, part).is_some());
        let first = if seconds < 2.0 * END { Self::PARTS as u64 / 2 } else { 0 };
        Self { each: if any { (seconds / Self::PARTS).min(1.0) } else { 0.0 }, first, ..Self::default() }
    }

    fn next(&self) -> f64 {
        if self.each > 0.0 { (self.done + 1) as f64 * self.each } else { f64::INFINITY }
    }

    /// `nodes` count from the start until `now`.
    fn count(&mut self, nodes: &[NodeReport], now: f64) {
        self.done += 1;
        self.joules.resize(nodes.len(), Vec::new());
        for (n, parts) in nodes.iter().zip(&mut self.joules) {
            parts.resize(n.parts.len(), [0.0; 4]);
            for (p, [joules, one, two, most]) in n.parts.iter().zip(parts) {
                let until_now = p.avg_watts * now;
                let more = if self.done > self.first { until_now - *joules } else { 0.0 };
                *most = most.max(one.min(*two).min(more));
                [*joules, *one, *two] = [until_now, *two, more];
            }
        }
    }
}

/// Length of the end of a scenario, s. Of a shorter one than two of them it is the second half.
const END: f64 = 1.0;

/// Looks for bursts in a second.
const BURSTS: u64 = 100;

/// Currents that differ by less than this share of all current are alike.
const ALIKE: f64 = 0.02;

/// The seconds of one device in which some part took most. No more than there are parts, and
/// one for all together.
#[derive(Default)]
struct Busy {
    seconds: Vec<Vec<f64>>,
    /// By part, then for the sum: which of the seconds, and the magnitude.
    most: Vec<(usize, f64)>,
}

fn magnitudes(amps: &[f64]) -> Vec<f64> {
    let sum = amps.iter().map(|a| a.abs()).sum();
    amps.iter().map(|a| a.abs()).chain([sum]).collect()
}

impl Busy {
    fn count(&mut self, amps: Vec<f64>) {
        let now = magnitudes(&amps);
        self.most.resize(now.len(), (0, 0.0));
        let slack = ALIKE * now[amps.len()];
        let more: Vec<usize> = (0..now.len()).filter(|&i| now[i] > self.most[i].1 + slack).collect();
        if more.is_empty() {
            return;
        }
        more.iter().for_each(|&i| self.most[i] = (self.seconds.len(), now[i]));
        self.seconds.push(amps);
        let mut kept = Vec::new();
        for (k, second) in std::mem::take(&mut self.seconds).into_iter().enumerate() {
            let mut of_it = self.most.iter_mut().filter(|m| m.1 > 0.0 && m.0 == k).peekable();
            if of_it.peek().is_some() {
                of_it.for_each(|m| m.0 = kept.len());
                kept.push(second);
            }
        }
        self.seconds = kept;
    }

    /// Without those that the averages over the scenario cover.
    fn beyond(&self, average: &[f64]) -> Vec<Vec<f64>> {
        let average = magnitudes(average);
        let more = |amps: &&Vec<f64>| {
            let now = magnitudes(amps);
            let slack = ALIKE * now[amps.len()];
            now.iter().zip(&average).any(|(a, b)| *a > b + slack)
        };
        self.seconds.iter().filter(more).cloned().collect()
    }
}

impl Seconds {
    /// For a scenario of this length, if its end is to be told by itself.
    pub fn of(d: &Design, ends: Option<f64>) -> Self {
        let surges =
            d.real_parts().any(|(part, _)| d.def(part).ratings.surge_seconds.is_some() || crate::judge::lasting_watts(d, part).is_some());
        let windows = ends.map_or(Windows::default(), |seconds| Windows::of(d, seconds));
        Self { end: ends.map(|at| (at - END).max(at / 2.0)), surges, windows, ..Self::default() }
    }

    /// Runs until so many seconds after `start`, the moment when the scenario began.
    pub fn run_until(&mut self, s: &mut Session, start: f64, to: f64) -> Result<(), Diag> {
        loop {
            let second = (self.counted + 1) as f64;
            let burst = if self.surges { (self.bursts + 1) as f64 / BURSTS as f64 } else { second };
            let window = self.windows.next();
            let next = burst.min(second).min(window);
            if let Some(end) = self.end.filter(|end| *end <= next.min(to) && self.before.is_empty()) {
                s.run_until(start + end)?;
                self.before = s.counts()?;
                self.batteries[0] = batteries(s, self.before.len())?;
            }
            if next > to {
                break;
            }
            s.run_until(start + next)?;
            let nodes = s.counts()?;
            if self.surges && next >= burst {
                self.bursts += 1;
                self.burst(&nodes, next);
            }
            if next >= window {
                self.windows.count(&nodes, next);
            }
            if next >= second {
                self.counted += 1;
                self.count(&nodes);
            }
        }
        s.run_until(start + to)
    }

    /// `nodes` count from the start until `now`.
    fn burst(&mut self, nodes: &[NodeReport], now: f64) {
        self.joules.resize(nodes.len(), Vec::new());
        for (n, parts) in nodes.iter().zip(&mut self.joules) {
            parts.resize(n.parts.len(), [0.0; 3]);
            for (p, [joules, before, most]) in n.parts.iter().zip(parts) {
                let until_now = p.avg_watts * now;
                let more = until_now - *joules;
                *most = most.max(*before + more);
                [*joules, *before] = [until_now, more];
            }
        }
    }

    fn count(&mut self, nodes: &[NodeReport]) {
        self.parts.resize(nodes.len(), Vec::new());
        self.busy.resize_with(nodes.len(), Busy::default);
        self.supply.resize(nodes.len(), [0.0; 2]);
        for (n, [coulombs, most]) in nodes.iter().zip(&mut self.supply) {
            let until_now = n.supply.avg_amps * self.counted as f64;
            *most = most.max(until_now - *coulombs);
            *coulombs = until_now;
        }
        for ((n, parts), busy) in nodes.iter().zip(&mut self.parts).zip(&mut self.busy) {
            let mut amps = Vec::with_capacity(n.parts.len());
            parts.resize(n.parts.len(), [0.0; 6]);
            for (p, [coulombs, joules, most_coulombs, most_joules, beside, most_beside]) in n.parts.iter().zip(parts) {
                let until_now = [p.avg_amps, p.avg_watts].map(|average| average * self.counted as f64);
                amps.push(until_now[0] - *coulombs);
                *most_coulombs = most_coulombs.max(until_now[0] - *coulombs);
                *most_joules = most_joules.max(until_now[1] - *joules);
                [*coulombs, *joules] = until_now;
                let until_now = p.beside.map_or(0.0, |b| b.avg_amps * self.counted as f64);
                *most_beside = most_beside.max(until_now - *beside);
                *beside = until_now;
            }
            busy.count(amps);
        }
    }

    /// Before `finish`: looks at what only a session that goes on can tell.
    pub fn last_look(&mut self, s: &mut Session) -> Result<(), Diag> {
        self.batteries[1] = batteries(s, self.before.len())?;
        Ok(())
    }

    /// Notes the worst seconds in what `finish` returned.
    pub fn note(&mut self, r: &mut SimReport) {
        if self.surges {
            // What came after the last look counts, too.
            self.burst(&r.nodes, r.seconds);
            for (p, [_, _, most]) in r.nodes.iter_mut().flat_map(|n| &mut n.parts).zip(self.joules.iter().flatten()) {
                p.burst_joules = *most;
            }
        }
        if self.windows.each > 0.0 && self.windows.done >= self.windows.first + 3 {
            for (p, [.., most]) in r.nodes.iter_mut().flat_map(|n| &mut n.parts).zip(self.windows.joules.iter().flatten()) {
                p.lasting_watts = Some(*most / self.windows.each);
            }
        }
        for (n, [_, most]) in r.nodes.iter_mut().zip(&self.supply) {
            n.supply.second_amps = *most;
        }
        for (n, busy) in r.nodes.iter_mut().zip(&self.busy) {
            n.busy = busy.beyond(&n.parts.iter().map(|p| p.avg_amps).collect::<Vec<_>>());
        }
        for (n, before) in r.nodes.iter_mut().zip(&self.before) {
            let (whole, until) = (r.seconds, self.end.unwrap_or(0.0));
            let seconds = whole - until;
            let since = |now: f64, then: f64| (now * whole - then * until) / seconds;
            let amps = n.parts.iter().zip(&before.parts).map(|(p, q)| since(p.avg_amps, q.avg_amps)).collect();
            let watts = n.parts.iter().zip(&before.parts).map(|(p, q)| since(p.avg_watts, q.avg_watts)).collect();
            let volts = n.nets.iter().zip(&before.nets).map(|(p, q)| since(p.avg_volts, q.avg_volts)).collect();
            n.end = (seconds > 0.0).then_some(End { seconds, amps, watts, volts });
        }
        for ((n, then), now) in r.nodes.iter_mut().zip(&self.batteries[0]).zip(&self.batteries[1]) {
            let used = |(&(_, _, before), &(part, coulombs, left)): (&(_, _, f64), &(PartId, f64, f64))| {
                let amps = n.parts[part].avg_amps;
                let at_end = n.end.as_ref().map_or(amps, |e| e.amps[part]);
                BatteryUse { part, coulombs, left, amps, at_end, charged: left > before }
            };
            n.batteries = then.iter().zip(now).map(used).collect();
        }
        for (p, most) in r.nodes.iter_mut().flat_map(|n| &mut n.parts).zip(self.parts.iter().flatten()) {
            (p.second_amps, p.second_watts) = (most[2], most[3]);
            if let Some(b) = &mut p.beside {
                b.second_amps = most[5];
            }
        }
    }
}

fn batteries(s: &mut Session, nodes: usize) -> Result<Vec<Vec<Cell>>, Diag> {
    (0..nodes).map(|node| s.batteries(node)).collect()
}

/// Who hears how far a run is, and may end it.
pub type At<'a> = &'a dyn Fn(f64) -> Result<(), Diag>;

/// `begin`, `run_until` its end, `finish`.
pub fn run_scenario(s: &mut Session, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<SimReport, Diag> {
    run_while(s, d, sc, o, &Moves::default(), &|_| Ok(()))
}

/// Simulated seconds after which a run says where it is.
const STRIDE: f64 = 0.05;

/// The same with bodies that move. `at` hears now and then how many seconds of the scenario are over;
/// its error ends the run.
pub fn run_while(s: &mut Session, d: &Design, sc: &Scenario, o: &RunOptions, moves: &Moves, at: At) -> Result<SimReport, Diag> {
    s.begin_moving(d, sc, o, moves)?;
    let mut seconds = Seconds::of(d, Some(sc.duration));
    let start = s.now();
    let strides = (sc.duration / STRIDE).ceil().max(1.0) as u64;
    for n in 1..=strides {
        at(s.now() - start)?;
        seconds.run_until(s, start, if n == strides { sc.duration } else { n as f64 * STRIDE })?;
    }
    seconds.last_look(s)?;
    let mut r = s.finish()?;
    seconds.note(&mut r);
    Ok(r)
}
