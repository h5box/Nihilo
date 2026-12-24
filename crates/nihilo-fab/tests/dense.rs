//! Chips with pins of a fine pitch, judged like every other board.

#[path = "route/audit.rs"]
#[allow(dead_code)]
mod audit;
#[path = "route/boards.rs"]
#[allow(dead_code)]
mod boards;
#[path = "dense/chips.rs"]
mod chips;
#[path = "route/paper.rs"]
#[allow(dead_code)]
mod paper;

use chips::{LQFP48, LQFP64, LQFP100, QFN32, QFN56, Quad, controller};
use nihilo_fab::{LayoutOptions, layout, route};
use nihilo_ir::{Design, Placement};
use std::path::PathBuf;

const FINE: &str = "rules { track 0.15mm; clearance 0.15mm; power-track 0.3mm; via 0.45mm drill 0.2mm }";

/// A board with places from the product's own placer. `DENSE_CACHE` names a directory that
/// keeps them, to compare two routers on the same boards.
fn board(chip: &Quad, seed: u64, rules: &str) -> (Design, Vec<Placement>) {
    let d = controller(chip, seed, 0.35, rules);
    let file = std::env::var_os("DENSE_CACHE").map(|dir| PathBuf::from(dir).join(format!("{}-{seed}.json", chip.name)));
    if let Some(text) = file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()) {
        return (d, serde_json::from_str(&text).unwrap());
    }
    let p = layout(&d, &LayoutOptions { seed, effort: 2 }).unwrap_or_else(|e| panic!("{}", e.0[0].message)).placements;
    if let Some(file) = file {
        std::fs::write(file, serde_json::to_string(&p).unwrap()).unwrap();
    }
    (d, p)
}

/// `cargo test --release --test dense campaign -- --ignored --nocapture`
#[test]
#[ignore = "takes minutes; run it by hand after changes"]
fn campaign() {
    let work = |chip: &Quad| {
        for seed in
            std::env::var("DENSE_FIRST").map_or(0, |n| n.parse().unwrap())..std::env::var("DENSE_BOARDS").map_or(6, |n| n.parse().unwrap())
        {
            let (mut d, p) = board(chip, seed, FINE);
            d.board.layers = std::env::var("DENSE_LAYERS").map_or(2, |n| n.parse().unwrap());
            let start = std::time::Instant::now();
            let l = route(&d, p, seed);
            let seconds = start.elapsed().as_secs_f64();
            if let Some(dir) = std::env::var_os("ROUTE_OUT") {
                let file = std::path::Path::new(&dir).join(format!("{}-{seed}.json", chip.name));
                std::fs::write(file, paper::numbers(&d, &l).to_string()).unwrap();
            }
            let found = audit::audit(&d, &l);
            let q = audit::quality(&d, &l);
            let pads: usize = d.real_parts().map(|(id, _)| d.footprint(id).pads.len()).sum();
            println!(
                "{} {seed}: {} parts, {pads} pads, {:.0} mm: {} missing, {} wrong, {seconds:.1} s, {q:?}",
                chip.name,
                d.real_parts().count(),
                d.board.width_mm,
                l.unrouted.len(),
                found.len()
            );
            for u in &l.unrouted {
                println!("     {} from {:.2?} to {:.2?}", d.nets[u.net].name, u.from, u.to);
            }
            found.iter().take(4).for_each(|f| println!("     {f}"));
        }
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut chips = vec![QFN32, QFN56, LQFP48, LQFP64, LQFP100];
    if let Ok(only) = std::env::var("DENSE_CHIPS") {
        chips.retain(|c| only.split(',').any(|name| name == c.name));
    }
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(chip) = chips.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    work(chip);
                }
            });
        }
    });
}
