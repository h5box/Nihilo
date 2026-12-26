//! Whether the search for ways past a stop finds those that there are, and no others, on circuits that everybody knows.

use nihilo_check::check_machine;
use nihilo_lang::{Found, compile_machine};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const PARTS: &str = "package \"1.0.0\"\n\
    part Bench { class harness; param volts voltage 12V; pin 1 P power-out; pin 2 N ground; model { supply s P N volts volts } }\n\
    part Plug { class connector; pin 1 A passive; pin 2 B passive; pin 3 G passive\n\
    footprint \"P\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Nc { class switch; pin 1 A passive; pin 2 B passive; through A B; stimulus pressed 0 0..1 \"a hand\"; model { switch nc A B closed 1 }\n\
    footprint \"K\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part No { class switch; pin 1 A passive; pin 2 B passive; through A B; stimulus pressed 0 0..1 \"a hand\"; model { switch no A B closed pressed }\n\
    footprint \"K\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Pfet { class transistor; pin 1 D passive; pin 2 G passive; pin 3 S passive; model { pmos m D G S vto 1.2V kp 40 }\n\
    footprint \"T\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Nfet { class transistor; pin 1 D passive; pin 2 G passive; pin 3 S passive; model { nmos m D G S vto 1.4V kp 40 }\n\
    footprint \"T\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Rect { class diode; pin 1 A passive; pin 2 B passive; model { diode d A B is 1e-14A }\n\
    footprint \"D\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Light { class led; pin 1 A passive; pin 2 B passive; model { diode d A B is 1e-18A n 2 }\n\
    footprint \"L\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Clamp { class diode; pin 1 A passive; pin 2 B passive; model { diode d A B is 2.4e-7A bv 36V }; rating { volts 10V; leaks 1uA..10uA }\n\
    footprint \"D\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part ClampUntold { class diode; pin 1 A passive; pin 2 B passive; model { diode d A B is 2.4e-7A bv 20V }\n\
    footprint \"D\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Leaky { class diode; pin 1 A passive; pin 2 B passive; model { diode d A B is 2e-6A }\n\
    footprint \"D\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Thin { class resistor; param ohms resistance 0.0125ohm; pin 1 A passive; pin 2 B passive; model { resistor r A B ohms ohms }; rating { watts 100mW }\n\
    footprint \"F\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Lifts { class other; param pumps text \"UP: VM L H\"; param pumps-by voltage 13V; pin 1 VM power-in operating 4V..60V; pin 2 G ground\n\
    pin 3 UP power-out operating 4V..80V; pin 4 L passive; pin 5 H passive\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm\n\
    pad 4 circle 1mm x 1mm at 6mm 0mm; pad 5 circle 1mm x 1mm at 8mm 0mm } }\n\
    part Magnet { class other; pin 1 A passive; pin 2 B passive; model { inductor l A B henries 10mH dcr 70ohm }\n\
    footprint \"L\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part ZenerSet { class diode; stimulus volts 5.1V 3V..30V \"a hand\"; pin 1 A passive; pin 2 K passive; model { diode d A K is 1e-14A bv volts }\n\
    footprint \"D\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Zener { class diode; pin 1 A passive; pin 2 K passive; model { diode d A K is 1e-14A bv 5.1V }\n\
    footprint \"D\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Coil { class inductor; pin 1 A passive; pin 2 B passive; model { inductor l A B henries 10uH dcr 0.1ohm }\n\
    footprint \"L\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part And { class logic; param low-while-low text \"Y: A B\"; pin 1 A input vih 2V vil 0.8V; pin 2 B input vih 2V vil 0.8V; pin 3 G ground\n\
    pin 4 Y output drive 23ohm; pin 5 VCC power-in operating 1.6V..5.5V\n\
    footprint \"A\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm\n\
    pad 4 circle 1mm x 1mm at 6mm 0mm; pad 5 circle 1mm x 1mm at 8mm 0mm } }\n\
    part Not { class logic; param inverts text \"Y: A\"; pin 1 A input vih 2V vil 0.8V; pin 2 G ground\n\
    pin 3 Y output drive 23ohm; pin 4 VCC power-in operating 1.6V..5.5V\n\
    footprint \"N\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm\n\
    pad 4 circle 1mm x 1mm at 6mm 0mm } }\n\
    part Opens { class other; param open-while-low text \"IN OUT: ON\"; pin 1 IN power-in operating 2.5V..30V; pin 2 OUT power-out; pin 3 G ground\n\
    pin 4 ON input vih 1.5V vil 0.4V; model { switch s IN OUT ron 0.1ohm }\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm } }\n\
    part Shuts { class other; param open-while-high text \"IN OUT: ON\"; pin 1 IN power-in operating 2.5V..30V; pin 2 OUT power-out; pin 3 G ground\n\
    pin 4 ON input vih 1.5V vil 0.4V; model { ldo s IN OUT G GO volts 12V dropout_ohms 0.1ohm limit 2A en_volts 0.5V; supply go GO G volts 0V ohms 1kohm }\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm } }\n\
    part Drain { class logic; pin 1 Q open-drain vih 2V vil 0.8V; pin 2 G ground; pin 3 VCC power-in operating 1.6V..5.5V\n\
    footprint \"D\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Pump { class other; pin 1 VM power-in operating 5V..60V; pin 2 G ground; pin 3 VCP power-out; model { supply s VCP VM volts 11V }\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Sense { class other; pin 1 IN power-in operating 4V..60V absolute -0.3V..65V; pin 2 G ground; pin 3 FB analog absolute -0.3V..7V\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Step { class regulator; pin 1 IN power-in operating 4V..60V; pin 2 G ground; pin 3 FB analog absolute -0.3V..7V; pin 4 SW power-out\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm } }\n\
    part Keeps { class regulator; pin 1 IN power-in operating 2.5V..30V; pin 2 OUT power-out; pin 3 G ground; pin 4 EN input vih 1.5V vil 0.4V\n\
    model { ldo r IN OUT G EN volts 3.3V dropout_ohms 0.3ohm limit 1A en_volts 1V }\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm } }\n\
    part Two { class other; pin 1 A input vih 2V vil 0.8V; pin 2 B input vih 2V vil 0.8V; pin 3 G ground; pin 4 P output; pin 5 Q output\n\
    pin 6 M input vih 2V vil 0.8V; pin 7 VCC power-in operating 1.6V..5.5V\n\
    footprint \"T\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm\n\
    pad 4 circle 1mm x 1mm at 6mm 0mm; pad 5 circle 1mm x 1mm at 8mm 0mm; pad 6 circle 1mm x 1mm at 10mm 0mm; pad 7 circle 1mm x 1mm at 12mm 0mm } }\n\
    part Half { class other; param keeps-apart text \"P Q: M VCC\"; pin 1 A input vih 2V vil 0.8V; pin 2 B input vih 2V vil 0.8V; pin 3 G ground; pin 4 P output; pin 5 Q output\n\
    pin 6 M input vih 2V vil 0.8V; pin 7 VCC power-in operating 1.6V..5.5V\n\
    footprint \"T\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm\n\
    pad 4 circle 1mm x 1mm at 6mm 0mm; pad 5 circle 1mm x 1mm at 8mm 0mm; pad 6 circle 1mm x 1mm at 10mm 0mm; pad 7 circle 1mm x 1mm at 12mm 0mm } }\n\
    part Makes { class regulator; pin 1 IN power-in operating 4V..60V; pin 2 OUT power-out operating 3.2V..3.4V; pin 3 G ground; rating { amps 1A }\n\
    footprint \"U\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm } }\n\
    part Motor { class other; pin 1 A passive; pin 2 B passive\n\
    footprint \"M\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A board with a supply of 12 V, a controller at 3.3 V and a rail `OUT` with a motor, which
/// pressing `stop` has to bring below 1 V, and a second board with nothing but a button.
/// All that is said of the stop.
fn said(name: &str, circuit: &str, button: &str, cable: &str) -> String {
    said_with(name, "", circuit, button, cable, "1V")
}

/// Tests that run side by side have a directory each.
static ONE: AtomicUsize = AtomicUsize::new(0);

