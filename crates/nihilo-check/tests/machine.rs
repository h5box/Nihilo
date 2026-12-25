//! What is wrong with a machine, on two boards of made-up parts and a cable between them.

use nihilo_check::{check_machine, numbers};
use nihilo_ir::machine::Machine;
use nihilo_ir::{Diag, Severity};
use nihilo_lang::{Found, compile_machine};
use std::path::PathBuf;

const PARTS: &str = "package \"1.0.0\"\n\
    part Bench { class harness; pin 1 P power-out; pin 2 N ground; stimulus volts 12V 0V..30V \"supply\"; model { supply s P N volts volts } }\n\
    part Probe { class harness; pin 1 D passive; pin 2 G ground }\n\
    part Turner { class harness; pin 1 S passive; port shaft SHAFT { shaft S }; param inertia number 0.000001 }\n\
    part Load { class harness; pin 1 S passive; port shaft SHAFT { shaft S } }\n\
    part Brake { class harness; pin 1 S passive; port shaft SHAFT { shaft S }; param holds number 0.05 }\n\
    part Gears { class harness; pin 1 I passive; pin 2 O passive; port in SHAFT { shaft I }; port out SHAFT { shaft O }; param ratio number -15; param out-inertia number 0.0002 }\n\
    part Lamp { class other; pin 1 D passive; pin 2 G passive\nfootprint \"L\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Plug { class connector; pin 1 V passive max 3A; pin 2 D passive max 3A; pin 3 G passive max 3A; pin 4 N passive; rating { wires 0.32mm2..2.1mm2 }\n\
    footprint \"P\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm } }\n";
const HUB: &str = "use a/parts\ndevice Hub {\nnet V 12V\nnet GND ground\nnet D\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
    a: Plug\na.V -- V\na.D -- D\na.G -- GND\nc: Plug\nc.V -- V\nc.D -- D\nc.G -- GND\nl: Lamp\nl.D -- D\nl.G -- GND\nlimits { supply-current 5A }\n}\n";
const LEAF: &str = "use a/parts\ndevice Leaf {\nnet V 12V\nnet GND ground\nnet D\nharness { b: Bench\nb.P -- V\nb.N -- GND\np: Probe\np.D -- D\np.G -- GND\nt: Turner\nt.S -- AXLE }\nnet AXLE\n\
    a: Plug\na.V -- V\na.D -- D\na.G -- GND\nc: Plug\nc.V -- V\nc.D -- D\nc.G -- GND\nl: Lamp\nl.D -- D\nl.G -- GND\nlimits { supply-current 1A }\n}\n";

/// Two leaves one behind the other on a hub: nothing is wrong with it.
const GOOD: &str = "use hub leaf\nmachine M {\n\
    link base { mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }\nlink arm { mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }\n\
    joint turn from base to arm { hinge z; range -90deg..90deg; drive x/t.S ratio 10; safe damp; speed 60rpm; torque 1Nm }\n\
    hub: Hub { on base }\nx: Leaf { on arm; mass 10g; without b p }\ny: Leaf { on arm; mass 10g; without b p }\n\
    cable one from hub/a to x/a { length 1000mm; section 1mm2; over turn; wire V to V; wire D to D; wire G to G }\n\
    cable two from x/c to y/a { length 1000mm; section 1mm2; wire V to V; wire D to D; wire G to G }\n}\n";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn found(name: &str, hub: &str, leaf: &str, machine: &str) -> Vec<Diag> {
    found_in(name, PARTS, &[("hub", hub), ("leaf", leaf)], machine)
}

fn found_in(name: &str, parts: &str, devices: &[(&str, &str)], machine: &str) -> Vec<Diag> {
    of_machine(name, parts, devices, machine, |m| check_machine(m).0)
}

