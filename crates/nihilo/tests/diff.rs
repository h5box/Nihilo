//! `nihilo diff`: one device in two states, changed by hand in a way whose every consequence is known.

mod cli;

use cli::{Dir, codes, nihilo};
use serde_json::Value;
use std::path::Path;

/// The small device that `init` makes, twice.
fn two(name: &str) -> Dir {
    let dir = Dir::new(name);
    for state in ["old", "new"] {
        assert_eq!(nihilo(&dir.0, &["init", state, "--name", "blinker"])["ok"], true);
    }
    dir
}

fn change(file: &Path, pairs: &[(&str, &str)]) {
    let mut text = std::fs::read_to_string(file).unwrap();
    for (was, is) in pairs {
        assert!(text.contains(was), "{was}");
        text = text.replacen(was, is, 1);
    }
    std::fs::write(file, text).unwrap();
}

fn lines(v: &Value, heading: &str) -> Vec<String> {
    let all = v["result"]["changes"][heading].as_array().cloned().unwrap_or_default();
    all.iter().map(|l| l.as_str().unwrap().trim().to_string()).collect()
}

#[test]
fn nothing_differs_from_itself() {
    let dir = two("diff-same");
    let v = nihilo(&dir.0, &["diff", "old", "new"]);
    assert_eq!(v["ok"], true, "{v:#}");
    assert_eq!(v["result"]["same"], true, "{v:#}");
    // From inside the newer one, which needs no name then.
    assert_eq!(nihilo(&dir.0.join("new"), &["diff", "../old"])["result"]["same"], true);
}

#[test]
fn promises_are_weighed() {
    let dir = two("diff-promises");
    change(
        &dir.0.join("new/hw/main.nhl"),
        &[
            ("3.2V..3.4V from 400ms", "3.0V..3.4V from 400ms"),
            ("0.9Hz..1.1Hz from 500ms", "0.95Hz..1.05Hz from 500ms\n    expect volts VBUS 4.5V..5.5V from 400ms"),
        ],
    );
    let forth = lines(&nihilo(&dir.0, &["diff", "old", "new"]), "promises");
    assert_eq!(forth.len(), 4, "{forth:#?}");
    assert_eq!(forth[0], "scenario alive");
    assert!(forth[1].starts_with("LOOSER: ") && forth[1].contains("3.2V..3.4V") && forth[1].contains("3.0V..3.4V"), "{forth:#?}");
    assert!(forth[2].starts_with("stricter: ") && forth[2].contains("0.95Hz"), "{forth:#?}");
    assert!(forth[3].starts_with("+ ") && forth[3].contains("VBUS"), "{forth:#?}");

    // The other way round each is its opposite.
    let back = lines(&nihilo(&dir.0, &["diff", "new", "old"]), "promises");
    let begins = |l: &String| l.split_whitespace().next().unwrap().to_string();
    assert_eq!(back.iter().map(begins).collect::<Vec<_>>(), ["scenario", "stricter:", "LOOSER:", "-"]);
    assert!(back[3].ends_with("is GONE"), "{back:#?}");
}

/// A window that begins later promises less, unless it is a mean, of which nobody can say.
#[test]
fn a_shorter_time_promises_less() {
    let dir = two("diff-time");
    change(&dir.0.join("new/hw/main.nhl"), &[("3.4V from 400ms", "3.4V from 600ms"), ("1.1Hz from 500ms", "1.1Hz from 700ms")]);
    let all = lines(&nihilo(&dir.0, &["diff", "old", "new"]), "promises");
    assert!(all[1].starts_with("LOOSER: "), "{all:#?}");
    assert!(all[2].starts_with("different: "), "{all:#?}");
}

#[test]
fn a_scenario_that_is_gone_is_said() {
    let dir = two("diff-gone");
    let file = dir.0.join("new/hw/main.nhl");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.split("scenario alive").next().unwrap()).unwrap();
    assert_eq!(lines(&nihilo(&dir.0, &["diff", "old", "new"]), "promises"), ["- scenario alive with 2 promises is GONE"]);
}

#[test]
fn what_is_built_is_compared() {
    let dir = two("diff-built");
    change(
        &dir.0.join("new/hw/main.nhl"),
        &[
            ("Res(1k) -- led", "Res(2.2k) -- led"),
            ("size 40mm x 30mm", "size 50mm x 30mm"),
            ("net GND ground\n", "net GND ground\n    extra: Res(10k)\n    extra.A -- V3V3\n    extra.B -- GND\n"),
            ("ambient 0C..40C", "ambient 0C..50C"),
        ],
    );
    let firmware = std::fs::read_dir(dir.0.join("new/fw")).unwrap().flatten().next().unwrap().path();
    let text = std::fs::read_to_string(&firmware).unwrap();
    std::fs::write(&firmware, format!("{text}// one\n// two\n")).unwrap();

    let v = nihilo(&dir.0, &["diff", "old", "new"]);
    let parts = lines(&v, "parts");
    assert!(parts.iter().any(|l| l.starts_with("rled: Res 1kΩ ") && l.contains(" -> Res 2.2kΩ ")), "{parts:#?}");
    assert!(parts.iter().any(|l| l.starts_with("+ extra: Res 10kΩ ")), "{parts:#?}");
    assert_eq!(parts.len(), 2, "{parts:#?}");
    let nets = lines(&v, "connections");
    assert_eq!(nets, ["V3V3: with extra.A", "GND: with extra.B"]);
    let board = lines(&v, "board and housing");
    assert!(board.contains(&"board: 40 x 30 mm -> 50 x 30 mm".to_string()), "{board:#?}");
    let holes = board.iter().find(|l| l.starts_with("holes: ")).expect("two screws moved");
    assert!(holes.contains("M2.5 at 36.5 3.5") && holes.contains("M2.5 at 46.5 3.5"), "{holes}");
    // The housing follows: a wall of 2 mm and its gap on either side stay what they are.
    let outside = board.iter().find_map(|l| l.strip_prefix("outside: ")).expect("the housing grew");
    let width = |s: &str| s.split(" x ").next().unwrap().parse::<f64>().unwrap();
    let (was, is) = outside.split_once(" -> ").unwrap();
    assert!((width(is) - width(was) - 10.0).abs() < 1e-9, "{outside}");
    assert_eq!(lines(&v, "limits"), ["air around it: 0C..40C -> 0C..50C"]);
    assert_eq!(lines(&v, "price").len(), 1, "{v:#}");
    let files = lines(&v, "firmware and other files");
    assert!(files.iter().any(|l| l.starts_with("fw/") && l.ends_with(": 2 lines new, 0 gone")), "{files:#?}");
}

