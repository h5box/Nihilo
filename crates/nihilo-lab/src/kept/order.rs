//! Which of many jobs go first: what failed the last time, then what came nearest to a limit, then what took longest. So a bad board says so
//! after minutes, and at the end three processors do not wait for the one with the longest job.
//!
//! The last time may have been another version of the device and another program. It decides only when something is heard: results come in the
//! order of the jobs, whichever was first.

use super::{Kept, name};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::Path;
use std::time::Duration;

/// What is known of a job by its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Weight {
    failed: bool,
    /// How far it went towards a limit: 1 is there.
    near: f64,
    seconds: f64,
}

/// A job that is over sooner than this had its answers already, and says nothing of how long it takes without.
const ANSWERED: Duration = Duration::from_millis(50);

struct Known {
    store: Kept,
    under: String,
    jobs: BTreeMap<String, Weight>,
    /// What was told since.
    told: bool,
}

thread_local! {
    /// Of the device that this thread judges: a job is given out by the thread that judges.
    static KNOWN: RefCell<Option<Known>> = const { RefCell::new(None) };
}

/// As long as this is there, the jobs that this thread gives out go in the order of the last time, and what they come to is noted for the next.
#[must_use]
pub struct Order {
    before: Option<Known>,
    /// It belongs to the thread that made it.
    here: PhantomData<*const ()>,
}

impl Order {
    /// `of` names the device, and what is done to it. `build` is where its results lie.
    pub fn of(build: &Path, of: &[&str]) -> Order {
        // Whichever program it was: a changed one meets the same device.
        let (store, under) = (Kept::made_by(build, "order", "1"), name(of));
        let jobs = store.get(&under).unwrap_or_default();
        Order { before: KNOWN.replace(Some(Known { store, under, jobs, told: false })), here: PhantomData }
    }
}

impl Drop for Order {
    fn drop(&mut self) {
        if let Some(k) = KNOWN.replace(self.before.take()).filter(|k| k.told) {
            k.store.put(&k.under, &k.jobs);
        }
    }
}

/// In which order the jobs with these names are begun.
pub(crate) fn queue(names: &[String]) -> Vec<usize> {
    let mut all: Vec<usize> = (0..names.len()).collect();
    KNOWN.with_borrow(|known| {
        let Some(known) = known.as_ref().filter(|k| !k.jobs.is_empty()) else { return };
        // What nobody knows yet may be anything, and comes before what is known to be harmless.
        let weight = |i: &usize| known.jobs.get(&names[*i]).copied();
        let urgent = |i: &usize| weight(i).map_or((false, 1.0), |w| (w.failed, w.near));
        let seconds = |i: &usize| weight(i).map_or(f64::INFINITY, |w| w.seconds);
        all.sort_by(|a, b| {
            let ((failed_a, near_a), (failed_b, near_b)) = (urgent(a), urgent(b));
            failed_b.cmp(&failed_a).then(near(near_b).cmp(&near(near_a))).then(seconds(b).total_cmp(&seconds(a)))
        });
    });
    all
}

/// Whether something was near to its limit: all that was not is alike, and the longest of it goes first.
fn near(share: f64) -> bool {
    share >= NEAR
}
const NEAR: f64 = 0.9;

pub(crate) fn took(name: &str, long: Duration) {
    if long >= ANSWERED {
        note(name, |w| w.seconds = long.as_secs_f64());
    }
}

/// What came of a job: whether it failed, and how near to a limit it went, as a share of that.
pub fn judged(name: &str, failed: bool, near: f64) {
    note(name, |w| (w.failed, w.near) = (failed, near));
}

fn note(name: &str, change: impl Fn(&mut Weight)) {
    KNOWN.with_borrow_mut(|known| {
        if let Some(k) = known {
            change(k.jobs.entry(name.to_string()).or_default());
            k.told = true;
        }
    });
}
