//! KiCad as a judge. Where it is not installed the tests that need it say so and pass.

#![allow(dead_code)]

use nihilo_ir::{Design, Layout};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The interpreter that KiCad's Python module belongs to.
const PYTHON: &str = "/usr/bin/python3";

pub fn installed() -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| {
        let there = Command::new(PYTHON).args(["-c", "import pcbnew"]).output().is_ok_and(|o| o.status.success());
        if !there {
            eprintln!("KiCad is not installed: not compared");
        }
        there
    })
}

/// A directory for one test. `NIHILO_KEEP` names another place where everything stays.
pub struct Scratch {
    pub dir: PathBuf,
    keep: bool,
}

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let (dir, keep) = match std::env::var_os("NIHILO_KEEP") {
            Some(keep) => (PathBuf::from(keep).join(name), true),
            None => (std::env::temp_dir().join(format!("nihilo-{}-{name}", std::process::id())), false),
        };
        std::fs::create_dir_all(&dir).unwrap();
        Scratch { dir, keep }
    }

    /// Writes the project of a board. The path of its board file.
    pub fn export(&self, d: &Design, l: &Layout, name: &str) -> PathBuf {
        let dir = self.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let files = nihilo_fab::kicad_project(d, l);
        for (name, bytes) in &files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        dir.join(&files.iter().find(|f| f.0.ends_with(".kicad_pcb")).unwrap().0)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

/// Runs a script of this directory. Its output, which has to be JSON.
pub fn script(name: &str, args: &[&Path]) -> Value {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/kicad").join(name);
    let out = Command::new(PYTHON).arg(script).args(args).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

pub fn cli(args: &[&str]) {
    let out = Command::new("kicad-cli").args(args).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let complaint = ["error", "warning", "fail", "assert"].iter().any(|w| said.to_lowercase().contains(w));
    assert!(out.status.success() && !complaint, "kicad-cli {args:?}: {said}");
}
