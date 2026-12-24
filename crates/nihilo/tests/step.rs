//! `nihilo step` as programs of others meet it: Gymnasium with its own checker, and Python.

use std::path::Path;
use std::process::{Command, Stdio};

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

#[test]
fn a_machine_is_an_environment_of_gymnasium() {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if !Command::new(&python).args(["-c", "import gymnasium"]).output().is_ok_and(|o| o.status.success()) {
        println!("not tried: `{python}` has no gymnasium (NIHILO_PYTHON names another interpreter)");
        return;
    }
    let out = Command::new(&python)
        .arg(root().join("crates/nihilo/tests/step.py"))
        .args([root().join("examples/lever"), env!("CARGO_BIN_EXE_nihilo").into()])
        .env("PYTHONPATH", root().join("python"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    println!("{said}");
}

/// What cannot be built is said in the first line, and the program fails.
#[test]
fn nothing_to_step() {
    let dir = std::env::temp_dir().join(format!("nihilo-step-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let nihilo = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir).arg("step").stdin(Stdio::null()).output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let first: serde_json::Value = serde_json::from_slice(&nihilo.stdout).unwrap();
    assert!(!nihilo.status.success() && first["error"][0]["code"].is_string(), "{first}");
}
