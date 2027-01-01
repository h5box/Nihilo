//! An arm with a gripper takes a cup from a table to a shelf: as its scenario says, and as a program outside of it finds best.

mod cli;

use cli::{Dir, copy, nihilo, started};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The example with the two that it is made of, and `rubber` for what the friction of its fingers is.
fn with(name: &str, rubber: &str) -> (Dir, PathBuf) {
    let dir = Dir::new(name);
    for of in ["arm", "gripper", "fetch"] {
        copy(&root().join("examples").join(of), &dir.0.join(of));
    }
    let at = dir.0.join("fetch");
    let source = std::fs::read_to_string(at.join("hw/main.nhl")).unwrap();
    assert_eq!(source.matches(" cup 0.8").count(), 2);
    std::fs::write(at.join("hw/main.nhl"), source.replace(" cup 0.8", &format!(" cup {rubber}"))).unwrap();
    (dir, at)
}

/// What the scenario does not keep.
fn broken(at: &Path) -> Vec<String> {
    let v = nihilo(at, &["sim"]);
    assert_eq!(v["result"]["runs"].as_array().map(Vec::len), Some(1), "{v:#}");
    let wrong = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] == "error");
    wrong.map(|d| format!("{} {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap())).collect()
}

#[test]
fn the_cup_gets_to_the_shelf() {
    let (_dir, at) = with("fetch", "0.8");
    assert_eq!(broken(&at), Vec::<String>::new());
}

/// 60 g weigh 0.59 N, and both fingers press with some 13 N: below 0.59 / (2 x 13) = 0.023 the cup stays where it is.
#[test]
fn with_soap_on_its_fingers_it_goes_without_the_cup() {
    let lifted = |wrong: &[String]| !wrong.iter().any(|w| w.contains("height cup"));
    let (one, other) = std::thread::scope(|s| {
        let slips = s.spawn(|| broken(&with("fetch-slips", "0.015").1));
        let (_dir, at) = with("fetch-holds", "0.035");
        (slips.join().unwrap(), broken(&at))
    });
    assert!(!lifted(&one), "{one:#?}");
    assert!(lifted(&other), "{other:#?}");
}

fn python(needs: &str) -> Option<String> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    if Command::new(&python).args(["-c", &format!("import {needs}")]).output().is_ok_and(|o| o.status.success()) {
        return Some(python);
    }
    println!("not tried: `{python}` has not all of {needs} (NIHILO_PYTHON names another interpreter)");
    None
}

#[test]
fn a_program_outside_finds_the_cup() {
    let Some(python) = python("gymnasium") else { return };
    let brain = |name: &str, x: &str, y: &str| {
        let (_dir, at) = with(name, "0.8");
        let mut run = Command::new(&python);
        run.arg(at.join("brain.py")).args([x, y, env!("CARGO_BIN_EXE_nihilo")]);
        let out = run.env("PYTHONPATH", root().join("python")).env("PYTHONDONTWRITEBYTECODE", "1").output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        println!("{x} {y}: {said}");
        (out.status.success(), said)
    };
    std::thread::scope(|s| {
        let places = [("left", "234", "50"), ("right", "226", "-80")].map(|(n, x, y)| s.spawn(move || brain(&format!("brain-{n}"), x, y)));
        // Fingers that are to stay level get to one distance only.
        let (done, said) = brain("brain-near", "215", "0");
        assert!(!done && said.contains("out of reach"), "{said}");
        for place in places {
            let (done, said) = place.join().unwrap();
            assert!(done && said.contains("the cup stands at"), "{said}");
        }
    });
}

/// By the pictures of a camera alone, which come as late as the source says.
#[test]
fn a_program_that_looks_finds_the_cup() {
    let Some(python) = python("gymnasium, numpy, websockets") else { return };
    let (_dir, at) = with("looks", "0.8");
    let wire = at.join("build/dev/wire");
    let mut dev = started(&at, &["dev", "--steps"], &[]);
    let begun = Instant::now();
    while !wire.is_file() && begun.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let address = std::fs::read_to_string(&wire).unwrap();
    let mut run = Command::new(python);
    run.arg(root().join("crates/nihilo/tests/fetch.py")).args([&address, at.to_str().unwrap()]);
    let out = run.env("PYTHONPATH", root().join("python")).env("PYTHONDONTWRITEBYTECODE", "1").output();
    dev.kill().unwrap();
    dev.wait().unwrap();
    let out = out.unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    println!("{said}");
}