/// The same on a board that uses another package, and with other volts that the stop leaves.
fn said_with(name: &str, uses: &str, circuit: &str, button: &str, cable: &str, most: &str) -> String {
    let dir =
        Dir(std::env::temp_dir().join(format!("nihilo-check-stop-{name}-{}-{}", std::process::id(), ONE.fetch_add(1, Ordering::Relaxed))));
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    // Nets that a circuit adds stand first: the order must not matter.
    let (nets, circuit): (Vec<&str>, Vec<&str>) = circuit.lines().partition(|l| l.starts_with("net "));
    let (nets, circuit) = (nets.join("\n"), circuit.join("\n"));
    let board = format!(
        "use a/parts\nuse logic/gate\nuse passive\nuse mcu/ch32v003\n{uses}\ndevice Board {{\n{nets}\nnet V 12V\nnet V3 3.3V\nnet OUT 12V\nnet GND ground\n\
         harness {{ b: Bench\nb.P -- V\nb.N -- GND\nl: Bench(3.3V)\nl.P -- V3\nl.N -- GND }}\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND\n\
         m: Motor\nm.A -- OUT\nm.B -- GND\nj: Plug\nj.G -- GND\n{circuit}\n}}\n"
    );
    let panel = "use a/parts\ndevice Panel {\nnet GND ground\nj: Plug\nstop: Nc\nstop.A -- j.A\nstop.B -- j.B\nt: Plug\nt.G -- GND\nt.A -- j.G\n}\n";
    write("nihilo.toml", "[machine]\nname = \"m\"\n");
    let machine = format!(
        "use board panel\nmachine M {{\nb: Board\np: Panel\n{cable}\nstop halt {{ press {button}; cuts b/OUT ..{most}; within 50ms }}\n}}\n"
    );
    write("hw/main.nhl", &machine);
    for (place, text) in [("board", board.as_str()), ("panel", panel)] {
        write(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\n"));
        write(&format!("{place}/hw/main.nhl"), text);
        write(&format!("{place}/packages/a/parts/package.nhl"), PARTS);
    }
    let Ok(Found::Machine(p)) = Found::load(&dir.0) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let of_devices: Vec<_> = c.devices.iter().flat_map(|u| u.compiled.diags.0.iter().filter(|d| d.is_error())).collect();
    let m = c.machine.as_ref().unwrap_or_else(|| panic!("{:#?}\n{of_devices:#?}", c.diags.0));
    let stops: Vec<_> = check_machine(m).0.into_iter().filter(|d| ["J020", "J021", "J022", "J024"].contains(&d.code.as_str())).collect();
    let [d] = &stops[..] else { panic!("{stops:#?}") };
    let help = d.help.as_deref().unwrap_or("");
    // What is said of every proof is no matter of these tests, but that it is said.
    let never = "; where `nihilo sim` shows something else (J023), believe that; what is never looked at stands in docs/DIAGNOSTICS.md, and somebody who knows safety has to look at it";
    let help = if d.code == "J021" { help.strip_suffix(never).unwrap_or_else(|| panic!("{help}")) } else { help };
    format!("{} {}; {help}", d.code, d.message)
}

fn alone(name: &str, circuit: &str) -> String {
    said(name, circuit, "b/stop", "")
}

#[test]
fn a_contact_in_the_supply() {
    let good = alone("contact", "stop: Nc\nstop.A -- V\nstop.B -- OUT");
    assert_eq!(
        good,
        "J021 no way found that keeps b/OUT alive after halt while b/stop is pressed, in the circuit as it is drawn, whatever its pins do, with nothing broken and no two wires touching; this rests on the contacts of b/stop; if one of them fails, the stop does"
    );
    let beside = alone("beside", "stop: Nc\nstop.A -- V\nstop.B -- OUT\nother: No\nother.A -- V\nother.B -- OUT");
    assert!(
        beside.starts_with("J020 b/OUT can still have 12V after halt, from b/b through b/other; the button interrupts nothing"),
        "{beside}"
    );
}

/// The usual switch for a rail: a P channel held off by a resistor, turned on by an N channel
/// that the controller turns on, and the button between the two.
const RAIL: &str = "q1: Pfet\nq1.S -- V\nq1.D -- OUT\nV -- r1: Res(10k) -- q1.G\nq2: Nfet\nq2.S -- GND\nmcu.out(on) -- q2.G\nq2.G -- r2: Res(10k) -- GND\n";

#[test]
fn a_transistor_that_the_button_turns_off() {
    let good = alone("rail", &format!("{RAIL}stop: Nc\nstop.A -- q1.G\nstop.B -- q2.D"));
    assert_eq!(
        good,
        "J021 no way found that keeps b/OUT alive after halt while b/stop is pressed, in the circuit as it is drawn, whatever its pins do, with nothing broken and no two wires touching; this rests on the contacts of b/stop, b/q1, b/r1; if one of them fails, the stop does; solder between two pins that lie beside each other ends it as well: D and G of b/q1"
    );
    // The controller sees the button and is trusted to do something.
    let trusting = alone("trusting", &format!("{RAIL}q1.G -- q2.D\nstop: No\nmcu.in(stop) -- stop -- GND"));
    assert_eq!(
        trusting,
        "J020 b/OUT can still have 12V after halt, from b/b through b/q1; b/q1 may stay on: b/q2 can pull down its gate, and the button does not prevent it"
    );
    let bare = alone("bare", &format!("{}stop: Nc\nstop.A -- q1.G\nstop.B -- q2.D", RAIL.replace("V -- r1: Res(10k) -- q1.G\n", "")));
    assert!(bare.contains("no resistor holds its gate at b/V when nothing else does"), "{bare}");
}

/// The button pulls the gate of an N channel down against a controller behind a resistor:
/// 3.3 V x 0.1 / 1000 are left if that is 1k, and 1.65 V if the button has a 1k too.
#[test]
fn a_gate_that_the_button_holds_down() {
    let low = |button: &str| {
        format!("{RAIL}q1.G -- q2.D\n").replace("mcu.out(on) -- q2.G", "mcu.out(on) -- r3: Res(1k) -- q2.G") + "stop: No\nq2.G -- " + button
    };
    let good = alone("low", &low("stop -- GND"));
    assert!(good.starts_with("J021 ") && good.contains("rests on the contacts of b/stop, b/q1, b/q2"), "{good}");
    let weak = alone("weak", &low("stop -- r4: Res(1k) -- GND"));
    assert!(weak.starts_with("J020 b/OUT can still have 12V"), "{weak}");
}

/// A pin that measures the rail can also feed it: 3.3 V through 10k, against 100k to ground.
#[test]
fn a_pin_that_measures_the_rail() {
    let sense =
        |ohms: &str| format!("stop: Nc\nstop.A -- V\nstop.B -- OUT\nmcu.adc(sense) -- r3: Res(10k) -- OUT\nOUT -- r4: Res({ohms}) -- GND");
    let fed = alone("sense", &sense("100k"));
    // The pin has a resistance of its own, some 25 ohms.
    assert!(fed.starts_with("J020 b/OUT can still have 2.99") && fed.contains(" through b/r3; "), "{fed}");
    assert!(fed.contains("a resistor to ground holds it down"), "{fed}");
    // 3.3 V x 1k / 11k is 0.3 V.
    assert!(alone("bleeds", &sense("1k")).starts_with("J021 "));
}

/// A button on another board, whose cable is part of the channel. A broken wire stops as well.
#[test]
fn a_button_at_the_end_of_a_cable() {
    let cable = "cable line from b/j to p/j { length 500mm; section 0.25mm2; wire A to A; wire B to B }";
    let good = said("far", &format!("{RAIL}q1.G -- j.A\nq2.D -- j.B"), "p/stop", cable);
    assert_eq!(
        good,
        "J021 no way found that keeps b/OUT alive after halt while p/stop is pressed, in the circuit as it is drawn, whatever its pins do, with nothing broken and no two wires touching; this rests on the contacts of p/stop, b/q1, b/r1, \
         the insulation of line between b/j.A and b/j.B; if one of them fails, the stop does; \
         solder between two pins that lie beside each other ends it as well: A and B of b/j, D and G of b/q1"
    );
}

/// Random numbers (xorshift) that are the same on every machine.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// A part of a random circuit: its kind and the nets of its pins.
#[derive(Clone, Copy)]
struct Piece(char, [usize; 3]);

const NETS: [&str; 9] = ["GND", "V", "OUT", "A", "B", "C", "D", "P", "Q"];

/// The switch of a rail with some of its wires in the wrong place and some more parts.
fn random(r: &mut Random) -> Vec<Piece> {
    let mut all = vec![
        Piece('p', [2, 3, 1]),
        Piece('R', [1, 3, 0]),
        Piece('n', [4, 5, 0]),
        Piece('r', [7, 5, 0]),
        Piece('R', [5, 0, 0]),
        Piece('b', [3, 4, 0]),
        Piece('r', [2, 0, 0]),
    ];
    for _ in 0..r.below(3) {
        let (piece, pin) = (r.below(all.len()), r.below(3));
        all[piece].1[pin] = r.below(NETS.len());
    }
    for _ in 0..r.below(4) {
        let kind = ['p', 'n', 'R', 'r', 'd', 'd', 'l'][r.below(7)];
        all.push(Piece(kind, [0; 3].map(|_| r.below(NETS.len()))));
    }
    all
}

fn source(all: &[Piece]) -> String {
    let mut s = String::from("net A\nnet B\nnet C\nnet D\nnet P\nnet Q\nmcu.PC0 -- P\nmcu.PC3 -- Q\n");
    for (i, Piece(kind, nets)) in all.iter().enumerate() {
        let [a, b, c] = nets.map(|n| NETS[n]);
        s += &match kind {
            'p' => format!("x{i}: Pfet\nx{i}.D -- {a}\nx{i}.G -- {b}\nx{i}.S -- {c}\n"),
            'n' => format!("x{i}: Nfet\nx{i}.D -- {a}\nx{i}.G -- {b}\nx{i}.S -- {c}\n"),
            'd' => format!("x{i}: Rect\nx{i}.A -- {a}\nx{i}.B -- {b}\n"),
            'l' => format!("x{i}: Light\nx{i}.A -- {a}\nx{i}.B -- {b}\n"),
            'b' => format!("stop: Nc\nstop.A -- {a}\nstop.B -- {b}\n"),
            _ => format!("x{i}: Res({})\nx{i}.A -- {a}\nx{i}.B -- {b}\n", if *kind == 'R' { "10k" } else { "1k" }),
        };
    }
    s
}

/// The highest voltages of `OUT` that ngspice finds, at rest and with the button pressed, for
/// each pin of the controller high, low and let go, and for transistors as their models say and with 0.39 of
/// the threshold, the least that a datasheet in the registry allows.
fn spice(name: &str, all: &[Piece]) -> Option<[f64; 2]> {
    let mut deck = String::from(
        "stop\n.model p0 pmos level=1 vto=-1.2 kp=40\n.model n0 nmos level=1 vto=1.4 kp=40\n\
         .model p1 pmos level=1 vto=-0.47 kp=40\n.model n1 nmos level=1 vto=0.55 kp=40\n.model d d\n.model l d is=1e-18 n=2\nVV V 0 12\n",
    );
    for case in 0..36 {
        let at = |n: usize| match n {
            0 => "0".to_string(),
            1 => "V".to_string(),
            _ => format!("{}{case}", NETS[n]),
        };
        for (pin, state) in [(7, case % 3), (8, case / 3 % 3)] {
            if state < 2 {
                // Without the ohm, less than any pin has, it drives 1e13 A through two diodes.
                deck += &format!("V{pin}_{case} I{pin}_{case} 0 {}\nRV{pin}_{case} I{pin}_{case} {} 1\n", 3.3 * state as f64, at(pin));
            }
        }
        (2..NETS.len()).for_each(|n| deck += &format!("RL{n}_{case} {} 0 1g\n", at(n)));
        for (i, Piece(kind, nets)) in all.iter().enumerate() {
            let [a, b, c] = nets.map(at);
            deck += &match kind {
                'p' | 'n' => format!("M{i}_{case} {a} {b} {c} {c} {kind}{}\n", case / 18),
                'd' => format!("D{i}_{case} {a} {b} d\n"),
                'l' => format!("D{i}_{case} {a} {b} l\n"),
                'b' => format!("R{i}_{case} {a} {b} {}\n", if case % 18 < 9 { "0.1" } else { "1e13" }),
                _ => format!("R{i}_{case} {a} {b} {}\n", if *kind == 'R' { "10k" } else { "1k" }),
            };
        }
    }
    // With its usual tolerances it takes two transistors that nothing holds on for a solution.
    deck += ".options reltol=1e-6 abstol=1e-14\n.control\nop\n";
    (0..36).for_each(|case| deck += &format!("print v(out{case})\n"));
    deck += "quit\n.endc\n.end\n";
    let file = std::env::temp_dir().join(format!("nihilo-check-stop-{name}-{}.cir", std::process::id()));
    std::fs::write(&file, deck).unwrap();
    let out = std::process::Command::new("ngspice").arg("-b").arg(&file).output().unwrap();
    let _ = std::fs::remove_file(&file);
    let text = String::from_utf8_lossy(&out.stdout);
    let found: Vec<f64> =
        text.lines().filter(|l| l.starts_with("v(out")).filter_map(|l| l.split('=').nth(1)?.trim().parse().ok()).collect();
    let highest = |pressed: usize| (0..36).filter(|case| case % 18 / 9 == pressed).map(|case| found[case]).fold(0.0, f64::max);
    (found.len() == 36).then(|| [highest(0), highest(1)])
}

/// What is said to be dead is dead in ngspice, in circuits that nobody has thought of.
#[test]
fn a_proof_holds_in_ngspice() {
    if std::process::Command::new("ngspice").arg("--version").output().is_err() {
        eprintln!("skipped: ngspice is not installed");
        return;
    }
    let trial = |seed: usize| {
        let mut r = Random(0x9e37_79b9_7f4a_7c15 ^ (seed as u64) << 32);
        // The first ones resemble each other.
        (0..5).for_each(|_| _ = r.below(2));
        let all = random(&mut r);
        let name = format!("random-{seed}");
        let said = alone(&name, &source(&all));
        let [rest, pressed] = spice(&name, &all)?;
        let proved = said.starts_with("J021");
        // Dead in any case.
        let idle = said.starts_with("J022");
        assert!(!idle || rest.max(pressed) <= 1.01, "{seed}: {rest} V, {pressed} V\n{said}\n{}", source(&all));
        assert!(!proved || pressed <= 1.01, "{seed}: {pressed} V\n{said}\n{}", source(&all));
        // It is on before and proved to be off after, or really on after.
        Some((proved && rest > 6.0, !proved && pressed > 1.0, !proved && !idle && pressed < 0.5))
    };
    let found: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4).map(|t| s.spawn(move || (0..100).map(|i| trial(4 * i + t)).collect::<Vec<_>>())).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let count = |f: fn(&(bool, bool, bool)) -> bool| found.iter().flatten().filter(|x| f(x)).count();
    let (cut, alive, doubted) = (count(|x| x.0), count(|x| x.1), count(|x| x.2));
    println!(
        "{cut} cut, {alive} alive, {doubted} doubted without need, {} without an answer",
        found.iter().filter(|x| x.is_none()).count()
    );
    assert!(cut > 120 && alive > 80 && doubted < 20 && found.iter().flatten().count() > 370, "{cut} {alive} {doubted}");
}

