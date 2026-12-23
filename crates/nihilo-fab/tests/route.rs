//! The router and the areas of ground, judged by a search over all pairs and,
//! where it is installed, by KiCad.

#[path = "route/audit.rs"]
mod audit;
#[path = "route/boards.rs"]
mod boards;
#[path = "route/paper.rs"]
mod paper;

use boards::{Turns, Wanted, generated, placed, sentinel};
use nihilo_fab::route;
use nihilo_ir::{Design, Layout, Placement};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Seconds that this thread was computing: the clock on the wall also counts
/// what others do on the machine.
fn busy() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    text.split(' ').next().and_then(|ns| ns.parse::<f64>().ok()).unwrap_or(0.0) / 1e9
}

/// Where a run leaves its boards for whoever wants to look at them.
fn out() -> Option<PathBuf> {
    std::env::var_os("ROUTE_OUT").map(PathBuf::from)
}

fn keep(name: &str, d: &Design, l: &Layout) {
    if let Some(dir) = out() {
        std::fs::write(dir.join(format!("{name}.json")), paper::numbers(d, l).to_string()).unwrap();
    }
}

#[test]
fn sample() {
    let d = sentinel();
    for seed in 1..=8 {
        let t = Instant::now();
        let Some(p) = placed(&d, seed, Turns::Quarter, 150_000) else {
            println!("no place for everything with seed {seed}");
            continue;
        };
        println!("placed in {:?}", t.elapsed());
        let t = busy();
        let l = route(&d, p, seed);
        println!("routed in {:.2} s", busy() - t);
        let t = Instant::now();
        let found = audit::audit(&d, &l);
        println!("{:#?}\n{:?} in {:?}", found, audit::quality(&d, &l), t.elapsed());
        keep(&format!("sample{seed}"), &d, &l);
    }
}

/// The boards of the campaign: from roomy to more than full.
fn wanted(seed: u64) -> Wanted {
    let i = seed as usize;
    Wanted {
        seed,
        fill: [0.15, 0.25, 0.35, 0.45, 0.55, 0.65][i % 6],
        aspect: [1.0, 1.4, 3.0, 5.0][i / 6 % 4],
        below: [0.0, 0.3, 0.7][i / 24 % 3],
        turns: [Turns::Quarter, Turns::Quarter, Turns::Eighth, Turns::Any][i / 6 % 7 % 4],
    }
}

/// A generated board with a place for every part. Where the search finds none,
/// the board grows a little.
fn board(seed: u64) -> (Wanted, Design, Vec<Placement>) {
    let mut w = wanted(seed);
    let cache = std::env::var_os("ROUTE_CACHE").map(|dir| PathBuf::from(dir).join(format!("{seed}.json")));
    if let Some(text) = cache.as_ref().and_then(|file| std::fs::read_to_string(file).ok()) {
        let (fill, p): (f64, Vec<Placement>) = serde_json::from_str(&text).unwrap();
        w.fill = fill;
        return (w, generated(&w), p);
    }
    for attempt in 0.. {
        let d = generated(&w);
        let parts = d.real_parts().count();
        if let Some(p) = placed(&d, seed + 1000 * attempt, w.turns, 4000 * parts) {
            if let Some(file) = cache {
                std::fs::write(file, serde_json::to_string(&(w.fill, &p)).unwrap()).unwrap();
            }
            return (w, d, p);
        }
        w.fill *= 0.92;
    }
    unreachable!()
}

/// `cargo test --release --test route campaign -- --ignored --nocapture`
#[test]
#[ignore = "takes minutes; run it by hand after changes"]
fn campaign() {
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse().ok());
    let boards = number("ROUTE_BOARDS").unwrap_or(240);
    let quick = number("ROUTE_QUICK").is_some();
    let next = AtomicU64::new(number("ROUTE_FIRST").unwrap_or(0));
    let sums = Mutex::new((0usize, 0usize, 0usize, 0.0f64));
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= boards {
                        break;
                    }
                    let (w, d, p) = board(seed);
                    let parts = d.real_parts().count();
                    let head = format!(
                        "{seed:3} full {:.2} aspect {:.1} below {:.1} {:?} parts {parts}",
                        boards::crowding(&d),
                        w.aspect,
                        w.below,
                        w.turns
                    );
                    let t = busy();
                    let l = route(&d, p, seed);
                    let time = busy() - t;
                    let found = if quick { Vec::new() } else { audit::audit(&d, &l) };
                    let mut all = sums.lock().unwrap();
                    *all = (all.0 + 1, all.1 + usize::from(!l.unrouted.is_empty()), all.2 + found.len(), all.3 + time);
                    if !quick || !l.unrouted.is_empty() {
                        let q = audit::quality(&d, &l);
                        println!("{head}: {} missing, {} wrong, {time:.2} s, {q:?}", l.unrouted.len(), found.len());
                    }
                    for f in found.iter().take(6) {
                        println!("     {seed}: {f}");
                    }
                    for u in &l.unrouted {
                        println!("     {seed}: missing {} from {:.2?} to {:.2?}", d.nets[u.net].name, u.from, u.to);
                    }
                    keep(&format!("g{seed}"), &d, &l);
                }
            });
        }
    });
    let (boards, failed, wrong, time) = *sums.lock().unwrap();
    println!("{boards} boards, {failed} not complete, {wrong} faults, {time:.1} s for routing");
}
