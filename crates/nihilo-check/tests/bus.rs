//! Buses that go from board to board.

use nihilo_check::check_machine;
use nihilo_ir::Severity;
use nihilo_ir::machine::can_seconds;
use nihilo_lang::{Found, compile_machine};
use std::path::PathBuf;

const PARTS: &str = "package \"1.0.0\"\n\
    part Trx { class logic; pin 1 H analog; pin 2 L analog; pin 3 G ground; port bus canbus { h H; l L }\n\
    footprint \"T\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Slide { class switch; pin 1 A passive; pin 2 C passive; pin 3 B passive; stimulus position 0 0..1 \"knob\"\n\
    model { switch a C A ron 0.1ohm roff 100Mohm; switch b C B ron 0.1ohm roff 100Mohm closed 1 }\n\
    footprint \"S\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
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
        ("switched", "Switched", "s: Slide\nr: Term(120)\ns.C -- H\ns.A -- r -- L\n"),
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
    write("hw/main.nhl", &format!("use end split weak node switched biased faint\nmachine M {{\n{units}\n{cables}}}\n"));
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

#[test]
fn a_termination_behind_a_switch() {
    let on = "{ set s.position 1 }";
    let ends = |x: &str, y: &str| format!("x: Switched(NODE: 1) {x}\ny: Switched(NODE: 2) {y}");
    assert_eq!(told("both-on", &ends(on, on), &["x/a y/a"]), [""; 0]);
    assert_eq!(told("one-on", &ends(on, ""), &["x/a y/a"]), ["J031 the canbus ends at y without a termination"]);
    assert_eq!(told("none-on", &ends("", ""), &["x/a y/a"]), ["J031! the canbus ends at x and y without a termination"]);
}

/// Classic frames are at most 55 + 10 n bits long: Davis et al., "Controller Area Network (CAN) schedulability
/// analysis", Real-Time Systems 35, 2007, equation 1, for identifiers of 11 bits.
#[test]
fn how_long_a_frame_takes() {
    for n in 0..=8 {
        let bits = can_seconds(n, 1.0, None);
        assert_eq!(bits, f64::from(55 + 10 * n), "{n} bytes");
    }
    // Longer ones are filled up to the next length there is.
    assert_eq!(can_seconds(9, 1e6, Some(5e6)), can_seconds(12, 1e6, Some(5e6)));
    assert_eq!(can_seconds(49, 1e6, None), can_seconds(64, 1e6, None));
}

#[test]
fn how_full_a_bus_is() {
    let on = |bus: &str| format!("x: End\ny: Split\n{bus}");
    let full = |name: &str, bus: &str| told(name, &on(bus), &["x/a y/a"]);
    // Four frames of 135 bits in a millisecond at 1 MHz are 54 %, six are 81 %, eight do not fit.
    assert_eq!(full("some", "bus b on y/H { rate 1MHz; frames 4 of 8 bytes every 1ms }"), [""; 0]);
    let six = full("more", "bus b on y/H { rate 1MHz; frames 6 of 8 bytes every 1ms }");
    assert_eq!(six, ["J034 the frames of bus b take 81% of its time, more than 80%"]);
    assert_eq!(full("allowed", "bus b on y/H { rate 1MHz; load 90%; frames 6 of 8 bytes every 1ms }"), [""; 0]);
    let eight = full("much", "bus b on x/L { rate 1MHz; frames 6 of 8 bytes every 1ms; frames 1 of 8 bytes every 500us }");
    assert_eq!(eight, ["J034! the frames of bus b take 108% of its time, more than 80%"]);
    let elsewhere = full("no-bus", "bus b on x/V3 { rate 1MHz; frames 1 of 8 bytes every 1ms }");
    assert_eq!(elsewhere, ["J035! nothing on x/V3 speaks CAN, RS-485 or a serial line on one wire"]);
    let long = full("long", "bus b on x/H { rate 1MHz; fast 5MHz; frames 1 of 65 bytes every 1ms }");
    assert_eq!(long, ["J035! bus b has frames of 65 bytes, and CAN FD ends at 64"]);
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
    assert_eq!(none, ["J036 while nobody sends the rs485 rests at 0V, and x/t needs 200mV to be sure of it"]);
    let faint = rest("rest-faint", &parts, "x: Faint\ny: End");
    assert!(faint.len() == 1 && faint[0].starts_with("J036 while nobody sends the rs485 rests at 96.12mV"), "{faint:?}");
    // One that is sure of an idle bus asks for nothing.
    assert_eq!(rest("rest-sure", &port, "x: End(NODE: 1)\ny: End(NODE: 2)"), [""; 0]);
}

