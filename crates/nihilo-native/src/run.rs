//! Whole scenarios.

use crate::body::Moves;
use crate::session::{RunOptions, Session};
use nihilo_ir::{AirLoad, Aired, BatteryUse, Design, Diag, End, NodeReport, PartId, Scenario, SimReport};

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
    /// Parts that bear a surge or may die of one: only of these the heat of short times is of interest.
    surges: Vec<PartId>,
    bursts: u64,
    /// By device and each of these: joules until the last look, those since the one before, and the most in two times
    /// that follow each other, for a pulse may lie in both.
    joules: Vec<Vec<[f64; 3]>>,
    windows: Windows,
    airs: Vec<InAir>,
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

/// By device and part: ampere-seconds and joules since the scenario began.
type Taken = Vec<Vec<[f64; 2]>>;

fn taken(nodes: &[NodeReport], now: f64) -> Taken {
    nodes.iter().map(|n| n.parts.iter().map(|p| [p.avg_amps * now, p.avg_watts * now]).collect()).collect()
}

/// The load while the air goes with one speed. Its seconds count from where it begins.
struct InAir {
    from: f64,
    to: f64,
    speed: f64,
    /// When its [`END`] begins.
    end: f64,
    /// Looks until now: one at `from`, one after every second, one at `end`, one at `to`.
    looks: Vec<f64>,
    done: usize,
    /// Whole seconds that are over.
    seconds: u32,
    first: Taken,
    before_end: Taken,
    last: Taken,
    second: Taken,
    /// The most within a second.
    most: Taken,
    busy: Vec<Busy>,
}

impl InAir {
    fn of((from, to, speed): (f64, f64, f64)) -> InAir {
        let end = (to - END).max((from + to) / 2.0);
        let seconds = (0..).map(|n| from + f64::from(n)).take_while(|at| *at <= to);
        let mut looks: Vec<f64> = seconds.chain([end, to]).collect();
        looks.sort_by(f64::total_cmp);
        looks.dedup();
        let none = Taken::default;
        let (first, before_end, last, second, most) = (none(), none(), none(), none(), none());
        InAir { from, to, speed, end, looks, done: 0, seconds: 0, first, before_end, last, second, most, busy: Vec::new() }
    }

    fn next(&self) -> f64 {
        self.looks.get(self.done).copied().unwrap_or(f64::INFINITY)
    }

    /// `nodes` count from the start until `now`, which is the next look.
    fn count(&mut self, nodes: &[NodeReport], now: f64) {
        self.done += 1;
        // Averages over no time say nothing.
        let here = if now > 0.0 { taken(nodes, now) } else { nodes.iter().map(|n| vec![[0.0; 2]; n.parts.len()]).collect() };
        if now == self.from {
            self.first = here.clone();
            self.second = here.clone();
            self.most = nodes.iter().map(|n| vec![[0.0; 2]; n.parts.len()]).collect();
            self.busy.resize_with(nodes.len(), Busy::default);
        } else if now == self.from + f64::from(self.seconds + 1) {
            self.seconds += 1;
            for (((all, then), most), busy) in here.iter().zip(&self.second).zip(&mut self.most).zip(&mut self.busy) {
                for ((x, y), m) in all.iter().zip(then).zip(most) {
                    [0, 1].into_iter().for_each(|i| m[i] = m[i].max(x[i] - y[i]));
                }
                busy.count(all.iter().zip(then).map(|(x, y)| x[0] - y[0]).collect());
            }
            self.second = here.clone();
        }
        if now == self.end {
            self.before_end = here.clone();
        }
        self.last = here;
    }

