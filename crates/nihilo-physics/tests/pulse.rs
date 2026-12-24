//! Copper under a current that does not last, against Onderdonk's formula and finite elements.

use nihilo_physics::pulse::{MELTS_C, Strip, alone_seconds};
use serde_json::json;
use std::io::Write;
use std::process::{Command, Stdio};

/// I = A sqrt(log10((T - Ta) / (234 + Ta) + 1) / (33 s)), A in circular mils: E. R. Stauffacher,
/// "Short-time current carrying capacity of copper wire", General Electric Review 31, 1928.
#[test]
fn onderdonk() {
    for (from, to) in [(25.0, MELTS_C), (40.0, 250.0), (25.0, 130.0)] {
        for seconds in [1e-3f64, 1.0] {
            let circular_mil: f64 = 5.067e-4;
            let density = (f64::log10((to - from) / (234.0 + from) + 1.0) / (33.0 * seconds)).sqrt() / circular_mil;
            let ours = alone_seconds(density, from, to);
            println!("{from} to {to} C at {density:.0} A/mm2: {ours:.4} s instead of {seconds}");
            assert!((ours / seconds - 1.0).abs() < 0.015);
        }
    }
}

/// Wide copper in the first moment gives away nothing.
#[test]
fn first_moment() {
    let s = Strip { width_mm: 10.0, copper_um: 70.0, board_mm: 1.6 };
    let amps = 2000.0;
    let alone = alone_seconds(amps / 0.7, 25.0, 60.0);
    let ours = s.lasts(amps, 25.0, 60.0, 1.0).unwrap();
    println!("{alone:.3e} {ours:.3e}");
    assert!(ours > alone && ours < 1.1 * alone);
    assert!(s.lasts(1.0, 25.0, 60.0, 1.0).is_none());
    assert_eq!(s.after(1e5, 1.0, 25.0), MELTS_C);
    assert!((s.after(amps, ours, 25.0) - 60.0).abs() < 0.3);
}

#[test]
fn against_finite_elements() {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if !Command::new(&python).args(["-c", "import skfem"]).output().is_ok_and(|o| o.status.success()) {
        println!("skipped: no Python with scikit-fem (set NIHILO_PYTHON)");
        return;
    }
    let cases = [(0.2, 35.0, 1.6, 3.0), (1.0, 35.0, 1.6, 8.0), (5.0, 35.0, 1.6, 25.0), (5.0, 70.0, 0.8, 40.0), (0.5, 70.0, 1.6, 9.0)];
    let seconds = [0.01, 0.1, 1.0, 10.0];
    let ask: Vec<_> = cases
        .iter()
        .map(|(w, c, b, a)| json!({ "width_mm": w, "copper_um": c, "board_mm": b, "amps": a, "start_c": 40.0, "seconds": seconds }))
        .collect();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pulse.py");
    let mut run = Command::new(python).arg(script).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    run.stdin.take().unwrap().write_all(serde_json::to_string(&ask).unwrap().as_bytes()).unwrap();
    let out = run.wait_with_output().unwrap();
    let theirs: Vec<Vec<f64>> = serde_json::from_slice(&out.stdout).expect("the script answers");
    for ((width_mm, copper_um, board_mm, amps), theirs) in cases.into_iter().zip(theirs) {
        let s = Strip { width_mm, copper_um, board_mm };
        for (t, theirs) in seconds.into_iter().zip(theirs) {
            let (ours, theirs) = (s.after(amps, t, 40.0) - 40.0, theirs - 40.0);
            println!(
                "{width_mm} mm {copper_um} um {amps} A {t} s: {ours:.1} K instead of {theirs:.1}, {:+.1} %",
                100.0 * (ours / theirs - 1.0)
            );
            // Too warm, as docs/PHYSICS.md says, and not by more than it says.
            assert!((-0.01..0.18).contains(&(ours / theirs - 1.0)));
        }
    }
}