fn of_machine<R>(name: &str, parts: &str, devices: &[(&str, &str)], machine: &str, ask: impl Fn(&Machine) -> R) -> R {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-check-machine-{name}-{}", std::process::id())));
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"m\"\n");
    write("hw/main.nhl", machine);
    for (place, text) in devices {
        write(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\n"));
        write(&format!("{place}/hw/main.nhl"), text);
        write(&format!("{place}/packages/a/parts/package.nhl"), parts);
    }
    let Ok(Found::Machine(p)) = Found::load(&dir.0) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let of_devices: Vec<&Diag> = c.devices.iter().flat_map(|u| u.compiled.diags.0.iter().filter(|d| d.is_error())).collect();
    let m = c.machine.as_ref().unwrap_or_else(|| panic!("{:#?}\n{of_devices:#?}", c.diags.0));
    ask(m)
}

/// The ground of a thin wire may lie behind a fuse, so that the current of a thick one does not take that way.
#[test]
fn a_ground_behind_a_fuse() {
    let two = |class: &str, model: &str| {
        let part = format!(
            "part Between {{ class {class}; pin 1 A passive; pin 2 B passive; through A B; model {{ {model} }}\n\
             footprint \"B\" {{ pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm }} }}\n"
        );
        let leaf = LEAF.replace("a.G -- GND", "a.G -- THIN\nnet THIN\nTHIN -- f: Between -- GND");
        let all =
            told(found_in(&format!("thin-{class}-{}", model.len()), &(PARTS.to_string() + &part), &[("hub", HUB), ("leaf", &leaf)], GOOD));
        all.iter().filter(|x| x.starts_with("J002!")).count()
    };
    assert_eq!(two("fuse", "resistor r A B ohms 900mohm"), 0);
    assert_eq!(two("resistor", "resistor r A B ohms 22ohm"), 0);
    assert_eq!(two("inductor", "resistor r A m ohms 100mohm\ninductor l m B henries 1uH"), 0);
    // It has to be a way for current that comes back: neither of these is one, and 1 kohm is a load.
    assert_ne!(two("capacitor", "capacitor c A B farads 100nF"), 0);
    assert_ne!(two("diode", "diode d A B is 1nA n 1"), 0);
    assert_ne!(two("resistor", "resistor r A B ohms 1kohm"), 0);
}

/// Codes and messages after one change of the machine.
fn after(name: &str, old: &str, new: &str) -> Vec<String> {
    assert!(GOOD.contains(old), "{old}");
    told(found(name, HUB, LEAF, &GOOD.replace(old, new)))
}

fn told(diags: Vec<Diag>) -> Vec<String> {
    diags.iter().map(|d| format!("{}{} {}", d.code, if d.severity == Severity::Error { "!" } else { "" }, d.message)).collect()
}

#[test]
fn a_good_machine_gets_no_word() {
    assert_eq!(told(found("good", HUB, LEAF, GOOD)), [""; 0]);
}

/// How heavy a rotor is decides how fast its joint speeds up, and only its package can say it before anything is simulated.
#[test]
fn a_motor_that_does_not_say_what_its_rotor_weighs() {
    let silent = PARTS.replace("; param inertia number 0.000001", "");
    let said = told(found_in("silent", &silent, &[("hub", HUB), ("leaf", LEAF)], GOOD));
    assert!(matches!(&said[..], [one] if one.starts_with("B009 nobody says how heavy what turns with the shaft of x/t is")), "{said:?}");
}

