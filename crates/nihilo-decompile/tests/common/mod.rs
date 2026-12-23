//! What the tests of this crate share.
#![allow(dead_code)]

pub mod compare;
pub mod devices;
pub mod factory;
pub mod kicad;
pub mod layout;

use nihilo_geom::{Shape, TOLERANCE_MM, union};
use nihilo_ir::Polygon;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// A new empty directory for what a test writes.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the build directory is writable");
    dir
}

/// How long this thread has been computing. On a machine that has much else to do the
/// clock says little about the code.
pub fn busy() -> Duration {
    static START: OnceLock<Instant> = OnceLock::new();
    let linux = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let computed = linux.and_then(|s| s.split(' ').next()?.parse().ok()).map(Duration::from_nanos);
    computed.unwrap_or_else(|| START.get_or_init(Instant::now).elapsed())
}

/// Runs a script of `tests/scripts` and returns what it prints, or None when Python
/// or a module it needs is not installed. NIHILO_PYTHON names the interpreter.
pub fn python(script: &str, args: &[&Path]) -> Option<String> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or_else(|_| "python3".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scripts").join(script);
    let out = Command::new(python).arg(&script).args(args).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if text.trim() == "missing" {
        return None;
    }
    assert!(out.status.success(), "{}:\n{text}\n{}", script.display(), String::from_utf8_lossy(&out.stderr));
    Some(text)
}

pub fn rings(area: &[Polygon]) -> Value {
    let all = area.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes));
    Value::Array(all.map(|r| Value::Array(r.iter().map(|p| serde_json::json!([p.0, p.1])).collect())).collect())
}

pub fn drilled(holes: &[nihilo_decompile::excellon::Hole]) -> Vec<Polygon> {
    let all: Vec<Polygon> = holes.iter().map(|h| Shape::stroke(h.from, h.to, h.diameter).polygon(TOLERANCE_MM).into()).collect();
    union(&all, &[])
}
