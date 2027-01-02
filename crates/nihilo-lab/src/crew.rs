//! Many jobs, few processors.

use crate::kept::{Keep, order};
use crate::times;
use nihilo_ir::*;
use nihilo_native::{At, Image, Moves, RunOptions, Session, SessionOptions, run_while};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// Nobody waits longer than this without a word.
const PATIENCE: Duration = Duration::from_secs(5);

/// The least time between two words on how far something is, in milliseconds. 0: every one is told.
static EVERY: AtomicU64 = AtomicU64::new(0);

/// From now on whoever waits hears of each piece of work where it begins and where it ends, and in between how far it is once in `every`: for a command
/// that writes into a file or to another program, where each line stays and somebody may pay for it. What nobody may miss is told at once all the same.
pub fn steps_every(every: Duration) {
    EVERY.store(every.as_millis() as u64, Ordering::Relaxed);
}

/// What is told of a job that is done.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// How far it all is. The next of these makes it old.
    Far(String),
    /// What somebody may be waiting for, such as that one has failed.
    Heard(String),
}

impl News {
    fn map(self, f: impl Fn(String) -> String) -> News {
        match self {
            News::Far(text) => News::Far(f(text)),
            News::Heard(text) => News::Heard(f(text)),
        }
    }
}

/// Which words of one piece of work are told.
struct Steps {
    every: Duration,
    began: Instant,
    said: Option<Instant>,
    /// What has not been told yet.
    held: Option<String>,
}

impl Steps {
    fn new(every: Duration, began: Instant) -> Steps {
        Steps { every, began, said: None, held: None }
    }

    fn says(&mut self, text: String, now: Instant) -> Option<String> {
        (self.said, self.held) = (Some(now), None);
        Some(text)
    }

    /// After a job: the first time at once.
    fn hears(&mut self, news: News, now: Instant) -> Option<String> {
        match news {
            News::Heard(text) => self.says(text, now),
            News::Far(text) if self.said.is_none_or(|said| now - said >= self.every) => self.says(text, now),
            News::Far(text) => {
                self.held = Some(text);
                None
            }
        }
    }

    /// While nothing is done for long. What was to be heard of when this work began has been said.
    fn waits(&mut self, text: String, now: Instant) -> Option<String> {
        if now - self.said.unwrap_or(self.began) >= self.every { self.says(text, now) } else { None }
    }

    /// Where it ends: how far it came.
    fn ends(self) -> Option<String> {
        self.held
    }
}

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

    /// `, about 12 min left`, or nothing as long as nobody can tell. If one of those `under` way takes far longer than what is done, the rest is
    /// no guess any more: then it says which.
    pub fn left(&self, done: usize, under: &UnderWay) -> String {
        rest(self.started.elapsed(), done, self.total, crowd(self.total), under)
    }
}

/// Jobs that are under way, by the names that people know, and for how long: the longest first.
#[derive(Default)]
pub struct UnderWay(Vec<(String, Duration)>);

impl UnderWay {
    /// So many are named.
    const NAMED: usize = 3;

    /// `` `hour` (12 min so far) and 2 more``, if there are any.
    fn words(&self) -> Option<String> {
        let some: Vec<String> =
            self.0.iter().take(Self::NAMED).map(|(name, long)| format!("`{name}` ({} so far)", lasted(*long))).collect();
        let more = self.0.len().saturating_sub(Self::NAMED);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        (!some.is_empty()).then(|| some.join(", ") + &more)
    }
}

/// How long something has lasted, also if that is short.
fn lasted(long: Duration) -> String {
    let s = long.as_secs_f64();
    said(s).filter(|_| s >= 90.0).unwrap_or_else(|| format!("{s:.0} s"))
}

/// A job is far behind when it takes so many times as long as the others did.
const BEHIND: f64 = 3.0;

