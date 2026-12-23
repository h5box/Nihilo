//! The circuit against ngspice.

#[path = "circuit/bench.rs"]
#[allow(dead_code)]
mod bench;
#[path = "circuit/cases.rs"]
mod cases;
#[path = "circuit/compare.rs"]
#[allow(dead_code)]
mod compare;
#[path = "circuit/device.rs"]
#[allow(dead_code)]
mod device;
#[path = "circuit/script.rs"]
#[allow(dead_code)]
mod script;
mod spice;

use compare::*;

#[test]
fn small_circuits_agree_with_the_referee() {
    if !referee() {
        return;
    }
    let only = std::env::var("NIHILO_CASE").ok();
    let mut bad = Vec::new();
    for (name, case) in cases::all() {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        for fidelity in [Fidelity::Exact, Fidelity::Fast] {
            let c = match compare(name, &case, fidelity) {
                Ok(c) => c,
                Err(e) => {
                    println!("{name:>16} {fidelity:?} {e}");
                    bad.push(format!("{name} {fidelity:?}: {e}"));
                    continue;
                }
            };
            let w = c.worst();
            println!(
                "{name:>16} {fidelity:?} {:6.3} {:>8} off {:9.3} mV at {:.9} s: ours {:.6}, referee {:.6} ({} points)",
                c.share(),
                w.net,
                w.off * 1e3,
                w.at,
                w.ours,
                w.theirs,
                c.points
            );
            if only.is_some() {
                println!("{}", c.table());
            }
            if c.share() > 1.0 || c.share().is_nan() {
                bad.push(format!("{name} {fidelity:?}\n{}", c.table()));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
