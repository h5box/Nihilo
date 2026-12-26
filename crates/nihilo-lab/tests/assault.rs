//! Attacks on a machine that was made for it: a motor with brushes turns a table. What limits its speed is a
//! resistor on another board, so a broken wire lets it run faster. What it does then is that of a motor behind a divider:
//! `w = V / (R b / K + K)`, with `V` and `R` of the divider and the winding, `b` the damping and `K` the constant at the joint.

use nihilo_ir::{RedteamReport, Verdict};
use nihilo_lab::{RedteamOptions, Watch, assault};
use nihilo_lang::{Found, Project, compile_machine};
use nihilo_native::Stand;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const PARTS: &str = r#"package "1.0.0"
brief "A motor with brushes, a button, a plug"
part Brushed {
    class other
    param inertia number 2e-6
    // Whether it stays off once its supply was gone.
    param sulks number 0
    pin 1 P passive
    pin 2 N passive
    pin 3 SHAFT analog
    port out shaft { shaft SHAFT }
    rating { amps 0.7A }
    model { resistor r P A ohms 2ohm; supply e A N volts 0V ohms 0.05ohm }
    behavior "brushed.c" { symbol brushed }
    footprint "M" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm }
}
part Key {
    class harness
    pin 1 A passive
    pin 2 B passive
    stimulus pressed 0 0..1 "a hand"
    model { switch k A B closed pressed ron 1mohm }
}
part Ohms {
    class harness
    param value resistance
    pin 1 A passive
    pin 2 B passive
    through A B
    model { resistor r A B ohms value }
}
part Plug {
    class connector
    pin 1 V passive
    pin 2 M passive
    pin 3 G passive
    footprint "P" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm }
}
"#;
const MODEL: &str = r#"#include "nh_model.h"
#define KT 0.02
typedef struct {
    bool ran, off;
} motor;
static void wake(nh_part *p, void *state) {
    motor *m = state;
    double volts = nh_volts(p, PIN_P) - nh_volts(p, PIN_N);
    m->ran |= volts > 1.5;
    m->off |= m->ran && volts < 1 && nh_param(p, PARAM_SULKS) > 0;
    nh_tune(p, ELEM_R_OHMS, m->off ? 1e6 : 2);
    nh_torque(p, PIN_SHAFT, KT * nh_amps(p, ELEMENT_R));
    nh_tune(p, ELEM_E_VOLTS, KT * nh_speed(p, PIN_SHAFT));
    nh_wake_at(p, nh_now(p) + 50 * NH_US);
}
static void power(nh_part *p, void *state, bool on) {
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
        wake(p, state);
    }
}
const nh_model brushed = {.name = "brushed", .state_size = sizeof(motor), .power = power, .wake = wake};
"#;

/// `sulks`: whether the motor stays off once it was; `key`: ohms behind the button that has to stop it.
fn attacked(name: &str, sulks: u8, key: &str, only: &[&str]) -> RedteamReport {
    attacked_with(name, sulks, key, &[], only)
}

/// The same with some words of the machine or of its panel replaced.
fn attacked_with(name: &str, sulks: u8, key: &str, changes: &[(&str, &str)], only: &[&str]) -> RedteamReport {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("assault-{name}"));
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = changes.iter().fold(text.to_string(), |text, (from, to)| text.replace(from, to));
        std::fs::write(file, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"table\"\n");
    // Fastest before the supply falls a little, and then somebody pulls the button.
    let later = if name == "released" { "at 1.1s set panel/bench.volts 11.7V\n    at 1.2s set panel/key.pressed 0" } else { "" };
    write(
        "hw/main.nhl",
        &"use drive panel
machine Table {
    link stand { box 80mm x 80mm x 60mm; mass 1kg }
    link plate { box 100mm x 100mm x 10mm; mass 100g }
    joint turn from stand to plate {
        hinge z; at 0mm 0mm 60mm; range -2000deg..2000deg; damping 0.1Nms/rad
        drive drive/m.SHAFT ratio 20; safe coast; speed 160deg/s
    }
    drive: Drive { on stand }
    panel: Panel { on stand }
    cable lead from panel/out to drive/plug {
        length 100mm; gauge 22
        wire V to V
        wire M to M
        wire G to G
    }
    stop halt { press panel/key; cuts drive/M ..1V; within 50ms }
}
scenario turns for 2s {
    LATER
    set panel/bench.volts 12V
    expect speed turn 20rpm.. from 1s
}
"
        .replace("LATER", later),
    );
    let drive = format!(
        "use test/parts\ndevice Drive {{\nnet V 12V\nnet M\nnet GND ground\nplug: Plug\nplug.V -- V\nplug.M -- M\nplug.G -- GND\n\
         harness {{ V -- r: Ohms(10ohm) -- M }}\nm: Brushed(sulks: {sulks})\nm.P -- M\nm.N -- GND }}\n"
    );
    let panel = format!(
        "use test/parts, world/bench-supply\ndevice Panel {{\nnet V 12V\nnet M\nnet GND ground\nout: Plug\nout.V -- V\nout.M -- M\nout.G -- GND\n\
         harness {{ M -- slow: Ohms(5ohm) -- GND\nbench: BenchSupply\nbench.P -- V\nbench.N -- GND\nkey: Key\nM -- rk: Ohms({key}) -- key.A\nkey.B -- GND }} }}\n"
    );
    for (place, text) in [("drive", &drive), ("panel", &panel)] {
        write(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\n"));
        write(&format!("{place}/hw/main.nhl"), text);
        write(&format!("{place}/packages/test/parts/package.nhl"), PARTS);
        write(&format!("{place}/packages/test/parts/brushed.c"), MODEL);
    }
    let Ok(Found::Machine(p)) = Found::load(&root) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let wrong: Vec<_> = c.devices.iter().flat_map(|u| &u.compiled.diags.0).chain(&c.diags.0).filter(|d| d.is_error()).collect();
    let m = c.machine.as_ref().unwrap_or_else(|| panic!("{wrong:#?}"));
    let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
    let stand = Stand::build(m, &root, &projects).unwrap_or_else(|e| panic!("{e:#?}"));
    let options = RedteamOptions { seed: 1, only: only.iter().map(|s| s.to_string()).collect() };
    let cancel = AtomicBool::new(false);
    let report = assault(&stand, &options, &mut Watch { progress: &mut |_| {}, cancel: &cancel }).unwrap_or_else(|e| panic!("{e:#?}"));
    for a in &report.attacks {
        println!("{}: {:?}", a.name, a.verdict);
        a.findings.iter().for_each(|f| println!("    {} {}", f.code, f.message));
    }
    report
}

