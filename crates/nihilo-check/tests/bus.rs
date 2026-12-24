//! Buses that go from board to board.

use nihilo_check::check_machine;
use nihilo_ir::Severity;
use nihilo_lang::{Found, compile_machine};
use std::path::PathBuf;

const PARTS: &str = "package \"1.0.0\"\n\
    part Trx { class logic; pin 1 H analog; pin 2 L analog; pin 3 G ground; port bus canbus { h H; l L }\n\
    footprint \"T\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Term { class resistor; param ohms resistance; pin 1 A passive; pin 2 B passive; through A B; model { resistor r A B ohms ohms }\n\
    footprint \"R\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Plug { class connector; pin 1 H passive; pin 2 L passive; pin 3 G passive\n\
    footprint \"P\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every device has a transceiver and three connectors on one bus. `End` terminates it.
fn told(name: &str, units: &str, cables: &[&str]) -> Vec<String> {
    told_with(name, PARTS, units, cables)
}

fn told_with(name: &str, parts: &str, units: &str, cables: &[&str]) -> Vec<String> {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-check-bus-{name}-{}", std::process::id())));
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let body = "net GND ground\nnet H\nnet L\nt: Trx\nt.H -- H\nt.L -- L\nt.G -- GND\n\
                a: Plug\na.H -- H\na.L -- L\na.G -- GND\nb: Plug\nb.H -- H\nb.L -- L\nb.G -- GND\nc: Plug\nc.H -- H\nc.L -- L\nc.G -- GND\n";
    // One resistor, the usual pair with a capacitor in its middle, one that is wrong, none.
    let ends = [
        ("end", "End", "r: Term(120)\nH -- r -- L\n"),
        ("split", "Split", "r: Term(60.4)\ns: Term(60.4)\nk: Cap(100nF)\nr.A -- H\nr.B -- s.A\ns.B -- L\nr.B -- k -- GND\n"),
        ("weak", "Weak", "r: Term(1k)\ns: Term(330)\nH -- r -- L\nH -- s -- L\n"),
        ("node", "Node", ""),
        ("biased", "Biased", "r: Term(120)\nH -- r -- L\nV3 -- up: Term(390) -- H\nL -- down: Term(390) -- GND\n"),
        ("faint", "Faint", "r: Term(120)\nH -- r -- L\nV3 -- up: Term(1k) -- H\nL -- down: Term(1k) -- GND\n"),
    ];
    for (place, device, more) in ends {
        let chip = "use mcu/ch32v003\n";
        let supply = "net V3 3.3V\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND\n";
        write(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\nfirmware = [\"fw/main.c\"]\n"));
        write(&format!("{place}/fw/main.c"), "int main(void) { return 0; }\n");
        write(&format!("{place}/hw/main.nhl"), &format!("use a/parts\nuse passive\n{chip}device {device} {{\n{body}{supply}{more}}}\n"));
        write(&format!("{place}/packages/a/parts/package.nhl"), parts);
    }
    write("nihilo.toml", "[machine]\nname = \"m\"\n");
    let cables: String = (cables.iter().enumerate())
        .map(|(i, c)| {
            let (ends, wires) = c.split_once("; ").unwrap_or((c, "wire H to H; wire L to L; wire G to G"));
            let (from, to) = ends.split_once(' ').unwrap();
            format!("cable c{i} from {from} to {to} {{ length 300mm; section 0.25mm2; {wires} }}\n")
        })
        .collect();
    write("hw/main.nhl", &format!("use end split weak node biased faint\nmachine M {{\n{units}\n{cables}}}\n"));
    let Ok(Found::Machine(p)) = Found::load(&dir.0) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let of_devices: Vec<_> = c.devices.iter().flat_map(|u| u.compiled.diags.0.iter().filter(|d| d.is_error())).collect();
    let m = c.machine.as_ref().unwrap_or_else(|| panic!("{:#?}\n{of_devices:#?}", c.diags.0));
    let all = check_machine(m).0;
    all.iter().map(|d| format!("{}{} {}", d.code, if d.severity == Severity::Error { "!" } else { "" }, d.message)).collect()
}

#[test]
fn a_line_with_two_ends() {
    let good = told("line", "x: End\ny: Node\nz: Split", &["x/a y/a", "y/b z/a"]);
    assert_eq!(good, [""; 0]);
    let one = told("one", "x: End\ny: Node(NODE: 1)\nz: Node(NODE: 2)", &["x/a y/a", "y/b z/a"]);
    assert_eq!(one, ["J031 the canbus ends at z without a termination"]);
    let none = told("none", "x: Node(NODE: 1)\ny: Node(NODE: 2)", &["x/a y/a"]);
    assert_eq!(none, ["J031! the canbus ends at x and y without a termination"]);
    let middle = told("middle", "x: End(NODE: 1)\ny: End(NODE: 2)\nz: Split", &["x/a y/a", "y/b z/a"]);
    assert_eq!(middle, ["J031 y terminate the canbus besides its ends"]);
    let star = told("star", "x: End\ny: Node\nz: Split\nw: Weak", &["y/a x/a", "y/b z/a", "y/c w/a"]);
    assert_eq!(star, ["J031 the canbus of x, y, z and w branches into 3 ends"]);
    let weak = told("weak", "x: End\nw: Weak", &["x/a w/a"]);
    assert_eq!(weak, ["J031 w terminates the canbus with 330Ω"]);
}

#[test]
fn a_pair_the_wrong_way_round() {
    let said = told("crossed", "x: End\ny: Split", &["x/a y/a; wire H to L; wire L to H; wire G to G"]);
    assert_eq!(said, ["J030! the canbus of x and y are joined the wrong way round"]);
}

#[test]
fn two_of_the_same_name() {
    let same = told("same", "x: End\ny: End", &["x/a y/a"]);
    assert_eq!(same, ["J032 x and y are on one bus with the very same firmware"]);
    assert_eq!(told("told-apart", "x: End(NODE: 1)\ny: End(NODE: 2)", &["x/a y/a"]), [""; 0]);
}

/// 3.3 V over 780 ohm and the 60 ohm of both terminations: 236 mV. Over 2060 ohm: 96 mV.
#[test]
fn a_bus_on_which_nobody_sends() {
    let port = PARTS.replace("canbus { h H; l L }", "rs485 { a H; b L }");
    let parts = port.replace("port bus rs485", "need idle H L 200mV; port bus rs485");
    assert_ne!(parts, PARTS);
    let rest = |name: &str, parts: &str, units: &str| told_with(name, parts, units, &["x/a y/a"]);
    assert_eq!(rest("rest-held", &parts, "x: Biased\ny: End"), [""; 0]);
    let none = rest("rest-none", &parts, "x: End(NODE: 1)\ny: End(NODE: 2)");
    assert_eq!(none, ["J034 while nobody sends the rs485 rests at 0V, and x/t needs 200mV to be sure of it"]);
    let faint = rest("rest-faint", &parts, "x: Faint\ny: End");
    assert!(faint.len() == 1 && faint[0].starts_with("J034 while nobody sends the rs485 rests at 96.12mV"), "{faint:?}");
    // One that is sure of an idle bus asks for nothing.
    assert_eq!(rest("rest-sure", &port, "x: End(NODE: 1)\ny: End(NODE: 2)"), [""; 0]);
}
