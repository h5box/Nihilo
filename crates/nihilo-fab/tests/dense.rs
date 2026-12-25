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
use nihilo_fab::{LayoutOptions, drc, layout, route};
use nihilo_ir::{Design, Placement, Severity};
use std::path::{Path, PathBuf};

const FINE: &str = "rules { track 0.15mm; clearance 0.15mm; power-track 0.3mm; via 0.45mm drill 0.2mm }";

/// What the hint of F002 names: as fine as the factory makes for its usual price.
const FREE: &str = "rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }";

/// With these a track out of a pin 0.5 mm from the next has 0.05 mm of room.
const WIDE: &str = "rules { track 0.25mm; clearance 0.2mm; power-track 0.4mm; via 0.6mm drill 0.3mm }";

/// A board with places that the product's own placer found, kept so that the router is
/// measured alone.
fn kept(chip: &Quad, seed: u64, rules: &str, places: &str) -> (Design, Vec<Placement>) {
    let mut d = controller(chip, seed, 0.35, rules);
    d.board.layers = 4;
    (d, serde_json::from_str(places).unwrap())
}

/// On four layers every pin comes out from between its neighbours.
#[test]
fn controllers_on_four_layers_are_complete() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("route-dense");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let boards = [
        ("lqfp48", LQFP48, FINE, 0, include_str!("dense/lqfp48.json")),
        ("qfn32", QFN32, FINE, 16, include_str!("dense/qfn32.json")),
        ("qfn56", QFN56, FINE, 9, include_str!("dense/qfn56.json")),
        ("qfn56-free", QFN56, FREE, 9, include_str!("dense/qfn56-free.json")),
        ("lqfp48-wide", LQFP48, WIDE, 0, include_str!("dense/lqfp48-wide.json")),
    ];
    std::thread::scope(|s| {
        for (name, chip, rules, vias, places) in &boards {
            let dir = &dir;
            s.spawn(move || {
                let (d, p) = kept(chip, 0, rules, places);
                let l = route(&d, p, 0);
                assert!(l.unrouted.is_empty(), "{}: {:?}", name, l.unrouted);
                let found = audit::audit(&d, &l);
                assert!(found.is_empty(), "{}: {found:#?}", name);
                // The pads of 0.2 mm are those of the package. What is told of them is not of wires.
                let errors = drc(&d, &l).0.into_iter().filter(|x| x.severity == Severity::Error).map(|x| x.message);
                let wrong: Vec<_> = errors.filter(|m| !m.contains("0.2 mm wide at")).collect();
                assert!(wrong.is_empty(), "{}: {wrong:#?}", name);
                // The heat goes through a grid of vias below the chip.
                let u = l.placements.iter().find(|p| d.parts[p.part].path == "u").expect("the chip");
                let side = chip.thermal.unwrap_or(0.0) / 2.0;
                let below = l.vias.iter().filter(|v| (v.x_mm - u.x_mm).abs().max((v.y_mm - u.y_mm).abs()) < side);
                assert_eq!(below.count(), *vias, "{}", name);
                std::fs::write(dir.join(format!("{}.json", name)), paper::numbers(&d, &l).to_string()).unwrap();
            });
        }
    });
    for (name, found) in paper::kicad(&dir).into_iter().flatten() {
        assert!(found.is_empty(), "KiCad on {name}: {found:#?}");
    }
}

/// With the usual rules a chip of 64 pins leaves little to choose. When everybody only paid more from
/// round to round one connection was missing in the end, after a longer search.
#[test]
fn the_last_connections_are_made_one_by_one() {
    let (d, p) = kept(&LQFP64, 0, WIDE, include_str!("dense/lqfp64-wide.json"));
    let l = route(&d, p, 0);
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    let found = audit::audit(&d, &l);
    assert!(found.is_empty(), "{found:#?}");
}

fn number(name: &str, otherwise: u64) -> u64 {
    std::env::var(name).map_or(otherwise, |n| n.parse().unwrap())
}

/// Places from the product's own placer. `DENSE_CACHE` names a directory that keeps them, to
/// compare two routers on the same boards.
fn board(chip: &Quad, seed: u64) -> (Design, Vec<Placement>) {
    let rules = std::env::var("DENSE_RULES").unwrap_or(FINE.into());
    let mut d = controller(chip, seed, 0.35, &rules);
    d.board.layers = number("DENSE_LAYERS", 4) as _;
    let file = std::env::var_os("DENSE_CACHE").map(|dir| PathBuf::from(dir).join(format!("{}-{seed}.json", chip.name)));
    let known = file.as_ref().and_then(|file| std::fs::read_to_string(file).ok());
    let p = match known {
        Some(text) => serde_json::from_str(&text).unwrap(),
        None => {
            let l = layout(&d, &LayoutOptions { seed, effort: 2 });
            l.unwrap_or_else(|e| panic!("{}", e.0[0].message)).placements
        }
    };
    if let Some(file) = file {
        std::fs::write(file, serde_json::to_string(&p).unwrap()).unwrap();
    }
    (d, p)
}

/// `cargo test --release --test dense campaign -- --ignored --nocapture`; `DENSE_CHIPS`,
/// `DENSE_FIRST`, `DENSE_BOARDS` and `DENSE_LAYERS` choose what is routed, `DENSE_RULES` by which `rules`, `ROUTE_OUT` names a
/// directory for the results.
#[test]
#[ignore = "takes minutes; run it by hand after changes"]
fn campaign() {
    let work = |chip: &Quad| {
        for seed in number("DENSE_FIRST", 0)..number("DENSE_BOARDS", 6) {
            let (d, p) = board(chip, seed);
            let start = std::time::Instant::now();
            let l = route(&d, p, seed);
            let seconds = start.elapsed().as_secs_f64();
            if let Some(dir) = std::env::var_os("ROUTE_OUT") {
                let file = Path::new(&dir).join(format!("{}-{seed}.json", chip.name));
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
                println!("     {} from {:.2?} to {:.2?}: {:?}", d.nets[u.net].name, u.from, u.to, u.obstacle);
            }
            found.iter().take(4).for_each(|f| println!("     {f}"));
            // What the product itself says, but for letters: they come after the router.
            let mut told = std::collections::BTreeMap::<String, (usize, String)>::new();
            for f in drc(&d, &l).0.into_iter().filter(|f| !["F002", "F021"].contains(&&f.code[..])) {
                told.entry(f.code).or_insert((0, f.message)).0 += 1;
            }
            told.iter().for_each(|(code, (n, first))| println!("     {code} x{n}: {first}"));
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