#[test]
fn cables_and_grounds() {
    assert_eq!(after("into", "x/c to", "x/a to"), ["J001! cables one and two are both plugged into x/a"]);
    assert_eq!(
        after(
            "lamp",
            "from x/c to y/a { length 1000mm; section 1mm2; wire V to V; wire D to D; wire G to G }",
            "from x/l to y/a { length 1000mm; section 1mm2; wire D to D; wire G to G }"
        )[0],
        "J001! cable two ends at x/l, which is no connector"
    );
    let open = after(
        "open",
        "cable two from x/c to y/a { length 1000mm; section 1mm2;",
        "cable two from x/c to y/a { length 1000mm; section 1mm2; wire N to N;",
    );
    assert_eq!(
        open,
        [
            "J001 cable two brings a wire to x/c.N, where the board has nothing",
            "J001 cable two brings a wire to y/a.N, where the board has nothing"
        ]
    );
    // The terminal holds AWG 22 to 14.
    let thin = after(
        "thin",
        "to y/a { length 1000mm; section 1mm2; wire V to V;",
        "to y/a { length 1000mm; section 1mm2; wire V to V section 0.05mm2;",
    );
    assert_eq!(
        thin,
        [
            "J001 a wire of cable two has 0.05 mm2, and the contacts of x/c hold 0.32 to 2.1 mm2",
            "J001 a wire of cable two has 0.05 mm2, and the contacts of y/a hold 0.32 to 2.1 mm2"
        ]
    );
    assert_eq!(after("gauge", "to y/a { length 1000mm; section 1mm2;", "to y/a { length 1000mm; gauge 22;"), [""; 0]);
    assert_eq!(after("no-ground", "; wire G to G }\n}", " }\n}")[0], "J002! cable two brings a supply without a ground wire");
    assert_eq!(
        after("turned", "wire V to V; wire D to D; wire G to G }\n}", "wire D to D; wire G to V; wire V to G }\n}")
            .iter()
            .filter(|x| x.starts_with("J002!"))
            .count(),
        2
    );
    // Signals alone need a ground too, but another cable may have it.
    let own = |s: &str| s.replace("without b p", "without p");
    let talk = GOOD.replace("wire V to V; ", "").replace("; wire G to G", "");
    let said = told(found("talk", HUB, LEAF, &own(&talk)));
    assert_eq!(said, ["J002 no cable joins the grounds of hub and x", "J002 no cable joins the grounds of x and y"]);
}

#[test]
fn supplies_have_one_voltage_and_one_source() {
    let low = told(found("levels", HUB, &LEAF.replace("net V 12V", "net V 5V"), GOOD));
    assert!(low[0].starts_with("J003! cables join ") && low[0].contains("5V") && low[0].contains("12V"), "{low:?}");
    let dark = after("dark", "hub: Hub { on base }", "hub: Hub { on base; without b }");
    assert_eq!(dark, ["J004! nothing in the machine feeds hub/V and what is joined to it"]);
    let two = after("two", "y: Leaf { on arm; mass 10g; without b p }", "y: Leaf { on arm; mass 10g; without p }");
    assert_eq!(two, ["J004 hub and y all feed hub/V"]);
    let probe = after("probe", "y: Leaf { on arm; mass 10g; without b p }", "y: Leaf { on arm; mass 10g; without b }");
    assert_eq!(probe, ["J007 y/p is still on D, where a cable comes to"]);
    let silent = told(found("silent", HUB, &LEAF.replace("limits { supply-current 1A }\n", ""), GOOD));
    assert_eq!(silent, ["J005 nobody says what x, y may draw from hub/V, so its cables are not judged"]);
}

/// Both leaves draw their current through the first cable: 2 A there and back through a metre
/// of 1 mm2, 17.24 mOhm (IEC 60028), and 1 A through the second. That makes 103 mV.
#[test]
fn copper_costs_voltage() {
    let drop = 2.0 * 0.01724 * (2.0 + 1.0) / 12.0;
    let limit = |share: f64| GOOD.replace("machine M {\n", &format!("machine M {{\nlimits {{ cable-drop {:.4}% }}\n", share * 100.0));
    assert_eq!(told(found("bears", HUB, LEAF, &limit(drop * 1.01))), [""; 0]);
    let said = told(found("drops", HUB, LEAF, &limit(drop * 0.99)));
    assert!(matches!(&said[..], [one] if one.starts_with("J006! y gets 103")), "{said:?}");
    // 2 x 2 A are more than a contact bears.
    let said = told(found("contact", HUB, &LEAF.replace("supply-current 1A", "supply-current 2A"), GOOD));
    assert_eq!(said.len(), 2, "there and back: {said:?}");
    assert!(said.iter().all(|x| x.starts_with("J006! ") && x.contains("may have to carry 4A") && x.contains("bears 3A")), "{said:?}");
}