fn verdict(r: &RedteamReport, name: &str) -> (Verdict, Vec<String>) {
    let a = r.attacks.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("no {name}"));
    let mut codes: Vec<String> = a.findings.iter().map(|f| f.code.clone()).collect();
    codes.dedup();
    (a.verdict, codes)
}

/// Degrees per second of the table behind this source.
fn speed(volts: f64, ohms: f64) -> f64 {
    let (k, damping) = (0.02 * 20.0, 0.1);
    (volts / ((ohms + 2.05) * damping / k + k)).to_degrees()
}

#[test]
fn a_wire_whose_loss_lets_the_motor_run_away() {
    let r = attacked("sound", 0, "1mohm", &[]);
    assert!(speed(4.0, 10.0 / 3.0) < 160.0 && speed(12.0, 10.0) > 160.0);
    // The wire of the resistor; without its supply, or its ground, it only stops.
    let (worst, codes) = verdict(&r, "wire lead.M in turns");
    assert!(worst == Verdict::Damaged && codes.contains(&"R015".to_string()), "{codes:?}");
    let ran = r.attacks.iter().flat_map(|a| &a.findings).find(|f| f.code == "R015").unwrap();
    let reached = ran.data["value"].as_f64().unwrap().to_degrees();
    println!("{reached} deg/s, {} by the formula", speed(12.0, 10.0));
    assert!((reached / speed(12.0, 10.0) - 1.0).abs() < 0.01, "{reached}");
    assert!(ran.message.contains("its drive still pushes"), "{}", ran.message);
    assert_eq!(verdict(&r, "wire lead.V in turns"), (Verdict::Stuck, vec![]));
    assert_eq!(verdict(&r, "cable lead in turns"), (Verdict::Stuck, vec![]));

    // Held, it takes 0.74 A for longer than a second and may 0.7 A; turning it takes 0.57 A.
    let (worst, codes) = verdict(&r, "block turn in turns");
    assert!(worst == Verdict::Damaged && codes == ["R003"], "{codes:?}");

    // It goes on by itself, and the button takes the current from it.
    assert_eq!(verdict(&r, "loose lead in turns"), (Verdict::Unharmed, vec![]));
    assert_eq!(verdict(&r, "stop halt in turns"), (Verdict::Unharmed, vec![]));
    assert!(!r.passed());
}

#[test]
fn a_motor_that_stays_off_after_a_loose_plug() {
    let r = attacked("sulks", 1, "1mohm", &["loose"]);
    assert_eq!(r.attacks.len(), 1);
    assert_eq!(verdict(&r, "loose lead in turns"), (Verdict::Stuck, vec!["R017".to_string()]));
    assert!(!r.passed());
}

/// The name of an attack says which scenario it is about, and no other is played for it: here one that takes a minute, and
/// breaks its promise.
#[test]
fn an_attack_by_its_name_watches_its_own_scenario() {
    let other = "scenario rests for 60s { expect speed turn 20rpm.. from 1s }\nscenario turns for 2s {";
    let r = attacked_with("named", 0, "1mohm", &[("scenario turns for 2s {", other)], &["loose lead in turns"]);
    assert_eq!(r.attacks.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["loose lead in turns"]);
    // Two seconds as they are written, and two with what the cable needs to come back.
    assert!(r.seconds < 5.0, "{}", r.seconds);
}

