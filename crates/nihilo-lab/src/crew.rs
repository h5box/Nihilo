//! Many jobs, few processors.

use crate::kept::Keep;
use nihilo_ir::*;
use nihilo_native::session::give_up_with;
use nihilo_native::{At, Image, Moves, RunOptions, Session, SessionOptions, run_while};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

/// Nobody waits longer than this without a word.
const PATIENCE: Duration = Duration::from_secs(5);
/// So soon somebody hears that nobody waits any more.
const LOOK: Duration = Duration::from_millis(100);

/// The line to whoever waits for a long command.
pub struct Watch<'a> {
    /// Told now and then what is going on.
    pub progress: &'a mut dyn FnMut(&str),
    /// Set when nobody waits any more.
    pub cancel: &'a AtomicBool,
}

/// How far a long row of jobs is.
pub struct Clock {
    started: Instant,
    said: Instant,
    total: usize,
}

/// Nobody waits longer than this for the next word on how far it is, if anything was done.
const NEWS: Duration = Duration::from_secs(30);

impl Clock {
    pub fn new(total: usize) -> Clock {
        let now = Instant::now();
        Clock { started: now, said: now, total }
    }

    /// Whether it is time for a word, once `done` jobs are: at every `few`th, and when the
    /// last word is long ago.
    pub fn strikes(&mut self, done: usize, few: usize) -> bool {
        let due = done.is_multiple_of(few) || done == self.total || self.said.elapsed() >= NEWS;
        if due {
            self.said = Instant::now();
        }
        due
    }

    /// `, about 12 min left`, or nothing as long as nobody can tell.
    pub fn left(&self, done: usize) -> String {
        left(self.started.elapsed(), done, self.total, crowd(self.total)).map_or(String::new(), |t| format!(", about {t} left"))
    }
}

/// So many jobs run at a time.
fn crowd(jobs: usize) -> usize {
    thread::available_parallelism().map_or(1, usize::from).min(jobs)
}

/// What the rest of `total` jobs will take if they are like those that are `done`. Those of
/// the `crowd` under way are half done.
fn left(gone: Duration, done: usize, total: usize, crowd: usize) -> Option<String> {
    let rest = total.saturating_sub(done);
    if done < crowd || rest == 0 {
        return None;
    }
    let begun = crowd.min(rest) as f64 / 2.0;
    said(gone.as_secs_f64() * (rest as f64 - begun) / (done as f64 + begun))
}

/// Seconds that `jobs` will take if each is like one of the few that took `gone` together.
pub fn ahead(gone: Duration, few: usize, jobs: usize) -> f64 {
    let rounds = |n: usize| n.div_ceil(crowd(usize::MAX)) as f64;
    gone.as_secs_f64() * rounds(jobs) / rounds(few.max(1))
}

/// `, waiting for A since 12 min and 2 more` of those under way, each with the time that it has taken. The longest is named.
fn awaited(under_way: &[(usize, Duration)], name: impl Fn(usize) -> String) -> String {
    let Some((longest, since)) = under_way.iter().max_by_key(|(i, since)| (*since, std::cmp::Reverse(*i))) else { return String::new() };
    let since = said(since.as_secs_f64()).map_or(String::new(), |t| format!(" since {t}"));
    let more = if under_way.len() > 1 { format!(" and {} more", under_way.len() - 1) } else { String::new() };
    format!(", waiting for {}{since}{more}", name(*longest))
}

/// `12 min`, and nothing for what nobody has to be told.
pub fn said(seconds: f64) -> Option<String> {
    match seconds {
        ..10.0 => None,
        ..90.0 => Some(format!("{:.0} s", (seconds / 10.0).round() * 10.0)),
        ..5400.0 => Some(format!("{:.0} min", seconds / 60.0)),
        _ => Some(format!("{:.1} h", seconds / 3600.0)),
    }
}