/// Two have to agree: a line that the button interrupts, and the controller.
#[test]
fn a_gate_that_takes_the_enable_away() {
    let gate = |name: &str, more: &str| {
        let line = "net LINE\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nu: And\nu.VCC -- V3\nu.G -- GND\nmcu.out(on) -- u.A\nu.B -- LINE\n";
        alone(name, &format!("{line}u.Y -- OUT\n{more}"))
    };
    let good = gate("gate", "LINE -- r: Res(10k) -- GND");
    // Without its supply the chip lifts nothing either.
    let rests = "this rests on the contacts of b/stop, b/u, b/r; if one of them fails, the stop does; solder between two pins that lie beside each other ends it as well: A and B of b/u, Y and VCC of b/u";
    assert_eq!(
        good,
        format!(
            "J021 no way found that keeps b/OUT alive after halt while b/stop is pressed, in the circuit as it is drawn, whatever its pins do, with nothing broken and no two wires touching; {rests}"
        )
    );
    let open = gate("gate-open", "");
    assert!(
        open.starts_with("J024 nobody can tell whether halt cuts b/OUT: b/OUT can still have 3.3V after halt, from b/u.Y; an input of b/u may be high: no resistor holds"),
        "{open}"
    );
    // The controller listens to the line and can hold it up, unless a resistor lies in between.
    let heard = gate("gate-heard", "LINE -- r: Res(10k) -- GND\nmcu.in(told) -- LINE");
    assert!(heard.starts_with("J020 b/OUT can still have 3.3V") && heard.contains("can lift its input"), "{heard}");
    let apart = gate("gate-apart", "LINE -- r: Res(10k) -- GND\nmcu.in(told) -- s: Res(100k) -- LINE");
    assert!(apart.starts_with("J021"), "{apart}");
    // Against a pull-up the output of the chip wins, against another chip it does not: 23 ohms, at worst twice as
    // many, share the 3.3 V with 22 and the 20 that the other pin has at best.
    let pulled = gate("gate-pulled", "LINE -- r: Res(10k) -- GND\nV3 -- p: Res(10k) -- OUT");
    assert!(pulled.starts_with("J021") && pulled.contains("b/u and its supply"), "{pulled}");
    // One that can only pull down lifts nothing.
    let drain = gate("gate-drain", "LINE -- r: Res(10k) -- GND\nd: Drain\nd.VCC -- V3\nd.G -- GND\nd.Q -- OUT");
    assert!(drain.starts_with("J021"), "{drain}");
    let fought = gate("gate-fought", "LINE -- r: Res(10k) -- GND\nmcu.out(other) -- p: Res(22ohm) -- OUT");
    assert!(fought.starts_with("J020 b/OUT can still have 1.725V"), "{fought}");
}

/// A chip holds its output low only as long as it has its supply. What a regulator or a transistor passes on counts as there
/// if nothing that firmware does can take it away, and the answer says that it was counted.
#[test]
fn a_gate_behind_a_regulator() {
    let gate = "net LINE\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nLINE -- r: Res(10k) -- GND\nnet V4 3.3V\nu: And\nu.VCC -- V4\nu.G -- GND\n\
        mcu.out(on) -- u.A\nu.B -- LINE\nu.Y -- OUT\nV4 -- p: Res(10k) -- OUT\n";
    let regulator = "use power/tlv702";
    let board = |name: &str, more: &str| {
        let ldo = "net V5 5V\nharness { k: Bench(5V)\nk.P -- V5\nk.N -- GND }\nreg: Tlv70233\nreg.GND -- GND\nreg.OUT -- V4\n";
        said_with(name, regulator, &format!("{gate}{ldo}{more}"), "b/stop", "", "1V")
    };
    for (name, more) in [
        ("on", "reg.IN -- V5\nreg.EN -- V5"),
        ("divided", "reg.IN -- V5\nV5 -- a: Res(10k) -- reg.EN\nreg.EN -- c: Res(10k) -- GND"),
        ("protected", "q: Pfet\nq.D -- V5\nq.S -- reg.IN\nq.G -- g: Res(10k) -- GND\nreg.EN -- reg.IN"),
    ] {
        let said = board(&format!("regulator-{name}"), more);
        assert!(said.starts_with("J021") && said.contains("b/u and its supply"), "{name}: {said}");
        assert!(said.contains("counted is that b/V4 is there"), "{name}: {said}");
    }
    for (name, more) in [
        ("switched", "reg.IN -- V5\nmcu.out(power) -- reg.EN"),
        ("pulled", "reg.IN -- V5\nV5 -- a: Res(10k) -- reg.EN\nmcu.out(power) -- c: Res(1k) -- reg.EN"),
        ("cut", "q: Pfet\nq.S -- V5\nq.D -- reg.IN\nq.G -- g: Res(10k) -- GND\nmcu.out(power) -- q.G\nreg.EN -- reg.IN"),
        ("by-hand", "main: No\nmain.A -- V5\nmain.B -- reg.IN\nreg.EN -- reg.IN"),
    ] {
        let said = board(&format!("regulator-{name}"), more);
        assert!(said.starts_with("J020"), "{name}: {said}");
    }
}

/// Two inverters pass on that a line is low, as long as nothing pulls at what lies between them.
#[test]
fn two_inverters_before_the_gate() {
    let line = "net LINE\nnet MID\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nu: Not\nu.VCC -- V3\nu.G -- GND\nu.A -- LINE\nu.Y -- MID\n\
        w: Not\nw.G -- GND\nw.A -- MID\nw.Y -- OUT\n";
    let pair = |name: &str, more: &str| alone(name, &format!("{line}{more}"));
    let hold = "LINE -- r: Res(10k) -- GND\nw.VCC -- V3\n";
    let good = pair("inverters", hold);
    let rests = "this rests on the contacts of b/stop, b/u, b/w, b/r; if one of them fails, the stop does; solder between two pins that lie beside each other ends it as well: G and Y of b/u, Y and VCC of b/w";
    assert_eq!(
        good,
        format!(
            "J021 no way found that keeps b/OUT alive after halt while b/stop is pressed, in the circuit as it is drawn, whatever its pins do, with nothing broken and no two wires touching; {rests}"
        )
    );
    let open = pair("inverters-open", "w.VCC -- V3");
    assert!(open.contains("from b/w.Y; an input of b/u may be high: no resistor holds"), "{open}");
    // Whatever else is on the net between them may pull it down, or lose its supply alone.
    let between = "an input of b/w may be low: on b/MID there has to be the output of an inverter with the same supply and beside it only inputs, or nothing but a resistor to that supply";
    for (name, more) in [
        ("listener", "mcu.in(told) -- MID\n"),
        ("resistor", "MID -- x: Res(100k) -- GND\n"),
        ("drain", "d: Drain\nd.VCC -- V3\nd.G -- GND\nd.Q -- MID\n"),
    ] {
        let said = pair(&format!("inverters-{name}"), &format!("{hold}{more}"));
        assert!(said.starts_with("J020 b/OUT can still have") && said.contains(between), "{name}: {said}");
    }
    // The first one lifts OUT past the second.
    let past = pair("inverters-diode", &format!("{hold}x: Rect\nx.A -- MID\nx.B -- OUT\n"));
    assert!(past.starts_with("J020 b/OUT can still have 3.3V after halt, from b/u.Y through b/x"), "{past}");
    let apart =
        pair("inverters-apart", "LINE -- r: Res(10k) -- GND\nnet V5 5V\nharness { k: Bench(5V)\nk.P -- V5\nk.N -- GND }\nw.VCC -- V5\n");
    assert!(apart.contains(between), "{apart}");
    // The gates of the registry, as a drive for a motor has them: a line with a filter, two inverters, and the firmware agrees.
    let real = alone(
        "inverters-real",
        "net LINE\nstop: Nc\nstop.A -- V3\nstop.B -- r: Res(10k) -- edge.A\nedge: SchmittInverter\nedge.VCC -- V3\nedge.GND -- GND\n\
        edge.A -- d: Res(100k) -- GND\nagain: SchmittInverter\nagain.VCC -- V3\nagain.GND -- GND\nedge.Y -- again.A\n\
        both: And2\nboth.VCC -- V3\nboth.GND -- GND\nagain.Y -- both.B\nmcu.out(on) -- both.A\nboth.Y -- OUT",
    );
    // Nothing holds the input of the gate if the chip before it loses its supply.
    assert!(real.starts_with("J021") && real.contains("b/again and its supply, b/both, b/edge, b/d;"), "{real}");
    // One inverter alone turns the stop into a start.
    let single = "net LINE\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nLINE -- r: Res(10k) -- GND\nu: Not\nu.VCC -- V3\nu.G -- GND\nu.A -- LINE\nu.Y -- OUT";
    let single = alone("inverter", single);
    assert!(single.starts_with("J020 b/OUT can still have 3.3V"), "{single}");
}

/// The line rises when its wire breaks or the button opens, and an inverter takes the gate away: a resistor to the supply of the inverter
/// alone says high, and only as long as nothing else has a word there. ngspice has the circuit in plan/stop/cases/right-line-that-rises.
#[test]
fn a_line_that_rises_before_an_inverter() {
    let line = "net LINE\nstop: Nc\nstop.A -- LINE\nstop.B -- GND\nu: Not\nu.G -- GND\nu.A -- LINE\nu.Y -- OUT\n\
        net V5 5V\nharness { k: Bench(5V)\nk.P -- V5\nk.N -- GND }\n";
    let gate = |name: &str, more: &str| alone(&format!("rises-{name}"), &format!("{line}{more}"));
    let good = gate("good", "u.VCC -- V3\nV3 -- r: Res(10k) -- LINE\n");
    assert!(good.starts_with("J021") && good.contains("this rests on the contacts of b/stop, b/u, b/r"), "{good}");
    for (name, more) in [
        ("nothing", "u.VCC -- V3\n"),
        ("weak", "u.VCC -- V3\nV3 -- r: Res(10M) -- LINE\n"),
        // 1.65 V, where 2 V are high.
        ("divided", "u.VCC -- V3\nV3 -- r: Res(10k) -- LINE\nLINE -- x: Res(10k) -- GND\n"),
        // The supply of the pull-up may go while the chip lives on.
        ("apart", "u.VCC -- V5\nV3 -- r: Res(10k) -- LINE\n"),
        ("pin", "u.VCC -- V3\nV3 -- r: Res(10k) -- LINE\nmcu.out(on) -- LINE\n"),
        ("pin-behind-a-resistor", "u.VCC -- V3\nV3 -- r: Res(10k) -- LINE\nmcu.out(on) -- x: Res(1k) -- LINE\n"),
        (
            "transistor",
            "u.VCC -- V3\nV3 -- r: Res(10k) -- LINE\nq: Nfet\nq.D -- LINE\nq.S -- GND\nmcu.out(on) -- q.G\nq.G -- x: Res(10k) -- GND\n",
        ),
        ("light", "u.VCC -- V3\nV3 -- r: Res(10k) -- LINE\nd: Rect\nd.A -- LINE\nd.B -- x: Res(100) -- GND\n"),
        ("pumped", "u.VCC -- V3\nV3 -- r: Res(10k) -- LINE\nLINE -- c: Cap(1uF) -- MOVES\nnet MOVES\nmcu.out(on) -- MOVES\n"),
    ] {
        let said = gate(name, more);
        assert!(said.starts_with("J020"), "{name}: {said}");
    }
}

/// A pin gives no more than the rail of its chip has, even beside a charge pump with a way back to its supply. The pump adds its
/// 11 V to the 12 V of the supply once, and not again to what comes back: 2.1 V at the pin that measures them.
#[test]
fn a_pin_beside_a_charge_pump() {
    let pump = "stop: Nc\nstop.A -- V3\nstop.B -- key: Res(10k) -- GND\nnet SENSE\nV -- a: Res(100k) -- SENSE\nSENSE -- a2: Res(10k) -- GND\nmcu.in(sense) -- SENSE\nu: Pump\nu.VM -- V\nu.G -- GND\nback: Rect\nback.A -- u.VCP\nback.B -- V\n";
    let driven = alone("pump", &format!("{pump}mcu.out(on) -- p: Res(1k) -- OUT\nOUT -- r: Res(100) -- GND"));
    // The button has no part in it.
    assert!(driven.starts_with("J022"), "{driven}");
    let free = alone("pump-free", &format!("{pump}V -- p: Res(1k) -- OUT"));
    assert!(free.starts_with("J020 b/OUT can still have 23V after halt, from b/u"), "{free}");
}

