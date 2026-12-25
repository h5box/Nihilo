//! The arm with six joints, `examples/arm6`: four boards with their firmware, seven bodies, one machine.

mod cli;

use cli::{Dir, nihilo};
use nihilo_lang::Project;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap()) {
        let (at, name) = (e.path(), e.file_name());
        if at.is_dir() && name != "build" {
            copy(&at, &to.join(name));
        } else if at.is_file() {
            std::fs::copy(&at, to.join(name)).unwrap();
        }
    }
}

/// The arm beside the device that it takes from the directory next to it.
fn arm(dir: &Dir) -> PathBuf {
    for project in ["arm6", "joint24"] {
        copy(&Path::new(ROOT).join("examples").join(project), &dir.0.join(project));
    }
    dir.0.join("arm6")
}

struct Judge {
    python: String,
    gear: f64,
}

impl Judge {
    /// `None` without MuJoCo and BAM.
    fn new(arm: &Path) -> Option<Judge> {
        let python = std::env::var("NIHILO_LEROBOT").unwrap_or("python3".into());
        let there = Command::new(&python).args(["-c", "import mujoco, bam.mujoco"]).output();
        if !there.is_ok_and(|o| o.status.success()) {
            println!("not compared: `{python}` has no mujoco and bam (set NIHILO_LEROBOT, see tools/lerobot.txt)");
            return None;
        }
        let design = nihilo_lang::compile(&Project::load(&arm.join("hub")).unwrap()).design.unwrap();
        let gear = design.parts[design.part_by_path("w4").unwrap()].params["gear"].value;
        Some(Judge { python, gear })
    }

    /// The same way in MuJoCo; from `loose` on nothing drives the joints named there.
    fn says(&self, arm: &Path, scenario: &str, orders: Value, loose: Value) -> Value {
        let mut child = Command::new(&self.python)
            .arg("-B") // no compiled files beside the sources
            .arg(Path::new(ROOT).join("crates/nihilo/tests/arm6_referee.py"))
            .arg(arm.join("build/motion/arm6.xml"))
            .arg(Path::new(ROOT).join("registry/firmware"))
            .arg(arm.join(format!("build/sim/{scenario}/motion.csv")))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let asked = json!({ "volts": 11.8, "gear": self.gear, "orders": orders, "loose": loose }).to_string();
        child.stdin.take().unwrap().write_all(asked.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        println!("{scenario}\n{text}");
        serde_json::from_str(text.lines().last().unwrap()).unwrap()
    }
}

fn worst(v: &Value) -> f64 {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).fold(0.0, f64::max)
}

/// What nobody has to simulate for hours: no scenario runs, the bodies are written out, and what each joint has to hold is a
/// matter of the masses in the source.
#[test]
fn the_bodies_carry_themselves() {
    let dir = Dir::new("arm6-bodies");
    let arm = arm(&dir);
    let v = nihilo(&arm, &["motion"]);
    assert_eq!(v["ok"], true, "{v:#}");
    // Stretched out level: each mass times its distance from the axis of the shoulder, by hand from hw/main.nhl.
    let level = [(1.844, 0.1122), (0.04, 0.120), (0.213, 0.1617), (0.074, 0.2816), (0.072, 0.3351), (0.020, 0.3697)];
    let asked: f64 = level.iter().map(|(kg, metres)| 9.80665 * kg * metres).sum();
    let held = &v["result"]["joints"][1];
    assert_eq!(held["name"], "shoulder");
    assert!((held["holds_torque"].as_f64().unwrap() - asked).abs() < 0.01, "{asked} {held}");
}

/// What the links are made of weighs what the source says, and stands where the joints put it.
#[test]
fn the_links_are_the_solids_of_the_package() {
    let dir = Dir::new("arm6-solids");
    let arm = arm(&dir);
    let v = nihilo(&arm, &["solids"]);
    let told: Vec<&Value> = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] != "note").collect();
    assert!(v["ok"] == true && told.is_empty(), "{told:#?}");
    let sheet = std::fs::read_to_string(arm.join("build/solids/machine.md")).unwrap();
    for line in ["| 3 | motor mj5208", "| 6 | bearing 61811", "### Arm"] {
        assert!(sheet.contains(line), "{sheet}");
    }
    assert!(arm.join("build/solids/machine.step").is_file());
}

/// Four boards with their firmware, and the arm between them. On the way there and back all six joints and the hand are where
/// MuJoCo has them; let go by the stop or by a cable the arm falls as fast as there.
#[test]
#[ignore = "takes half an hour on four cores"]
fn moves_and_falls_as_in_mujoco() {
    let dir = Dir::new("arm6");
    let arm = arm(&dir);
    assert_eq!(nihilo(&arm, &["motion"])["ok"], true);
    let v = nihilo(&arm, &["sim"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let Some(judge) = Judge::new(&arm) else { return };
    let pose = json!([0.42, [20, 25, -30, 20, 15, 30]]);

    let v = judge.says(&arm, "move", json!([pose, [1.2, [0, 0, 0, 0, 0, 0]]]), Value::Null);
    assert!(worst(&v["most"]) < 1.0 && v["hand"].as_f64().unwrap() < 2.0, "{v:#}");

    let all = json!([0.7, ["turn", "shoulder", "elbow", "nod", "aside", "roll"]]);
    let v = judge.says(&arm, "stop", json!([pose]), all);
    assert!(v["ours"][1].as_f64().unwrap() > 50.0, "{v:#}");
    assert!(worst(&v["most"]) < 1.0 && v["hand"].as_f64().unwrap() < 5.0, "{v:#}");

    // The hub notices after 35 ms that joint 2 says nothing, and brings base and wrist to rest.
    let v = judge.says(&arm, "cable-cut", json!([pose, [0.7355, null]]), json!([0.7, ["shoulder", "elbow"]]));
    assert!(v["ours"][1].as_f64().unwrap() > 50.0, "{v:#}");
    assert!(worst(&v["most"]) < 1.0 && v["hand"].as_f64().unwrap() < 5.0, "{v:#}");
}
