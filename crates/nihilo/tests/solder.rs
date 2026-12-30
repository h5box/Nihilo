//! Wires that are soldered into holes of two boards: what flows in them, what a scenario cuts, and what the pages for whoever builds it say.

mod cli;

use cli::{Dir, nihilo};
use serde_json::Value;

/// Four holes in one part, or one hole.
const HOLES: &str = r#"package "1.0.0"
part Four {
    class test-point
    pin 1 BATP passive
    pin 2 BATM passive
    pin 3 MOTM passive
    pin 4 MOTP passive
    footprint "HOLES-4" {
        pad 1 tht circle 2.4mm x 2.4mm at 0mm 0mm drill 1.4mm
        pad 2 tht circle 2.4mm x 2.4mm at 4.6mm 0mm drill 1.4mm
        pad 3 tht circle 2.4mm x 2.4mm at 9.8mm 0mm drill 1.4mm
        pad 4 tht circle 2.4mm x 2.4mm at 14.4mm 0mm drill 1.4mm
        body 16mm x 2.4mm x 0.1mm at 7.2mm 0mm 0mm leads 1.6mm
    }
}
part Hole {
    class test-point
    pin 1 P passive
    footprint "HOLE-1" {
        pad 1 tht circle 2.4mm x 2.4mm at 0mm 0mm drill 1.4mm
        body 2.4mm x 2.4mm x 0.1mm leads 1.6mm
    }
}
"#;
const GRIP: &str = r#"use passive, world/bench-supply, my/holes
device Grip {
    brief "Gives 5 V"
    net VCC 5V amps 1A
    net GND ground amps 1A
    leads: Four
    leads.BATP -- VCC
    leads.BATM -- GND
    leads.MOTP -- VCC
    leads.MOTM -- GND
    harness {
        s: BenchSupply
        s.P -- leads.BATP
        s.N -- leads.BATM
    }
    limits { supply-current 1A }
}
scenario runs for 5ms { at 0s set s.volts 5V; expect volts VCC 4.9V..5.1V from 1ms }
"#;
const LAMP: &str = r#"use passive, world/bench-supply, my/holes
device Load {
    brief "Takes 5 mA"
    net VCC 5V amps 1A
    net GND ground amps 1A
    bat_p: Hole
    bat_p.P -- VCC
    bat_m: Hole
    bat_m.P -- GND
    VCC -- r: PowerRes(1kohm) -- GND
    harness {
        s: BenchSupply
        s.P -- bat_p.P
        s.N -- bat_m.P
    }
    limits { supply-current 6mA }
}
scenario runs for 5ms { at 0s set s.volts 5V; expect volts VCC 4.9V..5.1V from 1ms }
"#;
const MACHINE: &str = r#"use grip load
machine Fan {
    brief "A board that feeds another by two wires"
    grip: Grip { with s }
    load: Load { without s }
    cable power from grip/leads to load/bat_p load/bat_m {
        length 1000mm
        section 0.25mm2
        wire MOTP to bat_p
        wire MOTM to bat_m
    }
}
scenario runs for 20ms {
    at 10ms cut power.MOTM
    expect volts load/VCC 4.9V..5V from 1ms to 9ms
    expect volts load/VCC ..0.1V from 12ms
}
scenario loses for 20ms {
    at 10ms cut power.bat_p for 5ms
    expect volts load/VCC ..0.1V from 12ms to 14ms
    expect volts load/VCC 4.9V..5V from 17ms
}
"#;

fn project(name: &str) -> Dir {
    let dir = Dir::new(name);
    let write = |name: &str, text: &str| {
        let path = dir.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"fan\"\nversion = \"0.1.0\"\n");
    write("hw/main.nhl", MACHINE);
    for (device, text) in [("grip", GRIP), ("load", LAMP)] {
        write(&format!("{device}/nihilo.toml"), &format!("[device]\nname = \"{device}\"\nversion = \"0.1.0\"\n"));
        write(&format!("{device}/hw/main.nhl"), text);
        write(&format!("{device}/packages/my/holes/package.nhl"), HOLES);
    }
    dir
}

#[test]
fn a_soldered_cable_carries_and_can_be_cut() {
    let dir = project("solder-sim");
    let v = nihilo(&dir.0, &["sim"]);
    let runs = v["result"]["runs"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    let checks: Vec<bool> = runs.iter().flat_map(|r| r["checks"].as_array().unwrap()).map(|c| c["passed"].as_bool().unwrap()).collect();
    assert_eq!(checks, [true; 4], "{v:#}");
}

#[test]
fn whoever_builds_it_is_told_to_solder() {
    let dir = project("solder-pages");
    let v = nihilo(&dir.0, &["check"]);
    let codes: Vec<&str> = v["diagnostics"].as_array().unwrap().iter().map(|d: &Value| d["code"].as_str().unwrap()).collect();
    assert!(!codes.iter().any(|c| ["C041", "J001", "J002"].contains(c)), "{v:#}");
    let v = nihilo(&dir.0, &["solids"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let page = std::fs::read_to_string(dir.0.join("build/solids/wiring.html")).unwrap();
    assert!(page.contains("Solder in 1 cable of 1000 mm.") && !page.contains("Plug in"), "{page}");
    assert!(page.contains("Each wire has its own hole:") && page.contains(".MOTP - ") && page.contains(".MOTM - "), "{page}");
    let v = nihilo(&dir.0, &["fab"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let read = |file: &str| std::fs::read_to_string(dir.0.join("build/fab").join(file)).unwrap();
    let wires = read("cables.csv");
    assert_eq!(wires.matches("none: soldered").count(), 4, "{wires}");
    let order = read("order.md");
    assert!(order.contains("MOTP to bat_p, MOTM to bat_m, 0.25 mm2 | soldered | soldered |"), "{order}");
}
