//! Many jobs, few processors.

use nihilo_ir::*;
use nihilo_native::{Image, RunOptions, Session, SessionOptions, run_scenario};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

/// The line to whoever waits for a long command.
pub struct Watch<'a> {
    /// Told now and then what is going on.
    pub progress: &'a mut dyn FnMut(&str),
    /// Set when nobody waits any more.
    pub cancel: &'a AtomicBool,
}

impl Watch<'_> {
    pub fn say(&mut self, what: impl AsRef<str>) {
        (self.progress)(what.as_ref());
    }

    /// Applies `f` to all jobs, as many at a time as there are processors. The
    /// results come in the order of the jobs. `news` hears of each as it is done,
    /// and how many are.
    pub fn each<J: Sync, R: Send>(
        &mut self,
        jobs: &[J],
        f: impl Fn(&J) -> R + Sync,
        mut news: impl FnMut(usize, &R) -> Option<String>,
    ) -> Result<Vec<R>, Diags> {
        let next = AtomicUsize::new(0);
        let threads = thread::available_parallelism().map_or(1, usize::from).min(jobs.len());
        let mut results: Vec<Option<R>> = jobs.iter().map(|_| None).collect();
        let (send, receive) = mpsc::channel();
        thread::scope(|s| {
            for _ in 0..threads {
                let (send, next, f, cancel) = (send.clone(), &next, &f, self.cancel);
                s.spawn(move || {
                    while !cancel.load(Ordering::Relaxed) {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else { break };
                        // The receiver outlives this scope.
                        let _ = send.send((i, f(job)));
                    }
                });
            }
            drop(send);
            for (done, (i, r)) in receive.iter().enumerate() {
                if let Some(text) = news(done + 1, &r) {
                    (self.progress)(&text);
                }
                results[i] = Some(r);
            }
        });
        let all: Option<Vec<R>> = results.into_iter().collect();
        all.ok_or_else(|| Diag::error("T011", "interrupted").into())
    }
}

/// Runs scenarios side by side, each on devices of its own.
pub fn simulate(
    image: &Image,
    d: &Design,
    scenarios: &[&Scenario],
    fidelity: Fidelity,
    o: &RunOptions,
    w: &mut Watch,
) -> Result<Vec<SimReport>, Diags> {
    let run = |sc: &&Scenario| {
        let options = SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain };
        run_scenario(&mut Session::start(image, d, &options)?, d, sc, o)
    };
    let news = |done, r: &Result<SimReport, Diag>| {
        let r = r.as_ref().ok()?;
        let verdict = if r.passed { "passed" } else { "failed" };
        Some(format!("{done}/{}: {} {verdict}", scenarios.len(), r.scenario))
    };
    let mut reports = Vec::new();
    let mut diags = Diags::default();
    for r in w.each(scenarios, run, news)? {
        match r {
            Ok(r) => reports.push(r),
            Err(d) => diags.push(d),
        }
    }
    if diags.0.is_empty() { Ok(reports) } else { Err(diags) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_in_the_order_of_the_jobs() {
        let mut said = Vec::new();
        let mut progress = |s: &str| said.push(s.to_string());
        let cancel = AtomicBool::new(false);
        let mut w = Watch { progress: &mut progress, cancel: &cancel };
        let jobs: Vec<u64> = (0..40).collect();
        let slow_first = |j: &u64| {
            thread::sleep(std::time::Duration::from_millis(40 - j));
            j * j
        };
        let done = w.each(&jobs, slow_first, |n, _| Some(format!("{n}"))).unwrap();
        assert_eq!(done, jobs.iter().map(|j| j * j).collect::<Vec<_>>());
        assert_eq!(said, (1..=40).map(|n| n.to_string()).collect::<Vec<_>>());
    }

    #[test]
    fn nobody_waits_any_more() {
        let cancel = AtomicBool::new(false);
        let mut w = Watch { progress: &mut |_| {}, cancel: &cancel };
        let stop = |j: &i32| cancel.fetch_or(*j == 3, Ordering::Relaxed);
        let done = w.each(&(0..1000).collect::<Vec<_>>(), stop, |_, _| None);
        assert_eq!(done.unwrap_err().0[0].code, "T011");
        cancel.store(false, Ordering::Relaxed);
        let mut w = Watch { progress: &mut |_| {}, cancel: &cancel };
        assert!(w.each(&[] as &[i32], |j| *j, |_, _| None).unwrap().is_empty());
    }
}
