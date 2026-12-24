//! Whole scenarios.

use crate::session::{RunOptions, Session};
use nihilo_ir::{Design, Diag, NodeReport, Scenario, SimReport};

/// The load on every part second by second, so that a short overload does not hide in a long
/// scenario.
#[derive(Default)]
pub struct Seconds {
    counted: u64,
    /// By device and part: ampere-seconds and joules until then, and the most within a second.
    parts: Vec<Vec<[f64; 4]>>,
}

impl Seconds {
    /// Runs until so many seconds after `start`, the moment when the scenario began.
    pub fn run_until(&mut self, s: &mut Session, start: f64, to: f64) -> Result<(), Diag> {
        while (self.counted + 1) as f64 <= to {
            self.counted += 1;
            s.run_until(start + self.counted as f64)?;
            self.count(&s.report()?);
        }
        s.run_until(start + to)
    }

    fn count(&mut self, nodes: &[NodeReport]) {
        self.parts.resize(nodes.len(), Vec::new());
        for (n, parts) in nodes.iter().zip(&mut self.parts) {
            parts.resize(n.parts.len(), [0.0; 4]);
            for (p, [coulombs, joules, most_coulombs, most_joules]) in n.parts.iter().zip(parts) {
                let until_now = [p.avg_amps, p.avg_watts].map(|average| average * self.counted as f64);
                *most_coulombs = most_coulombs.max(until_now[0] - *coulombs);
                *most_joules = most_joules.max(until_now[1] - *joules);
                [*coulombs, *joules] = until_now;
            }
        }
    }

    /// Notes the worst second in what `finish` returned.
    pub fn note(&self, r: &mut SimReport) {
        for (p, most) in r.nodes.iter_mut().flat_map(|n| &mut n.parts).zip(self.parts.iter().flatten()) {
            (p.second_amps, p.second_watts) = (most[2], most[3]);
        }
    }
}

/// `begin`, `run_until` its end, `finish`.
pub fn run_scenario(s: &mut Session, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<SimReport, Diag> {
    s.begin(d, sc, o)?;
    let mut seconds = Seconds::default();
    let start = s.now();
    seconds.run_until(s, start, sc.duration)?;
    let mut r = s.finish()?;
    seconds.note(&mut r);
    Ok(r)
}