/// What comes through resistors and diodes is shared with what hangs behind them.
#[test]
fn a_diode_that_has_little_to_give() {
    let button = "stop: Nc\nstop.A -- V3\nstop.B -- key: Res(10k) -- GND\n";
    let ways = "d1: Rect\nV -- r1: Res(10k) -- d1.A\nd1.B -- OUT\nd2: Rect\nV3 -- r2: Res(1k) -- d2.A\nd2.B -- OUT\n";
    // (12 V / 10k + 3.3 V / 1k) / (1/10k + 1/1k + 1/100) are 0.405 V.
    let good = alone("shared", &format!("{button}{ways}OUT -- r3: Res(100) -- GND"));
    // The button has no part in it.
    assert!(good.starts_with("J022"), "{good}");
    // With 1k instead of 100 ohm it is 2.143 V.
    let much = alone("shared-less", &format!("{button}{ways}OUT -- r3: Res(1k) -- GND"));
    assert!(much.starts_with("J020 b/OUT can still have 2.143V after halt"), "{much}");
    // With 10k both give: 3.3 V through 1k and 12 V through 10k, 3.75 V, more than the second has. It is blocked then:
    // 12 V are halved to 6 V.
    let one = alone("shared-one", &format!("{button}{ways}OUT -- r3: Res(10k) -- GND"));
    assert!(one.starts_with("J020 b/OUT can still have 6V after halt"), "{one}");
}

/// Machines of readers who took no part in the proof, each with the netlist that ngspice solved (`truth.cir`): `proof` is
/// alive although the first version of the proof called it dead, `alarm` is good and was refused, and in `list` something was
/// left out of what the proof rests on. `doubt` is good as well, but what makes it so no package says. Those without a netlist
/// were judged by `nihilo sim` or by a reckoning, which `why` tells; the boards called `warmer` are of this kind.
#[test]
fn machines_of_another_reader() {
    let cases = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/stop-cases");
    let mut all: Vec<_> = std::fs::read_dir(cases).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    let mut wrong = Vec::new();
    for dir in &all {
        let name = dir.file_name().unwrap().to_string_lossy();
        let case = std::fs::read_to_string(dir.join("case.txt")).unwrap();
        let field = |key: &str| case.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('=')).map(str::trim);
        let Ok(Found::Machine(p)) = Found::load(dir) else { panic!("{name} is a machine") };
        let c = compile_machine(&p);
        let m = c.machine.as_ref().unwrap_or_else(|| panic!("{name}: {:#?}", c.diags.0));
        let said: Vec<_> = check_machine(m).0.into_iter().filter(|d| ["J020", "J021", "J022", "J024"].contains(&d.code.as_str())).collect();
        let [d] = &said[..] else { panic!("{name}: {said:#?}") };
        let help = d.help.as_deref().unwrap_or("");
        let right = match field("kind") {
            Some("proof") => !["J021", "J022"].contains(&d.code.as_str()),
            Some("alarm") => d.code == "J021",
            Some("doubt") => d.code == "J024",
            _ => d.code == "J021" && field("names").is_some_and(|n| help.contains(n)),
        };
        println!("{name}: {} {}; {help}", d.code, d.message);
        if !right {
            wrong.push(name.into_owned());
        }
    }
    assert!(wrong.is_empty() && all.len() == 74, "{wrong:?} of {}", all.len());
}

/// Cutting a net that never has a voltage is no stop.
#[test]
fn a_net_that_was_dead_before() {
    let button = "net LINE\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nLINE -- r: Res(10k) -- GND\n";
    let dead = alone("dead", &format!("{button}OUT -- d: Res(1k) -- GND"));
    assert!(dead.starts_with("J022 b/OUT has no more before halt than after it"), "{dead}");
    assert!(dead.contains("it is drawn with 12V, so either its supply is missing or nobody sees here how it gets there"), "{dead}");
    let alive = alone("alive", &format!("{button}LINE -- d: Res(1k) -- OUT\nOUT -- e: Res(10k) -- GND"));
    assert!(alive.starts_with("J021"), "{alive}");
}

/// Two microamperes, as a Schottky diode lets back, are two volts at a megohm.
#[test]
fn a_diode_that_leaks_into_a_gate() {
    let gate = |name: &str, hold: &str, diode: &str| {
        let line =
            "net LINE\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nq: Nfet\nq.G -- LINE\nq.D -- V\nq.S -- OUT\nOUT -- load: Res(100) -- GND\n";
        alone(name, &format!("{line}LINE -- r: Res({hold}) -- GND\nx: {diode}\nx.A -- LINE\nx.B -- V"))
    };
    let weak = gate("leak-weak", "1M", "Leaky");
    assert!(weak.starts_with("J024"), "{weak}");
    let strong = gate("leak-strong", "10k", "Leaky");
    assert!(strong.starts_with("J021"), "{strong}");
    let silicon = gate("leak-silicon", "1M", "Rect");
    assert!(silicon.starts_with("J021"), "{silicon}");
}

/// A clamp from the line to 3.3 V lets back what its datasheet has measured, and no more.
#[test]
fn a_clamp_to_a_supply() {
    let line =
        "net LINE\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nq: Nfet\nq.G -- LINE\nq.D -- V\nq.S -- OUT\nOUT -- load: Res(100) -- GND\n";
    let clamped = |name: &str, part: &str, hold: &str, to: &str| {
        alone(name, &format!("{line}LINE -- r: Res({hold}) -- GND\nx: {part}\nx.A -- LINE\nx.B -- {to}"))
    };
    let told = clamped("clamp", "Clamp", "22k", "V3");
    assert!(told.starts_with("J021"), "{told}");
    // 4 uA on a warm board, through 1 megohm, is more than a gate needs.
    let light = clamped("clamp-light", "Clamp", "1M", "V3");
    assert!(light.starts_with("J024"), "{light}");
    // It breaks down at 20 V, and 3.6 V are more than a tenth of that.
    let untold = clamped("clamp-untold", "ClampUntold", "22k", "V3");
    assert!(untold.starts_with("J024"), "{untold}");
    // Sold for 10 V, not for 12 V.
    let high = clamped("clamp-high", "Clamp", "22k", "V");
    assert!(high.starts_with("J024"), "{high}");
}

/// A coil, a transistor that firmware switches and a diode lift a voltage above the one that feeds them.
#[test]
fn a_coil_that_is_switched() {
    let coil = "coil: Coil\ncoil.A -- V3\ncoil.B -- x.A\nx: Rect\nx.B -- OUT\nOUT -- load: Res(1k) -- GND\n";
    let boost = |name: &str, more: &str| said_with(name, "", &format!("{coil}{more}"), "b/stop", "", "4V");
    let switched =
        boost("boost", "stop: Nc\nstop.A -- V3\nstop.B -- key: Res(10k) -- GND\nq: Nfet\nq.D -- x.A\nq.S -- GND\nmcu.out(on) -- q.G");
    assert!(switched.starts_with("J024"), "{switched}");
    // The stop holds the transistor open, and what is left is 3.3 V.
    let held = "net LINE\nstop: Nc\nmcu.out(on) -- stop.A\nstop.B -- LINE\nLINE -- r: Res(10k) -- GND\nq: Nfet\nq.D -- x.A\nq.S -- GND\nq.G -- LINE";
    let held = boost("boost-held", held);
    assert!(held.starts_with("J021"), "{held}");
}

/// A plug that nothing is in may get something put in.
#[test]
fn a_socket_that_is_empty() {
    let button = "stop: Nc\nstop.A -- V\nstop.B -- OUT\nOUT -- load: Res(1k) -- GND\n";
    let empty = alone("socket", &format!("{button}k: Plug\nk.A -- OUT\nk.G -- GND"));
    assert!(empty.starts_with("J021") && empty.contains("nothing is put into b/k"), "{empty}");
}

/// An error is what ordinary parts do. Where only small ways are left, nothing is stopped, and nothing is promised either.
#[test]
fn three_answers() {
    let button = "stop: Nc\nstop.A -- V\nstop.B -- OUT\nOUT -- load: Res(1k) -- GND\n";
    let severity = |name: &str, more: &str| alone(name, &format!("{button}{more}")).split(' ').next().unwrap().to_string();
    assert_eq!(severity("cut", ""), "J021");
    // A pin drives the net: ordinary. A chip that only reads it may have a diode to its supply, and nobody says so.
    assert_eq!(severity("driven", "mcu.out(on) -- r: Res(100) -- OUT"), "J020");
    // The coil has no voltage at either end once the button is pressed, so it lifts nothing.
    let relay = "k: Magnet\nk.A -- OUT\nk.B -- q.D\nq: Nfet\nq.S -- GND\nmcu.out(on) -- q.G\nq.G -- hold: Res(10k) -- GND\nd: Rect\nd.A -- k.B\nd.B -- OUT";
    assert_eq!(severity("coil-dead", relay), "J021");
}

/// A P channel between a supply and a pin that nothing turns on holds nothing: the pin beats, and a pump lives behind it.
#[test]
fn a_transistor_that_is_off_holds_nothing() {
    let pump = "net P\nmcu.out(beat) -- r: Res(100) -- P\nP -- c: Cap(100nF) -- d2.A\nd1: Rect\nd1.A -- GND\nd1.B -- d2.A\n\
                d2: Rect\nd2.B -- OUT\nOUT -- load: Res(100k) -- GND\n";
    let off = "q: Pfet\nq.S -- V3\nq.D -- P\nq.G -- V3\n";
    let said = alone("off", &format!("{ASIDE}{pump}{off}"));
    assert!(said.starts_with("J024") || said.starts_with("J020"), "{said}");
}

/// Two things that hold themselves: a regulator whose own output keeps it on, and a supply that a load pulls down through a
/// transistor. That they can also be off says nothing.
#[test]
fn what_keeps_itself_alive_is_no_doubt() {
    // It starts with the button and stays on after it.
    let latch = "stop: Nc\nstop.A -- V3\nstop.B -- u.EN\nu: Keeps\nu.IN -- V\nu.G -- GND\nu.OUT -- OUT\nu.EN -- r: Res(100k) -- GND\nd: Rect\nd.A -- OUT\nd.B -- u.EN";
    let latched = alone("latch", latch);
    assert!(latched.starts_with("J020"), "{latched}");
    // The gate comes from a node that a transistor pulls down as far as its own gate lets it: 1.88 V are left in ngspice.
    let follows = "net A\nnet F\nstop: Nc\nstop.A -- V3\nstop.B -- A\nd: Rect\nd.A -- A\nd.B -- OUT\nV3 -- r1: Res(10k) -- F\nz: Zener\nz.A -- F\nz.K -- OUT\n\
                   OUT -- r2: Res(1k) -- GND\nq: Pfet\nq.D -- A\nq.G -- F\nq.S -- V3";
    let said = alone("follows-itself", follows);
    assert!(said.starts_with("J020"), "{said}");
}

/// The bounds count a pin and a transistor as firm whatever hangs behind them. What hangs there divides: 3.3 V behind 10 kohm at
/// 1 kohm are 0.299 V, in ngspice too. Where so little gets there for every place of pins and contacts it is no error, and with less load it is.
#[test]
fn a_load_behind_a_transistor() {
    let board = |name: &str, load: &str| {
        let circuit = format!(
            "net F\nstop: Nc\nstop.A -- V\nstop.B -- OUT\nmcu.out(on) -- r1: Res(10k) -- F\nq: Nfet\nq.D -- F\nq.G -- V\nq.S -- OUT\n\
             OUT -- r2: Res({load}) -- GND\n"
        );
        alone(name, &circuit)
    };
    let much = board("load-much", "1k");
    assert!(much.starts_with("J024") && much.contains("on or off it comes no further than 298.9mV,"), "{much}");
    let little = board("load-little", "10k");
    assert!(little.starts_with("J020 b/OUT can still have"), "{little}");
}

