//! A device with a side that an isolator keeps apart, as somebody uses the program: what knows both grounds works, and the rest says so.

mod cli;

use cli::{Dir, codes, nihilo};

const DEVICE: &str = "use passive\nuse world/bench-supply\nuse isolator/iso1540\ndevice Far {\n\
    brief \"A wire that comes over a gap\"\n\
    net GND ground\n net FGND ground\n net V3 3.3V\n net F5 5V over FGND\n net SDA\n net FAR_SDA\n\
    iso: Iso1540dr\n iso.VCC1 -- F5\n iso.GND1 -- FGND\n iso.VCC2 -- V3\n iso.GND2 -- GND\n\
    iso.SDA1 -- FAR_SDA -- up1: Res(2.2kohm) -- F5\n iso.SDA2 -- SDA -- up2: Res(2.2kohm) -- V3\n\
    iso.SCL1 -- up3: Res(2.2kohm) -- F5\n iso.SCL2 -- up4: Res(2.2kohm) -- V3\n\
    harness { near: BenchSupply\n near.P -- V3\n near.N -- GND\n far: BenchSupply\n far.P -- F5\n far.N -- FGND }\n\
    safety { volts FAR_SDA ..6V }\n}\n\
    scenario rests for 5ms { set near.volts 3.3V; set far.volts 5V; expect volts F5 4.9V..5.1V from 1ms; expect volts FAR_SDA 4.9V..5.1V from 1ms; \
    expect volts SDA 3.2V..3.4V from 1ms }\n";

#[test]
fn what_knows_one_ground_says_so() {
    let dir = Dir::new("second-ground");
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"far\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), DEVICE).unwrap();
    for command in ["check", "sim"] {
        let v = nihilo(&dir.0, &[command]);
        assert!(v["ok"] == true, "{command}: {v:#}");
    }
    for command in ["fab", "redteam", "faults"] {
        let v = nihilo(&dir.0, &[command]);
        assert!(v["ok"] == false && codes(&v).contains(&"E085"), "{command}: {v:#}");
        let said = v["diagnostics"].to_string();
        assert!(said.contains("FGND beside GND"), "{command}: {said}");
    }
}

/// What is wrong, by code, with the same device and one thing more that reaches from one side to the other.
fn checked(name: &str, uses: &str, more: &str) -> Vec<(String, String)> {
    checked_in(DEVICE, name, uses, more)
}

fn checked_in(device: &str, name: &str, uses: &str, more: &str) -> Vec<(String, String)> {
    let dir = Dir::new(name);
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"far\"\nversion = \"0.1.0\"\n").unwrap();
    assert!(device.starts_with("use passive\n") && device.contains("\nharness {"));
    let source =
        device.replacen("use passive\n", &format!("use passive\n{uses}"), 1).replacen("\nharness {", &format!("\n{more}\nharness {{"), 1);
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let v = nihilo(&dir.0, &["check"]);
    let text = |d: &serde_json::Value, key: &str| d[key].as_str().unwrap().to_string();
    let wrong = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] == "error");
    wrong.map(|d| (text(d, "code"), text(d, "message"))).collect()
}

