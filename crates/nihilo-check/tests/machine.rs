//! What is wrong with a machine, on two boards of made-up parts and a cable between them.

use nihilo_check::{check_machine, numbers};
use nihilo_ir::machine::Machine;
use nihilo_ir::{Diag, Severity};
use nihilo_lang::{CompiledMachine, Found, compile_machine};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    joint turn from base to arm { hinge z; range -90deg..90deg; drive x/t.S ratio 10 backlash 0deg; safe damp; speed 60rpm; torque 1Nm }\n\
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
    let c = compiled_machine(name, parts, devices, machine);
    let of_devices: Vec<&Diag> = c.devices.iter().flat_map(|u| u.compiled.diags.0.iter().filter(|d| d.is_error())).collect();
    ask(c.machine.as_ref().unwrap_or_else(|| panic!("{:#?}\n{of_devices:#?}", c.diags.0)))
}

fn compiled_machine(name: &str, parts: &str, devices: &[(&str, &str)], machine: &str) -> CompiledMachine {
    // Two tests that run at once may give the same name.
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let own = MADE.fetch_add(1, Ordering::Relaxed);
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-check-machine-{name}-{}-{own}", std::process::id())));
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"m\"\n");
    write("hw/main.nhl", machine);
    for (place, text) in devices {
        // One that stands below another belongs to that machine.
        let (kind, name) = (if text.contains("\nmachine ") { "machine" } else { "device" }, place.rsplit('/').next().unwrap());
        write(&format!("{place}/nihilo.toml"), &format!("[{kind}]\nname = \"{name}\"\n"));
        write(&format!("{place}/hw/main.nhl"), text);
        write(&format!("{place}/packages/a/parts/package.nhl"), parts);
    }
    let Ok(Found::Machine(p)) = Found::load(&dir.0) else { panic!("this is a machine") };
    compile_machine(&p)
}

/// Cables between boards that a joint moves against each other.
/// Within the inner machine 1 A goes through a metre of 1 mm2 and back: 34.5 mV, 0.287 % of 12 V. The 69 mV in front of it are not its own.
#[test]
fn an_inner_machine_answers_for_its_own_cables() {
    let said = |drop: &str| {
        let pair = format!(
            "use leaf\nmachine Pair {{\nx: Leaf {{ mass 10g; without b p }}\ny: Leaf {{ mass 10g; without b p }}\nfed x/V\n{drop}\n\
             cable two from x/c to y/a {{ length 1000mm; section 1mm2; wire V to V; wire D to D; wire G to G }}\n}}\n"
        );
        let outer = "use hub pair\nmachine M {\nlink base { mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }\nhub: Hub { on base }\npair: Pair { on base }\n\
                     cable one from hub/a to pair/x/a { length 1000mm; section 1mm2; wire V to V; wire D to D; wire G to G }\n}\n";
        told(found_in("inner-drop", PARTS, &[("hub", HUB), ("pair", &pair), ("pair/leaf", LEAF)], outer))
    };
    assert_eq!(said("limits { cable-drop 0.29% }"), [""; 0]);
    assert_eq!(said(""), [""; 0]);
    let less = said("limits { cable-drop 0.28% }");
    assert!(matches!(&less[..], [one] if one.starts_with("J006! pair/y gets 34.4") && one.ends_with("within pair")), "{less:?}");
}

#[test]
fn what_moves_a_cable() {
    let without = after("unsaid", "section 1mm2; over turn;", "section 1mm2;");
    assert_eq!(without, ["J037 cable one goes from base to arm and does not say that turn moves it"]);
    let slides = |length: &str| {
        let slide = GOOD.replace(
            "hinge z; range -90deg..90deg; drive x/t.S ratio 10 backlash 0deg; safe damp; speed 60rpm; torque 1Nm",
            "slide x; range 0mm..400mm",
        );
        let said = told(found("slides", HUB, LEAF, &slide.replacen("length 1000mm", length, 1)));
        said.into_iter().filter(|s| s.starts_with("J03")).collect::<Vec<_>>()
    };
    assert_eq!(slides("length 210mm"), [""; 0]);
    assert_eq!(slides("length 190mm"), ["J038! cable one is 190mm long, and turn takes its ends 400mm along each other"]);
}

/// Servos on one wire, each with its number.
#[test]
fn two_servos_with_one_number() {
    let part = "part Servo { class other; param id number 1; pin 1 D passive; pin 2 G passive; port bus HALF { data D }\n\
                footprint \"S\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    let said = |name: &str, hub: &str, leaf: &str| {
        let with = |board: &str, servos: &str| board.replace("l: Lamp", &format!("{servos}l: Lamp"));
        let all = told(found_in(name, &format!("{PARTS}{part}"), &[("hub", &with(HUB, hub)), ("leaf", &with(LEAF, leaf))], GOOD));
        all.into_iter().filter(|s| s.starts_with("J032!")).collect::<Vec<_>>()
    };
    assert_eq!(said("numbers", "s: Servo\ns.D -- D\ns.G -- GND\n", ""), [""; 0]);
    // The leaf is used twice, so its servo is there twice.
    let same = said("number", "s: Servo\ns.D -- D\ns.G -- GND\n", "s: Servo(id: 2)\ns.D -- D\ns.G -- GND\n");
    assert!(same.len() == 1 && same[0].contains("both answer to the number 2 on one wire"), "{same:?}");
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