#[test]
fn half_bus_duplicate_id() {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-check-bus-half-id-{}", std::process::id())));
    let servo = "package \"1.0.0\"\n\
        part Servo { class other; param id number 1; pin 1 DATA bidir vih 2V vil 0.8V; pin 2 G ground; port bus half { data DATA }\n\
        footprint \"S\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
        part Plug { class connector; pin 1 D passive; pin 2 G passive\n\
        footprint \"P\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    let check = |name: &str, units: &[(&str, &str, &str)], machine: &str| -> Vec<String> {
        let root = dir.0.join(name);
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        put("nihilo.toml", "[machine]\nname = \"m\"\n");
        put("hw/main.nhl", machine);
        for (place, dev, body) in units {
            put(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\n"));
            put(&format!("{place}/hw/main.nhl"), &format!("use a/servo\ndevice {dev} {{\nnet GND ground\n{body}}}\n"));
            put(&format!("{place}/packages/a/servo/package.nhl"), servo);
        }
        let Ok(Found::Machine(p)) = Found::load(&root) else { panic!("this is a machine") };
        let c = compile_machine(&p);
        let of_devices: Vec<_> = c.devices.iter().flat_map(|u| u.compiled.diags.0.iter().filter(|d| d.is_error())).collect();
        let m = c.machine.as_ref().unwrap_or_else(|| panic!("{:#?}\n{of_devices:#?}", c.diags.0));
        check_machine(m)
            .0
            .iter()
            .map(|d| format!("{}{} {}", d.code, if d.severity == Severity::Error { "!" } else { "" }, d.message))
            .collect()
    };
    let one_servo = |id: u8| format!("net D\ns: Servo(id: {id})\ns.DATA -- D\ns.G -- GND\np: Plug\np.D -- D\np.G -- GND\n");
    let link = "use a b\nmachine M {\nx: A\ny: B\ncable c from x/p to y/p { length 200mm; section 0.25mm2; wire D to D; wire G to G }\n}\n";
    assert_eq!(
        check("across-same", &[("a", "A", &one_servo(1)), ("b", "B", &one_servo(1))], link),
        ["J032! x/s and y/s have the same id 1 on one bus"]
    );
    assert_eq!(check("across-diff", &[("a", "A", &one_servo(1)), ("b", "B", &one_servo(2))], link), [""; 0]);
    let same_board = "net D\ns1: Servo(id: 1)\ns1.DATA -- D\ns1.G -- GND\ns2: Servo(id: 1)\ns2.DATA -- D\ns2.G -- GND\n";
    assert_eq!(
        check("local-same", &[("a", "A", same_board)], "use a\nmachine M {\nx: A\n}\n"),
        ["J032! x/s1 and x/s2 have the same id 1 on one bus"]
    );
    let two_buses = "net D1\nnet D2\ns1: Servo(id: 1)\ns1.DATA -- D1\ns1.G -- GND\ns2: Servo(id: 1)\ns2.DATA -- D2\ns2.G -- GND\n";
    assert_eq!(check("separate-buses", &[("a", "A", two_buses)], "use a\nmachine M {\nx: A\n}\n"), [""; 0]);
}