#[test]
fn bodies_and_joints() {
    assert_eq!(
        after("mass", "x: Leaf { on arm; mass 10g;", "x: Leaf { on arm;"),
        ["J010 nobody says what x weighs, so arm carries nothing for it"]
    );
    assert_eq!(after("limits", "; speed 60rpm; torque 1Nm", "; speed 60rpm"), ["J011 joint turn has a drive but no limit for its torque"]);
    assert_eq!(after("endless", "range -90deg..90deg", "endless"), ["J012! cable one goes over turn, which turns without end"]);
    let heavy = after("heavy", "machine M {\n", "machine M {\nlimits { mass 2.01kg }\n");
    assert!(matches!(&heavy[..], [one] if one.starts_with("J013! ")), "{heavy:?}");
}

/// 1 kg level at the end of 100 mm pulls with 0.98 N m, whatever the units on the arm add.
#[test]
fn a_drive_holds_what_hangs_on_it() {
    let arm = "link arm { mass 1kg; inertia";
    let far = "link arm { mass 1kg; centre 100mm 0mm 0mm; inertia";
    let level = |torque: &str| {
        let machine = GOOD.replace(arm, far).replace("hinge z", "hinge y").replace("torque 1Nm", torque);
        told(found("held", HUB, LEAF, &machine))
    };
    assert_eq!(level("torque 0.99Nm"), [""; 0]);
    assert_eq!(level("torque 0.97Nm"), ["J014! turn has to hold 981mNm against gravity, and its torque ends at 970mNm"]);
    // An axis that stands upright holds nothing.
    assert_eq!(told(found("upright", HUB, LEAF, &GOOD.replace(arm, far).replace("torque 1Nm", "torque 1mNm"))), [""; 0]);
}

/// What turns about its own axis pulls at nothing, however that axis leans: no crumbs of sines and cosines.
#[test]
fn a_drive_that_holds_nothing() {
    let mid = "link mid { mass 1kg; centre 0mm 0mm 50mm; inertia 1gcm2 1gcm2 1gcm2 }\n\
        joint lean from base to mid { hinge y; range -100deg..100deg; drive y/t.S ratio 10; safe damp; speed 60rpm; torque 9Nm }\n";
    let machine = GOOD
        .replace("link arm { mass 1kg; inertia", "link arm { mass 1kg; centre 0mm 0mm 20mm; inertia")
        .replace("joint turn from base", &format!("{mid}joint turn from mid"));
    let holds = |m: &Machine| numbers(m).holds.iter().map(|h| (h.joint.clone(), h.torque)).collect::<Vec<_>>();
    let holds = of_machine("nothing", PARTS, &[("hub", HUB), ("leaf", LEAF)], &machine, holds);
    // 1 kg at 50 mm and 1 kg at 20 mm.
    assert!(holds.iter().any(|(n, t)| n == "lean" && (t - 0.07 * 9.81).abs() < 1e-6), "{holds:?}");
    assert!(holds.iter().any(|(n, t)| n == "turn" && *t == 0.0), "{holds:?}");
}

const MORE: &str = "part Fuse { class other; param ohms resistance 20mohm; pin 1 A passive; pin 2 B passive; through A B; rating { amps 2A }; model { resistor r A B ohms ohms }\n\
    footprint \"F\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Chip { class regulator; pin 1 IN power-in operating 3V..30V; pin 2 OUT power-out max 1.9A; pin 3 G ground\n\
    footprint \"C\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n";

