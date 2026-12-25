//! Every device and machine below `examples/`, also those that nobody has entered anywhere.

mod cli;

use cli::nihilo;
use std::path::{Path, PathBuf};

/// Directories with a source in them. What is below `build` was made from one.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    if dir.join("nihilo.toml").is_file() {
        found.push(dir.into());
    }
    let mut below: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    below.sort();
    for d in below.iter().filter(|d| d.is_dir() && !d.ends_with("build")) {
        sources(d, found);
    }
}

/// Drivers and models move on below a device that nobody touches. These three were made by strangers, and no other test plays them.
fn still_plays(name: &str, scenarios: usize) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blind").join(name);
    let v = nihilo(&dir, &["sim"]);
    let runs = v["result"]["runs"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    let missed: Vec<_> = runs.iter().filter(|r| r["passed"] != true).map(|r| &r["scenario"]).collect();
    assert!(v["ok"] == true && missed.is_empty(), "{missed:?}: {:#}", v["diagnostics"]);
    assert_eq!(runs.len(), scenarios);
}

#[test]
fn the_door_of_the_freezer_still_calls() {
    still_plays("freezer-door", 11);
}

#[test]
fn the_light_bar_still_shines() {
    still_plays("light-bar", 10);
}

#[test]
fn the_hand_warmer_still_warms() {
    still_plays("hand-warmer", 13);
}

#[test]
fn no_example_has_errors() {
    let mut all = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"), &mut all);
    // Fewer than there have ever been: the search went wrong.
    assert!(all.len() >= 9, "{all:?}");
    let mut wrong = Vec::new();
    for dir in &all {
        let v = nihilo(dir, &["check"]);
        for d in v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] == "error") {
            wrong.push(format!("{}: {} {}", dir.display(), d["code"], d["message"]));
        }
        assert!(v["ok"] == true || !wrong.is_empty(), "{}: {v:#}", dir.display());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
