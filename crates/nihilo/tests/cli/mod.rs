//! The program as a person or an agent uses it.
#![allow(dead_code)] // no test needs all of it

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// A directory that goes away with the test.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("nihilo-cli-{}-{name}", std::process::id()));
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
    let env = env.iter().copied();
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(dir).envs(env).arg("--json").args(args).output().unwrap();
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