/// A battery board, a hub that passes its supply on, and two leaves behind that.
fn passed_on(name: &str, hub: &str, leaf_amps: &str, limits: &str) -> Vec<String> {
    let parts = format!("{PARTS}{MORE}");
    let hub = format!(
        "use a/parts\ndevice Hub {{\nnet V 12V\nnet W 12V\nnet GND ground\nnet D\nharness {{ b: Bench\nb.P -- V\nb.N -- GND }}\n\
        i: Plug\ni.V -- V\ni.G -- GND\na: Plug\na.V -- W\na.D -- D\na.G -- GND\nl: Lamp\nl.D -- D\nl.G -- GND\n{hub}\nlimits {{ supply-current 1mA }}\n}}\n"
    );
    let battery = "use a/parts\ndevice Battery {\nnet V 12V\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
        o: Plug\no.V -- V\no.G -- GND\nl: Lamp\nl.D -- V\nl.G -- GND\n}\n";
    let machine = GOOD
        .replace("machine M {\n", &format!("machine M {{\n{limits}"))
        .replace("use hub leaf\n", "use hub leaf battery\n")
        .replace("hub: Hub { on base }", "bat: Battery { on base }\nhub: Hub { on base; without b }")
        .replace("\ncable one", "\ncable zero from bat/o to hub/i { length 1000mm; section 1mm2; wire V to V; wire G to G }\ncable one");
    assert!(machine.contains("cable zero"));
    let leaf = LEAF.replace("supply-current 1A", &format!("supply-current {leaf_amps}"));
    told(found_in(name, &parts, &[("hub", &hub), ("leaf", &leaf), ("battery", battery)], &machine))
}

/// The contacts bear 3 A, the fuse 2 A, the chip 1.9 A.
#[test]
fn a_board_passes_its_supply_on() {
    assert_eq!(passed_on("fuse", "V -- f: Fuse -- W", "0.99A", ""), [""; 0]);
    assert_eq!(
        passed_on("fuse-blows", "V -- f: Fuse -- W", "1.01A", ""),
        ["J008! hub/f may have to carry 2.02A for the other units of the machine, and bears 2A"]
    );
    // Side by side they share.
    assert_eq!(passed_on("fuses", "V -- f: Fuse -- W\nV -- g: Fuse -- W", "1.4A", ""), [""; 0]);
    let chip = "c: Chip\nc.IN -- V\nc.OUT -- W\nc.G -- GND";
    assert_eq!(passed_on("chip", chip, "0.94A", ""), [""; 0]);
    let said = passed_on("chip-dies", chip, "0.96A", "");
    assert_eq!(said, ["J008! hub/c may have to carry 1.92A for the other units of the machine, and bears 1.9A"]);
    // What the chip gives has to come in, by the fuse before it and by the cable from the battery.
    let both = "V -- f: Fuse -- X\nnet X 12V\nc: Chip\nc.IN -- X\nc.OUT -- W\nc.G -- GND";
    let said = passed_on("both", both, "1.6A", "");
    assert!(said.iter().any(|x| x.starts_with("J008! hub/f may have to carry 3.2A")), "{said:?}");
    assert_eq!(said.iter().filter(|x| x.starts_with("J006!") && x.contains("behind cable zero")).count(), 2, "{said:?}");
    assert_eq!(passed_on("nothing", "", "1A", "")[0], "J004! nothing in the machine feeds hub/W and what is joined to it");
}

/// 2 A through the metre from the battery, 2 A through the next and 1 A through the last, there and back.
#[test]
fn copper_costs_voltage_through_a_board() {
    let millivolts = 2.0 * 17.24 * (2.0 + 2.0 + 1.0);
    let said = passed_on("far", "V -- f: Fuse -- W", "1A", "limits { cable-drop 1% }\n");
    let y = said.iter().find(|x| x.starts_with("J006! y gets ")).unwrap_or_else(|| panic!("{said:?}"));
    let told: f64 = y["J006! y gets ".len()..].split("mV").next().unwrap().parse().unwrap();
    assert!((told - millivolts).abs() < 0.5, "{y}");
}