    fn told(&self, node: usize) -> Aired {
        let since = |then: &Taken, seconds: f64, i: usize| -> Vec<f64> {
            self.last[node].iter().zip(&then[node]).map(|(x, y)| (x[i] - y[i]) / seconds).collect()
        };
        let seconds = self.to - self.from;
        let average = [0, 1].map(|i| since(&self.first, seconds, i));
        let load = |((amps, watts), most): ((&f64, &f64), &[f64; 2])| AirLoad {
            avg_amps: *amps,
            avg_watts: *watts,
            second_amps: most[0],
            second_watts: most[1],
        };
        let end = self.to - self.end;
        Aired {
            at: self.from,
            seconds,
            speed: self.speed,
            parts: average[0].iter().zip(&average[1]).zip(&self.most[node]).map(load).collect(),
            busy: self.busy[node].beyond(&average[0]),
            end: End { seconds: end, amps: since(&self.before_end, end, 0), watts: since(&self.before_end, end, 1), volts: Vec::new() },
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
    /// For a whole scenario.
    pub fn of_scenario(d: &Design, sc: &Scenario) -> Self {
        Self { airs: sc.airs().into_iter().map(InAir::of).collect(), ..Self::of(d, Some(sc.duration)) }
    }

    /// For a scenario of this length, if its end is to be told by itself.
    pub fn of(d: &Design, ends: Option<f64>) -> Self {
        let dies = |part: PartId| d.def(part).ratings.surge_seconds.is_some() || crate::judge::lasting_watts(d, part).is_some();
        let surges = d.real_parts().map(|(part, _)| part).filter(|&part| dies(part)).collect();
        let windows = ends.map_or(Windows::default(), |seconds| Windows::of(d, seconds));
        Self { end: ends.map(|at| (at - END).max(at / 2.0)), surges, windows, ..Self::default() }
    }

    /// Runs until so many seconds after `start`, the moment when the scenario began.
    pub fn run_until(&mut self, s: &mut Session, start: f64, to: f64) -> Result<(), Diag> {
        // Looks at the heat that lie before whatever else there is to do: one request for all of them.
        let mut looks: Vec<f64> = Vec::new();
        loop {
            let second = (self.counted + 1) as f64;
            let burst = if !self.surges.is_empty() { (self.bursts + 1) as f64 / BURSTS as f64 } else { second };
            let window = self.windows.next();
            let air = self.airs.iter().map(InAir::next).fold(f64::INFINITY, f64::min);
            let next = burst.min(second).min(window).min(air);
            if let Some(end) = self.end.filter(|end| *end <= next.min(to) && self.before.is_empty()) {
                self.look(s, &mut looks)?;
                s.run_until(start + end)?;
                self.before = s.counts()?;
                self.batteries[0] = batteries(s, self.before.len())?;
            }
            if next > to {
                break;
            }
            if next >= burst && !self.surges.is_empty() {
                self.bursts += 1;
                looks.push(start + next);
            }
            if next < second.min(window).min(air) {
                continue;
            }
            self.look(s, &mut looks)?;
            s.run_until(start + next)?;
            let nodes = s.counts()?;
            if next >= window {
                self.windows.count(&nodes, next);
            }
            self.airs.iter_mut().filter(|a| a.next() <= next).for_each(|a| a.count(&nodes, next));
            if next >= second {
                self.counted += 1;
                self.count(&nodes);
            }
        }
        self.look(s, &mut looks)?;
        s.run_until(start + to)
    }

    fn look(&mut self, s: &mut Session, looks: &mut Vec<f64>) -> Result<(), Diag> {
        if !looks.is_empty() {
            let heat = s.glow(&self.surges, looks)?;
            heat.iter().for_each(|heat| self.burst(heat));
            looks.clear();
        }
        Ok(())
    }

    /// The heat of each of `surges` since the start, by device.
    fn burst(&mut self, heat: &[Vec<f64>]) {
        self.joules.resize(heat.len(), vec![[0.0; 3]; self.surges.len()]);
        for (now, [joules, before, most]) in heat.iter().zip(&mut self.joules).flat_map(|(h, parts)| h.iter().zip(parts)) {
            let more = now - *joules;
            *most = most.max(*before + more);
            [*joules, *before] = [*now, more];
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
        // What came after the last look counts, too.
        let last: Vec<Vec<f64>> =
            r.nodes.iter().map(|n| self.surges.iter().map(|&part| n.parts[part].avg_watts * r.seconds).collect()).collect();
        self.burst(&last);
        for (n, heat) in r.nodes.iter_mut().zip(&self.joules) {
            self.surges.iter().zip(heat).for_each(|(&part, [_, _, most])| n.parts[part].burst_joules = *most);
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
        for (i, n) in r.nodes.iter_mut().enumerate() {
            n.airs = self.airs.iter().filter(|a| a.next() == f64::INFINITY).map(|a| a.told(i)).collect();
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

/// Simulated seconds after which a run says where it is, while there is much to compute. A device that sleeps is over with them in no time and goes
/// on in strides that are up to so many times as long. To whoever listens closely none is longer than this share of what is over: they are heard within
/// a tenth of it, and an hour has some dozens of strides more for that.
const STRIDE: f64 = 0.05;
const LONGER: u64 = 20;
const SHARE: u64 = 10;
/// Work on circuits, as [`Session::worked`] counts it, after which the next stride is as long as this one or shorter: some tenths of a second,
/// and a second. Counted and not timed, so that the same questions are asked each time and what has been answered is known.
const MUCH: f64 = 2e7;
const TOO_MUCH: f64 = 8e7;

/// The same with bodies that move. `at` hears now and then how many seconds of the scenario are over, at least once in about a second of a
/// processor; its error ends the run.
pub fn run_while(s: &mut Session, d: &Design, sc: &Scenario, o: &RunOptions, moves: &Moves, at: At) -> Result<SimReport, Diag> {
    run_heard(s, d, sc, o, moves, at, false)
}

/// [`run_while`], `closely` or not: then `at` also hears of it within a tenth of the seconds that are over, however little there is to compute. That
/// takes more requests, which a run that nobody looks at is spared.
pub(crate) fn run_heard(
    s: &mut Session,
    d: &Design,
    sc: &Scenario,
    o: &RunOptions,
    moves: &Moves,
    at: At,
    closely: bool,
) -> Result<SimReport, Diag> {
    s.begin_moving(d, sc, o, moves)?;
    let mut seconds = Seconds::of_scenario(d, sc);
    let start = s.now();
    let strides = (sc.duration / STRIDE).ceil().max(1.0) as u64;
    let (mut done, mut longer, mut worked) = (0, 1, s.worked()?.0);
    while done < strides {
        at(s.now() - start)?;
        done = (done + longer).min(strides);
        seconds.run_until(s, start, if done == strides { sc.duration } else { done as f64 * STRIDE })?;
        let before = std::mem::replace(&mut worked, s.worked()?.0);
        longer = match worked - before {
            ..MUCH => (longer * 2).min(LONGER),
            ..TOO_MUCH => longer,
            _ => longer / 2,
        }
        .min(if closely { done / SHARE } else { LONGER })
        .max(1);
    }
    seconds.last_look(s)?;
    let mut r = s.finish()?;
    seconds.note(&mut r);
    Ok(r)
}