fn rest(gone: Duration, done: usize, total: usize, crowd: usize, under: &UnderWay) -> String {
    let usual = gone.as_secs_f64() * crowd as f64 / done.max(1) as f64;
    match under.0.first() {
        Some((name, long)) if *long >= NEWS && long.as_secs_f64() > BEHIND * usual => {
            format!(", `{name}` is under way for {}", lasted(*long))
        }
        _ => left(gone, done, total, crowd).map_or(String::new(), |t| format!(", about {t} left")),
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
        times::turns_to(what.as_ref());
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
        let meanwhile = || Some(format!("{what}: {:.0} s so far{}", started.elapsed().as_secs_f64(), far()));
        let mut done = self.each_meanwhile(&[()], |()| f(), |_, _| None, patience, meanwhile)?;
        Ok(done.remove(0))
    }

    /// Does one thing that nobody has to be told of when it is short. When it is not, it is said now and then what is waited for.
    pub fn waits<R: Send>(&mut self, what: &str, f: impl FnOnce() -> R + Send) -> Result<R, Diags> {
        self.waits_within(what, f, NEWS)
    }

    fn waits_within<R: Send>(&mut self, what: &str, f: impl FnOnce() -> R + Send, patience: Duration) -> Result<R, Diags> {
        let started = Instant::now();
        let once = Mutex::new(Some(f));
        let one = |()| once.lock().ok().and_then(|mut f| f.take()).map(|f| f());
        let meanwhile = || Some(format!("{what}: {} so far", lasted(started.elapsed())));
        let done = self.each_meanwhile(&[()], |()| one(()), |_, _| None, patience, meanwhile)?;
        done.into_iter().flatten().next().ok_or_else(|| interrupted().into())
    }

    /// Applies `f` to all jobs, as many at a time as there are processors. The
    /// results come in the order of the jobs. `news` hears of each as it is done,
    /// and how many are.
    pub fn each<J: Sync, R: Send>(
        &mut self,
        jobs: &[J],
        f: impl Fn(&J) -> R + Sync,
        news: impl FnMut(usize, &R) -> Option<News>,
    ) -> Result<Vec<R>, Diags> {
        self.each_meanwhile(jobs, f, news, PATIENCE, || None)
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
        let news = |n: usize, _: &_| {
            clock.strikes(n, few).then(|| News::Far(format!("{}{}", word(known + n, jobs.len()), clock.left(n, &UnderWay::default()))))
        };
        let one = |i: &usize| {
            let r = f(&jobs[*i])?;
            keep.store.put(&names[*i], &r);
            Ok(r)
        };
        let done = self.each(&left, one, news)?;
        left.into_iter().zip(done).for_each(|(i, r)| all[i] = Some(r));
        Ok(all.into_iter().flatten().collect())
    }

    /// The same for a few long jobs: tells how far `what` is after each, and what is waited for while nothing is done for long.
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
        let total = jobs.len();
        let news = |done: usize, _: &R, _: &UnderWay| (done < total).then(|| News::Far(format!("{what}: {done} of {total} runs")));
        self.each_named_within(what, jobs, name, f, news, patience)
    }

    /// As [`Watch::each`] for jobs that may take very different times, such as what is done in a scenario. `name` is what whoever waits calls a
    /// job: when nothing was done for long it is said of `what` which are waited for. `news` gets those that are under way as well.
    pub fn each_named<J: Sync, R: Send>(
        &mut self,
        what: &str,
        jobs: &[J],
        name: impl Fn(&J) -> String,
        f: impl Fn(&J) -> R + Sync,
        news: impl FnMut(usize, &R, &UnderWay) -> Option<News>,
    ) -> Result<Vec<R>, Diags> {
        self.each_named_within(what, jobs, name, f, news, NEWS)
    }

    fn each_named_within<J: Sync, R: Send>(
        &mut self,
        what: &str,
        jobs: &[J],
        name: impl Fn(&J) -> String,
        f: impl Fn(&J) -> R + Sync,
        mut news: impl FnMut(usize, &R, &UnderWay) -> Option<News>,
        patience: Duration,
    ) -> Result<Vec<R>, Diags> {
        let (started, total, ready) = (Instant::now(), jobs.len(), Cell::new(0));
        // When each began, in milliseconds and one more; 0 is what is not under way.
        let begun: Vec<AtomicU64> = jobs.iter().map(|_| AtomicU64::new(0)).collect();
        let took: Vec<AtomicU64> = jobs.iter().map(|_| AtomicU64::new(0)).collect();
        let now = || started.elapsed().as_millis() as u64;
        let one = |i: &usize| {
            let at = now();
            begun[*i].store(at + 1, Ordering::Relaxed);
            let r = f(&jobs[*i]);
            begun[*i].store(0, Ordering::Relaxed);
            took[*i].store(now() - at, Ordering::Relaxed);
            r
        };
        let under_way = || {
            let mut all: Vec<(String, Duration)> = Vec::new();
            let mut since: Vec<(u64, usize)> = begun.iter().enumerate().map(|(i, at)| (at.load(Ordering::Relaxed), i)).collect();
            since.retain(|(at, _)| *at > 0);
            since.sort();
            for (at, i) in since {
                let name = name(&jobs[i]);
                if all.iter().all(|(n, _)| *n != name) {
                    all.push((name, Duration::from_millis((now() + 1).saturating_sub(at))));
                }
            }
            UnderWay(all)
        };
        let told = |done: usize, r: &R| {
            ready.set(done);
            news(done, r, &under_way())
        };
        let meanwhile = || {
            let far = format!("{what}: {} of {total} runs after {}", ready.get(), lasted(started.elapsed()));
            Some(under_way().words().map_or(far.clone(), |who| format!("{far}, waiting for {who}")))
        };
        let names: Vec<String> = jobs.iter().map(&name).collect();
        let done = self.in_turn(&order::queue(&names), one, told, patience, meanwhile);
        for (name, took) in names.iter().zip(&took) {
            let long = Duration::from_millis(took.load(Ordering::Relaxed));
            order::took(name, long);
            times::worked_on(|| name.clone(), long);
        }
        done
    }

    /// As [`Watch::each_meanwhile`] for the jobs with these numbers, which are all up to their count: they are begun as they stand there, and the results come
    /// in the order of their numbers.
    fn in_turn<R: Send>(
        &mut self,
        queue: &[usize],
        f: impl Fn(&usize) -> R + Sync,
        news: impl FnMut(usize, &R) -> Option<News>,
        patience: Duration,
        meanwhile: impl FnMut() -> Option<String>,
    ) -> Result<Vec<R>, Diags> {
        let done = self.each_meanwhile(queue, f, news, patience, meanwhile)?;
        let mut all: Vec<(usize, R)> = queue.iter().copied().zip(done).collect();
        all.sort_by_key(|(i, _)| *i);
        Ok(all.into_iter().map(|(_, r)| r).collect())
    }

    /// The same; `meanwhile` is asked for a word whenever nothing was done for so long.
    fn each_meanwhile<J: Sync, R: Send>(
        &mut self,
        jobs: &[J],
        f: impl Fn(&J) -> R + Sync,
        mut news: impl FnMut(usize, &R) -> Option<News>,
        patience: Duration,
        mut meanwhile: impl FnMut() -> Option<String>,
    ) -> Result<Vec<R>, Diags> {
        let next = AtomicUsize::new(0);
        let threads = crowd(jobs.len());
        let mut results: Vec<Option<R>> = jobs.iter().map(|_| None).collect();
        let (send, receive) = mpsc::channel();
        let mut steps = Steps::new(Duration::from_millis(EVERY.load(Ordering::Relaxed)), Instant::now());
        thread::scope(|s| {
            for _ in 0..threads {
                let (send, next, f, cancel) = (send.clone(), &next, &f, self.cancel);
                s.spawn(move || {
                    while !cancel.load(Ordering::Relaxed) {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else { break };
                        let begun = Instant::now();
                        let r = f(job);
                        times::worked(begun.elapsed());
                        // The receiver outlives this scope.
                        let _ = send.send((i, r));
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
                        text.and_then(|news| steps.hears(news, Instant::now()))
                    }
                    Err(RecvTimeoutError::Timeout) => meanwhile().and_then(|text| steps.waits(text, Instant::now())),
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if let Some(text) = text {
                    (self.progress)(&text);
                }
            }
            if let Some(text) = steps.ends() {
                (self.progress)(&text);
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
fn verdict(r: &SimReport) -> News {
    let word_for = if r.passed { "passed" } else { "failed" };
    let text = word(word_for, r.host_seconds, &missed(r));
    if r.passed { News::Far(text) } else { News::Heard(text) }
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
    verdict: impl Fn(&R) -> News,
    w: &mut Watch,
) -> Result<Vec<Result<R, Diag>>, Diags> {
    // Where each one is, in simulated milliseconds.
    let reached: Vec<AtomicU64> = scenarios.iter().map(|_| AtomicU64::new(0)).collect();
    let cancel = w.cancel;
    let one = |i: &usize| {
        let begun = Instant::now();
        let r = run(*i, &|seconds| {
            reached[*i].store((seconds * 1000.0) as u64, Ordering::Relaxed);
            if cancel.load(Ordering::Relaxed) { Err(interrupted()) } else { Ok(()) }
        });
        times::worked_on(|| scenarios[*i].0.to_string(), begun.elapsed());
        (*i, r, begun.elapsed())
    };
    let news = |done, (i, r, _): &(usize, Result<R, Diag>, Duration)| {
        // It is over, and no longer under way.
        reached[*i].store(0, Ordering::Relaxed);
        let said = match r {
            Ok(r) => verdict(r),
            Err(_) if cancel.load(Ordering::Relaxed) => return None,
            Err(e) => News::Heard(format!("broke down: {}", e.message)),
        };
        Some(said.map(|said| format!("{done}/{}: {} {said}", scenarios.len(), scenarios[*i].0)))
    };
    let under_way = || {
        let all = scenarios.iter().zip(&reached).map(|(sc, at)| (sc, at.load(Ordering::Relaxed) as f64 / 1000.0));
        let words: Vec<String> = all.filter(|(_, at)| *at > 0.0).map(|((name, of), at)| format!("{name} {at:.1} of {of:.1} s")).collect();
        (!words.is_empty()).then(|| words.join(", "))
    };
    let names: Vec<String> = scenarios.iter().map(|(name, _)| name.to_string()).collect();
    let done = w.in_turn(&order::queue(&names), one, news, PATIENCE, under_way)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(interrupted().into());
    }
    done.iter().for_each(|(i, _, long)| order::took(&names[*i], *long));
    Ok(done.into_iter().map(|(_, r, _)| r).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What failed the last time is begun first, then what nobody knows yet and what was near to a limit, then the longest; and the results come as
    /// if nobody had turned them.
    #[test]
    fn what_failed_the_last_time_goes_first() {
        let dir = std::env::temp_dir().join(format!("nihilo-order-{}", std::process::id()));
        let jobs = ["a", "b", "c", "d", "e", "long", "new"];
        let play = |jobs: &[&str]| {
            let begun = std::sync::Mutex::new(Vec::new());
            let (mut quiet, cancel) = (|_: &str| {}, AtomicBool::new(false));
            let mut w = Watch { progress: &mut quiet, cancel: &cancel };
            let one = |job: &&str| {
                begun.lock().unwrap().push(job.to_string());
                // Longer than what counts as an answer that was there.
                thread::sleep(Duration::from_millis(if *job == "long" { 400 } else { 120 }));
                job.to_string()
            };
            let done = w.each_named("letters", jobs, |j| j.to_string(), one, |_, _, _| None).unwrap();
            assert_eq!(done, jobs);
            begun.into_inner().unwrap()
        };
        let of = |device: &str| order::Order::of(&dir, &["letters", device]);
        {
            let _order = of("lamp");
            play(&jobs[..6]);
            order::judged("d", true, 1.5);
            order::judged("b", false, 0.95);
            order::judged("c", false, 0.2);
        }
        {
            let _order = of("lamp");
            assert_eq!(order::queue(&jobs.map(String::from))[..4], [3, 6, 1, 5]);
            assert_eq!(play(&jobs)[0], "d");
            // Another device has another past, and this one goes on after it.
            {
                let _other = of("clock");
                assert_eq!(order::queue(&jobs.map(String::from)), [0, 1, 2, 3, 4, 5, 6]);
            }
            assert_eq!(order::queue(&jobs.map(String::from))[0], 3);
        }
        assert_eq!(order::queue(&jobs.map(String::from)), [0, 1, 2, 3, 4, 5, 6]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
        let done = w.each(&jobs, slow_first, |n, _| Some(News::Far(format!("{n}")))).unwrap();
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
            0 => News::Far(word("passed", 0.4, &[])),
            _ => {
                News::Heard(word("failed", 61.23, &["`expect volts V3V3 3V..`, seen: 2.1V", "u: too hot", "u: too hot"].map(String::from)))
            }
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

    /// Where each line stays, a piece of work is told where it begins and where it ends, and once in so long in between. What has failed is told at once.
    #[test]
    fn few_words_where_nobody_watches() {
        let began = Instant::now();
        let told = |every: u64, jobs: &[(u64, News)]| {
            let mut steps = Steps::new(Duration::from_secs(every), began);
            let mut said: Vec<String> =
                jobs.iter().filter_map(|(at, news)| steps.hears(news.clone(), began + Duration::from_millis(*at))).collect();
            said.extend(steps.ends());
            said
        };
        let far = |ms: u64, n: usize| (1..=n).map(|i| (ms * i as u64, News::Far(format!("{i} of {n}")))).collect::<Vec<_>>();
        assert_eq!(told(10, &far(3, 64)), ["1 of 64", "64 of 64"]);
        assert_eq!(told(10, &far(1000, 25)), ["1 of 25", "11 of 25", "21 of 25", "25 of 25"]);
        // Whatever comes more seldom is told as it always was, and so is everything on a screen.
        assert_eq!(told(10, &far(12_000, 5)).len(), 5);
        assert_eq!(told(0, &far(3, 64)).len(), 64);
        assert_eq!(told(10, &far(3, 1)), ["1 of 1"]);
        assert!(told(10, &[]).is_empty());
        let mut some = far(3, 9);
        some[4].1 = News::Heard("5 of 9, `esd` has failed".into());
        assert_eq!(told(10, &some), ["1 of 9", "5 of 9, `esd` has failed", "9 of 9"]);
        // Signs of life in between, and none of them left over at the end.
        let mut steps = Steps::new(Duration::from_secs(10), began);
        let lives: Vec<u64> =
            (1..=7).map(|i| 5 * i).filter(|s| steps.waits("still".into(), began + Duration::from_secs(*s)).is_some()).collect();
        assert_eq!((lives, steps.ends()), (vec![10, 20, 30], None));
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

    /// A single long thing is as good as many.
    #[test]
    fn one_long_wait_is_not_silent() {
        let (mut said, cancel) = (Vec::new(), AtomicBool::new(false));
        let mut w = Watch { progress: &mut |s| said.push(s.to_string()), cancel: &cancel };
        let mut count = 0;
        let slow = || {
            thread::sleep(Duration::from_millis(300));
            count += 1;
            count
        };
        assert_eq!(w.waits_within("baking", slow, Duration::from_millis(20)).unwrap(), 1);
        assert_eq!(w.waits("a glance", || 2).unwrap(), 2);
        assert!(!said.is_empty() && said.iter().all(|s| s == "baking: 0 s so far"), "{said:?}");
        cancel.store(true, Ordering::Relaxed);
        assert!(Watch { progress: &mut |_| {}, cancel: &cancel }.waits("nothing", || ()).is_err());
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
        let meanwhile = || {
            asked += 1;
            (asked == 2).then(|| "still at it".to_string())
        };
        w.each_meanwhile(&[1], slow, |_, _| Some(News::Far("done".into())), Duration::from_millis(20), meanwhile).unwrap();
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
        w.each_of_few_within("the device alone", &[200, 1500], |ms| format!("for {ms}"), slow, Duration::from_millis(400)).unwrap();
        w.each_of_few("one", &[0], |_| "it".into(), slow).unwrap();
        assert!(said.contains(&"the device alone: 1 of 2 runs".to_string()), "{said:?}");
        assert!(
            said.iter().any(|s| s.starts_with("the device alone: 1 of 2 runs after ") && s.contains(", waiting for `for 1500` (")),
            "{said:?}"
        );
        assert!(!said.iter().any(|s| s.starts_with("one")), "{said:?}");
    }

    /// One scenario of an hour among attacks of seconds: how long the others took says nothing of the rest.
    #[test]
    fn one_that_is_far_behind_is_named_instead_of_a_guess() {
        let since = |all: &[(&str, u64)]| UnderWay(all.iter().map(|(n, s)| (n.to_string(), Duration::from_secs(*s))).collect());
        // Four at a time, 100 in 250 s: 10 s each.
        let after = |under: &UnderWay| rest(Duration::from_secs(250), 100, 1000, 4, under);
        assert_eq!(after(&since(&[("short of VDD", 29), ("cut", 3)])), ", about 37 min left");
        assert_eq!(after(&since(&[("hour", 240), ("cut", 3)])), ", `hour` is under way for 4 min");
        assert_eq!(after(&UnderWay::default()), ", about 37 min left");
        let many = since(&[("a", 700), ("b", 80), ("c", 7), ("d", 1), ("e", 0)]);
        assert_eq!(many.words().unwrap(), "`a` (12 min so far), `b` (80 s so far), `c` (7 s so far) and 2 more");
        assert_eq!(since(&[]).words(), None);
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
