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

fn replace(file: &Path, old: &str, new: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    assert_eq!(text.matches(old).count(), 1, "`{old}` in {text}");
    std::fs::write(file, text.replace(old, new)).unwrap();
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
    for file in
        ["order.md", "report/view.html", "electronics/sentinel-gerber.zip", "test/plan.json", "test/jig.md", "firmware/sentinel.bin"]
    {
        assert!(fab.join(file).exists(), "{file}");
    }
    // Nothing in it tells how long the computer took: another one makes the same.
    for (report, first) in [("sim", "/0"), ("redteam", "")] {
        let text = std::fs::read(fab.join(format!("report/{report}.json"))).unwrap();
        let first = serde_json::from_slice::<Value>(&text).unwrap().pointer(first).unwrap().clone();
        assert!(first["seconds"].as_f64().unwrap() > 0.0 && first.get("host_seconds").is_none(), "{report}");
    }
    assert_eq!(fine(nihilo(&project, &["view"]))["result"]["package"], true);

    // One more line in the source, and the package is about another device.
    let main = project.join("fw/main.c");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("{text}\n")).unwrap();
    assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"]);

    // Years later there is nothing left but what the factory got.
    let there = |file: &str| fab.join(file).to_str().unwrap().to_string();
    let files = ["gerber.zip", "bom.csv", "cpl.csv"].map(|f| there(&format!("electronics/sentinel-{f}")));
    let mut decompile = vec!["decompile", "--out", "back"];
    decompile.extend(files.iter().map(String::as_str));
    let image = there("firmware/sentinel.bin");
    decompile.push(&image);
    fine(nihilo(&dir.0, &decompile));
    let back = dir.0.join("back");
    fine(nihilo(&back, &["check"]));

    // Nobody told it what the device does. With somebody at the other end of its cable, it
    // shows.
    let source = back.join("hw/main.nhl");
    replace(&source, "use world/usb-host\n", "use world/usb-host\nuse world/terminal\n");
    replace(
        &source,
        "host.cable -- usb.usb\n",
        "host.cable -- usb.usb
        term: Terminal(115200baud)
        term.GND -- GND
        term.RX -- j1.P2
        term.TX -- j1.P3\n",
    );
    replace(
        &source,
        "expect volts V3V3",
        "expect term \"sentinel 0.1.0\" by 1s
    expect term \"T=25.0\" by 2s
    expect lit oled 200..
    expect volts V3V3",
    );
    fine(nihilo(&back, &["sim"]));
}
