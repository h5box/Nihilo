//! Where the time of a long command goes: what it was busy with, how many processors had work meanwhile, and which jobs took most of it.
//!
//! Nothing that is reported of a device may hang on a clock, so this goes to whoever waits and into no result.

use crate::crew::said;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// The variable of the environment that asks for it.
pub const TIMES: &str = "NIHILO_TIMES";

/// So many pieces of work are told, and of each so many jobs.
const PIECES: usize = 30;
const JOBS: usize = 4;
/// Shorter ones are counted together.
const SHORT: Duration = Duration::from_secs(1);

static LEDGER: Mutex<Option<Ledger>> = Mutex::new(None);

struct Ledger {
    began: Instant,
    pieces: Vec<Piece>,
}

/// From one word to whoever waits to the next.
struct Piece {
    what: String,
    began: Instant,
    jobs: usize,
    worked: Duration,
    by_name: BTreeMap<String, Duration>,
}

impl Piece {
    fn new(what: &str, began: Instant) -> Piece {
        Piece { what: what.into(), began, jobs: 0, worked: Duration::ZERO, by_name: BTreeMap::new() }
    }
}

fn ledger() -> MutexGuard<'static, Option<Ledger>> {
    LEDGER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A command begins. Its time is only looked at if [`TIMES`] is set.
pub fn begins() {
    let began = Instant::now();
    let asked = std::env::var_os(TIMES).is_some_and(|v| !v.is_empty());
    *ledger() = asked.then(|| Ledger { began, pieces: vec![Piece::new("before the first word", began)] });
}

/// From now on it is busy with this.
pub(crate) fn turns_to(what: &str) {
    if let Some(l) = &mut *ledger() {
        l.pieces.push(Piece::new(what, Instant::now()));
    }
}

/// A processor was busy with one job for so long.
pub(crate) fn worked(long: Duration) {
    if let Some(p) = ledger().as_mut().and_then(|l| l.pieces.last_mut()) {
        p.jobs += 1;
        p.worked += long;
    }
}

/// The same job by the name that people know. Some names are those of many jobs, as a fault at several moments is.
pub(crate) fn worked_on(name: impl FnOnce() -> String, long: Duration) {
    if let Some(p) = ledger().as_mut().and_then(|l| l.pieces.last_mut()) {
        *p.by_name.entry(name()).or_default() += long;
    }
}

/// What the command has been busy with since it began, the longest first. None if nobody has asked.
pub fn told() -> Option<String> {
    let now = Instant::now();
    let ledger = ledger();
    let l = ledger.as_ref()?;
    Some(table(l, now, thread::available_parallelism().map_or(1, usize::from)))
}

fn long(t: Duration) -> String {
    let s = t.as_secs_f64();
    said(s).unwrap_or_else(|| format!("{s:.1} s"))
}

fn table(l: &Ledger, now: Instant, processors: usize) -> String {
    let ends = l.pieces.iter().skip(1).map(|p| p.began).chain([now]);
    // What is said twice, such as the first word about each of several images, is one piece of work.
    let mut all: Vec<(Duration, Piece)> = Vec::new();
    for (p, end) in l.pieces.iter().zip(ends) {
        let place = all.iter().position(|(_, a)| a.what == p.what).unwrap_or_else(|| {
            all.push((Duration::ZERO, Piece::new(&p.what, p.began)));
            all.len() - 1
        });
        let (wall, a) = &mut all[place];
        *wall += end - p.began;
        a.jobs += p.jobs;
        a.worked += p.worked;
        p.by_name.iter().for_each(|(name, t)| *a.by_name.entry(name.clone()).or_default() += *t);
    }
    let whole = now - l.began;
    let busy = |worked: Duration, wall: Duration| worked.as_secs_f64() / wall.as_secs_f64().max(1e-9);
    let sum = all.iter().map(|(_, a)| a.worked).sum();
    let mut out = format!("where the time went: {}, and {:.1} of {processors} processors had a job\n", long(whole), busy(sum, whole));
    all.sort_by_key(|(wall, _)| std::cmp::Reverse(*wall));
    let told = all.iter().take(PIECES).take_while(|(wall, _)| *wall >= SHORT).count();
    for (wall, Piece { what, jobs, worked, by_name, .. }) in &all[..told] {
        let _ = write!(out, "{:>8}  {what}", long(*wall));
        if *jobs > 0 {
            let jobs = if *jobs == 1 { "1 job".into() } else { format!("{jobs} jobs") };
            let _ = write!(out, ": {jobs}, {:.1} at a time", busy(*worked, *wall));
        }
        let mut longest: Vec<(&String, &Duration)> = by_name.iter().collect();
        longest.sort_by_key(|(_, t)| std::cmp::Reverse(**t));
        let some: Vec<String> = longest.iter().take(JOBS).map(|(name, t)| format!("`{name}` {}", long(**t))).collect();
        if !some.is_empty() {
            let _ = write!(out, "; most for {}", some.join(", "));
        }
        out.push('\n');
    }
    let rest: Duration = all[told..].iter().map(|(wall, _)| *wall).sum();
    if rest >= SHORT {
        let _ = writeln!(out, "{:>8}  {} more", long(rest), all.len() - told);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_comes_first_and_idle_processors_are_seen() {
        let began = Instant::now();
        let at = |s: u64| began + Duration::from_secs(s);
        let piece = |what: &str, from: u64, jobs: &[(&str, u64)]| Piece {
            jobs: jobs.len(),
            worked: Duration::from_secs(jobs.iter().map(|j| j.1).sum()),
            by_name: jobs.iter().fold(BTreeMap::new(), |mut all, (name, s)| {
                *all.entry(name.to_string()).or_default() += Duration::from_secs(*s);
                all
            }),
            ..Piece::new(what, at(from))
        };
        let pieces = vec![
            piece("building", 0, &[]),
            piece("round 1", 20, &[("q1.G open", 100), ("q2.G open", 30), ("q1.G open", 60)]),
            piece("one slow run", 120, &[("hour", 1200)]),
            piece("building", 1320, &[]),
        ];
        let text = table(&Ledger { began, pieces }, at(1330), 4);
        assert_eq!(
            text,
            "where the time went: 22 min, and 1.0 of 4 processors had a job\n  \
             20 min  one slow run: 1 job, 1.0 at a time; most for `hour` 20 min\n   \
             2 min  round 1: 3 jobs, 1.9 at a time; most for `q1.G open` 3 min, `q2.G open` 30 s\n    \
             30 s  building\n"
        );
    }
}