/// What the button does here is all the same: it is about how high something comes that it does not touch.
const ASIDE: &str = "stop: Nc\nstop.A -- V3\nstop.B -- key: Res(10k) -- GND\n";

/// The source of an N channel comes no higher than its gate less a threshold, of which a quarter counts: 3.3 V - 0.35 V.
#[test]
fn a_transistor_between_two_levels() {
    let follows = alone("follows", &format!("{ASIDE}q: Nfet\nq.D -- V\nq.G -- V3\nq.S -- OUT\nOUT -- r: Res(10k) -- GND"));
    assert!(follows.starts_with("J020 b/OUT can still have 2.95V after halt, from b/b through b/q"), "{follows}");
    // One that is broken conducts whatever its gate has.
    let gate = "V3 -- r1: Res(10k) -- q.G\nV -- stop: Nc -- r2: Res(10k) -- q.G";
    let rests =
        said_with("follows-rests", "", &format!("q: Nfet\nq.D -- V\n{gate}\nq.S -- OUT\nOUT -- r: Res(10k) -- GND"), "b/stop", "", "3V");
    assert!(rests.starts_with("J021") && rests.contains("the contacts of b/stop, b/q, b/r1;"), "{rests}");
}

/// No pin gives more than it bears itself: 7 V from a chip at 12 V.
#[test]
fn a_pin_that_bears_less_than_its_supply() {
    let sense = alone("sense", &format!("{ASIDE}u: Sense\nu.IN -- V\nu.G -- GND\nu.FB -- r: Res(22) -- OUT"));
    assert!(sense.starts_with("J024 nobody can tell whether halt cuts b/OUT: b/OUT can still have 7V after halt, from b/u.FB"), "{sense}");
}

/// A step-down converter keeps its output, as a linear one does, unless somebody moves the pin that says how much.
#[test]
fn a_converter_with_a_coil() {
    let step = "net V5 5V\nu: Step\nu.IN -- V\nu.G -- GND\nk: Coil\nk.A -- u.SW\nk.B -- V5\nV5 -- r1: Res(47k) -- u.FB -- r2: Res(10k) -- GND\nV5 -- r: Res(22) -- OUT\n";
    let keeps = alone("step", &format!("{ASIDE}{step}"));
    assert!(keeps.starts_with("J020 b/OUT can still have 5.5V after halt"), "{keeps}");
    let moved = alone("step-moved", &format!("{ASIDE}{step}mcu.out(trim) -- r3: Res(47k) -- u.FB"));
    assert!(moved.starts_with("J020 b/OUT can still have 12V after halt"), "{moved}");
}

/// Nobody says what a converter makes whose net has no voltage: then the doubt names it. With the voltage it is a number.
#[test]
fn a_converter_whose_net_says_nothing() {
    let made = |net: &str| {
        alone(
            "nameless",
            &format!(
                "{ASIDE}net {net}\nu: Step\nu.IN -- V\nu.G -- GND\nk: Coil\nk.A -- u.SW\nk.B -- MADE\nMADE -- r1: Res(47k) -- u.FB -- r2: Res(10k) -- GND\n\
                 e: Drain\ne.VCC -- MADE\ne.G -- GND\ne.Q -- r: Res(22) -- OUT"
            ),
        )
    };
    let nameless = made("MADE");
    let hint = "no net behind the coil of b/u says what it has, so any voltage counts there: `net NAME 5V`";
    assert!(nameless.starts_with("J024") && nameless.contains(hint), "{nameless}");
    let named = made("MADE 5V");
    assert!(!named.contains("no net behind the coil"), "{named}");
}

/// A zener passes microamperes far below its voltage: behind 5.1 V hang 6 V, and ngspice finds 1.2 V at 100 kohm.
#[test]
fn a_zener_below_its_voltage() {
    let button = "V3 -- stop: Nc -- OUT\nOUT -- r3: Res(100k) -- GND\n";
    let zener = alone("zener", &format!("{button}V -- r1: Res(10k) -- z.K\nz: Zener\nz.K -- r2: Res(10k) -- GND\nz.A -- OUT"));
    assert!(zener.starts_with("J024 nobody can tell whether halt cuts b/OUT: b/OUT can still have"), "{zener}");
}

/// A program that toggles a pin holds a gate up through a capacitor and two diodes for as long as it likes.
#[test]
fn a_pin_that_never_rests() {
    let gate = "V3 -- stop: Nc -- r3: Res(1k) -- q2.G\n";
    let rail = RAIL.replace("mcu.out(on) -- q2.G\n", "q1.G -- q2.D\n").replace("Res(10k) -- GND", "Res(100k) -- GND");
    let quiet = alone("quiet", &format!("{rail}{gate}"));
    assert!(quiet.starts_with("J021"), "{quiet}");
    let beat = "mcu.out(beat) -- c: Cap(100nF) -- d2.A\nd1: Rect\nd1.A -- GND\nd1.B -- d2.A\nd2: Rect\nd2.B -- q2.G";
    let beats = alone("beats", &format!("{rail}{gate}{beat}"));
    assert!(
        beats.starts_with("J024 nobody can tell whether halt cuts b/OUT: b/OUT can still have 12V after halt, from b/b through b/q1"),
        "{beats}"
    );
    let pulls = beat.replace("mcu.out(beat) --", "u: Drain\nu.VCC -- V3\nu.G -- GND\nV3 -- r5: Res(1k) -- u.Q\nu.Q --");
    let pulls = alone("pulls", &format!("{rail}{gate}{pulls}"));
    assert!(pulls.starts_with("J024"), "{pulls}");
    // Behind a resistor it still moves; beside ground or a supply it rests.
    let slow = alone("slow", &format!("{rail}{gate}{}", beat.replace("-- c: Cap", "-- r4: Res(1k) -- c: Cap")));
    assert!(slow.starts_with("J024"), "{slow}");
    let filter = alone("filter", &format!("{rail}{gate}q2.G -- c: Cap(100nF) -- GND\nq1.G -- c2: Cap(100nF) -- V"));
    assert!(filter.starts_with("J021"), "{filter}");
}

/// Two transistors, each at the drain of the other one, and one capacitor go on and off without any program.
#[test]
fn two_transistors_that_never_rest() {
    let turns = "qa: Nfet\nqa.S -- GND\nqb: Nfet\nqb.S -- GND\nV3 -- ra: Res(1k) -- qa.D\nqa.D -- qb.G\nV3 -- rb: Res(1k) -- qb.D\n\
                 qb.D -- c: Cap(100nF) -- qa.G\nqa.G -- rc: Res(10k) -- qa.D\nd: Rect\nd.A -- qa.G\nd.B -- OUT\n";
    let said = alone("turns", &format!("{ASIDE}{turns}"));
    let volts: f64 = said.rsplit("have ").next().and_then(|x| x.split('V').next()).and_then(|x| x.parse().ok()).unwrap_or(0.0);
    assert!(said.starts_with("J020 b/OUT") && volts > 3.4, "{said}");
}

/// What a pin moves with the 3.3 V of its chip does not lift these 3.3 V, although a clamp leads there.
#[test]
fn a_capacitor_between_two_pins() {
    let said = alone("two-pins", &format!("{ASIDE}mcu.out(a) -- c: Cap(100nF) -- mcu.in(b)\nV3 -- r: Res(22) -- OUT"));
    assert!(said.starts_with("J020 b/OUT can still have 3.3V after halt"), "{said}");
}

/// A coil that a transistor switches gives any voltage, whatever it is in, and none to its own supply.
#[test]
fn the_coil_of_a_relay() {
    let coil = "k: Magnet\nk.A -- V3\nk.B -- q.D\nq: Nfet\nmcu.out(on) -- q.G\nq.S -- GND\n";
    let supply = alone("magnet-supply", &format!("{ASIDE}{coil}d: Rect\nd.A -- k.B\nd.B -- V3\nV3 -- r: Res(22) -- OUT"));
    assert!(supply.starts_with("J020 b/OUT can still have 3.3V after halt"), "{supply}");
    let other = alone("magnet-other", &format!("{ASIDE}{coil}d: Rect\nd.A -- k.B\nd.B -- OUT"));
    assert!(other.starts_with("J020 b/OUT can still have 3.3V after halt"), "{other}");
    assert!(other.ends_with("; with what is inside of chips, leaks or moves there is no limit"), "{other}");
}

/// Two diodes with a fuse between them feed the net past the button: 3.4 V in ngspice, in whatever order the nets stand.
#[test]
fn a_fuse_between_two_diodes() {
    let way = "V3 -- stop: Nc -- OUT\nd1: Rect\nd1.A -- V3\nd1.B -- IN\nf: Thin\nf.A -- IN\nf.B -- VM\nd2: Rect\nd2.A -- VM\nd2.B -- OUT\nOUT -- r: Res(1k) -- GND\n";
    for (name, nets) in [("fuse-first", "net IN\nnet VM\n"), ("fuse-last", "net VM\nnet IN\n")] {
        let said = alone(name, &format!("{nets}{way}"));
        assert!(said.starts_with("J020 b/OUT can still have 3.3V after halt"), "{said}");
    }
}

/// A chip that has lost its supply gets it from any pin, if the package does not say which supply that pin has: with 5 V behind
/// 1 kohm at a channel that is off, ngspice finds 3.97 V at the supply of a CD4051.
#[test]
fn a_chip_of_several_supplies() {
    let mux = "V3 -- stop: Nc -- OUT\nx: Mux4051\nx.VDD -- OUT\nx.VSS -- GND\nx.VEE -- GND\nx.CH0 -- r: Res(1k) -- V\nx.INH -- OUT\n\
               x.A -- GND\nx.B -- GND\nx.C -- GND\n";
    let said = said_with("mux", "use analog/multiplexer", mux, "b/stop", "", "1V");
    assert!(said.starts_with("J024 nobody can tell whether halt cuts b/OUT: b/OUT can still have"), "{said}");
}

/// An input that bears more than its supply has no diode to it (`Ioff` of an SN74LVC1G08: 10 uA), so a chip without supply holds
/// nothing down. The resistor to ground is there, and does.
#[test]
fn a_diode_that_nobody_promised() {
    let gate = "net LOGIC\nV3 -- stop: Nc -- LOGIC\nLOGIC -- coil: Res(100) -- GND\nV3 -- r: Res(10k) -- OUT\nu: And2\nu.VCC -- LOGIC\n\
                u.GND -- GND\nu.A -- OUT\nu.B -- LOGIC\n";
    let said = alone("ioff", gate);
    assert!(said.starts_with("J020 b/OUT can still have 3.3V after halt"), "{said}");
}

/// A gate that the ground of another board holds is as far above its own as the current in the ground wire makes it.
#[test]
fn a_thin_ground_wire() {
    let circuit = format!("{RAIL}q1.G -- q2.D\n").replace("mcu.out(on) -- q2.G", "mcu.out(on) -- j.B") + "q2.G -- j.A\n";
    let cable = "cable line from b/j to p/j { length 500mm; section 0.25mm2; wire A to A; wire B to B; wire G to G }";
    let said = said("thin-ground", &circuit, "p/stop", cable);
    assert!(said.starts_with("J021"), "{said}");
    assert!(said.ends_with("the grounds of b and p differ by less than 350mV"), "{said}");
    // On one board there is no such wire.
    let button = "stop: Nc\nstop.A -- q2.G\n";
    let alone = alone("own-ground", &circuit.replace("q2.G -- j.A\n", button).replace("j.B", "stop.B"));
    assert!(alone.starts_with("J021") && !alone.contains("differ"), "{alone}");
}

