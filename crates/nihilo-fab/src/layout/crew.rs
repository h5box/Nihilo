//! Several attempts at the same time, and a word now and then to whoever waits for them.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

/// After so long without a word somebody thinks that the program hangs.
const SILENT: Duration = Duration::from_secs(10);

pub struct Crew<'a> {
    threads: usize,
    say: Option<&'a mut dyn FnMut(&str)>,
    begun: Instant,
    said: Instant,
    silent: Duration,
}

impl<'a> Crew<'a> {
    pub fn new(threads: usize, say: &'a mut dyn FnMut(&str)) -> Crew<'a> {
        Crew { threads, say: Some(say), begun: Instant::now(), said: Instant::now(), silent: SILENT }
    }

    pub fn quiet(threads: usize) -> Crew<'static> {
        Crew { threads, say: None, begun: Instant::now(), said: Instant::now(), silent: SILENT }
    }

    pub fn say(&mut self, what: &str) {
        self.said = Instant::now();
        if let Some(say) = &mut self.say {
            say(what);
        }
    }

    /// Calls `f` with all numbers below `count` and returns the results in that order. The number of
    /// threads and the clock change what is said and nothing else.
    pub fn all<T: Send>(&mut self, what: &str, count: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
        self.until(what, count, f, |_| false)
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
        let mut done: Vec<(usize, T)> = Vec::with_capacity(count);
        std::thread::scope(|s| {
            for _ in 0..self.threads.min(count) {
                let send = send.clone();
                s.spawn(|| {
                    let send = send;
                    while let Some(k) = Some(next.fetch_add(1, Ordering::Relaxed)).filter(|k| *k < last.load(Ordering::Relaxed)) {
                        let one = f(k);
                        if enough(&one) {
                            last.fetch_min(k, Ordering::Relaxed);
                        }
                        send.send((k, one)).expect("somebody waits until all are done");
                    }
                });
            }
            drop(send);
            loop {
                match finished.recv_timeout(self.silent.saturating_sub(self.said.elapsed())) {
                    Ok(one) => done.push(one),
                    Err(RecvTimeoutError::Timeout) => {
                        let gone = self.begun.elapsed().as_secs();
                        self.say(&format!("{what}: {} of {count} attempts done, {gone} s so far", done.len()));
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
        let mut say = |what: &str| heard.push(what.into());
        let mut crew = Crew { silent: Duration::from_millis(20), ..Crew::new(2, &mut say) };
        // The second takes longer than the silence that is allowed.
        crew.all("placing", 2, |k| std::thread::sleep(Duration::from_millis(300 * k as u64)));
        assert!(heard.iter().any(|h| h.starts_with("placing: 1 of 2 attempts done, ")), "{heard:?}");
    }
}