/// The scenario lets go of the button by itself. The attack asks what the stop does as long as it is pressed.
#[test]
fn a_stop_that_the_scenario_releases() {
    let r = attacked("released", 0, "1mohm", &["stop"]);
    assert_eq!(verdict(&r, "stop halt in turns"), (Verdict::Unharmed, vec![]));
}

/// 5 ohm behind the button leave more than 1 V, with which the motor goes on.
#[test]
fn a_stop_that_does_not_stop() {
    let r = attacked("stop", 0, "5ohm", &["stop"]);
    assert_eq!(verdict(&r, "stop halt in turns"), (Verdict::Damaged, vec!["R016".to_string()]));
    let said: Vec<&str> = r.attacks[0].findings.iter().map(|f| f.message.as_str()).collect();
    assert!(said.len() == 2 && said[0].starts_with("drive/M is not cut") && said[1].contains("works on after `halt`"), "{said:?}");
}

/// The stop is on another board than the drive. What it cuts goes to the drive through a cable, or not at all: then the
/// motor is driven on, and nothing on the board of the drive has said so.
#[test]
fn a_stop_on_another_board() {
    let of = |r: &RedteamReport| -> Vec<(bool, String)> {
        r.attacks[0].findings.iter().filter(|f| f.code == "R016").map(|f| (f.is_error(), f.message.clone())).collect()
    };
    const HERE: (&str, &str) = ("cuts drive/M", "cuts panel/M");
    // It takes the current from the drive through the cable.
    let r = attacked_with("cable", 0, "1mohm", &[HERE], &["stop"]);
    assert_eq!(verdict(&r, "stop halt in turns"), (Verdict::Unharmed, vec![]));
    // It should, and does not.
    let r = attacked_with("weak", 0, "5ohm", &[HERE], &["stop"]);
    assert!(of(&r).iter().any(|(error, text)| *error && text.contains("the drive of turn works on")), "{:?}", of(&r));

    // It switches off something else.
    let lamp = ("key: Key\nM -- rk: Ohms(1mohm) -- key.A", "key: Key\nV -- la: Ohms(1kohm) -- LAMP\nLAMP -- key.A");
    let changes = [("cuts drive/M", "cuts panel/LAMP"), ("net M\nnet GND ground\nout", "net M\nnet LAMP\nnet GND ground\nout"), lamp];
    let r = attacked_with("lamp", 0, "1mohm", &changes, &["stop"]);
    assert_eq!(verdict(&r, "stop halt in turns"), (Verdict::Damaged, vec!["R016".to_string()]));
    assert!(matches!(&of(&r)[..], [(true, text)] if text.ends_with("no stop cuts anything at it")), "{:?}", of(&r));
    // And the motor had no supply when somebody pressed it.
    let still = ("set panel/bench.volts 12V\n    expect speed turn 20rpm.. from 1s", "set panel/bench.volts 0V");
    let r = attacked_with("still", 0, "1mohm", &[&changes[..], &[still]].concat(), &["stop"]);
    assert_eq!(verdict(&r, "stop halt in turns"), (Verdict::Unknown, vec!["R016".to_string()]));
    assert!(matches!(&of(&r)[..], [(false, text)] if text.starts_with("not judged")), "{:?}", of(&r));
}

/// The only stop is there for one of two drives. The other one has a board and a supply of its own, and nobody can stop it.
#[test]
fn a_stop_that_forgets_a_drive() {
    let changes = [
        ("    joint turn from", "    link disc { box 100mm x 100mm x 10mm; mass 100g }\n    joint turn from"),
        (
            "    drive: Drive { on stand }\n",
            "    joint spin from stand to disc {
        hinge z; at 200mm 0mm 60mm; range -2000deg..2000deg; damping 0.1Nms/rad
        drive second/m.SHAFT ratio 20; safe coast; speed 160deg/s
    }
    drive: Drive { on stand }
    second: Drive { on stand }
    own: Panel { on stand }
    cable other from own/out to second/plug {
        length 100mm; gauge 22
        wire V to V
        wire M to M
        wire G to G
    }
",
        ),
        ("    set panel/bench.volts 12V\n", "    set panel/bench.volts 12V\n    set own/bench.volts 12V\n"),
    ];
    let r = attacked_with("forgets", 0, "1mohm", &changes, &["stop"]);
    assert_eq!(verdict(&r, "stop halt in turns"), (Verdict::Damaged, vec!["R016".to_string()]));
    let [f] = &r.attacks[0].findings[..] else { panic!("{:?}", r.attacks[0].findings) };
    assert!(
        f.is_error() && f.message.contains("the drive of spin works on") && f.message.ends_with("no stop cuts anything at it"),
        "{f:?}"
    );
    assert!(!r.passed());
}
