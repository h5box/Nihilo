//! The program as a person or an agent uses it.
#![allow(dead_code)] // no test needs all of it

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A directory that goes away with the test.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        // Two tests of one program may choose the same name, and run side by side.
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("nihilo-cli-{}-{}-{name}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn nihilo(dir: &Path, args: &[&str]) -> Value {
    nihilo_with(dir, args, &[])
}

pub fn nihilo_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Value {
    let (env, begin) = (env.iter().copied(), std::time::Instant::now());
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(dir).envs(env).arg("--json").args(args).output().unwrap();
    // `-- --nocapture` tells where the time of a test goes.
    println!("{:.1} s: nihilo {}", begin.elapsed().as_secs_f64(), args.join(" "));
    let text = String::from_utf8(out.stdout).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}\n{}", String::from_utf8_lossy(&out.stderr)));
    assert_eq!(v["ok"] == true, out.status.success());
    v
}

/// Starts the program and leaves it alone.
pub fn started(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    command.current_dir(dir).envs(env.iter().copied()).args(args).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().unwrap()
}

pub fn codes(v: &Value) -> Vec<&str> {
    v["diagnostics"].as_array().unwrap().iter().map(|d| d["code"].as_str().unwrap()).collect()
}

/// A directory with all that is in it, but for what was built there.
pub fn copy(from: &Path, to: &Path) {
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

/// `project` with what it takes from the directories beside it, without what was built there.
pub fn copied(dir: &Dir, project: &str) -> PathBuf {
    for p in [project, "joint24"] {
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(p), &dir.0.join(p));
    }
    dir.0.join(project)
}

/// A scenario played by the machine in the page that `nihilo view --page` has made, see tests/own/drive.mjs. None without Node.
pub fn driven(at: &Path, scenario: &str, against: Option<&Path>) -> Option<Value> {
    if Command::new("node").arg("--version").output().is_err() {
        println!("node is not installed: nobody has played the page");
        return None;
    }
    let drive = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/own/drive.mjs");
    let out = Command::new("node").arg(drive).arg(at.join("build/page.html")).arg(scenario).args(against).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    Some(serde_json::from_slice(&out.stdout).unwrap())
}
