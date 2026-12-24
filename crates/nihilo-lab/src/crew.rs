//! Many jobs, few processors.

use nihilo_ir::*;
use nihilo_native::{Image, RunOptions, Seconds, Session, SessionOptions};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

/// Nobody waits longer than this without a word.
const PATIENCE: Duration = Duration::from_secs(5);
/// Simulated seconds after which a run looks whether anybody still waits for it.
const STRIDE: f64 = 0.25;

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
        news: impl FnMut(usize, &R) -> Option<String>,
    ) -> Result<Vec<R>, Diags> {
        self.each_meanwhile(jobs, f, news, PATIENCE, || None)
    }

    /// The same; `meanwhile` is asked for a word whenever nothing was done for so long.
    fn each_meanwhile<J: Sync, R: Send>(
        &mut self,
        jobs: &[J],
        f: impl Fn(&J) -> R + Sync,
        mut news: impl FnMut(usize, &R) -> Option<String>,
        patience: Duration,
        mut meanwhile: impl FnMut() -> Option<String>,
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
            let mut done = 0;
            loop {
                let text = match receive.recv_timeout(patience) {
                    Ok((i, r)) => {
                        done += 1;
                        let text = news(done, &r);
                        results[i] = Some(r);
                        text
                    }
                    Err(RecvTimeoutError::Timeout) => meanwhile(),
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if let Some(text) = text {
                    (self.progress)(&text);
                }
            }
        });
        let all: Option<Vec<R>> = results.into_iter().collect();
        all.ok_or_else(|| interrupted().into())
    }
}

fn interrupted() -> Diag {
    Diag::error("T011", "interrupted")
}

/// Work that a device may make which somebody broke, attacked or changed, in the unit of
/// [`Session::allow`]: so much at once, about ten seconds of a processor, and for each second
/// of its own so much, or so many times that of a sound one. A chip that starts again and
/// again draws its first picture all the time.
const AT_ONCE: f64 = 1e9;
const PER_SECOND: f64 = 5e8;
const TIMES: f64 = 10.0;
/// So much at once while a ripple is fed in, each period of which is work.
const RIPPLE: f64 = 2e10;

/// Nobody waits for a device that swings faster than that. `pace` is the
/// [pace](Session::pace) of a sound one.
pub fn mistrust(s: &mut Session, pace: f64, ripple: bool) -> Result<(), Diag> {
    s.allow(if ripple { RIPPLE } else { AT_ONCE }, PER_SECOND.max(TIMES * pace))
}

/// Runs scenarios side by side, each on devices of its own. An error is that of a
/// simulation that broke down.
pub fn play(
    image: &Image,
    d: &Design,
    scenarios: &[&Scenario],
    fidelity: Fidelity,
    o: &RunOptions,
    w: &mut Watch,
) -> Result<Vec<Result<SimReport, Diag>>, Diags> {
    // Where each one is, in simulated milliseconds.
    let reached: Vec<AtomicU64> = scenarios.iter().map(|_| AtomicU64::new(0)).collect();
    let cancel = w.cancel;
    let run = |i: &usize| {
        let sc = scenarios[*i];
        let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain })?;
        s.begin(d, sc, o)?;
        let (start, mut seconds) = (s.now(), Seconds::default());
        let strides = (sc.duration / STRIDE).ceil().max(1.0) as u64;
        for n in 1..=strides {
            if cancel.load(Ordering::Relaxed) {
                return Err(interrupted());
            }
            seconds.run_until(&mut s, start, if n == strides { sc.duration } else { n as f64 * STRIDE })?;
            reached[*i].store(((s.now() - start) * 1000.0) as u64, Ordering::Relaxed);
        }
        let mut r = s.finish()?;
        seconds.note(&mut r);
        Ok(r)
    };
    let news = |done, r: &Result<SimReport, Diag>| {
        let r = r.as_ref().ok()?;
        let verdict = if r.passed { "passed" } else { "failed" };
        Some(format!("{done}/{}: {} {verdict}", scenarios.len(), r.scenario))
    };
    let under_way = || {
        let all = scenarios.iter().zip(&reached).map(|(sc, at)| (sc, at.load(Ordering::Relaxed) as f64 / 1000.0));
        let some = all.filter(|(sc, at)| *at > 0.0 && *at < sc.duration - 0.001);
        let words: Vec<String> = some.map(|(sc, at)| format!("{} {at:.0} of {:.0} s", sc.name, sc.duration)).collect();
        (!words.is_empty()).then(|| words.join(", "))
    };
    let done = w.each_meanwhile(&(0..scenarios.len()).collect::<Vec<_>>(), run, news, PATIENCE, under_way)?;
    if cancel.load(Ordering::Relaxed) { Err(interrupted().into()) } else { Ok(done) }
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
    fn a_long_job_gives_signs_of_life() {
        let mut said = Vec::new();
        let mut progress = |s: &str| said.push(s.to_string());
        let mut w = Watch { progress: &mut progress, cancel: &AtomicBool::new(false) };
        let slow = |_: &i32| thread::sleep(Duration::from_millis(200));
        let mut asked = 0;
        let meanwhile = || {
            asked += 1;
            (asked == 2).then(|| "still at it".to_string())
        };
        w.each_meanwhile(&[1], slow, |_, _| Some("done".into()), Duration::from_millis(20), meanwhile).unwrap();
        assert_eq!(said, ["still at it", "done"]);
        assert!(asked >= 3, "{asked}");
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
