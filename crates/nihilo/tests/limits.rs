//! What `sim` says of a machine whose joint gets more than its `torque`, or is faster than its `speed`: a flap that a motor
//! drives against the end of its range.

mod cli;

use cli::{Dir, nihilo};
use serde_json::Value;

const PACKAGE: &str = r#"package "1.0.0"
brief "A motor with brushes"
part Brushed {
    class harness
    brief "Turns a shaft"
    param inertia number 2e-6
    pin 1 P passive
    pin 2 N passive
    pin 3 SHAFT analog
    port out shaft { shaft SHAFT }
    model { dcmotor m P N ohms 2.05ohm henries 50uH kt 0.02 }
    behavior "brushed.c" { symbol brushed }
}
"#;
const MODEL: &str = r#"#include "nh_model.h"
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
    }
}
const nh_model brushed = {.name = "brushed", .power = power};
"#;
const DRIVE: &str = "use world/bench-supply, test/brushed
device Drive {
    net V 12V
    net GND ground
    net SHAFT
    harness {
        m: Brushed
        m.P -- V
        m.N -- GND
        m.SHAFT -- SHAFT
        bench: BenchSupply
        bench.P -- V
        bench.N -- GND
    }
    limits { supply-current 7A }
}
";
/// At a stand the motor gives 20 * 0.02 * 12 / 2.1 = 2.29 Nm at the joint; it turns at 30 rad/s.
const MACHINE: &str = "use drive
machine Flap {
    link stand { box 80mm x 80mm x 60mm; mass 1kg }
    link flap { box 1mm x 1mm x 200mm; mass 200g }
    joint hinge from stand to flap {
        hinge y
        at 0mm 0mm 60mm
        range 0deg..60deg
        speed 600rpm;  torque 3Nm
        drive drive/m.SHAFT ratio 20
        safe coast
    }
    drive: Drive { on stand at 0mm 0mm 5mm; set bench.volts 12V }
    limits { cable-drop 10% }
}
scenario shuts for 300ms { pose hinge 0deg; expect angle hinge 59deg..61deg by 250ms }
";

fn written(name: &str, machine: &str, package: &str) -> Dir {
    let dir = Dir::new(name);
    for (path, text) in [
        ("nihilo.toml", "[machine]\nname = \"flap\"\n"),
        ("hw/main.nhl", machine),
        ("drive/nihilo.toml", "[device]\nname = \"drive\"\n"),
        ("drive/hw/main.nhl", DRIVE),
        ("drive/packages/test/brushed/package.nhl", package),
        ("drive/packages/test/brushed/brushed.c", MODEL),
    ] {
        let file = dir.0.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    dir
}

/// Whether it passed, and severity, message and help of each J027.
fn sim(name: &str, old: &[(&str, &str)]) -> (bool, Vec<[String; 3]>) {
    let mut machine = MACHINE.to_string();
    for (old, new) in old {
        assert_eq!(machine.matches(old).count(), 1, "{old}");
        machine = machine.replace(old, new);
    }
    let dir = written(name, &machine, PACKAGE);
    let v = nihilo(&dir.0, &["sim"]);
    let text = |d: &Value, key: &str| d[key].as_str().unwrap_or("").to_string();
    let said = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == "J027");
    let passed = v["result"]["runs"][0]["passed"].as_bool().unwrap_or_else(|| panic!("{v:#}"));
    assert_eq!(passed, v["ok"], "{v:#}");
    (passed, said.map(|d| [text(d, "severity"), text(d, "message"), text(d, "help")]).collect())
}

/// Against its stop a joint without `stiffness` gets a blow of which nobody knows how hard it is; that is said, and no verdict.
/// One that gives way gets sqrt(k J) w at most and what the motor adds, and that is held against the source.
#[test]
fn a_blow_at_the_end_of_the_range() {
    let sim = |old: &[(&str, &str)]| sim("limits-blow", old);
    let (passed, said) = sim(&[][..]);
    assert!(passed && said.len() == 1, "{said:?}");
    assert!(said[0][0] == "warning" && said[0][1].contains("gets a blow of") && said[0][2].contains("`stiffness`"), "{said:?}");

    let (passed, said) = sim(&[("ratio 20", "ratio 20 stiffness 500Nm/rad")][..]);
    assert!(!passed && said.len() == 1 && said[0][0] == "error" && said[0][1].contains("it may bear 3Nm"), "{said:?}");

    // The rotor counts 20 * 20 * 2e-6 = 8e-4 kg m2. At no more than 30 rad/s it winds a spring of 5 Nm/rad up to 1.9 Nm, and a motor
    // that pushes on adds twice its 2.29 Nm at most.
    let (passed, said) = sim(&[("ratio 20", "ratio 20 stiffness 5Nm/rad"), ("torque 3Nm", "torque 6.5Nm")][..]);
    assert!(passed && said.is_empty(), "{said:?}");
}

#[test]
fn a_drive_that_goes_on_pushing() {
    let sim = |old: &[(&str, &str)]| sim("limits-push", old);
    let (passed, said) = sim(&[("torque 3Nm", "torque 2Nm")][..]);
    assert!(!passed && said.len() == 1 && said[0][0] == "error" && said[0][1].contains("for more than 10ms"), "{said:?}");
    let (passed, said) = sim(&[("speed 600rpm;  torque 3Nm", "speed 60rpm;  torque 9Nm"), ("ratio 20", "ratio 20 stiffness 5Nm/rad")][..]);
    assert!(!passed && said.len() == 1 && said[0][1].contains("its drive still pushes"), "{said:?}");
}

/// Nobody has to simulate to hear that a package leaves out how heavy a rotor is.
#[test]
fn a_rotor_of_unknown_weight() {
    let dir = written("limits-rotor", MACHINE, &PACKAGE.replace("    param inertia number 2e-6\n", ""));
    let said = nihilo(&dir.0, &["check"]);
    let told: Vec<_> = said["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == "B009").collect();
    assert!(told.len() == 1 && told[0]["severity"] == "warning", "{said:#}");
}