/// How fast it blinks stands in the firmware alone: only a run shows what the change does.
#[test]
fn measured_numbers_are_compared() {
    let dir = two("diff-measured");
    assert_eq!(lines(&nihilo(&dir.0, &["diff", "old", "new", "--measured"]), "measured"), [""; 0]);
    change(&dir.0.join("new/fw/main.c"), &[("500", "250"), ("500", "250")]);
    let v = nihilo(&dir.0, &["diff", "old", "new", "--measured"]);
    // A promise that is broken is news about the device, not a failure to compare.
    assert_eq!(v["ok"], true, "{v:#}");
    let all = lines(&v, "measured");
    assert!(all.contains(&"alive: expect frequency status 0.9Hz..1.1Hz from 500ms: 1Hz -> FAILS, 2Hz".to_string()), "{all:#?}");
    // The voltage and the promise about it are the same.
    assert!(!all.iter().any(|l| l.contains("V3V3")), "{all:#?}");

    // Five times the current through the light, half of the time.
    change(&dir.0.join("old/fw/main.c"), &[("500", "250"), ("500", "250")]);
    change(&dir.0.join("new/hw/main.nhl"), &[("Res(1k)", "Res(220ohm)")]);
    let v = nihilo(&dir.0, &["diff", "old", "new", "--measured"]);
    let supply = lines(&v, "measured").iter().find_map(|l| l.strip_prefix("alive: supply on average: ").map(str::to_string));
    let (was, is) = supply.as_deref().and_then(|l| l.split_once(" -> ")).unwrap_or_else(|| panic!("{v:#}"));
    let ma = |s: &str| s.strip_suffix("mA").unwrap().parse::<f64>().unwrap();
    assert!(ma(is) > ma(was) + 1.0, "{was} -> {is}");
}

#[test]
fn a_state_that_does_not_compile_is_refused() {
    let dir = two("diff-broken");
    change(&dir.0.join("old/hw/main.nhl"), &[("Res(1k)", "Nothing(1k)")]);
    let v = nihilo(&dir.0, &["diff", "old", "new"]);
    assert_eq!(v["ok"], false);
    assert!(codes(&v).contains(&"T003"), "{v:#}");
    assert_eq!(nihilo(&dir.0, &["diff", "nowhere", "new"])["ok"], false);
}

/// The lever of the examples: what holds it together, what it promises, and a device in it.
#[test]
fn machines_are_compared() {
    let dir = Dir::new("diff-machine");
    let lever = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
    copy(&lever, &dir.0.join("old"));
    copy(&lever, &dir.0.join("new"));
    assert_eq!(nihilo(&dir.0, &["diff", "old", "new"])["result"]["same"], true);

    change(&dir.0.join("new/hw/main.nhl"), &[("length 350mm", "length 400mm"), ("55deg..60deg by 2s", "50deg..60deg by 2s")]);
    let device = dir.0.join("new/tip/hw/main.nhl");
    let text = std::fs::read_to_string(&device).unwrap();
    std::fs::write(&device, text.replacen("brief \"", "brief \"Another ", 1)).unwrap();
    let v = nihilo(&dir.0, &["diff", "old", "new"]);
    let all = lines(&v, "promises");
    assert_eq!(all[0], "scenario falls", "{v:#}");
    assert!(all[1].starts_with("LOOSER: ") && all[1].contains("50deg..60deg"), "{v:#}");
    assert_eq!(all.len(), 2, "{v:#}");
    assert_eq!(lines(&v, "machine"), ["cable lead length: 350 mm -> 400 mm"]);
    assert!(v["result"]["changes"]["devices"]["tip"].is_object(), "{v:#}");
    assert!(v["result"]["changes"]["devices"]["hub"].is_null(), "{v:#}");
    assert_eq!(codes(&nihilo(&dir.0, &["diff", "old", "new/tip"])), ["E002"]);
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let name = entry.file_name();
        match entry.file_type().unwrap().is_dir() {
            true if name == "build" => {}
            true => copy(&entry.path(), &to.join(&name)),
            false => drop(std::fs::copy(entry.path(), to.join(&name)).unwrap()),
        }
    }
}
