//! Boards that were picked because the router did not finish them. All are made up here: a controller with
//! pins of a fine pitch, and a board around an RP2354A. The places are those that the product's own placer found,
//! kept so that the router is measured alone and on the same boards.

#[path = "route/audit.rs"]
#[allow(dead_code)]
mod audit;
#[path = "route/boards.rs"]
#[allow(dead_code)]
mod boards;
#[path = "dense/chips.rs"]
#[allow(dead_code)]
mod chips;
#[path = "route/paper.rs"]
#[allow(dead_code)]
mod paper;

use chips::{LQFP48, LQFP64, Quad, controller};
use nihilo_fab::{drc, route};
use nihilo_ir::{Design, Placement, Severity};
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// What a board has whose source says nothing about it.
const USUAL: &str = "rules { track 0.25mm; clearance 0.2mm; power-track 0.4mm; via 0.6mm drill 0.3mm }";

/// Each board is laid out with this many seeds of the router.
const SEEDS: usize = 2;

/// Of all runs so many were complete on 25 December 2026, and so many connections were missing in the others.
const COMPLETE: usize = 6;
const MISSING: usize = 15;

/// `side_mm` is what `controller` chose when the places were found; it goes by the size of the parts, which may change.
fn quad(chip: &Quad, seed: u64, side_mm: f64) -> Design {
    let mut d = controller(chip, seed, 0.35, USUAL);
    d.board.layers = 4;
    (d.board.width_mm, d.board.height_mm) = (side_mm, side_mm);
    d
}

fn pico(layers: u8) -> Design {
    boards::device(&include_str!("hard/pico.nhl").replace("board {", &format!("board {{ layers {layers};")))
}

/// Places by the names of the parts, for their numbers change with the packages.
fn placed(d: &Design, places: &str) -> Vec<Placement> {
    let mut all: Vec<Value> = serde_json::from_str(places).unwrap();
    for place in &mut all {
        let path = place["part"].as_str().unwrap();
        place["part"] = d.parts.iter().position(|p| p.path == path).unwrap_or_else(|| panic!("no part {path}")).into();
    }
    all.into_iter().map(|p| serde_json::from_value(p).unwrap()).collect()
}

fn all() -> Vec<(&'static str, Design, Vec<Placement>)> {
    let boards = [
        ("lqfp48-0", quad(&LQFP48, 0, 49.3), include_str!("hard/lqfp48-0.json")),
        ("lqfp48-1", quad(&LQFP48, 1, 46.8), include_str!("hard/lqfp48-1.json")),
        ("lqfp48-2", quad(&LQFP48, 2, 44.7), include_str!("hard/lqfp48-2.json")),
        ("lqfp64-0", quad(&LQFP64, 0, 56.2), include_str!("hard/lqfp64-0.json")),
        ("pico-two-layers-0", pico(2), include_str!("hard/pico-two-layers-0.json")),
        ("pico-two-layers-2", pico(2), include_str!("hard/pico-two-layers-2.json")),
        ("pico-four-layers-0", pico(4), include_str!("hard/pico-four-layers-0.json")),
    ];
    let one = |(name, d, places): (&'static str, Design, &str)| {
        let places = placed(&d, places);
        (name, d, places)
    };
    boards.into_iter().map(one).collect()
}

/// A package that changes may take a part away or put one there, and nobody runs the long test every day.
#[test]
fn the_places_still_fit_the_boards() {
    for (name, d, places) in all() {
        let mut parts: Vec<usize> = places.iter().map(|p| p.part).collect();
        parts.sort_unstable();
        parts.dedup();
        assert_eq!(parts.len(), d.real_parts().count(), "{name}: a part twice or nowhere");
    }
}

/// `cargo test --release -p nihilo-fab --test hard -- --ignored --nocapture` prints a line for each run, and what KiCad says.
#[test]
#[ignore = "takes 11 minutes"]
fn boards_that_the_router_does_not_finish() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("route-hard");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let boards = all();
    let (next, runs) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    // The router takes one core for a board with places. The seconds are those of a machine that lays out four at once.
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let run = next.fetch_add(1, Ordering::Relaxed);
                    let Some((name, d, places)) = boards.get(run / SEEDS) else { return };
                    let seed = run % SEEDS;
                    let start = Instant::now();
                    let l = route(d, places.clone(), seed as u64);
                    let seconds = start.elapsed().as_secs_f64();
                    let mut wrong = audit::audit(d, &l);
                    // F002 is what is told of a connection that is missing.
                    let errors = drc(d, &l).0.into_iter().filter(|x| x.severity == Severity::Error && x.code != "F002");
                    wrong.extend(errors.map(|x| format!("{} {}", x.code, x.message)));
                    let mut text = format!("{name} seed {seed}: {} missing, {} vias, {seconds:.0} s", l.unrouted.len(), l.vias.len());
                    for u in &l.unrouted {
                        let _ = write!(text, "\n    {} from {:.2?} to {:.2?}", d.nets[u.net].name, u.from, u.to);
                    }
                    println!("{text}");
                    std::fs::write(dir.join(format!("{name}-{seed}.json")), paper::numbers(d, &l).to_string()).unwrap();
                    runs.lock().unwrap().push((format!("{name}-{seed}"), l.unrouted.len(), wrong));
                }
            });
        }
    });
    let runs = runs.into_inner().unwrap();
    let complete = runs.iter().filter(|r| r.1 == 0).count();
    let missing: usize = runs.iter().map(|r| r.1).sum();
    println!("{complete} of {} complete, {missing} connections missing", runs.len());
    let mut wrong: Vec<String> = runs.iter().flat_map(|(name, _, wrong)| wrong.iter().map(move |w| format!("{name}: {w}"))).collect();
    for (name, found) in paper::kicad(&dir).into_iter().flatten() {
        // It counts what is missing as we do, or one of the two is wrong.
        let (open, others): (Vec<_>, Vec<_>) = found.iter().partition(|(kind, _)| kind == "unconnected_items");
        println!("KiCad on {name}: {} missing, {} other findings", open.len(), others.len());
        wrong.extend(others.iter().map(|(kind, what)| format!("KiCad on {name}: {kind}: {what}")));
        let ours = runs.iter().find(|r| r.0 == name).expect("a run of this name").1;
        if open.len() != ours {
            wrong.push(format!("KiCad on {name}: {} missing instead of {ours}: {open:#?}", open.len()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(complete >= COMPLETE && missing <= MISSING, "it was {COMPLETE} complete and {MISSING} missing");
}