#[test]
fn only_what_is_made_for_it_reaches_over_the_gap() {
    let none: [(&str, &str, &str); 5] = [
        ("bleeder", "", "FGND -- away: Res(1Mohm) -- GND\n FGND -- edge: Cap(1nF, volts: 50V) -- GND"),
        (
            "optocoupler",
            "use isolator/el817s\n",
            "net LAMP\n net SEEN\n o: El817s\n F5 -- r1: Res(1kohm) -- LAMP\n o.A -- LAMP\n o.K -- FGND\n\
             o.C -- SEEN -- r2: Res(10kohm) -- V3\n o.E -- GND",
        ),
        (
            "two windings",
            "use power/b0505s\n",
            "net V5 5V\n harness { feeds: BenchSupply\n feeds.P -- V5\n feeds.N -- GND }\n net G5 5V over FGND\n c: B0505s\n c.VIN -- V5\n c.GND -- GND\n c.VOUT -- G5\n c.GND_OUT -- FGND\n\
             G5 -- draws: Res(1kohm) -- FGND\n V5 -- cin: Cap(4.7uF, volts: 25V) -- GND\n board { place cin near c.VIN within 9mm }",
        ),
        (
            "relay",
            "use relay/srd\nuse diode/schottky\n",
            "net V5 5V\n harness { feeds: BenchSupply\n feeds.P -- V5\n feeds.N -- GND }\n net LOAD over FGND\n k: Srd05\n k.COIL1 -- V5\n k.COIL2 -- GND\n GND -- back: Schottky(1A, volts: 40V) -- V5\n k.COM -- F5\n k.NO -- LOAD\n\
             LOAD -- draws: Res(1kohm) -- FGND",
        ),
        (
            "logic",
            "use isolator/adum1201\n",
            "u: Adum1201arzRl7\n u.VDD1 -- V3\n u.GND1 -- GND\n u.VDD2 -- F5\n u.GND2 -- FGND\n u.VIA -- FAR_SDA\n u.VIB -- SDA",
        ),
    ];
    for (name, uses, more) in none {
        assert_eq!(checked(name, uses, more), [], "{name}");
    }
    let bridges = [
        ("resistor between the grounds", "FGND -- over: Res(10ohm) -- GND", "over", ["FGND", "GND"]),
        ("supply to the other side", "V3 -- over: Res(10kohm) -- FAR_SDA", "over", ["V3", "FAR_SDA"]),
        ("clamp", "GND -- over: Schottky(1A, volts: 40V) -- F5", "over", ["GND", "F5"]),
    ];
    for (name, more, part, nets) in bridges {
        let wrong = checked(name, "use diode/schottky\n", more);
        // A resistor between the grounds alone leaves the voltages of both sides what they are.
        let told = format!("FGND, which {part} holds against GND");
        let held = wrong.iter().all(|(code, text)| code == "E085" && text.contains(&told));
        assert!(held || nets == ["FGND", "GND"] && wrong.len() == 1 && wrong[0].0 == "C086", "{name}: {wrong:?}");
        // Without a voltage of the other side to measure the rule itself speaks.
        let plain = DEVICE.replace("expect volts F5 4.9V..5.1V from 1ms; expect volts FAR_SDA 4.9V..5.1V from 1ms; ", "");
        let plain = plain.replace("safety { volts FAR_SDA ..6V }\n", "");
        let said = checked_in(&plain, name, "use diode/schottky\n", more);
        assert!(said.len() == 1 && said[0].0 == "C086" && said[0].1.starts_with(&format!("{part} joins two sides")), "{name}: {said:?}");
        assert!(nets.iter().all(|n| said[0].1.contains(n)), "{name}: {said:?}");
    }
}

/// A chip that listens on the wrong side has no element that leads there: its pin counts from its own ground.
#[test]
fn a_chip_belongs_to_the_side_of_its_ground() {
    let gate = |input: &str| {
        format!(
            "net OUT\n u: Sn74lvc1g34\n u.VCC -- V3\n u.GND -- GND\n u.A -- {input}\n u.Y -- OUT\n V3 -- cu: Cap(100nF, volts: 25V) -- GND\n board {{ place cu near u.VCC within 5mm }}"
        )
    };
    assert_eq!(checked("near", "use logic/sn74lvc1g34\n", &gate("SDA")), []);
    let said = checked("far", "use logic/sn74lvc1g34\n", &gate("FAR_SDA"));
    assert!(said.len() == 1 && said[0].0 == "C086" && said[0].1.contains("its A is at FAR_SDA, which counts from FGND"), "{said:?}");
    // Of an isolator too each input listens on its own side only.
    let isolator = "u: Adum1201arzRl7\n u.VDD1 -- V3\n u.GND1 -- GND\n u.VDD2 -- F5\n u.GND2 -- FGND\n u.VIA -- FAR_SDA\n u.VIB -- FAR_SDA";
    let wrong = checked("far input", "use isolator/adum1201\n", isolator);
    // 5 V at an input that runs from 3.3 V are too much besides.
    assert!(wrong.iter().all(|(code, _)| code == "C086" || code == "C010"), "{wrong:?}");
    assert!(wrong.iter().any(|(code, text)| code == "C086" && text.contains("its VIB is at FAR_SDA, which counts from FGND")), "{wrong:?}");
}
