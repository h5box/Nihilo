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

/// The program that `nihilo explain step` shows, as it stands there.
#[test]
fn the_program_in_the_guide_runs() {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if !Command::new(&python).arg("--version").output().is_ok_and(|o| o.status.success()) {
        println!("not tried: there is no `{python}` (NIHILO_PYTHON names another interpreter)");
        return;
    }
    let guide = std::fs::read_to_string(root().join("docs/STEP.md")).unwrap();
    let program = guide.split("```python\n").nth(1).unwrap().split("```").next().unwrap();
    let nihilo = Path::new(env!("CARGO_BIN_EXE_nihilo")).parent().unwrap();
    let path = std::env::join_paths([nihilo.into()].into_iter().chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))).unwrap();
    let out = Command::new(&python).args(["-c", program]).current_dir(root().join("examples/lever")).env("PATH", path).output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[0], "['hub/term'] ['pivot']", "{said}");
    assert!(lines[1].starts_with("whole:") && said.contains("tip 7 touched"), "{said}");
    let cut = lines.iter().find(|l| l.starts_with("cut:")).unwrap();
    assert!(!cut.contains("touched"), "{said}");
    // It falls to the end of its range, 60 degrees.
    assert!(lines.last().unwrap().starts_with("1.0") && lines.last().unwrap().ends_with(" 0.00 rad/s"), "{said}");
}
