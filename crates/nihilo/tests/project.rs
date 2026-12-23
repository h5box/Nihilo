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

/// The sample is a start for one's own device, which goes by its own name.
#[test]
fn the_sample_takes_another_name() {
    let dir = Dir::new("renamed");
    assert_eq!(nihilo(&dir.0, &["init", "weather", "--from", "sentinel"])["result"]["name"], "weather");
    let project = dir.0.join("weather");
    let found = nihilo(&project, &["check"]);
    assert_eq!((found["ok"].as_bool(), found["result"]["device"].as_str()), (Some(true), Some("weather")), "{found:#}");
    let text = std::fs::read_to_string(project.join("hw/main.nhl")).unwrap();
    assert!(text.contains("device Weather {") && text.contains("expect term \"weather 0.1.0\""), "{text}");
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
    // What a regulator takes lies above what it makes, whatever the others run on.
    let regulator = nihilo(&dir.0, &["add", "power/ap2112k", "--name", "ldo"]);
    assert!(wrote(&regulator).contains(&"VBUS -- ldo.VIN".to_string()), "{regulator:#}");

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
fn add_inserts_lines_and_touches_nothing_else() {
    let dir = Dir::new("lines");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    for name in ["foo bar", "3x", "a--b", "", "x: Res(1k) -- GND //"] {
        assert_eq!(codes(&nihilo(&dir.0, &["add", "sensor/sht40", "--name", name])), ["E021"], "{name}");
        assert_eq!(std::fs::read_to_string(&main).unwrap(), text);
    }
    // Some editors end lines with two characters.
    let text = text.replace('\n', "\r\n");
    std::fs::write(&main, &text).unwrap();
    assert_eq!(nihilo(&dir.0, &["add", "sensor/sht40"])["ok"], true);
    let after = std::fs::read_to_string(&main).unwrap();
    assert!(after.contains("sht40: Sht40\r\n"), "{after:?}");
    assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
    let mut lines = after.split_inclusive('\n');
    assert!(text.split_inclusive('\n').all(|old| lines.any(|l| l == old)), "{after:?}");
    // A line behind the last wire would be outside.
    let tight = "use mcu/ch32v003\ndevice X {\nnet V3 3.3V\nnet GND ground\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND }\n";
    std::fs::write(&main, tight).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["add", "sensor/sht40"])), ["E020"]);
    assert_eq!(std::fs::read_to_string(&main).unwrap(), tight);
}

#[test]
fn what_updates_the_lock_file_says_so() {
    let dir = Dir::new("lock");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    assert_eq!(nihilo(&dir.0, &["check"])["ok"], true);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, &text[..text.find("scenario").unwrap()]).unwrap();
    let lock = dir.0.join("nihilo.lock");
    let text = std::fs::read_to_string(&lock).unwrap();
    let at = text.find("sha256 = \"").unwrap() + 10;
    std::fs::write(&lock, format!("{}{}{}", &text[..at], "0".repeat(64), &text[at + 64..])).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["fab"])), ["E012", "E040"]);
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), text);
}

/// A scenario that expects nothing passes whatever the device does.
#[test]
fn a_package_takes_a_promise() {
    let dir = Dir::new("promise");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let mute: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("expect")).collect();
    std::fs::write(&main, mute.join("\n")).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["fab"])), ["E040"]);
    // An earlier package must not be taken for one of this run.
    std::fs::create_dir_all(dir.0.join("build/fab")).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["fab"])), ["E040", "F040"]);
}

/// `nihilo check --json > answer.json` on a full disk.
#[cfg(target_os = "linux")]
#[test]
fn an_answer_that_gets_lost_is_a_failure() {
    let dir = Dir::new("lost");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let full = std::fs::File::options().write(true).open("/dev/full").unwrap();
    let mut check = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
    let out = check.current_dir(&dir.0).args(["check", "--json"]).stdout(full).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8(out.stderr).unwrap().starts_with("cannot write the answer"));
}

#[test]
fn mistakes_have_codes() {
    let dir = Dir::new("mistakes");
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E001"]);
    nihilo(&dir.0, &["init", "--name", "thing"]);
    assert_eq!(codes(&nihilo(&dir.0, &["add", "sensor/sht41"])), ["E010"]);
    assert_eq!(codes(&nihilo(&dir.0, &["add", "passive", "--type", "Coil"])), ["E030"]);
    assert_eq!(codes(&nihilo(&dir.0, &["explain", "C999"])), ["E010"]);
    // What was added to a device with errors is no news.
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, text.replace("for 3s", "for 3s 4s")).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E021"]);
    for known in ["language", "workflow", "C013", "Buzzer", "mcu/ch32v003"] {
        assert_eq!(nihilo(&dir.0, &["explain", known])["ok"], true, "{known}");
    }
}
