//! The whole way once: from an empty directory to an order, and from the files the
//! factory gets back to a device that runs the firmware it was shipped with.

mod cli;

use cli::{Dir, codes, nihilo};
use serde_json::Value;
use std::path::Path;

fn fine(v: Value) -> Value {
    assert_eq!(v["ok"], true, "{v:#}");
    v
}

/// What the sample promises about its start, for a source without promises: the names of
/// parts and nets are gone with the source.
fn promise(source: &Path, scenario: &str) {
    let text = std::fs::read_to_string(source).unwrap();
    let end = text.trim_end().strip_suffix('}').unwrap_or_else(|| panic!("a device ends with a brace: {text}"));
    std::fs::write(source, format!("{end}\n{scenario}\n}}\n")).unwrap();
}

#[test]
fn from_nothing_to_an_order_and_back() {
    let dir = Dir::new("chain");
    fine(nihilo(&dir.0, &["init", "sentinel", "--from", "sentinel"]));
    let project = dir.0.join("sentinel");
    fine(nihilo(&project, &["check"]));

    // What was not verified is not ordered.
    assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"]);
    fine(nihilo(&project, &["fab"]));
    let ready = fine(nihilo(&project, &["deploy"]));
    assert_eq!(ready["result"]["state"], "waiting for a person");
    let fab = project.join("build/fab");
    for file in ["order.md", "report/view.html", "electronics/sentinel-gerber.zip", "test/plan.json", "firmware/sentinel.bin"] {
        assert!(fab.join(file).exists(), "{file}");
    }
    assert_eq!(fine(nihilo(&project, &["view"]))["result"]["package"], true);

    // One more line in the source, and the package is about another device.
    let main = project.join("fw/main.c");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("{text}\n")).unwrap();
    assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"]);
}
