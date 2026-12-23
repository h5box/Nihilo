//! Places parts, routes connections, pours ground, puts letters where there is
//! room.

mod letters;
mod place;
mod pour;
mod route;

pub use route::route;

use nihilo_ir::{Design, Diags, Layout};
use place::{Found, Placer, Random};
use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutOptions {
    pub seed: u64,
    /// How many complete attempts to compare.
    pub effort: u32,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        LayoutOptions { seed: 1, effort: 8 }
    }
}

/// Fails only when the parts do not fit. Connections it cannot make are listed
/// in `unrouted`.
pub fn layout(d: &Design, o: &LayoutOptions) -> Result<Layout, Diags> {
    layout_on(d, o, std::thread::available_parallelism().map_or(1, NonZero::get))
}

/// The number of threads changes the time it takes and nothing else.
fn layout_on(d: &Design, o: &LayoutOptions, threads: usize) -> Result<Layout, Diags> {
    let placer = Placer::new(d)?;
    let effort = o.effort.max(1) as usize;
    let seed = |k: usize| Random::new(Random::new(o.seed).next() ^ k as u64).next();
    let mut first = side_by_side(threads, effort.div_ceil(2), |k| placer.search(seed(k)));
    if !first.iter().any(Found::is_right) {
        first = side_by_side(threads, first.len(), |k| placer.improve(&first[k], seed(k)));
    }
    if !first.iter().any(Found::is_right) {
        // The one that comes closest says what is wrong.
        let best = first.iter().min_by(|a, b| (a.clashes, a.missed).cmp(&(b.clashes, b.missed)).then(a.cost.total_cmp(&b.cost)));
        if let Some(why) = placer.excuse(best.expect("there is at least one attempt")) {
            return Err(why);
        }
    }
    let attempts = side_by_side(threads, first.len(), |k| Attempt::finish(d, &first[k], seed(k)));
    let mut best = Attempt::best(attempts.into_iter().flatten()).expect("one of them has no clashes");
    let rest = first.len()..effort;
    let from = &best.found;
    let again = side_by_side(threads, rest.len(), |k| {
        let k = rest.start + k;
        Attempt::finish(d, &placer.improve(from, seed(k)), seed(k))
    });
    best = Attempt::best(std::iter::once(best).chain(again.into_iter().flatten())).expect("there is one already");
    Ok(best.layout)
}

/// Calls `f` with all numbers below `count` and returns the results in that order.
fn side_by_side<T: Send>(threads: usize, count: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let work = || {
        let numbers = std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|k| *k < count));
        numbers.map(|k| (k, f(k))).collect::<Vec<(usize, T)>>()
    };
    let mut done: Vec<(usize, T)> = std::thread::scope(|s| {
        let others: Vec<_> = (1..threads.min(count)).map(|_| s.spawn(work)).collect();
        let own = work();
        own.into_iter().chain(others.into_iter().flat_map(|t| t.join().expect("an attempt does not panic"))).collect()
    });
    done.sort_by_key(|(k, _)| *k);
    done.into_iter().map(|(_, t)| t).collect()
}

/// A complete layout, and the arrangement it began with.
struct Attempt {
    found: Found,
    layout: Layout,
    score: Score,
}

/// What attempts are compared by, the first field first. Less is better.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
struct Score {
    unrouted: usize,
    /// Wishes of the source, among them its texts and the designators of parts
    /// that are soldered by hand.
    missed: usize,
    /// Millimetres of track.
    length: f64,
}

impl Attempt {
    /// Routes and letters an arrangement; `None` if parts are in each other's way.
    fn finish(d: &Design, found: &Found, seed: u64) -> Option<Attempt> {
        if found.clashes > 0 {
            return None;
        }
        let mut layout = route(d, found.placements.clone(), seed);
        let letters = letters::letters(d, &layout);
        layout.texts = letters.texts;
        let score = Score { unrouted: layout.unrouted.len(), missed: found.missed + letters.lost, length: length(d, &layout) };
        Some(Attempt { found: found.clone(), layout, score })
    }

    /// The first of the best.
    fn best(all: impl Iterator<Item = Attempt>) -> Option<Attempt> {
        all.reduce(|a, b| if b.score < a.score { b } else { a })
    }
}

/// Of all tracks, with what a via is worth. Those into the ground do not count:
/// they are no detour.
fn length(d: &Design, l: &Layout) -> f64 {
    const VIA_MM: f64 = 2.5;
    let vias = l.vias.iter().filter(|v| v.net != d.ground).count();
    l.tracks.iter().map(|t| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1)).sum::<f64>() + VIA_MM * vias as f64
}

impl Found {
    /// Nothing clashes and all wishes are kept.
    fn is_right(&self) -> bool {
        self.clashes == 0 && self.missed == 0
    }
}
