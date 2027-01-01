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
