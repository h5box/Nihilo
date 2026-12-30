//! Scenarios in which a pin comes off, `at 15s cut co2.SDA`. What a formula or a wire that was left out of the source says is
//! what has to come out.

mod cli;

use cli::{Dir, codes, copied, nihilo};
use serde_json::Value;

/// 3 V across two times 1 Mohm, with 1 nF at the middle: 0.5 ms while both are there, 1 ms with one. A capacitor for 50 V keeps
/// all but 1 % of its value at 1.5 V.
const DIVIDER: &str = r#"
use passive
use world/bench-supply

device Divider {
    net V 3V
    net MID
    net GND ground
    V -- upper: Res(1M) -- MID -- lower: Res(1M) -- GND
    MID -- c: Cap(1nF, 50V) -- GND
    harness {
        supply: BenchSupply
        supply.P -- V
        supply.N -- GND
    }
}

scenario stays for 20ms {
    set supply.volts 3V
    expect volts MID 1.49V..1.51V from 10ms
}

scenario loose for 20ms {
    set supply.volts 3V
    at 10ms cut upper.B for 2ms
    expect volts MID 1.49V..1.51V from 9ms to 10ms
    // 1.5 V x exp(-1) = 0.552 V and 1.5 V x exp(-2) = 0.203 V
    expect volts MID 0.54V..0.56V from 10.998ms to 11.002ms
    expect volts MID 0.198V..0.208V from 11.99ms to 12ms
    // 1.5 V - 1.297 V x exp(-1) = 1.023 V
    expect volts MID 1.01V..1.035V from 12.498ms to 12.502ms
}

scenario gone for 20ms {
    set supply.volts 3V
    cut lower.A
    expect volts MID 2.9V.. from 19ms
}
"#;

fn divider(dir: &Dir, source: &str) {
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"divider\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
}

fn passed(v: &Value) -> Vec<(&str, bool)> {
    v["result"]["runs"].as_array().unwrap().iter().map(|r| (r["scenario"].as_str().unwrap(), r["passed"] == true)).collect()
}

#[test]
fn a_capacitor_empties_by_its_formula_while_a_joint_is_open() {
    let dir = Dir::new("torn-divider");
    divider(&dir, DIVIDER);
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(v["ok"], true, "{v:#}");
    assert_eq!(passed(&v), [("stays", true), ("loose", true), ("gone", true)]);
    // One by its name, and what was not touched is not told of a device with more parts than it has.
    let v = nihilo(&dir.0, &["sim", "gone"]);
    assert_eq!(passed(&v), [("gone", true)]);
    assert!(!v.to_string().contains("(cut)"), "{v:#}");
    // The promise of the joint that holds is broken by the one that does not.
    divider(&dir, &DIVIDER.replace("expect volts MID 2.9V.. from 19ms", "expect volts MID 1.49V..1.51V from 19ms"));
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(passed(&v), [("stays", true), ("loose", true), ("gone", false)]);
}

/// Its firmware says `ERR sensor`, and until now nobody could make it say so.
#[test]
fn a_firmware_misses_the_sensor_whose_data_pin_comes_off() {
    let dir = Dir::new("torn-sentinel");
    let at = copied(&dir, "sentinel");
    let path = at.join("hw/main.nhl");
    let more = "\nscenario comes-off for 4s {\n    set host.volts 5V\n    at 2s cut env.SDA\n    expect term never \"ERR\" to 2s\n    expect term \"ERR sensor\" from 2s\n}\n";
    let source = std::fs::read_to_string(&path).unwrap() + more;
    std::fs::write(&path, source).unwrap();
    let v = nihilo(&at, &["sim", "comes-off"]);
    assert_eq!((v["ok"] == true, passed(&v)), (true, vec![("comes-off", true)]), "{v:#}");
    // The board that is made of it has no switch.
    let v = nihilo(&at, &["check"]);
    assert_eq!(v["ok"], true, "{v:#}");
    assert!(!v.to_string().contains("(cut)"), "{v:#}");
}

#[test]
fn what_cannot_come_off_is_said() {
    let dir = Dir::new("torn-wrong");
    for (pin, says) in [("upper", "there is no pin `upper`"), ("upper.9", "there is no pin `upper.9`"), ("nobody.A", "there is no pin")] {
        divider(&dir, &DIVIDER.replace("cut lower.A", &format!("cut {pin}")));
        let v = nihilo(&dir.0, &["check"]);
        assert!(codes(&v).contains(&"E040") && v.to_string().contains(says), "{pin}: {v:#}");
    }
    divider(&dir, DIVIDER);
    let v = nihilo(&dir.0, &["sim", "gone", "--live=1"]);
    assert!(v["ok"] == false && codes(&v).contains(&"T002"), "{v:#}");
    // Whoever attacks a device goes by the scenarios in which it is whole, and says so.
    let v = nihilo(&dir.0, &["redteam", "first"]);
    assert!(codes(&v).contains(&"S052"), "{v:#}");
}
