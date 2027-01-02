//! How much work whole boards are for the simulator. Prints, and judges nothing but the promises of the board:
//!
//!     NIHILO_ONLY=joint24 cargo test --release -p nihilo-native --test boards_speed -- --ignored --nocapture
//!
//! `NIHILO_ONLY` names boards by a part of their path, `NIHILO_WRITE` a directory for what each net and part has seen, a line for each, which
//! shows what another solver makes of it. Work is counted and the same everywhere; seconds are those of a clock, so they need an idle machine.

use nihilo_ir::Fidelity;
use nihilo_lang::{Found, Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, broken_promises, build_firmware, build_with, run_scenario};
use std::fmt::Write;
use std::path::Path;
use std::time::Instant;

const BOARDS: &[(&str, &str)] = &[
    ("blower/drive", "comes-up"),
    ("joint24", "stall"),
    ("duck/board", "all_at_once"),
    ("busbars/reader", "reads"),
    ("arm-driver", "starts"),
    ("brain", "works"),
];

fn played(p: &Project, name: &str, scenario: &str, fidelity: Fidelity) {
    let d = compile(p).design.unwrap();
    let image = build_with(p, &d, &build_firmware(p, &d).unwrap()).unwrap();
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    let sc = d.scenarios.iter().find(|s| s.name == scenario).unwrap();
    let begun = Instant::now();
    let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    let took = begun.elapsed().as_secs_f64();
    let (work, seconds) = s.worked().unwrap();
    println!("{name:>15} {scenario:>12} {fidelity:?}: {took:7.2} s for {seconds:.3} s, {:.3e} units of work for each", work / seconds);
    let broken = broken_promises(&d, std::slice::from_ref(&r));
    if let Ok(dir) = std::env::var("NIHILO_WRITE") {
        let node = &r.nodes[0];
        let mut out = String::new();
        for (net, v) in d.nets.iter().zip(&node.nets) {
            let all = [v.avg_volts, v.min_volts, v.max_volts, v.final_volts, v.settled_min_volts, v.settled_max_volts, v.edges as f64];
            let _ = writeln!(out, "net {} {}", net.name, all.map(|x| format!("{x:.9}")).join(" "));
        }
        for (part, v) in d.parts.iter().zip(&node.parts) {
            let all = [v.avg_amps, v.peak_amps, v.peak_volts, v.avg_watts, v.peak_watts];
            let _ = writeln!(out, "part {} {}", part.path, all.map(|x| format!("{x:.9}")).join(" "));
        }
        for (who, text) in &node.consoles {
            let _ = writeln!(out, "says {who} {text:?}");
        }
        std::fs::write(Path::new(&dir).join(format!("{}-{fidelity:?}.txt", name.replace('/', "-"))), out).unwrap();
    }
    assert!(!broken.has_errors(), "{name}: {broken:?}");
}

#[test]
#[ignore = "measures time"]
fn boards() {
    let only = std::env::var("NIHILO_ONLY").unwrap_or_default();
    let fidelity = if std::env::var("NIHILO_SETTINGS").is_ok_and(|s| s == "fine") { Fidelity::Fine } else { Fidelity::Fast };
    for (name, scenario) in BOARDS.iter().filter(|(name, _)| name.contains(&only)) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name);
        let Ok(Found::Device(p)) = Found::load(&dir) else { panic!("{name} is a device") };
        played(&p, name, scenario, fidelity);
    }
}
