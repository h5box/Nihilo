//! Several attempts at the same time, and a word now and then to whoever waits for them.

use super::Heard;
use nihilo_geom::share;
use nihilo_ir::Layout;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// After so long without a word somebody thinks that the program hangs.
const SILENT: Duration = Duration::from_secs(10);

/// How far each attempt is that somebody works at, by its number.
type News = Arc<Mutex<BTreeMap<usize, String>>>;

thread_local! {
    /// Where the attempt of this thread tells how far it is.
    static NEWS: RefCell<Option<(News, usize)>> = const { RefCell::new(None) };
}

/// Tells how far this attempt is, for whoever waits. It changes nothing that comes out.
pub fn news(what: impl FnOnce() -> String) {
    NEWS.with_borrow(|n| {
        if let Some((news, k)) = n {
            news.lock().unwrap_or_else(PoisonError::into_inner).insert(*k, what());
        }
    });
}

/// The same for a thread that helps with the attempt of this one: calls `f` there with whoever waits here.
pub fn heard_by<T>(f: impl Fn(&(dyn Fn() + Sync)) -> T) -> T {
    let mine = NEWS.with_borrow(Clone::clone);
    f(&|| NEWS.set(mine.clone()))
}

pub struct Crew<'a> {
    threads: usize,
    hear: Option<&'a mut dyn FnMut(Heard)>,
    begun: Instant,
    said: Instant,
    silent: Duration,
}

impl<'a> Crew<'a> {
    pub fn new(threads: usize, hear: &'a mut dyn FnMut(Heard)) -> Crew<'a> {
        Crew { threads, hear: Some(hear), begun: Instant::now(), said: Instant::now(), silent: SILENT }
    }

    pub fn quiet(threads: usize) -> Crew<'static> {
        Crew { threads, hear: None, begun: Instant::now(), said: Instant::now(), silent: SILENT }
    }

    pub fn say(&mut self, what: &str) {
        self.said = Instant::now();
        if let Some(hear) = &mut self.hear {
            hear(Heard::Word(what));
        }
    }

    /// Shows the best board so far to whoever waits.
    pub fn show(&mut self, l: &Layout) {
        if let Some(hear) = &mut self.hear {
            hear(Heard::Board(l));
        }
    }

    /// Calls `f` with all numbers below `count` and returns the results in that order. The number of
    /// threads and the clock change what is said and nothing else.
    pub fn all<T: Send>(&mut self, what: &str, count: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
        self.until(what, count, f, |_| false)
    }

    /// A single piece of work that may take long.
    pub fn one<T: Send>(&mut self, what: &str, f: impl Fn() -> T + Sync) -> T {
        self.all(what, 1, |_| f()).pop().expect("one was made")
    }