/// A converter from 12 V to 5 V takes less than it gives: 2 x 3 A x 5/12, and a quarter more for its losses.
#[test]
fn a_converter_takes_its_share() {
    let hub = "V -- f: Fuse -- X\nnet X 12V\nc: Chip\nc.IN -- X\nc.OUT -- U\nc.G -- GND\nnet U 5V\nU -- g: Fuse -- W";
    let said = passed_on("converts", hub, "3A", "");
    assert!(said.iter().any(|x| x.starts_with("J008! hub/f may have to carry 3.125A")), "{said:?}");
    assert!(said.iter().any(|x| x.starts_with("J008! hub/g may have to carry 6A")), "{said:?}");
}

#[test]
fn boards_that_feed_each_other_have_no_source() {
    let relay = "use a/parts\ndevice Relay {\nnet V 12V\nnet W 12V\nnet GND ground\nc: Chip\nc.IN -- V\nc.OUT -- W\nc.G -- GND\n\
        i: Plug\ni.V -- V\ni.G -- GND\na: Plug\na.V -- W\na.G -- GND\nlimits { supply-current 1mA }\n}\n";
    let wires = "length 100mm; section 1mm2; wire V to V; wire G to G";
    let machine = format!(
        "use relay\nmachine M {{\nlink base {{ mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }}\np: Relay {{ on base }}\nq: Relay {{ on base }}\n\
        cable there from p/a to q/i {{ {wires} }}\ncable back from q/a to p/i {{ {wires} }}\n}}\n"
    );
    let said = told(found_in("ring", &format!("{PARTS}{MORE}"), &[("relay", relay)], &machine));
    assert_eq!(said, ["J004! what feeds p/V is fed by it in the end", "J004! what feeds p/W is fed by it in the end"]);
}

/// What `after` tells of a leaf with more on its shaft.
fn on_the_shaft(name: &str, more: &str, change: &[(&str, &str)]) -> Vec<String> {
    let leaf = LEAF.replace("t.S -- AXLE }\n", &format!("t.S -- AXLE\n{more} }}\n"));
    let machine = change.iter().fold(GOOD.to_string(), |text, (old, new)| {
        assert!(text.contains(old), "{old}");
        text.replace(old, new)
    });
    told(found(name, HUB, &leaf, &machine))
}

#[test]
fn a_brake_is_a_part_that_holds() {
    let brake = ("safe damp", "safe brake");
    let none = "J016! joint turn is to brake without supply, and nothing on x/t.S does";
    assert_eq!(on_the_shaft("no-brake", "", &[brake]), [none]);
    assert_eq!(on_the_shaft("brake", "k: Brake\nk.S -- AXLE", &[brake]), [""; 0]);
    assert_eq!(
        on_the_shaft("brake-gone", "k: Brake\nk.S -- AXLE", &[brake, ("mass 10g; without b p }\ny", "mass 10g; without b p k }\ny")]),
        [none]
    );

    // 1 kg 100 mm beside the axis are 0.981 Nm; the brake holds 0.05 Nm times the ratio.
    let heavy = [brake, ("hinge z", "hinge y"), ("link arm { mass 1kg;", "link arm { mass 1kg; centre 100mm 0mm 0mm;")];
    let weak = on_the_shaft("weak-brake", "k: Brake\nk.S -- AXLE", &heavy);
    assert_eq!(weak, ["J016! without supply turn has to hold 981mNm against gravity, and its brake holds 500mNm"]);
    let more = [&heavy[..], &[("ratio 10", "ratio -20"), ("torque 1Nm", "torque 2Nm")]].concat();
    assert_eq!(on_the_shaft("more-turns", "k: Brake\nk.S -- AXLE", &more), [""; 0]);
    // Before a gear of 15:1 it holds 0.75 Nm behind it.
    let geared = "net SLOW\ng: Gears\ng.I -- AXLE\ng.O -- SLOW\nk: Brake\nk.S -- AXLE\ns: Turner\ns.S -- SLOW";
    let slow = [&heavy[..], &[("x/t.S ratio 10", "x/s.S"), ("torque 1Nm", "torque 2Nm")]].concat();
    let said = on_the_shaft("behind-a-gear", geared, &slow);
    assert_eq!(said, ["J016! without supply turn has to hold 981mNm against gravity, and its brake holds 750mNm"]);
    // The same when the gear's output pin carries no net on the device and the machine drives it directly.
    let open_gear = "g: Gears\ng.I -- AXLE\nk: Brake\nk.S -- AXLE";
    let direct = [&heavy[..], &[("x/t.S ratio 10", "x/g.O"), ("torque 1Nm", "torque 2Nm")]].concat();
    let said = on_the_shaft("behind-unnetted-gear", open_gear, &direct);
    assert_eq!(said, ["J016! without supply turn has to hold 981mNm against gravity, and its brake holds 750mNm"]);
    // With a lighter arm (0.5 kg at 100 mm = 490.5 mNm <= 750 mNm), the motor-side brake holds with no J016.
    let light = [&direct[..], &[("link arm { mass 1kg; centre 100mm", "link arm { mass 500g; centre 100mm")]].concat();
    assert_eq!(on_the_shaft("behind-unnetted-gear-holds", open_gear, &light), [""; 0]);
}

