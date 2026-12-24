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
