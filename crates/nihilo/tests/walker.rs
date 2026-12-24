//! Bodies in MuJoCo on servos, firmware and bus of ours: `python/nihilo_gym/limbs.py` and `examples/walker`.

mod cli;

use cli::Dir;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What a script says in its last line; `None` without MuJoCo.
fn said(script: &str, arguments: &[&str]) -> Option<Value> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let there = Command::new(&python).args(["-c", "import mujoco, gymnasium"]).output();
    if !there.is_ok_and(|o| o.status.success()) {
        println!("not run: `{python}` lacks mujoco or gymnasium (NIHILO_PYTHON names another interpreter)");
        return None;
    }
    let out = Command::new(python)
        .arg("-B") // no compiled files beside the sources
        .arg(root().join(script))
        .args(arguments)
        .env("PYTHONPATH", root().join("python"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    println!("{text}");
    Some(serde_json::from_str(text.lines().last().unwrap()).unwrap())
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

/// Servos, firmware and orders are the same, the bodies once those of our engine and once MuJoCo's. They are farthest apart when
/// the arm leaves its stops, which are rigid here and give way there.
#[test]
fn bodies_outside_move_as_those_inside() {
    let dir = Dir::new("limbs");
    let place = dir.0.join("arm");
    let arm = root().join("examples/arm-driver");
    let xml = root().join("crates/nihilo-motion/models/so101.xml");
    let paths = [&arm, &xml, &place].map(|p| p.to_str().unwrap());
    let Some(v) = said("crates/nihilo/tests/limbs_referee.py", &[env!("CARGO_BIN_EXE_nihilo"), paths[0], paths[1], paths[2]]) else {
        return;
    };
    assert!(v["looks"].as_u64().unwrap() > 700);
    assert!(numbers(&v["travel"]).iter().all(|x| *x > 45.0));
    assert!(numbers(&v["most"]).iter().all(|x| *x < 0.6));
    assert!(numbers(&v["mean"]).iter().all(|x| *x < 0.03));
    assert!(v["shaft_from_joint"].as_f64().unwrap() < 0.02);
}

#[test]
fn a_biped_walks_on_ideal_joints_and_on_servos() {
    let Some(ideal) = said("examples/walker/walk.py", &["ideal", "--seconds", "5"]) else { return };
    let whole = said("examples/walker/walk.py", &["whole", "--seconds", "5", "--nihilo", env!("CARGO_BIN_EXE_nihilo")]).unwrap();
    for v in [&ideal, &whole] {
        let share = v["metres"].as_f64().unwrap() / v["wanted"].as_f64().unwrap();
        assert!(v["fell"].is_null() && (0.5..1.1).contains(&share), "{v}");
    }
    let late = |v: &Value| numbers(&v["late_ms"]).into_iter().fold(0.0, f64::max);
    assert!(late(&ideal) < 20.0 && (90.0..145.0).contains(&late(&whole)));
    // No answer was lost, the board has nothing to complain of, and the supply bears it.
    assert_eq!((&whole["unanswered"], &whole["board"]), (&0.into(), &serde_json::json!([1, 0, 0, 0, 0])));
    assert!(whole["lowest_volts"].as_f64().unwrap() > 11.8 && whole["peak_amps"].as_f64().unwrap() < 2.0);
}
