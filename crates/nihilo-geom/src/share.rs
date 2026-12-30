//! Work that is cut into pieces for the processors that have nothing to do. How many there are changes the time it takes and nothing else.

use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::ScopedJoinHandle;
use std::time::Duration;

/// Processors without work. Whoever asks is at work, so with one of them there is nobody else.
fn idle() -> &'static AtomicIsize {
    static IDLE: OnceLock<AtomicIsize> = OnceLock::new();
    IDLE.get_or_init(|| AtomicIsize::new(std::thread::available_parallelism().map_or(1, NonZero::get) as isize - 1))
}

/// Something about how many are idle that holds until this is dropped.
pub struct Held(isize);

impl Drop for Held {
    fn drop(&mut self) {
        idle().fetch_sub(self.0, Ordering::Relaxed);
    }
}

/// One more thread works, whether there is a processor for it or not.
pub fn busy() -> Held {
    idle().fetch_sub(1, Ordering::Relaxed);
    Held(-1)
}

/// This thread does nothing but wait for others.
pub fn waiting() -> Held {
    idle().fetch_add(1, Ordering::Relaxed);
    Held(1)
}

/// A processor that has nothing to do, if there is one.
fn helper() -> Option<Held> {
    // Given back at once where there was none.
    let held = busy();
    (idle().load(Ordering::Relaxed) >= 0).then_some(held)
}

/// How often somebody looks whether a processor has become idle.
const LOOKS_EVERY: Duration = Duration::from_millis(50);

/// What a thread has come to, or why it could not.
fn joined<T>(thread: ScopedJoinHandle<'_, T>) -> T {
    thread.join().unwrap_or_else(|why| std::panic::resume_unwind(why))
}

/// Calls `f` with each of them and returns the results in their order. This thread works as well, so it may be called within itself.
/// Processors that become idle later help from then on: the last large piece of work would keep one busy and the others waiting.
pub fn each<A: Sync, B: Send>(all: &[A], f: impl Fn(&A) -> B + Sync) -> Vec<B> {
    let next = AtomicUsize::new(0);
    let left = || next.load(Ordering::Relaxed) < all.len();
    let work = || {
        let mut done = Vec::new();
        while let Some((i, one)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, all.get(i)?))) {
            done.push((i, f(one)));
        }
        done
    };
    let helping = |held: Held| {
        let _held = held;
        work()
    };
    let mut done = std::thread::scope(|s| {
        let helpers: Vec<_> = (1..all.len()).map_while(|_| helper()).map(|held| s.spawn(|| helping(held))).collect();
        let later = (helpers.len() + 1 < all.len()).then(|| {
            s.spawn(|| {
                let mut helpers = Vec::new();
                while left() {
                    match helper() {
                        Some(held) => helpers.push(s.spawn(|| helping(held))),
                        None => std::thread::park_timeout(LOOKS_EVERY),
                    }
                }
                helpers
            })
        });
        let mut done = work();
        let _held = waiting();
        let later = later.map(|l| {
            l.thread().unpark();
            joined(l)
        });
        helpers.into_iter().chain(later.into_iter().flatten()).for_each(|h| done.extend(joined(h)));
        done
    });
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, b)| b).collect()
}

/// Two different things at the same time.
pub fn both<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B) -> (A, B) {
    let Some(held) = helper() else { return (a(), b()) };
    std::thread::scope(|s| {
        let a = s.spawn(move || {
            let _held = held;
            a()
        });
        let b = b();
        (joined(a), b)
    })
}

/// `first`, and `then` as well if that is `wanted` by what came of it. As soon as a processor is idle `then` is begun beforehand. It hears by
/// its flag when nobody wants it any more, and may return whatever it has.
pub fn ahead<A, B: Send>(
    first: impl FnOnce() -> A,
    wanted: impl FnOnce(&A) -> bool,
    then: impl Fn(&Arc<AtomicBool>) -> B + Sync,
) -> (A, Option<B>) {
    let (stop, taken) = (Arc::new(AtomicBool::new(false)), AtomicBool::new(false));
    // Whoever is first does it, and nobody else.
    let mine = || !taken.swap(true, Ordering::Relaxed);
    std::thread::scope(|s| {
        let beforehand = s.spawn(|| {
            while !taken.load(Ordering::Relaxed) {
                if let Some(_held) = helper() {
                    return mine().then(|| then(&stop));
                }
                std::thread::park_timeout(LOOKS_EVERY);
            }
            None
        });
        let a = first();
        let wanted = wanted(&a);
        stop.store(!wanted, Ordering::Relaxed);
        let own = mine().then(|| wanted.then(|| then(&stop))).flatten();
        beforehand.thread().unpark();
        let _held = waiting();
        let other = joined(beforehand);
        (a, own.or(other).filter(|_| wanted))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn in_their_order_also_within_each_other() {
        let all: Vec<usize> = (0..40).collect();
        let sums = each(&all, |a| each(&all[..*a], |b| a * b).into_iter().sum::<usize>());
        let right: Vec<usize> = all.iter().map(|a| (0..*a).map(|b| a * b).sum()).collect();
        assert_eq!(sums, right);
        assert!(each(&[] as &[u8], |x| *x).is_empty());
        assert_eq!(both(|| 1, || "two"), (1, "two"));
    }

    /// All processors are busy when the work begins, and idle soon after.
    #[test]
    fn who_becomes_idle_helps() {
        let taken = Mutex::new((0..64).map(|_| busy()).collect::<Vec<_>>());
        let begun = AtomicUsize::new(0);
        let both = each(&[0, 1], |k| {
            if begun.fetch_add(1, Ordering::Relaxed) == 1 {
                return *k;
            }
            taken.lock().unwrap().clear();
            // The other one is only done meanwhile if somebody else does it.
            for _ in 0..400 {
                if begun.load(Ordering::Relaxed) == 2 {
                    return *k;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            panic!("nobody has helped");
        });
        assert_eq!(both, [0, 1]);
    }

    #[test]
    fn what_was_begun_beforehand_counts_only_if_it_is_wanted() {
        for wanted in [false, true] {
            for pause in [0, 120] {
                let first = || std::thread::sleep(Duration::from_millis(pause));
                // It would never end by itself if nobody told it.
                let then = |stop: &Arc<AtomicBool>| {
                    while !wanted && !stop.load(Ordering::Relaxed) {
                        std::thread::yield_now();
                    }
                    7
                };
                assert_eq!(ahead(first, |()| wanted, then), ((), wanted.then_some(7)));
            }
        }
    }

    #[test]
    fn who_has_worked_is_idle_again() {
        let before = idle().load(Ordering::Relaxed);
        each(&[1, 2, 3], |x| x + 1);
        let held = [busy(), busy()];
        drop(waiting());
        drop(held);
        // Other tests may work at the same time, but nobody is lost.
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(idle().load(Ordering::Relaxed) >= before.min(0));
    }
}