#[test]
fn what_the_bench_left_on_a_shaft() {
    let load = "l2: Load\nl2.S -- AXLE";
    assert_eq!(on_the_shaft("load", load, &[]), ["J007 x/l2 is still on x/t.S, which moves joint turn now"]);
    assert_eq!(on_the_shaft("load-gone", load, &[("mass 10g; without b p }\ny", "mass 10g; without b p l2 }\ny")]), [""; 0]);
}

#[test]
fn one_gear_said_twice() {
    let gears = "net SLOW\ng: Gears\ng.I -- AXLE\ng.O -- SLOW";
    assert_eq!(
        on_the_shaft("twice", gears, &[("x/t.S ratio 10", "x/g.O ratio 15")]),
        ["J017 between the motor and joint turn are two gears: x/g with 15:1 and the `drive` with 15:1, together 225:1"]
    );
    assert_eq!(on_the_shaft("once", gears, &[("x/t.S ratio 10", "x/g.O")]), [""; 0]);
    assert_eq!(on_the_shaft("idle", gears, &[]), ["J007 x/g is still on x/t.S, which moves joint turn now"]);
    // Also when the gear's output pin carries no net on the device.
    let open_gear = "g: Gears\ng.I -- AXLE";
    assert_eq!(
        on_the_shaft("twice-unnetted", open_gear, &[("x/t.S ratio 10", "x/g.O ratio 15")]),
        ["J017 between the motor and joint turn are two gears: x/g with 15:1 and the `drive` with 15:1, together 225:1"]
    );
    assert_eq!(on_the_shaft("once-unnetted", open_gear, &[("x/t.S ratio 10", "x/g.O")]), [""; 0]);
}

