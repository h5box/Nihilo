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

/// What the assembler does not keep on its line costs hundreds of times its price, and whoever chooses it reads that.
#[test]
fn a_feeder_is_told() {
    let dir = Dir::new("parts-feeder");
    let of = |what: &str| ask(&dir, what)["result"]["parts"][0]["feeder_usd"].as_f64().unwrap();
    assert_eq!((of("CL10B103KB8NNNC"), of("CC0603KRX7R9BB104")), (3.07, 0.0));
    let text = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).args(args).output().unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let (dear, usual) = (text(&["parts", "CL10B103KB8NNNC"]), text(&["parts", "CC0603KRX7R9BB104"]));
    assert!(
        dear.contains(", a feeder") && dear.contains("a feeder is 3.07 USD on every order") && !usual.contains("feeder"),
        "{dear}{usual}"
    );
    assert!(text(&["explain", "passive"]).contains(" need a feeder, 3.07 USD an order"));
    // Leads only: put in by hand.
    assert_eq!(of("grk"), 0.0);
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
    assert!(of("load-switch", "package").contains(&"power/tps22918".to_string()));
    assert!(of("ldo", "package").contains(&"power/ap2112k".to_string()));
    let large = of("capacitor 22uF", "package");
    assert!(large.contains(&"passive".to_string()), "{large:?}");
    assert_eq!(large.len(), of("capacitor value=22uF", "package").len());
    // A limit with two ends, a supply, a price without its unit.
    // Of more than fifty it shows the cheapest, so a word more stands here than people need.
    assert!(of("sensor humidity supply=3.3V ambient>=85C ambient<=-40C", "package").contains(&"sensor/sht40".to_string()));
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

/// The numbers that `explain` prints of a regulator, against its datasheet: HT7550-1, 6 to 30 V in, 5 V out, 100 mA.
#[test]
fn a_regulator_is_found_by_what_goes_in_and_comes_out() {
    let dir = Dir::new("parts-regulator");
    let of = |what: &str| -> Vec<String> {
        let v = ask(&dir, what);
        assert_eq!(v["ok"], true, "{v:#}");
        v["result"]["parts"].as_array().unwrap().iter().map(|p| p["type"].as_str().unwrap().to_string()).collect()
    };
    let found = of("regulator volts>=30V output=5V amps>=100mA");
    assert!(found.contains(&"Ht7550".to_string()) && !found.contains(&"Ht7533".to_string()), "{found:?}");
    assert!(!of("regulator volts>30V output=5V").contains(&"Ht7550".to_string()));
}

/// 0.1311 USD from 5, 0.1051 from 50, 0.0776 from 1000.
#[test]
fn prices_are_for_as_many_as_one_buys() {
    let dir = Dir::new("parts-count");
    for (count, usd) in [("1", 0.1311), ("60", 0.1051), ("1000", 0.0776)] {
        let v = nihilo(&dir.0, &["parts", "ht7550", "--count", count]);
        assert_eq!(v["result"]["parts"][0]["numbers"]["usd"], usd, "{v:#}");
    }
    assert_eq!(ask(&dir, "ht7550")["result"]["parts"][0]["numbers"]["usd"], 0.1051);
}

/// Whoever chooses a controller for its price learns before, not after, that no scenario will run on it.
/// All of the registry have a model, so this one is a package of the project's own.
#[test]
fn a_controller_without_a_model_says_so() {
    let dir = Dir::new("parts-unsimulated");
    assert_eq!(nihilo(&dir.0, &["init", "--name", "thing"])["ok"], true);
    let own = dir.0.join("packages/own/unmodelled");
    std::fs::create_dir_all(&own).unwrap();
    let text = r#"package "1.0.0"
brief "A controller of which only the pins are known"
part Unmodelled {
    class mcu
    brief "A controller of which only the pins are known"
    pin 1 VDD power-in operating 2V..3.6V absolute -0.3V..4V
    pin 2 GND ground
    pin 3 PA0 bidir vih 2V vil 0.8V
    source { maker "Nobody"; mpn "UNMODELLED"; price 1USD; as-of "2026-12-25" }
    footprint "SOT-23" {
        pad 1 rect 0.6mm x 1mm at -0.95mm 1.1mm
        pad 2 rect 0.6mm x 1mm at 0.95mm 1.1mm
        pad 3 rect 0.6mm x 1mm at 0mm -1.1mm
    }
    body 2.9mm x 1.3mm x 1mm
}
"#;
    std::fs::write(own.join("package.nhl"), text).unwrap();
    let v = ask(&dir, "mcu");
    let all = v["result"]["parts"].as_array().unwrap();
    let of = |ty: &str| all.iter().find(|p| p["type"] == ty).unwrap_or_else(|| panic!("{v:#}"))["unsimulated"].clone();
    assert_eq!(of("Unmodelled"), "firmware not simulated");
    assert_eq!(of("Ch32v003"), Value::Null);
    let told = nihilo(&dir.0, &["explain", "Unmodelled"]).to_string();
    assert!(told.contains("firmware not simulated"), "{told}");
}

/// A node of a bus that got a line without its end puts nothing on the wires.
#[test]
fn a_line_that_nobody_ends_is_told() {
    let dir = Dir::new("parts-line");
    assert_eq!(nihilo(&dir.0, &["init", "--name", "thing"])["ok"], true);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    for (sent, told) in
        [("1ms send far \"123#00\\n\"", false), ("1ms send far \"123#00\"", true), ("1ms { send far \"12\"; send far \"3#\\n\" }", false)]
    {
        let with = text.replacen(
            "harness {",
            "net CH\n    net CL\n    harness {\n        far: CanNode\n        far.H -- CH\n        far.L -- CL\n        far.GND -- GND",
            1,
        );
        std::fs::write(&main, format!("use world/can-node\n{with}\nscenario bus for 2ms {{\n    at {sent}\n}}\n")).unwrap();
        let v = nihilo(&dir.0, &["check"]);
        assert_eq!(codes(&v).contains(&"S030"), told, "{sent}: {v:#}");
    }
}

#[test]
fn a_parameter_says_what_it_does() {
    let dir = Dir::new("parts-parameter");
    let v = nihilo(&dir.0, &["explain", "world/serial-node"]).to_string();
    assert!(v.contains("1: what it hears is written as hexadecimal numbers"), "{v}");
}

/// A driver has the supply of its motor as well, and what a maker has given up is offered with a word.
#[test]
fn a_line_says_the_higher_supply_and_the_end_of_a_part() {
    let dir = Dir::new("parts-aged");
    let of = |what: &str| ask(&dir, what)["result"]["parts"].as_array().unwrap().clone();
    // Allegro's sheet: VBB 8 V to 35 V, VDD 3 V to 5.5 V.
    assert_eq!(of("a4988")[0]["numbers"]["volts"], 35.0);
    assert_eq!(of("tja1050")[0]["lifecycle"], "obsolete");
    assert_eq!(of("bno055")[0]["lifecycle"], "not_recommended");
    assert_eq!(of("tja1051")[0]["lifecycle"], "active");
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["parts", "tja1050"]).current_dir(&dir.0).output().unwrap();
    let told = String::from_utf8(run.stdout).unwrap();
    let line = told.lines().find(|l| l.contains("Tja1050")).unwrap();
    assert!(line.ends_with("no longer made"), "{line}");
}
