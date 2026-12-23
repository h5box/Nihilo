//! The commands the way a person or an agent uses them: from an empty directory.

mod cli;

use cli::{Dir, codes, nihilo};
use serde_json::Value;

#[test]
fn templates_start_clean() {
    let dir = Dir::new("templates");
    for from in ["blank", "sentinel"] {
        let made = nihilo(&dir.0, &["init", from, "--from", from]);
        assert_eq!(made["ok"], true, "{made:#}");
        let project = dir.0.join(from);
        assert!(project.join("AGENTS.md").exists());
        let found = nihilo(&project, &["check"]);
        assert_eq!(found["ok"], true, "{found:#}");
        assert_eq!(codes(&found), [""; 0]);
        // The first check wrote the lock file, the next one agrees with it.
        assert_eq!(nihilo(&project, &["check", "--locked"])["ok"], true);
        assert_eq!(codes(&nihilo(&dir.0, &["init", from, "--from", from])), ["E001"]);
    }
}

#[test]
fn add_wires_by_type() {
    let dir = Dir::new("add");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let wrote = |v: &Value| -> Vec<String> {
        assert_eq!(v["ok"], true, "{v:#}");
        v["result"]["added"][0]["wrote"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
    };

    let first = nihilo(&dir.0, &["add", "sensor/sht40", "--name", "env"]);
    assert_eq!(wrote(&first), ["env: Sht40", "V3V3 -- env.VDD", "GND -- env.VSS", "mcu.i2c(bus) -- env.i2c"]);
    assert_eq!(first["result"]["added"][0]["headers"][0], "sht40_drv.h");
    // The second device on the bus joins it; names stay unique.
    let second = nihilo(&dir.0, &["add", "display/oled-096"]);
    assert_eq!(wrote(&second)[3], "mcu.i2c(bus) -- oled096.i2c");
    let clash = nihilo(&dir.0, &["add", "sensor/sht40", "--name", "env"]);
    assert_eq!(wrote(&clash)[0], "env2: Sht40");
    let found: Vec<&str> = clash["result"]["findings"].as_array().unwrap().iter().map(|d| d["code"].as_str().unwrap()).collect();
    assert!(found.contains(&"C012"), "two sensors with one address: {found:?}");

    // Simulated parts go into the harness, links of a chain only get a `use`.
    nihilo(&dir.0, &["add", "world/terminal", "--name", "term"]);
    assert_eq!(wrote(&nihilo(&dir.0, &["add", "switch/ts1187a"])), [""; 0]);
    let text = std::fs::read_to_string(&main).unwrap();
    let harness = &text[text.find("harness {").unwrap()..];
    assert!(harness[..harness.find("\n    }").unwrap()].contains("term: Terminal"), "{text}");
    assert_eq!(text.matches("use sensor/sht40").count(), 1);
    assert!(text.contains("use switch/ts1187a"));
}

#[test]
fn add_makes_missing_supplies_but_not_voltages() {
    let dir = Dir::new("supply");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let bare = "device Thing {\n    net GND ground\n}\n";
    std::fs::write(&main, bare).unwrap();
    let refused = nihilo(&dir.0, &["add", "sensor/sht40"]);
    assert_eq!(codes(&refused), ["E061"]);
    assert_eq!(std::fs::read_to_string(&main).unwrap(), bare, "a refused package leaves no trace");

    let v = nihilo(&dir.0, &["add", "power/usb-c-3v3", "--name", "usb"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let text = std::fs::read_to_string(&main).unwrap();
    assert!(text.contains("net VBUS 5V") && text.contains("net V3V3 3.3V") && text.contains("usb.v3v3 -- V3V3"), "{text}");
    assert_eq!(nihilo(&dir.0, &["add", "sensor/sht40"])["ok"], true);
}

/// Whoever edits a package of the project knows that it changed.
#[test]
fn own_packages_change_without_a_word() {
    let dir = Dir::new("own");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("use test/mark\n{text}")).unwrap();
    let package = dir.0.join("packages/test/mark/package.nhl");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    for version in ["1.0.0", "1.1.0"] {
        std::fs::write(&package, format!("package \"{version}\"\nmodule Mark {{ port gnd ground }}\n")).unwrap();
        assert_eq!(codes(&nihilo(&dir.0, &["check"])), [""; 0]);
        let lock = std::fs::read_to_string(dir.0.join("nihilo.lock")).unwrap();
        assert!(lock.contains("test/mark") && lock.contains(version), "{lock}");
    }
}

#[test]
fn mistakes_have_codes() {
    let dir = Dir::new("mistakes");
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E001"]);
    nihilo(&dir.0, &["init", "--name", "thing"]);
    assert_eq!(codes(&nihilo(&dir.0, &["add", "sensor/sht41"])), ["E010"]);
    assert_eq!(codes(&nihilo(&dir.0, &["add", "passive", "--type", "Coil"])), ["E030"]);
    assert_eq!(codes(&nihilo(&dir.0, &["explain", "C999"])), ["E010"]);
    for known in ["language", "workflow", "C013", "Buzzer", "mcu/ch32v003"] {
        assert_eq!(nihilo(&dir.0, &["explain", known])["ok"], true, "{known}");
    }
}
