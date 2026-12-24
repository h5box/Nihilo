//! What is wrong with a machine, on two boards of made-up parts and a cable between them.

use nihilo_check::check_machine;
use nihilo_ir::{Diag, Severity};
use nihilo_lang::{Found, compile_machine};
use std::path::PathBuf;

const PARTS: &str = "package \"1.0.0\"\n\
    part Bench { class harness; pin 1 P power-out; pin 2 N ground; stimulus volts 12V 0V..30V \"supply\"; model { supply s P N volts volts } }\n\
    part Probe { class harness; pin 1 D passive; pin 2 G ground }\n\
    part Lamp { class other; pin 1 D passive; pin 2 G passive\nfootprint \"L\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Plug { class connector; pin 1 V passive max 3A; pin 2 D passive max 3A; pin 3 G passive max 3A; pin 4 N passive\n\
    footprint \"P\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm } }\n";
const HUB: &str = "use a/parts\ndevice Hub {\nnet V 12V\nnet GND ground\nnet D\nharness { b: Bench\nb.P -- V\nb.N -- GND }\n\
    a: Plug\na.V -- V\na.D -- D\na.G -- GND\nc: Plug\nc.V -- V\nc.D -- D\nc.G -- GND\nl: Lamp\nl.D -- D\nl.G -- GND\nlimits { supply-current 5A }\n}\n";
const LEAF: &str = "use a/parts\ndevice Leaf {\nnet V 12V\nnet GND ground\nnet D\nharness { b: Bench\nb.P -- V\nb.N -- GND\np: Probe\np.D -- D\np.G -- GND }\n\
    a: Plug\na.V -- V\na.D -- D\na.G -- GND\nc: Plug\nc.V -- V\nc.D -- D\nc.G -- GND\nl: Lamp\nl.D -- D\nl.G -- GND\nlimits { supply-current 1A }\n}\n";

/// Two leaves one behind the other on a hub: nothing is wrong with it.
const GOOD: &str = "use hub leaf\nmachine M {\n\
    link base { mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }\nlink arm { mass 1kg; inertia 1gcm2 1gcm2 1gcm2 }\n\
    joint turn from base to arm { hinge z; range -90deg..90deg; drive x/l.D ratio 10; safe damp; speed 60rpm; torque 1Nm }\n\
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
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-check-machine-{name}-{}", std::process::id())));
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"m\"\n");
    write("hw/main.nhl", machine);
    for (place, text) in [("hub", hub), ("leaf", leaf)] {
        write(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\n"));
        write(&format!("{place}/hw/main.nhl"), text);
        write(&format!("{place}/packages/a/parts/package.nhl"), PARTS);
    }
    let Ok(Found::Machine(p)) = Found::load(&dir.0) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let of_devices: Vec<&Diag> = c.devices.iter().flat_map(|u| u.compiled.diags.0.iter().filter(|d| d.is_error())).collect();
    let m = c.machine.as_ref().unwrap_or_else(|| panic!("{:#?}\n{of_devices:#?}", c.diags.0));
    check_machine(m).0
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
    assert_eq!(level("torque 0.97Nm"), ["J014! turn has to hold 980.7mNm against gravity, and its torque ends at 970mNm"]);
    // An axis that stands upright holds nothing.
    assert_eq!(told(found("upright", HUB, LEAF, &GOOD.replace(arm, far).replace("torque 1Nm", "torque 1mNm"))), [""; 0]);
}
