//! `nihilo parts` finds what stands in the packages, no more and no less.

mod cli;

use cli::{Dir, codes, nihilo};
use serde_json::Value;
use std::path::Path;

fn ask(dir: &Dir, what: &str) -> Value {
    nihilo(&dir.0, &["parts", what])
}

fn numbers(v: &Value) -> Vec<String> {
    let mut all: Vec<String> = v["result"]["parts"].as_array().unwrap().iter().map(|p| p["mpn"].as_str().unwrap().to_string()).collect();
    all.sort();
    all
}

/// The table read by nothing but a comma.
#[test]
fn conditions_choose_the_rows_of_a_catalog() {
    let dir = Dir::new("parts-rows");
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/diode/schottky/schottky.csv");
    let text = std::fs::read_to_string(file).unwrap();
    let mut lines = text.lines().map(|l| l.split(',').collect::<Vec<_>>());
    let head = lines.next().unwrap();
    let at = |name: &str| head.iter().position(|c| *c == name).unwrap();
    let (mpn, amps, volts) = (at("mpn"), at("amps"), at("volts"));
    let number = |s: &str| s.trim_end_matches(char::is_alphabetic).parse::<f64>().unwrap();
    let rows: Vec<(String, f64, f64)> = lines.map(|l| (l[mpn].to_string(), number(l[amps]), number(l[volts]))).collect();
    for (what, holds) in [
        ("amps>=3A", &(|a, _| a >= 3.0) as &dyn Fn(f64, f64) -> bool),
        ("amps>3A", &|a, _| a > 3.0),
        ("amps=3A", &|a, _| a == 3.0),
        ("volts<=40V amps<3A", &|a, v| v <= 40.0 && a < 3.0),
        ("volts >= 100V", &|_, v| v >= 100.0),
        ("volts>=1kV", &|_, v| v >= 1000.0),
    ] {
        let mut expected: Vec<String> = rows.iter().filter(|r| holds(r.1, r.2)).map(|r| r.0.clone()).collect();
        expected.sort();
        let found = ask(&dir, &format!("diode/schottky {what}"));
        assert_eq!(found["ok"], true, "{found:#}");
        assert_eq!(numbers(&found), expected, "{what}");
        assert_eq!(found["result"]["found"], expected.len());
    }
}

#[test]
fn words_meet_whatever_names_a_part() {
    let dir = Dir::new("parts-words");
    let of = |what: &str, key: &str| -> Vec<String> {
        let v = ask(&dir, what);
        assert_eq!(v["ok"], true, "{v:#}");
        v["result"]["parts"].as_array().unwrap().iter().map(|p| p[key].as_str().unwrap().to_string()).collect()
    };
    // Class and interface, order number, number in the shop.
    assert!(of("sensor i2c", "package").contains(&"sensor/sht40".to_string()));
    assert_eq!(of("ss34", "mpn"), ["SS34"]);
    assert_eq!(of("C8678", "mpn"), ["SS34"]);
    // As people write it: a kind of part with its hyphen, the short word for a linear regulator, a value.
    assert!(of("load-switch", "package").contains(&"power/sy6280".to_string()));
    assert!(of("ldo", "package").contains(&"power/ap2112k".to_string()));
    let large = of("capacitor 22uF", "package");
    assert!(large.contains(&"passive".to_string()), "{large:?}");
    assert_eq!(large.len(), of("capacitor value=22uF", "package").len());
    // A limit with two ends, a supply, a price without its unit.
    assert!(of("sensor supply=3.3V ambient>=85C ambient<=-40C", "package").contains(&"sensor/sht40".to_string()));
    assert!(!of("sensor supply=12V", "package").contains(&"sensor/sht40".to_string()));
    let cheap = ask(&dir, "diode usd<0.02");
    let parts = cheap["result"]["parts"].as_array().unwrap();
    assert!(!parts.is_empty() && parts.iter().all(|p| p["numbers"]["usd"].as_f64().unwrap() < 0.02), "{cheap:#}");
    // A word is looked for from its beginning: a clamp of Littelfuse is no fuse.
    assert!(of("fuse", "package").iter().all(|p| !p.starts_with("diode/")));
    assert!(of("littelfuse", "package").contains(&"diode/smf5v0a".to_string()));
    // Nobody buys the supply of a test bench.
    assert_eq!(of("bench", "package"), [""; 0]);
}

/// What it says to write is what a source may say.
#[test]
fn what_is_found_can_be_written() {
    let dir = Dir::new("parts-written");
    assert_eq!(nihilo(&dir.0, &["init", "--name", "thing"])["ok"], true);
    let found = ask(&dir, "diode volts>=100V amps>=2A");
    let part = &found["result"]["parts"][0];
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let (before, after) = text.split_once("device Thing {").unwrap();
    let (package, written) = (part["package"].as_str().unwrap(), part["write"].as_str().unwrap());
    std::fs::write(&main, format!("use {package}\n{before}device Thing {{\n    GND -- d: {written} -- VBUS\n{after}")).unwrap();
    let checked = nihilo(&dir.0, &["check", "--netlist"]);
    let parts = checked["result"]["netlist"]["parts"].as_array().unwrap_or_else(|| panic!("{checked:#}"));
    assert!(parts.iter().any(|p| p["path"] == "d"), "{checked:#}");
}

#[test]
fn a_question_that_makes_no_sense_is_told() {
    let dir = Dir::new("parts-wrong");
    for (what, code) in [
        ("", "E021"),
        ("volts>=", "E021"),
        (">=60V", "E021"),
        ("volts>=20A", "E021"),
        ("volts>=20", "E021"),
        ("volts>=6parsec", "E021"),
        ("vlots>=20V", "E010"),
    ] {
        let v = ask(&dir, what);
        assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(false), vec![code]), "{what}: {v:#}");
    }
    assert!(ask(&dir, "vlots>=20V").to_string().contains("did you mean `volts`"));
    // A part that says nothing about its voltage is counted, not taken for good.
    let v = ask(&dir, "sensor volts>=1V");
    assert!(v["result"]["silent"].as_u64().unwrap() > 0, "{v:#}");
}
