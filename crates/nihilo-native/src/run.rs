//! Whole scenarios.

use crate::body::Moves;
use crate::session::{RunOptions, Session};
use nihilo_ir::{Design, Diag, NodeReport, Scenario, SimReport};

/// The load on every part second by second, so that a short overload does not hide in a long
/// scenario.
#[derive(Default)]
pub struct Seconds {
    counted: u64,
    /// By device and part: ampere-seconds and joules until then, and the most within a second.
    parts: Vec<Vec<[f64; 4]>>,
    busy: Vec<Busy>,
    /// By device: ampere-seconds of its supply until then, and the most within a second.
    supply: Vec<[f64; 2]>,
    /// Whether some part bears a surge: only then the heat of short times is of interest.
    surges: bool,
    bursts: u64,
    /// By device and part: joules until the last look, those since the one before, and the most in two times
    /// that follow each other, for a pulse may lie in both.
    joules: Vec<Vec<[f64; 3]>>,
}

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
    pub fn of(d: &Design) -> Seconds {
        Seconds { surges: d.real_parts().any(|(part, _)| d.def(part).ratings.surge_seconds.is_some()), ..Seconds::default() }
    }

    /// Runs until so many seconds after `start`, the moment when the scenario began.
    pub fn run_until(&mut self, s: &mut Session, start: f64, to: f64) -> Result<(), Diag> {
        while self.surges && (self.bursts + 1) as f64 / BURSTS as f64 <= to {
            self.bursts += 1;
            let now = self.bursts as f64 / BURSTS as f64;
            s.run_until(start + now)?;
            let nodes = s.counts()?;
            self.burst(&nodes, now);
            if self.bursts.is_multiple_of(BURSTS) {
                self.counted += 1;
                self.count(&nodes);
            }
        }
        while (self.counted + 1) as f64 <= to {
            self.counted += 1;
            s.run_until(start + self.counted as f64)?;
            self.count(&s.counts()?);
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
            parts.resize(n.parts.len(), [0.0; 4]);
            for (p, [coulombs, joules, most_coulombs, most_joules]) in n.parts.iter().zip(parts) {
                let until_now = [p.avg_amps, p.avg_watts].map(|average| average * self.counted as f64);
                amps.push(until_now[0] - *coulombs);
                *most_coulombs = most_coulombs.max(until_now[0] - *coulombs);
                *most_joules = most_joules.max(until_now[1] - *joules);
                [*coulombs, *joules] = until_now;
            }
            busy.count(amps);
        }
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
        for (n, [_, most]) in r.nodes.iter_mut().zip(&self.supply) {
            n.supply.second_amps = *most;
        }
        for (n, busy) in r.nodes.iter_mut().zip(&self.busy) {
            n.busy = busy.beyond(&n.parts.iter().map(|p| p.avg_amps).collect::<Vec<_>>());
        }
        for (p, most) in r.nodes.iter_mut().flat_map(|n| &mut n.parts).zip(self.parts.iter().flatten()) {
            (p.second_amps, p.second_watts) = (most[2], most[3]);
        }
    }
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
    let mut seconds = Seconds::of(d);
    let start = s.now();
    let strides = (sc.duration / STRIDE).ceil().max(1.0) as u64;
    for n in 1..=strides {
        at(s.now() - start)?;
        seconds.run_until(s, start, if n == strides { sc.duration } else { n as f64 * STRIDE })?;
    }
    let mut r = s.finish()?;
    seconds.note(&mut r);
    Ok(r)
}