/// The bus of examples/joint24: 220 ohm keep the current of the motor out of the thin wire. That is no wrong wire, but no common ground
/// either, and a net that anything else pulls or looks at is a signal.
#[test]
fn a_ground_behind_a_resistor() {
    let part = "part Between { class resistor; param ohms resistance 220ohm; pin 1 A passive; pin 2 B passive; through A B\n\
                model { resistor r A B ohms ohms }\n\
                footprint \"B\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    let said = |name: &str, more: &str, machine: &str| {
        let leaf = LEAF.replace("a.G -- GND", &format!("a.G -- THIN\nnet THIN\nTHIN -- f: Between -- GND\n{more}"));
        let all = told(found_in(name, &(PARTS.to_string() + part), &[("hub", HUB), ("leaf", &leaf)], machine));
        all.into_iter().filter(|x| x.starts_with("J002")).collect::<Vec<_>>()
    };
    let talk = GOOD.replace("wire V to V; ", "");
    let apart = said("behind", "", &talk);
    assert!(apart.len() == 2 && apart.iter().all(|x| x.starts_with("J002 no cable joins the grounds of")), "{apart:?}");
    let feeds = said("behind-fed", "", GOOD);
    assert!(!feeds.is_empty() && feeds.iter().all(|x| x.contains("brings a supply without a ground wire")), "{feeds:?}");
    for more in ["THIN -- up: Between -- V", "THIN -- D"] {
        assert!(said("signal", more, &talk).iter().any(|x| x.starts_with("J002! a wire of cable")), "{more}");
    }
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
    // Boards that bear a range are at home on whatever lies in it.
    let wide = |hub: &str, leaf: &str| {
        let net = |board: &str, volts: &str| board.replace("net V 12V", &format!("net V {volts}"));
        let said = told(found("levels-wide", &net(HUB, hub), &net(LEAF, leaf), GOOD));
        said.into_iter().filter(|s| s.starts_with("J003")).collect::<Vec<_>>()
    };
    let none: [&str; 0] = [];
    assert_eq!((wide("12V", "9V..28V"), wide("9V..13V", "12V..24V")), (none.map(String::from).into(), none.map(String::from).into()));
    assert!(wide("5V..9V", "12V..24V")[0].contains("9V"));
    let dark = after("dark", "hub: Hub { on base }", "hub: Hub { on base; without b }");
    assert_eq!(dark, ["J004! nothing in the machine feeds hub/V and what is joined to it"]);
    let two = after("two", "y: Leaf { on arm; mass 10g; without b p }", "y: Leaf { on arm; mass 10g; without p }");
    assert_eq!(two, ["J004 hub and y all feed hub/V"]);
    let probe = after("probe", "y: Leaf { on arm; mass 10g; without b p }", "y: Leaf { on arm; mass 10g; without b }");
    assert_eq!(probe, ["J007 y/p is still on D, where a cable comes to"]);
    let kept = after("kept", "y: Leaf { on arm; mass 10g; without b p }", "y: Leaf { on arm; mass 10g; without b; with p }");
    assert_eq!(kept, [""; 0]);
    let silent = told(found("silent", HUB, &LEAF.replace("limits { supply-current 1A }\n", ""), GOOD));
    assert_eq!(silent, ["J005 nobody says what x, y may draw from hub/V, so its cables are not judged"]);
}