impl Watch<'_> {
    pub fn say(&mut self, what: impl AsRef<str>) {
        (self.progress)(what.as_ref());
    }

    /// Says `what` goes on now, and as long as it does every few seconds for how long already, with what
    /// `far` says of how far it is.
    pub fn during<R: Send>(&mut self, what: &str, f: impl Fn() -> R + Sync, far: impl FnMut() -> String) -> Result<R, Diags> {
        self.during_within(what, f, far, PATIENCE)
    }

    fn during_within<R: Send>(
        &mut self,
        what: &str,
        f: impl Fn() -> R + Sync,
        mut far: impl FnMut() -> String,
        patience: Duration,
    ) -> Result<R, Diags> {
        self.say(what);
        let started = Instant::now();
        let meanwhile = |_: &[_]| Some(format!("{what}: {:.0} s so far{}", started.elapsed().as_secs_f64(), far()));
        let mut done = self.each_meanwhile(&[()], |()| f(), |_, _| None, patience, meanwhile)?;
        Ok(done.remove(0))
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
        self.each_meanwhile(jobs, f, news, PATIENCE, |_| None)
    }

    /// The same for jobs that may take long: when nothing was done for a while it says how many are and which one is waited for.
    pub fn each_named<J: Sync, R: Send>(
        &mut self,
        what: &str,
        jobs: &[J],
        name: impl Fn(&J) -> String,
        f: impl Fn(&J) -> R + Sync,
        mut news: impl FnMut(usize, &R) -> Option<String>,
    ) -> Result<Vec<R>, Diags> {
        let ready = Cell::new(0);
        let counted = |done: usize, r: &R| {
            ready.set(done);
            news(done, r)
        };
        let meanwhile =
            |on: &[(usize, Duration)]| Some(format!("{}/{} {what}{}", ready.get(), jobs.len(), awaited(on, |i| name(&jobs[i]))));
        self.each_meanwhile(jobs, f, counted, NEWS, meanwhile)
    }

    /// The same for jobs whose results are kept as each is done: whoever was interrupted goes on there.
    /// `name` tells what a job is among those of `keep`. After every `few`th there is a word, how
    /// many of `total` are done, for the first number that it gets, and how long the rest takes.
    pub fn each_kept<J: Sync, R: Send + Serialize + DeserializeOwned>(
        &mut self,
        jobs: &[J],
        keep: &Keep,
        name: impl Fn(&J) -> String,
        f: impl Fn(&J) -> Result<R, Diag> + Sync,
        few: usize,
        word: impl Fn(usize, usize) -> String,
    ) -> Result<Vec<Result<R, Diag>>, Diags> {
        let names: Vec<String> = jobs.iter().map(|j| keep.name(&name(j))).collect();
        let mut all: Vec<Option<Result<R, Diag>>> = names.iter().map(|n| keep.store.get(n).map(Ok)).collect();
        let left: Vec<usize> = (0..jobs.len()).filter(|i| all[*i].is_none()).collect();
        let known = jobs.len() - left.len();
        keep.count(known, jobs.len());
        let mut clock = Clock::new(left.len());
        let news = |n: usize, _: &_| clock.strikes(n, few).then(|| format!("{}{}", word(known + n, jobs.len()), clock.left(n)));
        let one = |i: &usize| {
            let r = f(&jobs[*i])?;
            keep.store.put(&names[*i], &r);
            Ok(r)
        };
        let done = self.each(&left, one, news)?;
        left.into_iter().zip(done).for_each(|(i, r)| all[i] = Some(r));
        Ok(all.into_iter().flatten().collect())
    }

    /// The same for a few long jobs: tells how far `what` is after each and while nothing is done for long.
    pub fn each_of_few<J: Sync, R: Send>(
        &mut self,
        what: &str,
        jobs: &[J],
        name: impl Fn(&J) -> String,
        f: impl Fn(&J) -> R + Sync,
    ) -> Result<Vec<R>, Diags> {
        self.each_of_few_within(what, jobs, name, f, NEWS)
    }

    fn each_of_few_within<J: Sync, R: Send>(
        &mut self,
        what: &str,
        jobs: &[J],
        name: impl Fn(&J) -> String,
        f: impl Fn(&J) -> R + Sync,
        patience: Duration,
    ) -> Result<Vec<R>, Diags> {
        let (started, total, ready) = (Instant::now(), jobs.len(), Cell::new(0));
        let news = |done: usize, _: &R| {
            ready.set(done);
            (done < total).then(|| format!("{what}: {done} of {total} runs"))
        };
        let meanwhile = |on: &[(usize, Duration)]| {
            let gone = started.elapsed().as_secs_f64();
            Some(format!("{what}: {} of {total} runs after {gone:.0} s{}", ready.get(), awaited(on, |i| name(&jobs[i]))))
        };
        self.each_meanwhile(jobs, f, news, patience, meanwhile)
    }

    /// The same; `meanwhile` is asked for a word whenever nothing was done for so long, and told which jobs are under way and since when.
    fn each_meanwhile<J: Sync, R: Send>(
        &mut self,
        jobs: &[J],
        f: impl Fn(&J) -> R + Sync,
        mut news: impl FnMut(usize, &R) -> Option<String>,
        patience: Duration,
        mut meanwhile: impl FnMut(&[(usize, Duration)]) -> Option<String>,
    ) -> Result<Vec<R>, Diags> {
        let next = AtomicUsize::new(0);
        let begun: Vec<OnceLock<Instant>> = jobs.iter().map(|_| OnceLock::new()).collect();
        let threads = crowd(jobs.len());
        let mut results: Vec<Option<R>> = jobs.iter().map(|_| None).collect();
        let (send, receive) = mpsc::channel();
        // A session that repeats what was said to it before looks at this one.
        let stop = Arc::new(AtomicBool::new(false));
        thread::scope(|s| {
            for _ in 0..threads {
                let (send, next, f, cancel, begun, stop) = (send.clone(), &next, &f, self.cancel, &begun, stop.clone());
                s.spawn(move || {
                    give_up_with(Some(stop));
                    while !cancel.load(Ordering::Relaxed) {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else { break };
                        begun[i].get_or_init(Instant::now);
                        // The receiver outlives this scope.
                        let _ = send.send((i, f(job)));
                    }
                });
            }
            drop(send);
            let (mut done, mut quiet) = (0, Instant::now());
            loop {
                stop.fetch_or(self.cancel.load(Ordering::Relaxed), Ordering::Relaxed);
                let text = match receive.recv_timeout(LOOK.min(patience)) {
                    Ok((i, r)) => {
                        (done, quiet) = (done + 1, Instant::now());
                        let text = news(done, &r);
                        results[i] = Some(r);
                        text
                    }
                    Err(RecvTimeoutError::Timeout) if quiet.elapsed() < patience => continue,
                    Err(RecvTimeoutError::Timeout) => {
                        quiet = Instant::now();
                        let on = begun.iter().zip(&results).enumerate().filter(|(_, (_, r))| r.is_none());
                        meanwhile(&on.filter_map(|(i, (since, _))| Some((i, since.get()?.elapsed()))).collect::<Vec<_>>())
                    }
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

pub fn interrupted() -> Diag {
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

/// The same with so much more at once.
pub fn hurry(s: &mut Session, pace: f64, more: f64) -> Result<(), Diag> {
    s.allow(AT_ONCE + more, PER_SECOND.max(TIMES * pace))
}

/// Runs scenarios side by side, each on devices of its own. `done` gets each as soon as it is over: the
/// others may be interrupted. An error is that of a simulation that broke down.
pub fn play(
    image: &Image,
    d: &Design,
    scenarios: &[&Scenario],
    fidelity: Fidelity,
    o: &RunOptions,
    done: impl Fn(usize, &SimReport) + Sync,
    w: &mut Watch,
) -> Result<Vec<Result<SimReport, Diag>>, Diags> {
    let long: Vec<_> = scenarios.iter().map(|sc| (sc.name.as_str(), sc.duration)).collect();
    let run = |i: usize, at: At| {
        let sc = scenarios[i];
        let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain })?;
        let r = run_while(&mut s, d, sc, o, &Moves::default(), at)?;
        done(i, &r);
        Ok(r)
    };
    side_by_side(&long, run, verdict, w)
}

/// What came of a run in a line: nobody has to wait for the last of forty to hear which promise the first one broke.
fn verdict(r: &SimReport) -> String {
    let word_for = if r.passed { "passed" } else { "failed" };
    word(word_for, r.host_seconds, &missed(r))
}

/// The promises that a run broke, and what its parts would not have forgiven.
pub fn missed(r: &SimReport) -> Vec<String> {
    let broken = r.checks.iter().filter(|c| !c.passed).map(|c| format!("`{}`, seen: {}", c.text, c.measured));
    let faults = r.nodes.iter().flat_map(|n| &n.log).filter(|l| l.fault).map(|l| format!("{}: {}", l.part, l.text));
    broken.chain(faults).collect()
}

/// So many reasons are told at once; the report has all.
const REASONS: usize = 4;

/// `failed after 3.2 s: ` and why. A part may say the same a thousand times: it is told once.
pub fn word(verdict: &str, host_seconds: f64, why: &[String]) -> String {
    let mut own: Vec<&str> = Vec::new();
    for x in why {
        if !own.contains(&x.as_str()) {
            own.push(x);
        }
    }
    let more = own.len().saturating_sub(REASONS);
    own.truncate(REASONS);
    let colon = if own.is_empty() { "" } else { ": " };
    let rest = if more > 0 { format!("; and {more} more") } else { String::new() };
    format!("{verdict} after {host_seconds:.1} s{colon}{}{rest}", own.join("; "))
}

/// Runs scenarios, each with its name and its seconds, side by side: `run` one by its number, and tell
/// where it is. Says what became of each and how far the others are, and ends all when nobody waits.
pub fn side_by_side<R: Send>(
    scenarios: &[(&str, f64)],
    run: impl Fn(usize, At) -> Result<R, Diag> + Sync,
    verdict: impl Fn(&R) -> String,
    w: &mut Watch,
) -> Result<Vec<Result<R, Diag>>, Diags> {
    // Where each one is, in simulated milliseconds.
    let reached: Vec<AtomicU64> = scenarios.iter().map(|_| AtomicU64::new(0)).collect();
    let cancel = w.cancel;
    let one = |i: &usize| {
        let r = run(*i, &|seconds| {
            reached[*i].store((seconds * 1000.0) as u64, Ordering::Relaxed);
            if cancel.load(Ordering::Relaxed) { Err(interrupted()) } else { Ok(()) }
        });
        (*i, r)
    };
    let news = |done, (i, r): &(usize, Result<R, Diag>)| {
        // It is over, and no longer under way.
        reached[*i].store(0, Ordering::Relaxed);
        let said = match r {
            Ok(r) => verdict(r),
            Err(_) if cancel.load(Ordering::Relaxed) => return None,
            Err(e) => format!("broke down: {}", e.message),
        };
        Some(format!("{done}/{}: {} {said}", scenarios.len(), scenarios[*i].0))
    };
    let under_way = |_: &[_]| {
        let all = scenarios.iter().zip(&reached).map(|(sc, at)| (sc, at.load(Ordering::Relaxed) as f64 / 1000.0));
        let words: Vec<String> = all.filter(|(_, at)| *at > 0.0).map(|((name, of), at)| format!("{name} {at:.1} of {of:.1} s")).collect();
        (!words.is_empty()).then(|| words.join(", "))
    };
    let done = w.each_meanwhile(&(0..scenarios.len()).collect::<Vec<_>>(), one, news, PATIENCE, under_way)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(interrupted().into());
    }
    Ok(done.into_iter().map(|(_, r)| r).collect())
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

    /// Each run is told as soon as it is over: with what it broke, also when it was the simulation that broke down.
    #[test]
    fn each_verdict_is_told_with_its_reasons() {
        let mut said = Vec::new();
        let mut progress = |s: &str| said.push(s.to_string());
        let mut w = Watch { progress: &mut progress, cancel: &AtomicBool::new(false) };
        // The later ones are over first.
        let run = |i: usize, _: At| {
            thread::sleep(Duration::from_millis([400, 0, 200][i]));
            if i == 1 { Err(Diag::error("S020", "no solution")) } else { Ok(i) }
        };
        let judged = |i: &usize| match i {
            0 => word("passed", 0.4, &[]),
            _ => word("failed", 61.23, &["`expect volts V3V3 3V..`, seen: 2.1V", "u: too hot", "u: too hot"].map(String::from)),
        };
        let all = side_by_side(&[("good", 1.0), ("wild", 1.0), ("bad", 1.0)], run, judged, &mut w).unwrap();
        assert_eq!(all.iter().map(Result::is_ok).collect::<Vec<_>>(), [true, false, true]);
        said.sort();
        let words = [
            "bad failed after 61.2 s: `expect volts V3V3 3V..`, seen: 2.1V; u: too hot",
            "good passed after 0.4 s",
            "wild broke down: no solution",
        ];
        for word in words {
            assert!(said.iter().any(|s| s.ends_with(word)), "{word}: {said:?}");
        }
        assert_eq!(said.len(), 3);
        let many: Vec<String> = (0..9).map(|n| format!("reason {n}")).collect();
        assert_eq!(word("failed", 1.0, &many), "failed after 1.0 s: reason 0; reason 1; reason 2; reason 3; and 5 more");
    }

    #[test]
    fn what_is_left() {
        let after = |seconds, done, total, crowd| left(Duration::from_secs(seconds), done, total, crowd);
        // Forty of 191 in four minutes, one at a time: 6 s each, and half of one is done.
        assert_eq!(after(243, 40, 191, 1).unwrap(), "15 min");
        // Eight at a time that take 100 s each: when the first is done, so are nearly all.
        assert_eq!(after(100, 1, 80, 8), None);
        assert_eq!(after(110, 8, 80, 8).unwrap(), "10 min");
        assert_eq!(after(7200, 20, 179, 4).unwrap(), "14.3 h");
        assert_eq!(after(60, 60, 100, 1).unwrap(), "40 s");
        // Nobody needs to know that it is over soon, or over.
        assert_eq!((after(60, 99, 100, 1), after(60, 100, 100, 1), after(0, 0, 0, 0)), (None, None, None));
    }

    #[test]
    fn what_goes_on_is_told_again_and_again() {
        let mut said = Vec::new();
        let mut progress = |s: &str| said.push(s.to_string());
        let mut w = Watch { progress: &mut progress, cancel: &AtomicBool::new(false) };
        let slow = || {
            thread::sleep(Duration::from_millis(200));
            7
        };
        assert_eq!(w.during_within("cooking", slow, || ", 3 pots".into(), Duration::from_millis(20)).unwrap(), 7);
        assert!(said.len() > 2, "{said:?}");
        assert_eq!((said[0].as_str(), said[1].as_str()), ("cooking", "cooking: 0 s so far, 3 pots"));
    }

    #[test]
    fn a_long_job_gives_signs_of_life() {
        let mut said = Vec::new();
        let mut progress = |s: &str| said.push(s.to_string());
        let mut w = Watch { progress: &mut progress, cancel: &AtomicBool::new(false) };
        let slow = |_: &i32| thread::sleep(Duration::from_millis(200));
        let mut asked = 0;
        let meanwhile = |_: &[_]| {
            asked += 1;
            (asked == 2).then(|| "still at it".to_string())
        };
        w.each_meanwhile(&[1], slow, |_, _| Some("done".into()), Duration::from_millis(20), meanwhile).unwrap();
        assert_eq!(said, ["still at it", "done"]);
        assert!(asked >= 3, "{asked}");
    }

    /// Whoever starts something long hears how far it is, also while the first run goes on.
    #[test]
    fn a_word_while_it_lasts() {
        let mut said = Vec::new();
        let mut progress = |s: &str| said.push(s.to_string());
        let mut w = Watch { progress: &mut progress, cancel: &AtomicBool::new(false) };
        let slow = |ms: &u64| thread::sleep(Duration::from_millis(*ms));
        let name = |ms: &u64| if *ms == 200 { "short".into() } else { "hour".into() };
        w.each_of_few_within("the device alone", &[200, 1500], name, slow, Duration::from_millis(400)).unwrap();
        w.each_of_few("one", &[0], name, slow).unwrap();
        assert!(said.contains(&"the device alone: 1 of 2 runs".to_string()), "{said:?}");
        let waits = |s: &String| s.starts_with("the device alone: 1 of 2 runs after ") && s.ends_with(" s, waiting for hour");
        assert!(said.iter().any(waits), "{said:?}");
        assert!(!said.iter().any(|s| s.starts_with("one")), "{said:?}");
    }

    #[test]
    fn who_is_waited_for_is_named() {
        let after = |all: &[(usize, u64)]| all.iter().map(|(i, s)| (*i, Duration::from_secs(*s))).collect::<Vec<_>>();
        let name = |i: usize| ["a spark", "ripple of 1MHz", "a cut"][i].to_string();
        assert_eq!(awaited(&[], name), "");
        assert_eq!(awaited(&after(&[(2, 3)]), name), ", waiting for a cut");
        assert_eq!(awaited(&after(&[(0, 5), (1, 740), (2, 3)]), name), ", waiting for ripple of 1MHz since 12 min and 2 more");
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