#[test]
fn unguarded_emergency_stop_in_machine() {
    let stop_parts = format!(
        "{PARTS}\n\
         part EStop {{ class switch; off-board; emergency-stop; pin 1 A passive; pin 2 B passive; through A B;\n\
         stimulus pressed 0 0..1 \"pressed\"; model {{ switch s A B ron 50mohm roff 50Mohm closed 1 }};\n\
         source {{ maker \"X\"; mpn \"S\"; supplier \"Y\"; price 1USD; as-of \"2026-12-24\" }} }}\n\
         module StopMod {{ emergency-stop; port vin 12V; port vout 12V; port gnd ground;\n\
         vin -- r: Res(10k) -- vout; vout -- rl: Res(10k) -- gnd }}\n"
    );
    let hub = "use a/parts\ndevice Hub {\nnet V 12V\nnet OUT 12V\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
        V -- sw: EStop -- OUT\nOUT -- rl: Res(1k) -- GND\n}\n";
    let base_m = "use hub\nmachine M {\n\
        link base { mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }\n\
        h: Hub { on base }\n";
    // Without a `stop` section, J029 notes that nothing judges h/sw.
    let bare = found_in("estop-bare", &stop_parts, &[("hub", hub)], &format!("{base_m}}}\n"));
    let note = bare.iter().find(|d| d.code == "J029").unwrap_or_else(|| panic!("expected J029, got {bare:?}"));
    assert_eq!(note.severity, Severity::Note);
    assert!(note.help.as_deref().unwrap_or_default().contains("stop "), "{note:?}");
    // With a `stop` section naming h/sw, J029 is gone.
    let guarded = found_in(
        "estop-guarded",
        &stop_parts,
        &[("hub", hub)],
        &format!("{base_m}stop halt {{ press h/sw; cuts h/OUT ..1V; within 50ms }}\n}}\n"),
    );
    assert!(!guarded.iter().any(|d| d.code == "J029"), "{guarded:?}");
    // Removing a harness emergency-stop part via `without` also removes J029.
    let harness_parts = format!(
        "{stop_parts}\n\
         part BenchStop {{ class harness; emergency-stop; pin 1 A passive; pin 2 B passive; through A B;\n\
         stimulus pressed 0 0..1 \"pressed\"; model {{ switch s A B ron 50mohm roff 50Mohm closed 1 }} }}\n"
    );
    let harness_hub = "use a/parts\ndevice Hub {\nnet V 12V\nnet OUT 12V\nnet GND ground\n\
        harness { b: Bench\nb.P -- V\nb.N -- GND\nV -- sw: BenchStop -- OUT }\nOUT -- rl: Res(1k) -- GND\n}\n";
    let removed = found_in(
        "estop-without",
        &harness_parts,
        &[("hub", harness_hub)],
        &format!("{}\n", base_m.replace("on base", "on base; without sw") + "}"),
    );
    assert!(!removed.iter().any(|d| d.code == "J029"), "{removed:?}");

    // The same for an `emergency-stop` module (`StopTwoChannels`).
    let mod_hub = "use a/parts\ndevice Hub {\nnet V 12V\nnet OUT 12V\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
        V -- sw: EStop -- M\nnet M 12V\nx: StopMod\nx.vin -- M\nx.vout -- OUT\nx.gnd -- GND\n}\n";
    let mod_only_hub = "use a/parts\npart PlainSw { class switch; off-board; pin 1 A passive; pin 2 B passive; through A B;\n\
        stimulus pressed 0 0..1 \"pressed\"; model { switch s A B ron 50mohm roff 50Mohm closed 1 };\n\
        source { maker \"X\"; mpn \"S\"; supplier \"Y\"; price 1USD; as-of \"2026-12-24\" } }\n\
        device Hub {\nnet V 12V\nnet OUT 12V\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
        V -- sw: PlainSw -- M\nnet M 12V\nx: StopMod\nx.vin -- M\nx.vout -- OUT\nx.gnd -- GND\n}\n";
    let mod_bare = found_in("estop-mod-bare", &stop_parts, &[("hub", mod_only_hub)], &format!("{base_m}}}\n"));
    assert!(mod_bare.iter().any(|d| d.code == "J029"), "{mod_bare:?}");
    let mod_guarded = found_in(
        "estop-mod-guarded",
        &stop_parts,
        &[("hub", mod_only_hub)],
        &format!("{base_m}stop halt {{ press h/sw; cuts h/OUT ..1V; within 50ms }}\n}}\n"),
    );
    assert!(!mod_guarded.iter().any(|d| d.code == "J029"), "{mod_guarded:?}");
    let both_guarded = found_in(
        "estop-both-guarded",
        &stop_parts,
        &[("hub", mod_hub)],
        &format!("{base_m}stop halt {{ press h/sw; cuts h/OUT ..1V; within 50ms }}\n}}\n"),
    );
    assert!(!both_guarded.iter().any(|d| d.code == "J029"), "{both_guarded:?}");
}