/// The button is in the minus line of a chip and of a coil beside it. Once it opens, the coil lifts the ground of the chip to its
/// supply, and the chip lifts what it only reads: 4 V of 5 V in ngspice.
#[test]
fn a_chip_whose_ground_is_taken_away() {
    let gate = "net LOW\nLOW -- stop: Nc -- GND\nV3 -- coil: Res(100) -- LOW\nu: And2\nu.VCC -- V3\nu.GND -- LOW\nu.B -- V3\nu.A -- OUT\n\
                OUT -- r: Res(1k) -- GND\n";
    let said = alone("minus", gate);
    assert!(said.starts_with("J024 nobody can tell whether halt cuts b/OUT: b/OUT can still have 3.3V after halt"), "{said}");
}

/// The simplest machine: a relay whose coil the button takes from ground.
#[test]
fn a_button_on_the_minus_side_of_a_relay() {
    let relay =
        "net LOW\nk: Srd05\nk.COIL1 -- V\nk.COIL2 -- LOW\nLOW -- stop: Nc -- GND\nk.COM -- V\nk.NO -- OUT\nd: Rect\nd.A -- LOW\nd.B -- V\n";
    let said = said_with("minus-relay", "use relay/srd", relay, "b/stop", "", "1V");
    assert!(said.starts_with("J021"), "{said}");
}

/// What a pump in a chip makes stands in its package, and the capacitors that belong to it are no pumps of their own.
#[test]
fn a_pump_that_the_package_knows() {
    let pump = |of: &str| {
        format!(
            "V3 -- stop: Nc -- k: Res(10k) -- GND\nu: {of}\nu.VM -- V\nu.G -- GND\nu.UP -- c: Cap(100nF) -- V\nu.L -- f: Cap(100nF) -- u.H\nu.UP -- r: Res(1k) -- OUT\n"
        )
    };
    let known = alone("pumps", &pump("Lifts"));
    assert!(known.starts_with("J020 b/OUT can still have 25V after halt"), "{known}");
}

/// A motor between two half bridges gives its supply nothing that J021 would not say; between a supply and one transistor it does.
#[test]
fn a_motor_between_two_bridges() {
    let half = |n: &str, end: &str| {
        format!(
            "h{n}: Nfet\nh{n}.D -- VM\nh{n}.S -- {end}\nmcu.out(h{n}) -- h{n}.G\nl{n}: Nfet\nl{n}.D -- {end}\nl{n}.S -- GND\nmcu.out(l{n}) -- l{n}.G\n"
        )
    };
    let bridge = format!("net VM\nV -- f: Thin -- VM\n{}{}w: Magnet\nw.A -- w1\nw.B -- w2\n", half("1", "w.A"), half("2", "w.B"))
        .replace("V -- f: Thin -- VM\n", "f: Thin\nf.A -- V\nf.B -- VM\n")
        .replace("w.A -- w1\nw.B -- w2\n", "");
    let bridge = format!("w: Magnet\n{}", bridge.replace("w: Magnet\n", ""));
    let said = alone("bridges", &format!("{ASIDE}{bridge}VM -- r: Res(1k) -- OUT"));
    assert!(said.starts_with("J020 b/OUT can still have 12V after halt"), "{said}");
}

/// The doubler as everybody draws it: a diode from the supply, a pin that toggles behind a capacitor, a diode. 8.6 V of 5 V in
/// ngspice; a diode keeps a net from falling and not from rising.
#[test]
fn a_doubler() {
    let button =
        "net Q\nV -- stop: Nc -- OUT\nd1: Rect\nd1.A -- V3\nd1.B -- Q\nd2: Rect\nd2.A -- Q\nd2.B -- OUT\nOUT -- r: Res(10k) -- GND\n";
    let still = said_with("doubler-still", "", button, "b/stop", "", "4V");
    assert!(still.starts_with("J021"), "{still}");
    let beats = said_with("doubler", "", &format!("{button}mcu.out(beat) -- c: Cap(100nF) -- Q"), "b/stop", "", "4V");
    assert!(beats.starts_with("J024"), "{beats}");
}

/// A supply whose plus lies at ground says nothing about what else hangs on ground.
#[test]
fn a_supply_the_other_way_round() {
    let rail = RAIL.replace("mcu.out(on) -- q2.G\n", "q1.G -- q2.D\n").replace("Res(10k) -- GND", "Res(100k) -- GND");
    let pump = "mcu.out(beat) -- c: Cap(100nF) -- d2.A\nd1: Rect\nd1.A -- GND\nd1.B -- d2.A\nd2: Rect\nd2.B -- q2.G";
    let below = "net VM\nharness { low: Bench(12V); low.P -- GND; low.N -- VM }\n";
    let said = alone("below", &format!("{below}{rail}V3 -- stop: Nc -- r3: Res(1k) -- q2.G\n{pump}"));
    assert!(said.starts_with("J024"), "{said}");
}

/// The stop takes the enable of a load switch away, and behind that the supply of the chip that holds the net. Nobody knows
/// here what the switch does with its gate, but it does one thing for good, unless firmware tells it something.
#[test]
fn a_supply_that_goes_with_the_stop() {
    let uses = "use power/lm74502\nuse power/tlv702\nuse transistor/mosfet\nuse fuse/0451";
    let board_with = |name: &str, switched: &str, more: &str| {
        let circuit = format!(
            "net LINE\nnet V5 5V\nnet LET 5V\nnet V4 3.3V\nstop: Nc\nstop.A -- V3\nstop.B -- LINE\nLINE -- r: Res(10k) -- GND\n\
             harness {{ k: Bench(5V)\nk.P -- V5\nk.N -- GND }}\nq: Bsc014n06ns\nq.D -- V5\nq.S -- {switched}\n\
             h: Lm74502\nh.VS -- V5\nh.GND -- GND\nh.OV -- GND\nh.SRC -- {switched}\nh.GATE -- q.G\nh.VCAP -- c: Cap(100nF, volts: 50V) -- V5\n\
             reg: Tlv70233\nreg.GND -- GND\nreg.IN -- LET\nreg.EN -- LET\nreg.OUT -- V4\n\
             u: And\nu.VCC -- V4\nu.G -- GND\nmcu.out(on) -- u.A\nu.B -- LINE\nu.Y -- OUT\nV4 -- p: Res(10k) -- OUT\n{more}"
        );
        // With two inverters between the line and the gate.
        let chain = "net M\nnet N\nn1: Not\nn1.VCC -- V4\nn1.G -- GND\nn1.A -- LINE\nn1.Y -- M\nn2: Not\nn2.VCC -- V4\nn2.G -- GND\nn2.A -- M\nn2.Y -- N\nu.B -- N";
        let circuit = if name == "rail-chain" { circuit.replace("u.B -- LINE", chain) } else { circuit };
        said_with(name, uses, &circuit, "b/stop", "", "1V")
    };
    let board = |name: &str, more: &str| board_with(name, "LET", more);
    let good = board("rail-line", "LINE -- h.EN_UVLO");
    assert!(good.starts_with("J021") && good.contains("b/u and its supply"), "{good}");
    assert!(good.contains("b/V4 is either high enough for the chips on it or gone, whatever leaks into it"), "{good}");
    // Without V4 the inverters say nothing to the gate, and the gate nothing to the net. With it the proof rests on all three.
    let good = board("rail-chain", "LINE -- h.EN_UVLO");
    for part in ["b/n1", "b/n2", "b/u"] {
        assert!(
            good.starts_with("J021") && good.contains(&format!("{part}{}", if part == "b/n1" { "" } else { " and its supply" })),
            "{part}: {good}"
        );
    }
    for (name, more) in [
        ("pin", "mcu.out(power) -- h.EN_UVLO"),
        ("weak-pin", "LINE -- w: Res(100k) -- h.EN_UVLO\nmcu.out(power) -- x: Res(1k) -- h.EN_UVLO"),
        ("gate", "LINE -- h.EN_UVLO\nmcu.out(power) -- x: Res(1k) -- q.G"),
        ("fed", "LINE -- h.EN_UVLO\nmcu.out(power) -- V4"),
    ] {
        let said = board(&format!("rail-{name}"), more);
        assert!(said.starts_with("J020"), "{name}: {said}");
    }
    // A shunt, a fuse, a bead or a coil behind the switch is a piece of the same supply, and firmware that has the switch has it.
    let within = |name: &str, part: &str, more: &str| {
        let circuit = format!("LINE -- h.EN_UVLO\nnet SWITCHED 5V\n{part}\nw.A -- SWITCHED\nw.B -- LET\n{more}");
        board_with(&format!("rail-{name}"), "SWITCHED", &circuit)
    };
    for (name, part) in [("shunt", "w: Thin"), ("fuse", "w: Fuse0451"), ("bead", "w: Thin(ohms: 300mohm)")] {
        let good = within(name, part, "");
        assert!(good.starts_with("J021") && good.contains("b/V4 is either high enough"), "{name}: {good}");
        let driven = within(&format!("{name}-pin"), part, "mcu.out(power) -- x: Res(1k) -- q.G");
        assert!(driven.starts_with("J020"), "{name}: {driven}");
    }
    // A coil may kick when what is behind it switches, so it is no proof, and no error either.
    let coil = within("coil", "w: Coil", "");
    assert!(coil.starts_with("J024"), "{coil}");
}

/// The gate of a P channel is held at its source by a resistor. A capacitor at the far end of a divider keeps it down while firmware
/// switches the source on and off: ngspice has more than 11 V at the output, again and again.
#[test]
fn a_gate_that_lags_behind_its_source() {
    let circuit = "net W\nq3: Pfet\nq3.S -- V\nq3.D -- W\nV -- r3: Res(1k) -- q3.G\nq4: Nfet\nq4.D -- q3.G\nq4.S -- GND\nmcu.out(supply) -- q4.G\n\
             W -- r4: Res(10k) -- GND\nq1: Pfet\nq1.S -- W\nq1.D -- OUT\nW -- r1: Res(10k) -- q1.G\nq1.G -- r2: Res(10k) -- far: Nc -- q2.D\n\
             q2: Nfet\nq2.S -- GND\nmcu.out(on) -- q2.G\nr2.B -- c: Cap(1uF, volts: 50V) -- GND\n";
    let kept = said("lags", circuit, "b/far", "");
    assert!(kept.starts_with("J024") || kept.starts_with("J020"), "{kept}");
}

/// Somebody joins the supply of a gate with ground by hand. A supply that gives way has 1.1 V then: too little for the gate, and
/// more than 1 V behind the resistor.
#[test]
fn a_supply_that_is_dragged_down() {
    let gate = |name: &str, more: &str| {
        let circuit = format!(
            "net B\na: And\na.VCC -- V3\na.G -- GND\na.B -- B\nmcu.out(on) -- a.A\nB -- r1: Res(10k) -- GND\nV3 -- stop: Nc -- B\n\
             V3 -- r2: Res(10k) -- OUT\na.Y -- OUT\n{more}"
        );
        alone(name, &circuit)
    };
    let good = gate("held-up", "");
    assert!(good.starts_with("J021"), "{good}");
    let dragged = gate("dragged", "key: No\nkey.A -- V3\nkey.B -- GND\n");
    assert!(dragged.starts_with("J024"), "{dragged}");
}

/// A regulator whose enable pin is at ground holds nothing, so a pin at its output moves what hangs there.
#[test]
fn a_regulator_that_is_off() {
    let circuit = "net P\nu: Keeps\nu.IN -- V3\nu.G -- GND\nu.OUT -- P\nu.EN -- GND\nmcu.out(on) -- P\nP -- c: Cap(1uF) -- OUT\n\
             d1: Rect\nd1.A -- GND\nd1.B -- OUT\nd2: Rect\nd2.A -- OUT\nd2.B -- V\nV -- stop: Nc -- r: Res(10k) -- GND\n";
    let off = alone("off", circuit);
    assert!(!off.starts_with("J021") && !off.starts_with("J022"), "{off}");
}