    /// The same up to the first result in that order that is `enough`. What comes after it is not begun
    /// any more, or is thrown away: which one it is must not depend on who was quicker.
    pub fn until<T: Send>(
        &mut self,
        what: &str,
        count: usize,
        f: impl Fn(usize) -> T + Sync,
        enough: impl Fn(&T) -> bool + Sync,
    ) -> Vec<T> {
        let next = AtomicUsize::new(0);
        // Who is after this one is not needed.
        let last = AtomicUsize::new(count);
        let (send, finished) = channel();
        let told = News::default();
        let mut done: Vec<(usize, T)> = Vec::with_capacity(count);
        std::thread::scope(|s| {
            for _ in 0..self.threads.min(count) {
                let send = send.clone();
                s.spawn(|| {
                    let send = send;
                    let _held = share::busy();
                    while let Some(k) = Some(next.fetch_add(1, Ordering::Relaxed)).filter(|k| *k < last.load(Ordering::Relaxed)) {
                        NEWS.set(Some((told.clone(), k)));
                        let one = f(k);
                        NEWS.set(None);
                        told.lock().unwrap_or_else(PoisonError::into_inner).remove(&k);
                        if enough(&one) {
                            last.fetch_min(k, Ordering::Relaxed);
                        }
                        send.send((k, one)).expect("somebody waits until all are done");
                    }
                });
            }
            drop(send);
            // Whoever is left has the processors of those that are done.
            let _held = share::waiting();
            loop {
                match finished.recv_timeout(self.silent.saturating_sub(self.said.elapsed())) {
                    Ok(one) => done.push(one),
                    Err(RecvTimeoutError::Timeout) => {
                        let gone = self.begun.elapsed().as_secs();
                        // The first of those that are not done is told of: with several it says enough.
                        let first = told.lock().unwrap_or_else(PoisonError::into_inner).first_key_value().map(|(_, v)| format!("; {v}"));
                        let first = first.unwrap_or_default();
                        let many = if count == 1 { String::new() } else { format!("{} of {count} attempts done, ", done.len()) };
                        self.say(&format!("{what}: {many}{gone} s so far{first}"));
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        done.sort_by_key(|(k, _)| *k);
        let last = last.into_inner();
        done.retain(|(k, _)| *k <= last);
        done.into_iter().map(|(_, t)| t).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_in_order_whoever_made_them() {
        for threads in [1, 2, 7] {
            let mut crew = Crew::quiet(threads);
            assert_eq!(crew.all("", 20, |k| k * k), (0..20).map(|k| k * k).collect::<Vec<usize>>());
            assert!(crew.all("", 0, |k| k).is_empty());
        }
    }

    #[test]
    fn nobody_begins_what_is_not_needed() {
        for threads in [1, 2, 7] {
            let begun = AtomicUsize::new(0);
            let mut crew = Crew::quiet(threads);
            // The fourth is done long before the third, which is enough as well and comes first.
            let one = |k: usize| {
                begun.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(if k == 2 { 100 } else { 1 }));
                k
            };
            assert_eq!(crew.until("", 1000, one, |k| *k == 2 || *k == 3), [0, 1, 2], "{threads} threads");
            assert!(begun.into_inner() < 500);
        }
    }

    #[test]
    fn who_waits_long_hears_something() {
        let mut heard: Vec<String> = Vec::new();
        let mut say = |what: Heard| {
            if let Heard::Word(what) = what {
                heard.push(what.into());
            }
        };
        let mut crew = Crew { silent: Duration::from_millis(20), ..Crew::new(2, &mut say) };
        // The second takes longer than the silence that is allowed.
        crew.all("placing", 2, |k| std::thread::sleep(Duration::from_millis(300 * k as u64)));
        assert!(heard.iter().any(|h| h.starts_with("placing: 1 of 2 attempts done, ")), "{heard:?}");
    }

    #[test]
    fn who_waits_long_hears_how_far_it_is() {
        let mut heard: Vec<String> = Vec::new();
        let mut say = |what: Heard| {
            if let Heard::Word(what) = what {
                heard.push(what.into());
            }
        };
        let mut crew = Crew { silent: Duration::from_millis(20), ..Crew::new(2, &mut say) };
        let made = crew.all("laying", 2, |k| {
            news(|| format!("{} are missing", 7 + k));
            std::thread::sleep(Duration::from_millis(150 + 150 * k as u64));
            k
        });
        let alone = crew.one("checking", || {
            std::thread::sleep(Duration::from_millis(100));
            7
        });
        assert_eq!((made, alone), (vec![0, 1], 7));
        let has = |begin: &str, end: &str| heard.iter().any(|h| h.starts_with(begin) && h.ends_with(end));
        assert!(has("laying: 0 of 2 attempts done, ", " so far; 7 are missing"), "{heard:?}");
        assert!(has("laying: 1 of 2 attempts done, ", " so far; 8 are missing"), "{heard:?}");
        assert!(has("checking: 0 s so far", ""), "{heard:?}");
        // Nobody listens outside of an attempt.
        news(|| panic!("nobody asked"));
    }
}