/// A driver of transistors makes a voltage above its supply, as DRV8323 does at VCP. That feeds its gates and not the supply.
#[test]
fn what_a_chip_makes_does_not_feed_it() {
    let part = "part Pumps { class other; pin 1 VM power-in operating 4V..60V; pin 2 G ground; pin 3 UP power-out operating 4V..80V\n\
                model { supply s UP VM volts 11V }\nfootprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm\n\
                pad 3 circle 1mm x 1mm at 4mm 0mm } }\n";
    let leaf = LEAF.replace("a: Plug\n", "u: Pumps\nu.VM -- V\nu.G -- GND\nnet UP\nu.UP -- UP\na: Plug\n");
    assert_eq!(told(found_in("pumps", &(PARTS.to_string() + part), &[("hub", HUB), ("leaf", &leaf)], GOOD)), [""; 0]);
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

/// The weight hangs on a lever without a motor, 1 kg at 100 mm, and a rod at 50 mm of both pushes it up: 2 m g, and the motor holds m g l. The rod itself weighs
/// 20.1 g, half at each end: 9.9 mN m more.
#[test]
fn a_drive_holds_through_a_rod() {
    let lever = "link lever { mass 1kg; centre 100mm 0mm 0mm; inertia 1gcm2 1gcm2 1gcm2 }\n\
        joint idle from base to lever { hinge y; at 0mm 0mm 200mm; range -60deg..60deg }\n\
        rod tie from arm at 50mm 0mm 0mm to lever at 50mm 0mm 0mm { round 4mm; material 304; force 500N }\n";
    let with = |torque: &str, lever: &str| {
        let machine =
            GOOD.replace("hinge z", "hinge y").replace("torque 1Nm", torque).replace("machine M {\n", &format!("machine M {{\n{lever}"));
        let mut all = told(found("rod", HUB, LEAF, &machine));
        all.iter_mut().for_each(|s| s.truncate(90));
        all
    };
    assert_eq!(with("torque 0.992Nm", lever), [""; 0]);
    assert_eq!(with("torque 0.99Nm", lever), ["J014! turn has to hold 990.9mNm against gravity, and its torque ends at 990mNm"]);
    let rod = |old: &str, new: &str| with("torque 1Nm", &lever.replace(old, new));
    assert!(
        matches!(&rod("force 500N", "force 19N")[..], [one] if one.starts_with("J049! `rod tie` has to bear 19.72N")),
        "{:?}",
        rod("force 500N", "force 19N")
    );
    let silent = rod("; force 500N", "");
    assert!(matches!(&silent[..], [one] if one.starts_with("J049 nobody says what `rod tie` bears: 19.72N")), "{silent:?}");
    // pi2 E I / l2 = 200 GPa x 12.6 mm4 x 9.87 / (200 mm)2 = 620 N.
    let length = format!("{:?}", rod("force 500N", "force 700N"));
    assert!(length.contains("J049 `rod tie` bends aside under 620") && length.contains("less than its `force`"), "{length}");
    let thin = format!("{:?}", rod("round 4mm", "round 1mm"));
    assert!(thin.contains("J049! `rod tie` bends aside under 2.4"), "{thin}");
}

/// What turns about its own axis pulls at nothing, however that axis leans: no crumbs of sines and cosines.
#[test]
fn a_drive_that_holds_nothing() {
    let mid = "link mid { mass 1kg; centre 0mm 0mm 50mm; inertia 1gcm2 1gcm2 1gcm2 }\n\
        joint lean from base to mid { hinge y; range -100deg..100deg; drive y/t.S ratio 10 backlash 0deg; safe damp; speed 60rpm; torque 9Nm }\n";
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

/// A bridge whose driver a stop puts to sleep brakes nothing: what was said of an arm that fell down at 4 m/s.
#[test]
fn a_stop_that_takes_the_brake_away() {
    let bridge = "part Motor { class motor; pin 1 A passive; pin 2 B passive; pin 3 S passive; port shaft SHAFT { shaft S }; footprint \"M\" { \
        pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
        part Drives { class other; pin 1 VM power-in; pin 2 G ground; pin 3 EN input vih 2V vil 0.8V; pin 4 Q output; pin 5 P output; pin 6 LAMP output; footprint \"D\" { \
        pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm; \
        pad 5 circle 1mm x 1mm at 8mm 0mm; pad 6 circle 1mm x 1mm at 10mm 0mm } }\n\
        part Fet { class transistor; pin 1 D passive; pin 2 G passive; pin 3 S passive; model { nmos m D G S vto 1.4V kp 40 }; footprint \"T\" { \
        pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
        part Short { class relay; pin 1 A passive; pin 2 B passive; footprint \"R\" { \
        pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
        part Nc { class switch; pin 1 A passive; pin 2 B passive; through A B; stimulus pressed 0 0..1 \"a hand\"; model { switch nc A B closed 1 }; \
        footprint \"K\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    let board = |more: &str| {
        format!(
            "use a/parts\nuse passive\ndevice Drive {{\nnet V 12V\nnet EN\nnet GND ground\nharness {{ b: Bench\nb.P -- V\nb.N -- GND }}\n\
             V -- stop: Nc -- EN -- r: Res(10k) -- GND\nd: Drives\nd.VM -- V\nd.G -- GND\nd.EN -- EN\nm: Motor\nq: Fet\nq.D -- m.A\nq.S -- GND\n\
             d.Q -- rg: Res(10) -- q.G\nm.B -- V\nnet AXLE\nm.S -- AXLE\n{more}\n}}\n"
        )
    };
    let said = |name: &str, safe: &str, cut: &str, more: &str| {
        let machine = format!(
            "use drive\nmachine M {{\nlink base {{ mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }}\nlink arm {{ mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }}\n\
             joint turn from base to arm {{ hinge z; range -90deg..90deg; drive u/m.S ratio 10 backlash 0deg; safe {safe}; speed 60rpm; torque 1Nm }}\n\
             u: Drive {{ on base }}\nstop halt {{ press u/stop; cuts u/{cut} ..0.4V; within 50ms }}\n}}\n"
        );
        let found = found_in(name, &format!("{PARTS}{bridge}"), &[("drive", &board(more))], &machine);
        told(found.into_iter().filter(|d| d.code == "J029").collect())
    };
    let free = "J029 joint turn says `safe damp`, and halt takes u/d.EN away, so nothing slows it down: it turns freely";
    assert_eq!(said("damp", "damp", "EN", ""), [free]);
    assert_eq!(said("hold", "hold", "EN", ""), [free.replace("damp", "hold").replace("slows it down", "holds it")]);
    assert_eq!(said("coast", "coast", "EN", ""), [""; 0]);
    // Another net, and a relay across the motor.
    assert_eq!(said("other", "damp", "SIDE", "net SIDE\nd.LAMP -- SIDE\nSIDE -- r9: Res(10k) -- GND"), [""; 0]);
    assert_eq!(said("shorted", "damp", "EN", "k: Short\nk.A -- m.A\nk.B -- m.B"), [""; 0]);
    // What the stop takes away on another board comes through a cable.
    let hub = "use a/parts\nuse passive\ndevice Hub {\nnet V 12V\nnet EN\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
               V -- stop: Nc -- EN -- r: Res(10k) -- GND\nout: Plug\nout.V -- V\nout.D -- EN\nout.G -- GND\n}\n";
    let far = |name: &str, wires: &str| {
        let machine = format!(
            "use hub drive\nmachine M {{\nlink base {{ mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }}\nlink arm {{ mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }}\n\
             joint turn from base to arm {{ hinge z; range -90deg..90deg; drive u/m.S ratio 10 backlash 0deg; safe damp; speed 60rpm; torque 1Nm }}\n\
             h: Hub {{ on base }}\nu: Drive {{ on base; without b }}\ncable p from h/out to u/in {{ length 200mm; section 1mm2; {wires} }}\n\
             stop halt {{ press h/stop; cuts h/EN ..0.4V; within 50ms }}\n}}\n"
        );
        let drive = board("in: Plug\nin.V -- V\nin.D -- EN\nin.G -- GND").replace("V -- stop: Nc -- EN -- r:", "EN -- r:");
        let found = found_in(name, &format!("{PARTS}{bridge}"), &[("hub", hub), ("drive", &drive)], &machine);
        told(found.into_iter().filter(|d| d.code == "J029").collect())
    };
    assert_eq!(far("far", "wire V to V; wire D to D; wire G to G"), [free]);
    assert_eq!(far("far-without", "wire V to V; wire G to G"), [""; 0]);
}

#[test]
fn a_button_that_no_stop_names() {
    let halt = "part Halt { class switch; param stops text \"pressed\"; pin 1 A passive; pin 2 B passive; through A B; stimulus pressed 0 0..1 \"a hand\"; \
        model { switch nc A B closed 1 }; footprint \"K\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    let board = "use a/parts\nuse passive\ndevice Board {\nnet V 12V\nnet LOAD\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
                 V -- red: Halt -- LOAD -- r: Res(10k) -- GND\nV -- other: Halt -- LOAD\n}\n";
    let said = |name: &str, more: &str| {
        let machine =
            format!("use board\nmachine M {{\nlink base {{ mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }}\nu: Board {{ on base }}\n{more}\n}}\n");
        told(found_in(name, &format!("{PARTS}{halt}"), &[("board", board)], &machine).into_iter().filter(|d| d.code == "J039").collect())
    };
    let of =
        |name: &str| format!("J039 u/{name} is there to stop something, and no `stop` of the machine says what is dead once it is pressed");
    assert_eq!(said("silent", ""), [of("other"), of("red")]);
    assert_eq!(said("one-named", "stop halt { press u/red; cuts u/LOAD ..1V; within 50ms }"), [of("other")]);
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
    // 50 kg are 490.5 N, and 0.05 Nm at 100 mm for a turn hold 3.14 N: 2 pi over the lead.
    let lift = |kg: &'static str| {
        [
            brake,
            ("hinge z; range -90deg..90deg", "slide z; range 0mm..500mm"),
            ("ratio 10 backlash 0deg", "lead 100mm backlash 0mm"),
            ("speed 60rpm; torque 1Nm", "speed 0.5m/s; force 1000N"),
            ("link arm { mass 1kg", kg),
        ]
    };
    let falls = on_the_shaft("lift", "k: Brake\nk.S -- AXLE", &lift("link arm { mass 49.98kg"));
    assert_eq!(falls, ["J016! without supply turn has to hold 490.5N against gravity, and its brake holds 3.142N"]);
    assert_eq!(on_the_shaft("light-lift", "k: Brake\nk.S -- AXLE", &lift("link arm { mass 200g")), [""; 0]);
    // Before a gear of 15:1 it holds 0.75 Nm behind it.
    let geared = "net SLOW\ng: Gears\ng.I -- AXLE\ng.O -- SLOW\nk: Brake\nk.S -- AXLE\ns: Turner\ns.S -- SLOW";
    let slow = [&heavy[..], &[("x/t.S ratio 10", "x/s.S"), ("torque 1Nm", "torque 2Nm")]].concat();
    let said = on_the_shaft("behind-a-gear", geared, &slow);
    assert_eq!(said, ["J016! without supply turn has to hold 981mNm against gravity, and its brake holds 750mNm"]);
    // The same when the slow shaft of the gear is wired to nothing: the joint is what it moves.
    let bare = "g: Gears\ng.I -- AXLE\nk: Brake\nk.S -- AXLE";
    let slow = [&heavy[..], &[("x/t.S ratio 10", "x/g.O"), ("torque 1Nm", "torque 2Nm")]].concat();
    let said = on_the_shaft("behind-a-bare-gear", bare, &slow);
    assert_eq!(said, ["J016! without supply turn has to hold 981mNm against gravity, and its brake holds 750mNm"]);
    let twice = [&heavy[..], &[("x/t.S ratio 10", "x/g.O ratio 15"), ("torque 1Nm", "torque 2Nm")]].concat();
    let said = on_the_shaft("a-bare-gear-twice", bare, &twice);
    assert_eq!(said, ["J017 between the motor and joint turn are two gears: x/g with 15:1 and the `drive` with 15:1, together 225:1"]);
}

#[test]
fn what_the_bench_left_on_a_shaft() {
    let load = "l2: Load\nl2.S -- AXLE";
    assert_eq!(on_the_shaft("load", load, &[]), ["J007 x/l2 is still on x/t.S, which moves joint turn now"]);
    assert_eq!(on_the_shaft("load-gone", load, &[("mass 10g; without b p }\ny", "mass 10g; without b p l2 }\ny")]), [""; 0]);
    // A thing in the gap of a window may have to be there.
    assert_eq!(on_the_shaft("load-kept", load, &[("mass 10g; without b p }\ny", "mass 10g; without b p; with l2 }\ny")]), [""; 0]);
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
}

/// A line goes from board to board with two cables in each plug, if its contacts are said to hold that.
#[test]
fn two_wires_in_one_contact() {
    let two = |name: &str, parts: &str, of: &str| {
        let more = format!("}}\ncable three from x/c to y/a {{ length 1000mm; section {of}; wire V to V; wire G to G }}\n");
        let at = GOOD.find("cable two").unwrap();
        let mut source = GOOD.to_string();
        let end = at + source[at..].find('}').unwrap();
        source.replace_range(end..=end, &more);
        told(found_in(name, parts, &[("hub", HUB), ("leaf", LEAF)], &source))
            .into_iter()
            .filter(|x| x.starts_with("J001"))
            .collect::<Vec<_>>()
    };
    let twin = |each: &str| PARTS.replace("wires 0.32mm2..2.1mm2", &format!("wires 0.32mm2..2.1mm2; twin {each}"));
    assert_ne!(twin("1mm2"), PARTS);
    let none = two("twin-none", PARTS, "1mm2");
    assert_eq!(none, ["J001! cables two and three are both plugged into x/c", "J001! cables two and three are both plugged into y/a"]);
    assert_eq!(two("twin", &twin("1mm2"), "1mm2"), [""; 0]);
    let thick = two("twin-thick", &twin("1mm2"), "1.5mm2");
    assert_eq!(thick[0], "J001! cables two and three are both plugged into x/c, and of two wires V holds 1 mm2 each, not 1.5");
}

/// A machine that is made to stand in a larger one gets its supply from there. What it takes is that of all its boards.
#[test]
fn fed_from_outside() {
    let alone = GOOD.replace("hub: Hub { on base }", "hub: Hub { on base; without b }");
    let told_of = |name: &str, source: &str| told(found(name, HUB, LEAF, source));
    assert!(told_of("fed-not", &alone)[0].starts_with("J004! nothing in the machine feeds hub/V"));
    let fed = alone.replace("cable one from", "fed hub/V\ncable one from");
    // 5 A of the hub itself and 1 A of each leaf are more than its plug bears: only what goes on through the cables counts there.
    assert_eq!(told_of("fed", &fed), [""; 0]);
    let feeds = of_machine("fed-sum", PARTS, &[("hub", HUB), ("leaf", LEAF)], &fed, |m| nihilo_check::numbers(m).feeds);
    let [one] = &feeds[..] else { panic!("one supply") };
    assert_eq!((one.from.as_str(), one.amps, one.units.join(" ")), ("what feeds hub/V from outside", 7.0, "hub x y".to_string()));
}

/// Holes for wires as two boards have them: four in one part, and one in each of two that stand apart. A cell behind a lead, a chip that charges it.
const HOLES: &str = "part Four { class test-point; pin 1 BATP passive; pin 2 BATM passive; pin 3 MOTM passive; pin 4 MOTP passive\n\
    footprint \"H\" { body 2mm x 2mm x 1mm leads 3mm; pad 1 tht circle 2.4mm x 2.4mm at 0mm 0mm drill 1.5mm; pad 2 tht circle 2.4mm x 2.4mm at 4.6mm 0mm drill 1.5mm\n\
    pad 3 tht circle 2.4mm x 2.4mm at 9.8mm 0mm drill 1.5mm; pad 4 tht circle 2.4mm x 2.4mm at 14.4mm 0mm drill 1.5mm } }\n\
    part Hole { class test-point; pin 1 P passive; footprint \"I\" { body 2mm x 2mm x 1mm leads 3mm; pad 1 tht circle 2.4mm x 2.4mm at 0mm 0mm drill 1.5mm } }\n\
    part Two { class test-point; pin 1 A passive; pin 2 B passive\n\
    footprint \"J\" { body 2mm x 2mm x 1mm leads 3mm; pad 1 tht circle 2.4mm x 2.4mm at 0mm 0mm drill 1.5mm; pad 2 tht circle 2.4mm x 2.4mm at 4mm 0mm drill 1.5mm } }\n\
    part Spot { class test-point; pin 1 P passive; footprint \"K\" { pad 1 smd circle 2mm x 2mm at 0mm 0mm } }\n\
    part Cell { class harness; pin 1 P power-out; pin 2 N ground; stimulus charge 1 0..1 passing \"how full\"\n\
    model { battery cell P N v0 3V v20 3.5V v40 3.6V v60 3.8V v80 4V v100 4.2V ohms 20mohm coulombs 9000 charge charge } }\n\
    part Leads { class harness; pin 1 A passive; pin 2 B passive; model { resistor r A M ohms 5mohm; inductor l M B henries 100nH } }\n\
    part Charger { class regulator; pin 1 IN power-in operating 3V..30V; pin 2 OUT power-out max 1.5A; pin 3 G ground\n\
    footprint \"C\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n";
const GRIP: &str = "use a/parts\ndevice Grip {\nnet BAT 3.7V\nnet RAW 3.7V\nnet V5 5V\nnet GND ground\nharness { c: Cell\nc.P -- RAW\nc.N -- GND\nk: Leads\nk.A -- RAW\nk.B -- BAT }\n\
    ch: Charger\nch.IN -- V5\nch.OUT -- BAT\nch.G -- GND\nw: Four\nw.BATP -- BAT\nw.BATM -- GND\nw.MOTP -- BAT\nw.MOTM -- GND\n\
    t: Two\nt.A -- GND\nt.B -- TALK\nnet TALK\ns: Spot\ns.P -- BAT\n}\n";
const FAN: &str = "use a/parts\ndevice Fan {\nnet BAT 3.7V\nnet GND ground\nnet TALK\nbat_p: Hole\nbat_p.P -- BAT\nbat_m: Hole\nbat_m.P -- GND\n\
    t: Two\nt.A -- GND\nt.B -- TALK\nlimits { supply-current 12A }\n}\n";
const SOLDERED: &str = "use grip fan\nmachine M {\nlimits { cable-drop 20% }\ngrip: Grip\nfan: Fan\n\
    cable power from grip/w to fan/bat_p fan/bat_m { length 80mm; section 1.3mm2; wire MOTP to bat_p; wire MOTM to bat_m.P }\n\
    cable talk from grip/t to fan/t { length 80mm; section 0.08mm2 }\n}\n";

fn soldered(name: &str, old: &str, new: &str) -> Vec<String> {
    assert!(SOLDERED.contains(old), "{old}");
    let parts = format!("{PARTS}{MORE}{HOLES}");
    let all = told(found_in(name, &parts, &[("grip", GRIP), ("fan", FAN)], &SOLDERED.replace(old, new)));
    all.into_iter().filter(|x| ["J001", "J002", "J004", "J008", "E"].iter().any(|c| x.starts_with(c))).collect()
}

#[test]
fn wires_are_soldered_into_holes() {
    assert_eq!(soldered("solder", "", ""), [""; 0]);
    // The leads of the pack and those of the motor share a part, but no hole.
    let pack = "cable more from grip/w to fan/t { length 80mm; section 0.08mm2; wire BATP to B; wire BATM to A }\n}\n";
    let both = soldered("solder-both", "section 0.08mm2 }\n}\n", &format!("section 0.08mm2 }}\n{pack}"));
    assert_eq!(
        both,
        [
            "J001! two wires, of cables talk and more, are soldered into the one hole fan/t.B",
            "J001! two wires, of cables talk and more, are soldered into the one hole fan/t.A"
        ]
    );
    let twice = soldered("solder-twice", "wire MOTM to bat_m.P", "wire MOTM to bat_m.P; wire BATM to bat_m");
    assert_eq!(twice, ["J001! two wires, of cable power, are soldered into the one hole fan/bat_m.P"]);
    // 1.8 mm2 in one round wire are 1.51 mm across.
    let thick = soldered("solder-thick", "section 1.3mm2", "section 1.8mm2");
    assert_eq!(thick.len(), 4, "{thick:?}");
    assert_eq!(thick[0], "J001! a wire of cable power has 1.8 mm2, at least 1.51 mm across, and the hole grip/w.MOTP is 1.5 mm wide");
    // 1.4 mm2 are 1.34 mm as one wire, which goes in, and 1.54 mm as a strand, which does not.
    let strand = soldered("solder-strand", "section 1.3mm2", "section 1.4mm2");
    assert_eq!(strand.len(), 4, "{strand:?}");
    assert_eq!(strand[0], "J001 a wire of cable power has 1.4 mm2, as a strand 1.54 mm across, and the hole grip/w.MOTP is 1.5 mm wide");
    let idle = soldered("solder-idle", "wire MOTM to bat_m.P", "wire MOTM to bat_p");
    assert!(idle.iter().any(|x| x == "J001 cable power is said to end at fan/bat_m, and none of its wires does"), "{idle:?}");
    // Ground counts for the whole cable, whichever part it ends at.
    let alone = soldered("solder-alone", "; wire MOTM to bat_m.P", "").join("\n");
    assert!(alone.contains("J002! cable power brings a supply without a ground wire"), "{alone}");
    // A spot of copper without a hole is for a needle.
    let spot = soldered("solder-spot", "from grip/w to fan/bat_p", "from grip/w grip/s to fan/bat_p").join("\n");
    assert!(spot.contains("J001! cable power ends at grip/s, which is no connector"), "{spot}");
}

#[test]
fn an_end_is_on_one_board() {
    let parts = format!("{PARTS}{MORE}{HOLES}");
    let wrong = |name: &str, old: &str, new: &str| {
        let source = SOLDERED.replace(old, new);
        assert_ne!(source, SOLDERED);
        told(compiled_machine(name, &parts, &[("grip", GRIP), ("fan", FAN)], &source).diags.0)
    };
    let two = wrong("end-two", "fan/bat_p fan/bat_m", "fan/bat_p grip/t");
    assert_eq!(two, ["E042! one end of `cable power` is on fan and on grip"]);
    let same = wrong("end-same", "fan/bat_p fan/bat_m", "fan/bat_p fan/bat_p");
    assert_eq!(same, ["E041! `cable power` names fan/bat_p twice"]);
    let none = wrong("end-none", "to bat_m.P", "to bat_x");
    assert_eq!(none, ["E040! bat_p and bat_m have no contact `bat_x`"]);
}

/// The lead of a cell has a switch in it, with which a scenario tears it off. Closed it is copper.
#[test]
fn a_closed_switch_in_a_lead_is_copper() {
    let lead = "inductor l M B henries 100nH }";
    let with = |switch: &str| {
        let parts = format!("{PARTS}{MORE}{HOLES}");
        assert!(parts.contains(lead));
        let parts = parts.replace(lead, &format!("inductor l M K henries 100nH; switch s K B {switch} }}"));
        let name = format!("lead-{}", switch.replace(' ', "-"));
        let said = told(found_in(&name, &parts, &[("grip", GRIP), ("fan", FAN)], SOLDERED));
        said.into_iter().filter(|x| x.starts_with("J008")).collect::<Vec<_>>()
    };
    let charger = "J008! grip/ch may have to carry 12A for the other units of the machine, and bears 1.5A";
    assert_eq!(with("ron 0.1mohm roff 1Gohm closed 1"), [""; 0]);
    assert_eq!(with("ron 0.1mohm roff 1Gohm closed 0"), [charger]);
    assert_eq!(with("ron 50ohm roff 1Gohm closed 1"), [charger]);
}

/// The grip has a supply of its own, and its 2.2 A do not come through the thin wire that ends at 11 kohm.
#[test]
fn a_wire_to_a_resistor_feeds_nobody() {
    let parts = format!(
        "{PARTS}{MORE}{HOLES}part Buck {{ class regulator; pin 1 IN power-in operating 3V..30V; pin 2 OUT power-out max 1A; pin 3 G ground\n\
        footprint \"C\" {{ pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm }} }}\n\
        part Look {{ class other; pin 1 V power-in operating 3V..4V; pin 2 G ground; pin 3 IO input vih 1.5V vil 0.8V\n\
        footprint \"D\" {{ pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm }} }}\n"
    );
    let fan =
        FAN.replace("limits {", "net V33 3.3V\nbuck: Buck\nbuck.IN -- BAT\nbuck.OUT -- V33\nbuck.G -- GND\nv: Hole\nv.P -- V33\nlimits {");
    let source = SOLDERED.replace("cable talk", "cable sense from grip/v to fan/v { length 80mm; section 0.08mm2 }\ncable talk");
    let grip = |more: &str| {
        let sense = format!("net SENSE\nv: Hole\nv.P -- SENSE\n{more}\nlimits {{ supply-current 2.2A }}\nch: Charger");
        GRIP.replace("ch: Charger", &sense)
    };
    let said = |name: &str, grip: &str| {
        let all = told(found_in(name, &parts, &[("grip", grip), ("fan", &fan)], &source));
        all.into_iter().filter(|x| x.starts_with("J008") || x.starts_with("J004") || x.starts_with('E')).collect::<Vec<_>>()
    };
    let ohms = "net MID\nSENSE -- a: Fuse(10k) -- MID\nMID -- b: Fuse(1k) -- GND";
    let resistors = grip(ohms);
    assert_eq!(said("sense", &resistors), [""; 0]);
    let feeds = of_machine("sense-sum", &parts, &[("grip", &resistors), ("fan", &fan)], &source, |m| nihilo_check::numbers(m).feeds);
    // 12 A for the fan, and 3.3 V at the nearest resistor, whatever stands behind it: that much power from 3.7 V, by a converter that keeps 80 %.
    let [cell] = &feeds[..] else { panic!("one source") };
    let wanted = 12.0 + 3.3 / 10e3 * (3.3 / 3.7) / 0.8;
    assert!(cell.from == "grip/BAT" && (cell.amps - wanted).abs() < 1e-9, "{} {}", cell.from, cell.amps);
    // A pin that only looks takes nothing either.
    assert_eq!(said("sense-pin", &grip(&format!("{ohms}\nu: Look\nu.V -- V5\nu.G -- GND\nu.IO -- SENSE"))), [""; 0]);
    // What may take all of it counts as before: a chip, 1 ohm, or something that nobody has drawn.
    let coil = "J008! fan/buck may have to carry 2.2A for the other units of the machine, and bears 1A";
    let chip = grip(&format!("{ohms}\nu: Look\nu.V -- SENSE\nu.G -- GND\nu.IO -- MID"));
    assert!(said("sense-chip", &chip).iter().any(|x| x == coil));
    assert!(said("sense-ohm", &grip("SENSE -- a: Fuse(1ohm) -- GND")).iter().any(|x| x == coil));
    assert!(said("sense-bare", &grip("")).iter().any(|x| x == coil));
    // The same resistor on a board with no other supply: where its 2.2 A go nobody has drawn.
    let poor = resistors.replace("c: Cell\nc.P -- RAW\nc.N -- GND\nk: Leads\nk.A -- RAW\nk.B -- BAT", "").replace("harness {  }\n", "");
    let poor = poor.replace("net V5 5V\n", "").replace("ch: Charger\nch.IN -- V5\nch.OUT -- BAT\nch.G -- GND\n", "");
    let powered = source.replace("limits { cable-drop", "fed fan/BAT\nlimits { cable-drop").replace("wire MOTP to bat_p; ", "");
    let all = told(found_in("sense-poor", &parts, &[("grip", &poor), ("fan", &fan)], &powered));
    assert!(all.iter().any(|x| x == coil), "{all:#?}");
}

/// 12 A for the fan come from the cell, through its lead, and not from the chip that charges it with 1.5 A.
#[test]
fn a_cell_feeds_what_its_charger_does_not() {
    assert_eq!(soldered("cell", "", ""), [""; 0]);
    let parts = format!("{PARTS}{MORE}{HOLES}");
    // Without the cell only the chip is left.
    let alone = GRIP.replace("c: Cell\nc.P -- RAW\nc.N -- GND\nk: Leads\nk.A -- RAW\nk.B -- BAT", "b: Bench\nb.P -- V5\nb.N -- GND");
    let said = told(found_in("cell-none", &parts, &[("grip", &alone), ("fan", FAN)], SOLDERED));
    assert!(said.iter().any(|x| x == "J008! grip/ch may have to carry 12A for the other units of the machine, and bears 1.5A"), "{said:?}");
    // What stands between the cell and the fan carries it all the same.
    let fused = GRIP.replace("w.MOTP -- BAT", "BAT -- f: Fuse -- W\nnet W 3.7V\nw.MOTP -- W");
    let said = told(found_in("cell-fuse", &parts, &[("grip", &fused), ("fan", FAN)], SOLDERED));
    assert!(said.iter().any(|x| x == "J008! grip/f may have to carry 12A for the other units of the machine, and bears 2A"), "{said:?}");
}