/// The datasheet of a servo at 12 V says that a high of its data line has 2 V to 5 V. A push-pull pin of which nobody says that
/// gives all that its supply has.
#[test]
fn a_pin_that_gives_less_than_its_supply() {
    let servo =
        "V -- stop: Nc -- OUT\ns: Sts3215C018\ns.VCC -- V\ns.GND -- GND\ns.SIGNAL -- r: Res(1k) -- OUT\nOUT -- load: Res(10k) -- GND\n";
    let said = said_with("servo", "use servo/sts3215", servo, "b/stop", "", "5.5V");
    assert!(said.starts_with("J021"), "{said}");
    let tight = said_with("servo-tight", "use servo/sts3215", servo, "b/stop", "", "4V");
    assert!(tight.starts_with("J020"), "{tight}");
}

/// Two capacitors side by side are one with more farads. They are no charge pump, which takes two in different places.
#[test]
fn capacitors_side_by_side() {
    let bridge = |name: &str, more: &str| {
        let circuit = format!(
            "net VCC 12V\nnet VB\nV -- stop: Nc -- VCC\nu: Ir2104s\nu.VCC -- VCC\nu.COM -- GND\nu.VS -- OUT\nu.VB -- VB\nu.IN -- VCC\nu.SD -- VCC\n\
             VCC -- d: Diode4148 -- VB\nVB -- c: Cap(1uF) -- OUT\n{more}q: Aod4184a\nq.D -- V\nq.S -- OUT\nq.G -- u.HO\nq.G -- rh: Res(10k) -- OUT\n\
             low: Aod4184a\nlow.D -- OUT\nlow.S -- GND\nlow.G -- u.LO\nlow.G -- rl: Res(10k) -- GND\nOUT -- load: Res(2.2k) -- GND\n"
        );
        said_with(name, "use gate-driver/half-bridge\nuse transistor/mosfet\nuse diode/1n4148w", &circuit, "b/stop", "", "1V")
    };
    for (name, more) in [("two-beside", "VB -- c2: Cap(100nF) -- OUT\n"), ("two-turned", "OUT -- c2: Cap(100nF) -- VB\n")] {
        let said = bridge(name, more);
        assert!(said.starts_with("J021"), "{name}: {said}");
    }
}

/// A transistor puts a shunt of 12.5 milliohms at the supply. A tenth of a watt is what it bears, and with a hundred times as much
/// it has 0.35 V; 100 ohms there may have all of the supply.
#[test]
fn a_shunt_burns_before_it_has_volts() {
    let shunt = |ohms: &str| {
        let circuit =
            "net LOW\nstop: Nc\nstop.A -- V\nstop.B -- OUT\nq: Nfet\nq.D -- V\nmcu.out(on) -- q.G\nq.S -- LOW\nLOW -- d: Res(1k) -- OUT";
        alone("shunt", &format!("{circuit}\ns: {ohms}\ns.A -- LOW\ns.B -- GND"))
    };
    let good = shunt("Thin");
    assert!(good.starts_with("J021") && good.contains("no more than 353.6mV ever stand across b/s, 100 times the power"), "{good}");
    assert!(shunt("Res(100)").starts_with("J020"));
}

