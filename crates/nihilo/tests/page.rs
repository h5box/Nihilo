//! The one page of plan/view.md: the same face for a device, for a machine that moves and for one of which nobody knows how it moves.

mod cli;

use cli::{Dir, copied, nihilo};
use serde_json::{Value, json};
use std::process::Command;

fn looked(made: &std::path::Path) -> Option<Value> {
    let ask = "process.exit(require('fs').existsSync(require('playwright').chromium.executablePath()) ? 0 : 1)";
    if !Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success()) {
        println!("node, Playwright or its Chromium is not installed: nobody has looked at the page");
        return None;
    }
    let look = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page/look.mjs");
    let out = Command::new("node").arg(look).arg(made.join("build/page.html")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(told["problems"].as_array().unwrap().is_empty(), "{:#}", told["problems"]);
    Some(told)
}

#[test]
fn one_face_for_everything() {
    let dir = Dir::new("page");
    for (name, tabs) in [
        ("sentinel", json!(["run", "plots", "explode", "parts"])),
        ("skeleton", json!(["run", "plots", "explode", "parts"])),
        // It has no joints.toml: its joints can be put somewhere, and nothing runs.
        ("lever", json!(["run", "explode", "parts"])),
    ] {
        let at = copied(&dir, name);
        let mut args = vec!["view", "--page"];
        if at.join("words.zh.csv").exists() {
            args.extend(["--words", "words.zh.csv"]);
        }
        let v = nihilo(&at, &args);
        assert!(v["ok"] == true && !v["diagnostics"].to_string().contains("M020"), "{name}: {v:#}");
        let page = std::fs::read_to_string(at.join("build/page.html")).unwrap();
        assert!(page.len() < 10_000_000, "{name}: {} bytes", page.len());
        // The same source gives the same bytes.
        nihilo(&at, &args);
        assert!(std::fs::read_to_string(at.join("build/page.html")).unwrap() == page, "{name}: another page");
        if let Some(told) = looked(&at) {
            assert_eq!(told["tabs"], tabs, "{name}");
        }
    }
}

/// Everything that a device can be asked or told is in the description, each once, and belongs to something of the tree.
#[test]
fn the_description_is_whole() {
    let dir = Dir::new("page-what");
    let v = nihilo(&copied(&dir, "sentinel"), &["view", "--page"]);
    let what = &v["result"]["what"];
    let ids = |list: &str| -> Vec<&str> { what[list].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect() };
    let controls = ids("controls");
    for id in ["env.temperature", "env.humidity", "host.connected", "sw.pressed"] {
        assert_eq!(controls.iter().filter(|c| **c == id).count(), 1, "{id}: {controls:?}");
    }
    assert!(ids("readings").starts_with(&["VBUS", "V3V3", "host.mains.amps"]), "{:?}", ids("readings"));
    assert_eq!(ids("shows"), ["dled", "oled", "buzzer.bz"]);
    fn walk<'a>(nodes: &'a Value, all: &mut Vec<&'a str>) {
        for n in nodes.as_array().into_iter().flatten() {
            all.push(n["id"].as_str().unwrap());
            walk(&n["children"], all);
        }
    }
    let mut tree = Vec::new();
    walk(&what["tree"], &mut tree);
    let count = tree.len();
    tree.sort_unstable();
    tree.dedup();
    assert_eq!(tree.len(), count, "a name stands twice in the tree");
    for list in ["controls", "readings", "shows"] {
        for of in what[list].as_array().unwrap().iter().filter_map(|x| x["of"].as_str()) {
            assert!(tree.contains(&of), "{list}: nobody has {of}");
        }
    }
}