/// Whatever feeds a board from outside, a stop is judged as behind a plain supply: past the right one no way is found, and for
/// each that stops nothing it is said why. Every source of the world has to be here.
#[test]
fn every_source_of_the_world() {
    let world = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../registry/world");
    let mut sources: Vec<String> = std::fs::read_dir(world)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| std::fs::read_to_string(p.join("package.nhl")).is_ok_and(|text| text.contains(" power-out")))
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    sources.sort();
    // Their outputs show a time, a current and a temperature as volts, and feed nothing.
    for shows in ["bench-edges", "coil", "heated-body"] {
        let at = sources.iter().position(|s| s == shows).expect("still there");
        sources.remove(at);
    }
    let known = [
        ("aa-cells", "AaCells", "P N", "3V"),
        ("aaa-cells", "AaaCells", "P N", "4.5V"),
        ("adapter", "Adapter(12V, 3A)", "P N", "12V"),
        ("battery-pack", "LithiumPack", "P N", "14.8V"),
        ("bench-source", "BenchSource(1ohm)", "P N", "12V"),
        ("bench-supply", "BenchSupply", "P N", "12V"),
        ("bench-touch", "Source", "P N", "24V"),
        ("pd-charger", "PdCharger(65W)", "VBUS GND", "20V"),
        ("usb-host", "UsbHost(1.5A)", "VBUS GND", "5V"),
    ];
    assert_eq!(sources, known.map(|k| k.0), "give the new source of the world a line here");
    let mut wrong = Vec::new();
    for (package, part, pins, volts) in known {
        let (plus, minus) = pins.split_once(' ').unwrap();
        let mut judge = |what: &str, code: &str, contact: &str, pull: &str, load: &str, more: &str| {
            let circuit = format!(
                "net FEED {volts}\nharness {{ high: {part}\nhigh.{plus} -- FEED\nhigh.{minus} -- GND }}\nq1: Pfet\n{load}\n{pull}\n\
                 q2: Nfet\nq2.D -- q1.G\nq2.S -- GND\nstop: Nc\n{contact}\nr2.B -- q2.G\nOUT -- load: Res(2.2k) -- GND\n{more}"
            );
            let said =
                said_with(&format!("{package}-{}", what.replace(' ', "-")), &format!("use world/{package}"), &circuit, "b/stop", "", "1V");
            if !code.contains(&said[..4]) {
                wrong.push(format!("{package}, {what}: {said}"));
            }
        };
        let contact = "V3 -- stop.A\nstop.B -- r2: Res(1k)";
        let pull = "FEED -- r1: Res(10k) -- q1.G";
        let load = "q1.S -- FEED\nq1.D -- OUT";
        let down = "q2.G -- r3: Res(100k) -- GND\n";
        judge("right", "J021", contact, pull, load, down);
        let beside = "V3 -- r2: Res(1k)\nstop.A -- V3\nstop.B -- r9: Res(1k) -- GND";
        judge("wired to nothing", "J020", beside, pull, load, down);
        let in_pull = "FEED -- r1: Res(10k) -- stop.A\nstop.B -- q1.G";
        judge("in the pull-up", "J020", "V3 -- r2: Res(1k)", in_pull, load, down);
        let second = format!("{down}q5: Pfet\nq5.S -- FEED\nq5.D -- OUT\nq5.G -- r8: Res(1k) -- GND");
        judge("a second transistor", "J020", contact, pull, load, &second);
        judge("nothing pulls back", "J020 J024", contact, "", load, "");
        judge("across the contact", "J020", contact, pull, load, &format!("{down}V3 -- r8: Res(10k) -- r2.A"));
        judge("drain and source", "J020", contact, pull, "q1.D -- FEED\nq1.S -- OUT", down);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A gate that holds the switch of the rail off as long as it has its supply `LOGIC`.
const HOLDS: &str = "net LINE\nnet LOGIC 3.3V\nV3 -- stop: Nc -- LINE\nLINE -- r1: Res(10k) -- GND\n\
    hold: And\nhold.VCC -- LOGIC\nhold.G -- GND\nhold.A -- LINE\nhold.B -- LINE\nhold.Y -- q2.G\nV -- r2: Res(10k) -- q2.G\n\
    q1: Pfet\nq1.S -- V\nq1.D -- OUT\nV -- r3: Res(10k) -- q1.G\nq2: Nfet\nq2.S -- GND\nq2.D -- q1.G\n";

/// Whether the supply of what holds is there: each time a circuit where it may be missing, and beside it one where it is there.
#[test]
fn a_supply_that_may_be_missing() {
    let mut wrong = Vec::new();
    let mut is = |name: &str, more: &str, code: &str| {
        let said = alone(name, &format!("{HOLDS}{more}"));
        if !said.starts_with(code) {
            wrong.push(format!("{name} is not {code}: {said}"));
        }
    };
    // An inverter from 2 V on, and its input stands at 1.2 V: nobody knows its output.
    let feeds = "f: Pfet\nf.S -- V3\nf.D -- fed: Res(2.2ohm) -- LOGIC\nn: Not\nn.VCC -- V3\nn.G -- GND\nn.Y -- f.G\n";
    let low = "net LOW 1.2V\nharness { w: Bench(1.2V); w.P -- LOW; w.N -- GND }\nn.A -- LOW";
    is("half-high", &format!("{feeds}{low}"), "J020");
    is("high", &format!("{feeds}n.A -- V3"), "J021");
    // 3.3 V behind 10k, and a diode takes the input down to 1.4 V, where nobody knows the output. One that leads to the supply does not.
    let clamped = |to: &str| format!("{feeds}V3 -- p: Res(10k) -- n.A\nd: Rect\nd.A -- n.A\nd.B -- {to}");
    is("high-but-for-a-diode", &format!("net LOW 0.7V\nharness {{ w: Bench(0.7V); w.P -- LOW; w.N -- GND }}\n{}", clamped("LOW")), "J020");
    is("high-beside-a-diode", &clamped("V3"), "J021");
    // Right at the drain, and with a transistor beside it that shorts it.
    let right = feeds.replace("f.D -- fed: Res(2.2ohm) -- LOGIC", "f.D -- LOGIC");
    is("right-at-the-drain", &format!("{right}n.A -- V3"), "J021");
    is("right-at-the-drain-shorted", &format!("{right}n.A -- V3\ny: Nfet\ny.D -- LOGIC\ny.S -- GND\nmcu.out(short) -- y.G"), "J020");
    is("right-at-the-drain-pulled", &format!("{right}n.A -- V3\ne: Drain\ne.VCC -- V3\ne.G -- GND\ne.Q -- LOGIC"), "J020");
    // Two of four gates open two transistors in a row: that is no driver, which would keep them apart.
    let makes = "k: Keeps\nk.IN -- V\nk.OUT -- LOGIC\nk.G -- GND\nk.EN -- V3\n";
    let row = "net MID\nh: Nfet\nh.D -- LOGIC\nh.S -- MID\ng: Nfet\ng.D -- MID\ng.S -- GND\nq: QuadAnd2\nq.VCC -- V3\nq.GND -- GND\n\
               mcu.out(both) -- q.\"1A\"\nq.\"1B\" -- V3\nq.\"2A\" -- q.\"1A\"\nq.\"2B\" -- V3\nq.\"3A\" -- GND\nq.\"3B\" -- GND\nq.\"4A\" -- GND\n\
               q.\"4B\" -- GND\nq.\"1Y\" -- h.G\nq.\"2Y\" -- g.G";
    is("in-a-row", &format!("{makes}{row}"), "J024");
    is("not-in-a-row", makes, "J021");
    // Two drivers in one case that know nothing of each other, and one that says that it keeps them apart: that holds for these two
    // alone, and not where a third one or its own mode ends it.
    let both = |part: &str, more: &str| {
        format!(
            "{makes}net MID\nh: Nfet\nh.D -- LOGIC\nh.S -- MID\ng: Nfet\ng.D -- MID\ng.S -- GND\nw: {part}\nw.VCC -- V3\nw.G -- GND\n\
             mcu.out(up) -- w.A\nmcu.out(down) -- w.B\nw.P -- h.G\nw.Q -- rq: Res(10ohm) -- g.G\n{more}"
        )
    };
    is("two-drivers", &both("Two", "w.M -- GND"), "J024");
    is("a-half-bridge", &both("Half", "w.M -- GND"), "J021");
    is("a-half-bridge-let-loose", &both("Half", "w.M -- V3"), "J024");
    is("a-half-bridge-and-a-third", &both("Half", "w.M -- GND\ne: Nfet\ne.D -- MID\ne.S -- GND\nmcu.out(third) -- e.G"), "J024");
    // Never both high: that keeps a P channel at the one and an N channel at the other from nothing.
    let mixed = both("Half", "w.M -- GND").replace("h: Nfet\nh.D -- LOGIC\nh.S -- MID", "h: Pfet\nh.S -- LOGIC\nh.D -- MID");
    is("a-half-bridge-of-both-kinds", &mixed, "J024");
    is("a-half-bridge-with-a-pin-at-its-gate", &both("Half", "w.M -- GND\nmcu.out(third) -- h.G"), "J024");
    is("a-half-bridge-with-a-pin-behind-a-diode", &both("Half", "w.M -- GND\nd: Rect\nmcu.out(third) -- d.A\nd.B -- h.G"), "J024");
    is("a-half-bridge-whose-one-output-lifts-both", &both("Half", "w.M -- GND\nd: Rect\nw.Q -- d.A\nd.B -- h.G"), "J024");
    is("a-half-bridge-whose-one-output-moves-both", &both("Half", "w.M -- GND\nd: Res(100ohm)\nw.Q -- d.A\nd.B -- h.G"), "J024");
    // 12 V through 62k and 9.1k are 1.54 V, more than the 1.5 V that EN needs. Behind three diodes it is 0.2 V less.
    let behind = |ohms: &str| {
        format!(
            "net A1\nnet A2\nnet A3\nd1: Rect\nd1.A -- V\nd1.B -- A1\nd2: Rect\nd2.A -- A1\nd2.B -- A2\nd3: Rect\nd3.A -- A2\nd3.B -- A3\n\
             A3 -- t: Res({ohms}) -- k.EN\nk.EN -- u: Res(9.1k) -- GND\n{}",
            makes.replace("k.EN -- V3\n", "")
        )
    };
    is("behind-diodes", &behind("62k"), "J024");
    is("behind-diodes-enough", &behind("47k"), "J021");
    // 3 A from a converter that bears one.
    let load = |ohms: &str| {
        format!(
            "c: Makes\nc.IN -- V\nc.OUT -- LOGIC\nc.G -- GND\nLOGIC -- x: PowerRes({ohms}, bears: 1W) -- y.D\ny: Nfet\ny.S -- GND\nmcu.out(load) -- y.G"
        )
    };
    is("too-much", &load("1ohm"), "J024");
    is("not-too-much", &load("1k"), "J021");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A coil without a diode gives back what nobody knows. That is no number.
#[test]
fn a_coil_behind_a_capacitor() {
    let coil = alone(
        "coil-behind-a-capacitor",
        "stop: Nc\nstop.A -- V\nstop.B -- OUT\nnet SW\nfeed: Coil\nfeed.A -- V\nfeed.B -- SW\nchop: Nfet\nchop.D -- SW\nchop.S -- GND\nmcu.out(beat) -- chop.G\n\
         SW -- couple: Cap(100nF, volts: 25V) -- OUT\nOUT -- bleed: Res(10k) -- GND",
    );
    assert!(coil.starts_with("J024") && coil.contains("nothing limits how high b/OUT is after halt"), "{coil}");
}

/// A capacitor that shorts takes the supply away from what holds the rail off.
#[test]
fn a_capacitor_beside_what_holds() {
    let makes = "k: Keeps\nk.IN -- V\nk.OUT -- LOGIC\nk.G -- GND\nk.EN -- V3\n";
    let one = alone("one-capacitor", &format!("{HOLDS}{makes}LOGIC -- c1: Cap(100nF) -- GND\nV -- c2: Cap(100nF, volts: 25V) -- GND"));
    assert!(one.starts_with("J021") && one.contains("b/c1") && !one.contains("b/c2"), "{one}");
    let more: String = (1..=6).map(|i| format!("LOGIC -- c{i}: Cap(100nF) -- GND\n")).collect();
    let many = alone("many-capacitors", &format!("{HOLDS}{makes}{more}"));
    assert!(many.contains("6 capacitors, each of which ends it by a short: b/c1, b/c2, b/c3 and 3 more"), "{many}");
}

/// A load switch that is on while its input is high, and one that is on while it is low. The button pulls the input down, or lets go
/// of it, and a resistor lifts it.
#[test]
fn a_load_switch_that_counts_either_way() {
    let with = |name: &str, part: &str, circuit: &str| alone(name, &format!("s: {part}\ns.IN -- V\ns.OUT -- OUT\ns.G -- GND\n{circuit}"));
    let pulls = "mcu.out(on) -- r3: Res(100k) -- s.ON\nstop: No\ns.ON -- stop -- GND";
    let lets_go = "stop: Nc\nstop.A -- s.ON\nstop.B -- GND\nV -- r1: Res(1k) -- s.ON";
    // Without the other supply the input is low again.
    let elsewhere = lets_go.replace("V -- r1", "V3 -- r1");
    for (name, part, circuit, good) in [
        ("opens-pulls", "Opens", pulls, true),
        ("opens-lets-go", "Opens", lets_go, false),
        ("shuts-pulls", "Shuts", pulls, false),
        ("shuts-lets-go", "Shuts", lets_go, true),
        ("shuts-elsewhere", "Shuts", &elsewhere, false),
    ] {
        let said = with(name, part, circuit);
        assert_eq!(said.starts_with("J021 "), good, "{name}: {said}");
        let which = if part == "Shuts" { "an input of b/s may be low" } else { "b/s" };
        assert!(good || said.contains(which), "{name}: {said}");
    }
}

/// A supply that the stop does not take away, coils on it, and OUT behind 10 kohm: whatever lifts these above 20 V keeps OUT alive. Before the
/// button 24 V do.
const BESIDE: &str = "harness { more: Bench(24V)\nmore.P -- W\nmore.N -- GND }\nnet W 24V\nW -- stop: Nc -- feed: Res(100) -- OUT\n";

fn beside(name: &str, uses: &str, circuit: &str) -> String {
    said_with(name, uses, &format!("{BESIDE}{circuit}"), "b/stop", "", "20V")
}

/// A zener diode above the supply ends what a coil gives back: 12 V, 5.1 V of it and a diode, 18.0 V in ngspice.
#[test]
fn a_coil_that_gives_back_into_a_zener_diode() {
    let coil = |diode: &str| {
        format!(
            "k: Magnet\nk.A -- V\nk.B -- SW\nnet SW\nq: Nfet\nmcu.out(on) -- q.G\nq.S -- GND\nq.D -- SW\n{diode}\nSW -- r: Res(10k) -- OUT"
        )
    };
    let zener = "d: Rect\nd.A -- SW\nd.B -- z.K\nz: Zener\nz.A -- ";
    let right = beside("zener-above", "", &coil(&format!("{zener}V")));
    assert!(right.starts_with("J021") && right.contains("b/z"), "{right}");
    for (name, wrong) in [
        ("zener-none", String::new()),
        ("zener-behind-a-resistor", "d: Rect\nd.A -- SW\nd.B -- slow: Res(1k) -- z.K\nz: Zener\nz.A -- V".into()),
        // Twice as many volts are more than the stop allows, and one to another supply counts from there.
        ("zeners-in-a-row", "d: Rect\nd.A -- SW\nd.B -- z.K\nz: Zener\nz.A -- y.K\ny: Zener\ny.A -- V".into()),
        ("zener-to-another", format!("{zener}W")),
        ("zener-that-is-set", "d: Rect\nd.A -- SW\nd.B -- z.K\nz: ZenerSet\nz.A -- V".into()),
    ] {
        let said = beside(name, "", &coil(&wrong));
        assert!(said.starts_with("J024"), "{name}: {said}");
    }
}

/// The bridge of a motor whose wire a relay opens. The open end of the motor touches nothing that could take harm.
fn bridge_behind_a_relay(more: &str) -> String {
    let half = |n: &str| {
        format!(
            "h{n}: Nfet\nh{n}.D -- V\nh{n}.S -- P{n}\nmcu.out(h{n}) -- h{n}.G\nl{n}: Nfet\nl{n}.D -- P{n}\nl{n}.S -- GND\nmcu.out(l{n}) -- l{n}.G\nnet P{n}\n"
        )
    };
    format!(
        "{}{}net MOVES\nw: Magnet\nw.A -- MOVES\nw.B -- P2\nk: Grk112\nk.COM -- MOVES\nk.NO -- P1\nk.NC -- P2\nk.COIL1 -- V\nk.COIL2 -- LOWER\n\
         net LOWER\nd: Rect\nd.A -- LOWER\nd.B -- V\nq: Nfet\nmcu.out(pull) -- q.G\nq.D -- LOWER\nq.S -- GND\nP1 -- r: Res(10k) -- OUT\n{more}",
        half("1"),
        half("2")
    )
}

#[test]
fn a_contact_between_a_bridge_and_its_motor() {
    let said = |name: &str, more: &str| beside(name, "use relay/grk", &bridge_behind_a_relay(more));
    let right = said("relay-in-the-motor", "");
    assert!(right.starts_with("J021"), "{right}");
    for (name, wrong) in [
        ("relay-and-a-megohm", "MOVES -- leak: Res(1M) -- OUT"),
        ("relay-and-a-capacitor", "MOVES -- c: Cap(100nF, volts: 50V) -- OUT"),
        ("relay-and-a-pin", "MOVES -- x.B\nx: Two\nx.G -- GND\nx.VCC -- V3"),
    ] {
        let said = said(name, wrong);
        assert!(said.starts_with("J024"), "{name}: {said}");
    }
    // The end of the motor is itself what the stop has to cut.
    let whole = bridge_behind_a_relay("").replace("P1 -- r: Res(10k) -- OUT\n", "").replace("net MOVES\n", "").replace("MOVES", "OUT");
    let end = beside("relay-and-the-end-itself", "use relay/grk", &whole);
    assert!(end.starts_with("J024"), "{end}");
}

/// A pin of 3.3 V that feeds a bridge through 1 kohm gives 3 mW, which lift 100 kohm by 18 V and 10 Mohm by 180.
#[test]
fn a_weak_feed_into_a_bridge() {
    let half = |n: &str| {
        format!(
            "h{n}: Nfet\nh{n}.D -- VM\nh{n}.S -- P{n}\nmcu.out(h{n}) -- h{n}.G\nl{n}: Nfet\nl{n}.D -- P{n}\nl{n}.S -- GND\nmcu.out(l{n}) -- l{n}.G\nnet P{n}\n"
        )
    };
    let bridge = format!(
        "net VM\nonce: Rect\nonce.A -- V\nonce.B -- VM\n{}{}w: Magnet\nw.A -- P1\nw.B -- P2\nP1 -- r: Res(10k) -- OUT\n",
        half("1"),
        half("2")
    );
    let said = |name: &str, more: &str| beside(name, "", &format!("{bridge}{more}"));
    let feed = |n: &str, end: &str| format!("mcu.out(ask{n}) -- d{n}.A\nd{n}: Rect\nd{n}.B -- rask{n}: Res(1k) -- {end}\n");
    let one = feed("", "P1");
    let right = said("weak-feed", &format!("{one}VM -- load: Res(47k) -- GND"));
    assert!(right.starts_with("J021"), "{right}");
    for (name, more) in [
        ("weak-feed-and-no-load", String::new()),
        ("weak-feed-and-little-load", "VM -- load: Res(10M) -- GND".into()),
        ("two-weak-feeds", format!("{}VM -- load: Res(82k) -- GND", feed("2", "P2"))),
        ("weak-feed-without-resistor", "mcu.out(also) -- d2.A\nd2: Rect\nd2.B -- P2\nVM -- load: Res(47k) -- GND".into()),
        // The bridge lifts the supply of the pin through it.
        ("weak-feed-without-diode", "mcu.out(also) -- ralso: Res(1k) -- P2\nVM -- load: Res(47k) -- GND".into()),
        // Before the diode stands more than the pin gives.
        ("weak-feed-from-above", "V -- lift: Res(1k) -- d.A\nVM -- load: Res(47k) -- GND".into()),
    ] {
        let said = said(name, &format!("{one}{more}"));
        assert!(said.starts_with("J024"), "{name}: {said}");
    }
}
