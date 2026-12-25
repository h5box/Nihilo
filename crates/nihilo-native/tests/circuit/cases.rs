//! Small circuits that exercise one thing each.

use crate::bench::*;
use crate::compare::Case;
use crate::script::*;
use nihilo_ir::ElementKind::*;
use nihilo_ir::{PartClass, PinDef, PinKind, PinRef, Range, Threshold};
use std::path::Path;

/// Parameters of parts from the registry.
pub const AO3400A: &[(&str, f64)] = &[
    ("vto", 1.45),
    ("kp", 140.0),
    ("lambda", 0.073),
    ("rds", 17e-3),
    ("cgs", 816e-12),
    ("cgd", 120e-12),
    ("cds", 25e-12),
    ("body_is", 1.76e-10),
    ("body_n", 1.204),
    ("body_rs", 12.5e-3),
];
pub const AO3401A: &[(&str, f64)] = &[
    ("vto", 1.263),
    ("kp", 37.4),
    ("lambda", 0.048),
    ("rds", 38e-3),
    ("cgs", 780e-12),
    ("cgd", 80e-12),
    ("cds", 40e-12),
    ("body_is", 1e-10),
    ("body_n", 1.2),
    ("body_rs", 30e-3),
];
const D4148: &[(&str, f64)] =
    &[("is", 1.06e-8), ("n", 1.997), ("rs", 1.076), ("cj", 0.78e-12), ("bv", 75.0), ("rbv", 1.0), ("tc_v", -1.4e-3)];
const GREEN: &[(&str, f64)] = &[("is", 2.935e-10), ("n", 6.0058), ("rs", 14.682), ("cj", 20e-12)];
const ESD5Z5V0: &[(&str, f64)] = &[("is", 6.3e-14), ("n", 1.2), ("rs", 0.3), ("cj", 80e-12), ("bv", 6.7), ("rbv", 1.27)];
const AP2112K: &[(&str, f64)] = &[
    ("volts", 3.3),
    ("dropout_ohms", 0.428),
    ("limit", 0.775),
    ("short", 0.073),
    ("iq", 55e-6),
    ("en_volts", 1.0),
    ("out_ohms", 7e-3),
    ("line", 6e-4),
    ("soft_start", 20e-6),
];
const MLCC_10U: &[(&str, f64)] = &[("farads", 10e-6), ("esr", 2.97e-3), ("v_half", 5.1)];

fn range(min: f64, max: f64) -> Range {
    Range { min, max }
}
fn fixed(volts: f64) -> Option<Threshold> {
    Some(Threshold { ratio: 0.0, offset: volts })
}

/// Some periods of any coil here with the capacitance around it, s.
pub const RINGING: f64 = 5e-6;

/// 3.3 V with a capacitor from a source outside, and a chip on it with pins P1 to
/// P4, which comes on at 2.5 V.
struct Board {
    b: Bench,
    s: Script,
    first: usize,
    chip: usize,
}

impl Board {
    fn new(pins: &[(PinDef, Option<&str>)]) -> Board {
        let mut b = Bench::new();
        b.supply("V3V3", 3.3);
        b.source("bench", "V3V3", 3.3, 0.1);
        b.element("c1", Capacitor, &["V3V3", "GND"], MLCC_10U);
        let mut all = vec![(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
        all.extend(pins.iter().cloned());
        let chip = b.chip("u1", Some("VDD"), 2.5, 2.48, &all);
        let first = b.numbers().first_pin(chip) + 2;
        Board { b, s: Script::default(), first, chip }
    }
    fn case(self, seconds: f64) -> Case {
        Case::new(self.b, self.s, seconds)
    }
}

pub fn charging() -> Case {
    let mut b = Bench::new();
    b.supply("V5", 5.0);
    b.source("host", "V5", 5.0, 0.05);
    b.capacitor("bulk", "V5", "GND", 10e-6);
    b.resistor("r", "V5", "OUT", 1e3);
    b.capacitor("c", "OUT", "GND", 100e-9);
    Case::new(b, Script::default(), 1e-3)
}

pub fn divider() -> Case {
    let mut b = Bench::new();
    b.supply("V5", 5.0);
    let host = b.source("host", "V5", 5.0, 0.05);
    b.capacitor("bulk", "V5", "GND", 10e-6);
    b.resistor("top", "V5", "MID", 100e3);
    b.resistor("low", "MID", "GND", 47e3);
    b.element("cs", Capacitor, &["MID", "GND"], &[("farads", 100e-9), ("esr", 20e-3), ("v_half", 59.95)]);
    let volts = b.numbers().param(&b.design, host, "e", "volts").unwrap();
    let mut s = Script::default();
    s.at(20e-3, Change::Param { param: volts, value: 4.0, until: 25e-3, tuned: false });
    s.at(30e-3, Change::Param { param: volts, value: 5.0, until: 0.0, tuned: false });
    Case::new(b, s, 40e-3)
}

pub fn light() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Bidir), Some("LED"))]);
    x.b.resistor("r", "LED", "A", 1e3);
    x.b.element("d", Diode, &["A", "GND"], GREEN);
    x.s.when_on(x.chip, Change::Load(x.first - 2, 5e-3));
    x.s.at(200e-6, Change::Drive(x.first, Out::High));
    x.s.at(400e-6, Change::Drive(x.first, Out::Low));
    x.s.at(500e-6, Change::Drive(x.first, Out::Z));
    x.s.at(600e-6, Change::Pull(x.first, Out::High));
    x.case(1e-3)
}

/// A slow triangle through a resistor into a diode, once each way.
pub fn diode(celsius: f64) -> Case {
    let mut b = Bench::new();
    let source = b.source("src", "IN", 0.0, 1.0);
    b.resistor("r", "IN", "A", 1e3);
    b.element(
        "d",
        Diode,
        &["A", "GND"],
        &[("is", 1.06e-8), ("n", 1.997), ("rs", 1.076), ("cj", 5e-12), ("bv", 6.7), ("rbv", 0.5), ("tc_v", -1.4e-3)],
    );
    let volts = b.numbers().param(&b.design, source, "e", "volts").unwrap();
    let mut s = Script::default();
    s.at(10e-6, Change::Param { param: volts, value: 20.0, until: 1e-3, tuned: false });
    s.at(1.1e-3, Change::Param { param: volts, value: -20.0, until: 3e-3, tuned: false });
    s.at(3.1e-3, Change::Param { param: volts, value: 0.0, until: 0.0, tuned: false });
    Case { celsius, ..Case::new(b, s, 3.3e-3) }
}

/// Elements between P and N.
type Between = &'static [Inside<'static>];
pub const HEATER: Between = &[(Resistor, &["P", "N"], &[("ohms", 10.0)])];
/// With its flyback diode.
pub const COIL: Between = &[(Inductor, &["P", "N"], &[("henries", 100e-6), ("dcr", 5.0)]), (Diode, &["N", "P"], D4148)];

pub fn low_side(load: Between, seconds: f64, hertz: f64) -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Output), Some("DRV"))]);
    x.b.resistor("rg", "DRV", "G", 100.0);
    x.b.resistor("rgs", "G", "GND", 100e3);
    x.b.element("q", Nmos, &["D", "G", "GND"], AO3400A);
    let pins = [(pin("P", PinKind::Passive), Some("V3V3")), (pin("N", PinKind::Passive), Some("D"))];
    x.b.assembly("load", PartClass::Other, &pins, load);
    x.s.square(x.first, 100e-6, seconds, hertz, 0.5);
    x.case(seconds)
}

pub fn high_side(load: Between, seconds: f64, hertz: f64) -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::OpenDrain), Some("G"))]);
    x.b.resistor("rgs", "G", "V3V3", 10e3);
    x.b.element("q", Pmos, &["D", "G", "V3V3"], AO3401A);
    let pins = [(pin("P", PinKind::Passive), Some("D")), (pin("N", PinKind::Passive), Some("GND"))];
    x.b.assembly("load", PartClass::Other, &pins, load);
    x.s.square(x.first, 100e-6, seconds, hertz, 0.5);
    x.case(seconds)
}

/// A shunt and a transistor between two supplies, the second of them with the larger
/// capacitor: what every switched rail looks like.
pub fn load_switch(shunt: f64, near: f64, far: f64, gate: f64) -> Case {
    let mut b = Bench::new();
    b.supply("VIN", 5.0).supply("VSYS", 5.0);
    b.source("bench", "VIN", 5.0, 0.1);
    b.capacitor("cin", "VIN", "GND", near);
    b.resistor("shunt", "VIN", "SENSE", shunt);
    b.element("q", Pmos, &["VSYS", "G", "SENSE"], AO3401A);
    b.resistor("rg", "G", "SENSE", 100e3);
    b.capacitor("cg", "G", "SENSE", gate);
    b.resistor("rd", "G", "EN", 10e3);
    b.capacitor("cout", "VSYS", "GND", far);
    let pins = |out: &'static str| {
        [
            (pin("VDD", PinKind::PowerIn), Some(if out == "EN" { "VIN" } else { "VSYS" })),
            (pin("VSS", PinKind::Ground), Some("GND")),
            (io("P1", if out == "EN" { PinKind::OpenDrain } else { PinKind::Output }), Some(out)),
        ]
    };
    let host = b.chip("host", Some("VDD"), 2.0, 1.8, &pins("EN"));
    let guest = b.chip("guest", Some("VDD"), 2.7, 2.4, &pins("LED"));
    b.resistor("rl", "LED", "A", 100.0);
    b.element("d", Diode, &["A", "GND"], GREEN);
    let (first, other) = (b.numbers().first_pin(host), b.numbers().first_pin(guest));
    let mut s = Script::default();
    s.at(50e-6, Change::Drive(first + 2, Out::Low));
    s.at(600e-6, Change::Drive(first + 2, Out::Z));
    s.when_on(guest, Change::Load(other, 0.3));
    s.when_on(guest, Change::Drive(other + 2, Out::High));
    Case::new(b, s, 1e-3)
}

/// Current through the channel, then through the body of the same transistor.
pub fn body_diodes() -> Case {
    let mut b = Bench::new();
    let source = b.source("src", "IN", 0.0, 1.0);
    b.resistor("r1", "IN", "D1", 10.0);
    b.element("q1", Nmos, &["D1", "GND", "GND"], AO3400A);
    b.resistor("r2", "IN", "D2", 10.0);
    b.element("q2", Pmos, &["D2", "GND", "GND"], AO3401A);
    let volts = b.numbers().param(&b.design, source, "e", "volts").unwrap();
    let mut s = Script::default();
    s.at(10e-6, Change::Param { param: volts, value: 5.0, until: 500e-6, tuned: false });
    s.at(600e-6, Change::Param { param: volts, value: -5.0, until: 1.5e-3, tuned: false });
    Case::new(b, s, 1.6e-3)
}

fn regulator(output: &[(&str, f64)], enable: &str) -> (Bench, usize) {
    let mut b = Bench::new();
    b.supply("VBUS", 5.0);
    b.supply("V3V3", 3.3);
    let host = b.source("host", "VBUS", 5.0, 0.2);
    b.element("cin", Capacitor, &["VBUS", "GND"], &[("farads", 4.7e-6), ("esr", 4.81e-3), ("v_half", 7.55)]);
    b.element("ldo", Ldo, &["VBUS", "V3V3", "GND", enable], AP2112K);
    b.element("cout", Capacitor, &["V3V3", "GND"], output);
    (b, host)
}

pub fn start_up() -> Case {
    let (mut b, _) = regulator(MLCC_10U, "VBUS");
    b.resistor("load", "V3V3", "GND", 33.0);
    Case::new(b, Script::default(), 500e-6)
}

/// A short on the output comes and goes.
pub fn short_circuit() -> Case {
    let (mut b, _) = regulator(MLCC_10U, "VBUS");
    b.resistor("load", "V3V3", "GND", 330.0);
    let short = b.outside("short", Switch, &["V3V3", "GND"], &[("ron", 0.5), ("roff", 1e9)]);
    let closed = b.numbers().param(&b.design, short, "e", "closed").unwrap();
    let mut s = Script::default();
    s.at(300e-6, Change::Param { param: closed, value: 1.0, until: 0.0, tuned: false });
    s.at(800e-6, Change::Param { param: closed, value: 0.0, until: 0.0, tuned: false });
    Case::new(b, s, 2e-3)
}

/// A load switch with a limit: it closes onto an empty capacitor, its output is shorted for a
/// while, and then somebody feeds the output from a higher voltage, back through it. A second one
/// lies in a signal.
pub fn limited_switch() -> Case {
    let mut b = Bench::new();
    b.supply("V5", 5.0).supply("OUT", 5.0).source("s", "V5", 5.0, 0.05);
    b.element("cin", Capacitor, &["V5", "GND"], &[("farads", 22e-6), ("esr", 0.005)]);
    let limits = |limit| [("ron", 0.085), ("roff", 1e8), ("limit", limit)];
    let u = b.element("u", Switch, &["V5", "OUT"], &limits(0.6));
    b.element("cout", Capacitor, &["OUT", "GND"], &[("farads", 47e-6), ("esr", 0.01)]);
    b.resistor("load", "OUT", "GND", 25.0);
    let short = b.outside("short", Switch, &["OUT", "GND"], &[("ron", 0.5), ("roff", 1e9)]);
    let back = b.outside("back", Supply, &["B", "GND"], &[("volts", 7.0), ("ohms", 0.3)]);
    let touch = b.outside("touch", Switch, &["B", "OUT"], &[("ron", 0.1), ("roff", 1e9)]);
    let w = b.element("w", Switch, &["OUT", "SIG"], &limits(1e-3));
    b.element("csig", Capacitor, &["SIG", "GND"], &[("farads", 100e-9)]);
    b.resistor("rsig", "SIG", "GND", 10e3);
    let mut s = Script::default();
    let _ = back;
    for (part, from, to) in [(u, 100e-6, 5e-3), (w, 1e-3, 5e-3), (short, 1.5e-3, 1.9e-3), (touch, 3e-3, 3.3e-3)] {
        let param = b.numbers().param(&b.design, part, "e", "closed").unwrap();
        s.at(from, Change::Param { param, value: 1.0, until: 0.0, tuned: false });
        s.at(to, Change::Param { param, value: 0.0, until: 0.0, tuned: false });
    }
    Case::new(b, s, 6e-3)
}

/// The input sags until the regulator cannot hold its output, and comes back.
pub fn dropout() -> Case {
    let (mut b, host) = regulator(MLCC_10U, "VBUS");
    b.outside("load", Load, &["V3V3", "GND"], &[("amps", 0.3)]);
    let volts = b.numbers().param(&b.design, host, "e", "volts").unwrap();
    let mut s = Script::default();
    s.at(500e-6, Change::Param { param: volts, value: 0.0, until: 3e-3, tuned: false });
    s.at(3.5e-3, Change::Param { param: volts, value: 5.0, until: 5e-3, tuned: false });
    Case::new(b, s, 6e-3)
}

pub fn enable() -> Case {
    let (mut b, _) = regulator(&[("farads", 1e-6)], "EN");
    b.resistor("load", "V3V3", "GND", 100.0);
    let en = b.source("en", "EN", 0.0, 1e3);
    let volts = b.numbers().param(&b.design, en, "e", "volts").unwrap();
    let mut s = Script::default();
    s.at(100e-6, Change::Param { param: volts, value: 1.2, until: 700e-6, tuned: false });
    s.at(800e-6, Change::Param { param: volts, value: 0.0, until: 1.4e-3, tuned: false });
    Case::new(b, s, 1.6e-3)
}

/// Half of its capacitance is gone at 5.1 V.
pub fn bias() -> Case {
    let mut b = Bench::new();
    let source = b.source("src", "IN", 10.0, 1.0);
    b.resistor("r", "IN", "OUT", 100.0);
    b.element("c", Capacitor, &["OUT", "GND"], MLCC_10U);
    let volts = b.numbers().param(&b.design, source, "e", "volts").unwrap();
    let mut s = Script::default();
    s.at(5e-3, Change::Param { param: volts, value: 0.0, until: 0.0, tuned: false });
    Case::new(b, s, 10e-3)
}

pub fn buzzer() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Output), Some("TONE"))]);
    x.b.resistor("rg", "TONE", "G", 100.0);
    x.b.resistor("rgs", "G", "GND", 100e3);
    x.b.element("q", Nmos, &["N", "G", "GND"], AO3400A);
    x.b.element("coil", Inductor, &["V3V3", "N"], &[("henries", 500e-6), ("dcr", 16.0)]);
    x.b.element("fly", Diode, &["N", "V3V3"], D4148);
    x.s.square(x.first, 100e-6, 4e-3, 2700.0, 0.5);
    x.case(4e-3)
}

pub fn bus() -> Case {
    let od = |n: &str| io(n, PinKind::OpenDrain);
    let mut x = Board::new(&[(od("SCL"), Some("SCL")), (od("SDA"), Some("SDA"))]);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("V3V3")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (od("SCL"), Some("SCL")),
        (od("SDA"), Some("SDA")),
    ];
    x.b.chip("u2", Some("VDD"), 1.0, 0.9, &pins);
    x.b.resistor("r1", "SCL", "V3V3", 4.7e3);
    x.b.resistor("r2", "SDA", "V3V3", 4.7e3);
    x.b.capacitor("c2", "SDA", "GND", 100e-12);
    let (scl, sda) = (x.first, x.first + 1);
    x.s.square(scl, 100e-6, 200e-6, 400e3, 0.6);
    for (i, high) in [false, false, true, false, true, true, false, false, true].into_iter().enumerate() {
        x.s.at(100e-6 + 2e-6 + i as f64 * 2.5e-6, Change::Drive(sda, if high { Out::High } else { Out::Low }));
    }
    x.case(200e-6)
}

/// The bus among so many other nets, on which nothing happens: inputs with a pull-up, some
/// with a capacitor, outputs, lights and transistors that stay off.
pub fn bus_among(nets: usize) -> Case {
    let mut x = Board::new(&[(io("SCL", PinKind::OpenDrain), Some("SCL"))]);
    x.b.resistor("r1", "SCL", "V3V3", 4.7e3);
    let supply = vec![(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
    let mut pins = supply.clone();
    pins.push((io("SCL", PinKind::OpenDrain), Some("SCL")));
    x.b.chip("u2", Some("VDD"), 1.0, 0.9, &pins);
    let names: Vec<String> = (0..nets).map(|i| format!("Q{i}")).collect();
    for (chip, names) in names.chunks(10).enumerate() {
        let mut pins = supply.clone();
        pins.extend(names.iter().map(|n| (io(n, PinKind::Bidir), Some(n.as_str()))));
        x.b.chip(&format!("quiet{chip}"), Some("VDD"), 1.0, 0.9, &pins);
        for (i, n) in names.iter().enumerate() {
            match i % 5 {
                0 => x.b.resistor(&format!("up.{n}"), n, "V3V3", 10e3),
                1 => {
                    x.b.resistor(&format!("up.{n}"), n, "V3V3", 100e3);
                    x.b.element(&format!("c.{n}"), Capacitor, &[n, "GND"], &[("farads", 1e-9), ("esr", 0.1)])
                }
                2 => x.b.resistor(&format!("down.{n}"), n, "GND", 10e3),
                3 => x.b.element(&format!("d.{n}"), Diode, &[n, "GND"], GREEN),
                _ => {
                    x.b.resistor(&format!("down.{n}"), n, "GND", 100e3);
                    x.b.element(&format!("m.{n}"), Nmos, &["V3V3", n, "GND"], AO3400A)
                }
            };
        }
    }
    x.s.square(x.first, 100e-6, 10e-3, 280e3, 0.5);
    x.case(10e-3)
}

/// 12 V behind a diode against wrong polarity and 22 ohm, from there 3.3 V for a load that
/// changes all the time, `every` so many seconds. Between the diode and the resistor there is no
/// capacitor, or one of `farads`.
pub fn supply_in_between(farads: f64, every: f64, seconds: f64) -> Case {
    let mut b = Bench::new();
    b.supply("VIN", 12.0).supply("LOGIC", 12.0).supply("VLOGIC", 12.0).supply("V3V3", 3.3);
    b.source("host", "VIN", 12.0, 0.05);
    b.capacitor("bulk", "VIN", "GND", 10e-6);
    b.element("d", Diode, &["VIN", "LOGIC"], D4148);
    if farads > 0.0 {
        b.capacitor("c", "LOGIC", "GND", farads);
    }
    b.resistor("r", "LOGIC", "VLOGIC", 22.0);
    b.capacitor("in", "VLOGIC", "GND", 10e-6);
    let regulator = [("volts", 3.3), ("dropout_ohms", 0.4), ("limit", 0.6), ("iq", 50e-6), ("out_ohms", 0.01), ("line", 0.0)];
    b.element("reg", Ldo, &["VLOGIC", "V3V3", "GND", "VLOGIC"], &regulator);
    b.capacitor("out", "V3V3", "GND", 10e-6);
    let pins = [(pin("VDD", PinKind::PowerIn), Some("V3V3")), (pin("VSS", PinKind::Ground), Some("GND"))];
    let chip = b.chip("u1", Some("VDD"), 2.0, 1.8, &pins);
    let vdd = b.numbers().first_pin(chip);
    let mut s = Script::default();
    for i in 0..(seconds / every) as usize {
        s.at((i + 1) as f64 * every, Change::Load(vdd, 10e-3 + 1e-3 * (i * i % 31) as f64));
    }
    Case::new(b, s, seconds)
}

/// A supply net that is held by next to nothing: the outputs of the chip and its own
/// current pull at it.
pub fn little_capacitance(farads: f64) -> Case {
    let mut b = Bench::new();
    b.supply("V5", 5.0).supply("V3V3", 3.3);
    b.source("host", "V5", 5.0, 0.05);
    b.capacitor("bulk", "V5", "GND", 10e-6);
    b.resistor("feed", "V5", "V3V3", 47.0);
    b.capacitor("c", "V3V3", "GND", farads);
    b.element("z", Diode, &["GND", "V3V3"], &[("is", 1e-9), ("n", 1.5), ("bv", 3.3), ("rbv", 2.0)]);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("V3V3")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (io("P1", PinKind::Output), Some("FAST")),
        (io("P2", PinKind::Output), Some("LED")),
        (io("P3", PinKind::OpenDrain), Some("OD")),
    ];
    let chip = b.chip("u1", Some("VDD"), 2.0, 1.8, &pins);
    b.capacitor("cl", "FAST", "GND", 47e-12);
    b.resistor("rl", "LED", "A", 220.0);
    b.element("d", Diode, &["A", "GND"], GREEN);
    b.resistor("up", "OD", "V3V3", 2.2e3);
    let first = b.numbers().first_pin(chip);
    let mut s = Script::default();
    s.square(first + 2, 20e-6, 60e-6, 1e6, 0.5);
    s.square(first + 3, 20.3e-6, 100e-6, 50e3, 0.5);
    s.square(first + 4, 20.1e-6, 100e-6, 200e3, 0.4);
    s.at(70e-6, Change::Load(first, 5e-3));
    s.at(90e-6, Change::Load(first, 0.0));
    Case::new(b, s, 100e-6)
}

/// A supply behind a filter, which takes its time to recover from every edge.
pub fn weak_supply(ohms: f64, farads: f64) -> Case {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3).supply("VREF", 3.3);
    b.source("bench", "V3V3", 3.3, 0.05);
    b.capacitor("bulk", "V3V3", "GND", 10e-6);
    b.resistor("feed", "V3V3", "VREF", ohms);
    b.capacitor("c", "VREF", "GND", farads);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("VREF")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (io("P1", PinKind::Output), Some("FAST")),
        (io("P2", PinKind::OpenDrain), Some("OD")),
    ];
    let chip = b.chip("u1", Some("VDD"), 2.0, 1.0, &pins);
    b.capacitor("cl", "FAST", "GND", 10e-12);
    b.resistor("up", "OD", "VREF", 100.0 * ohms);
    let first = b.numbers().first_pin(chip);
    let (tau, mut s) = (ohms * farads, Script::default());
    s.square(first + 2, 10.0 * tau, 20.0 * tau, 1.0 / tau, 0.5);
    s.square(first + 3, 12.0 * tau, 30.0 * tau, 0.3 / tau, 0.4);
    s.at(25.0 * tau, Change::Load(first, 0.3 / ohms));
    s.at(28.0 * tau, Change::Load(first, 0.0));
    Case::new(b, s, 40.0 * tau)
}

/// A supply net with next to no capacitance of its own, and a large capacitor behind a
/// small resistor on a net that is none.
pub fn remote_reservoir(farads: f64, ohms: f64) -> Case {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3).supply("VREF", 3.3);
    b.source("bench", "V3V3", 3.3, 0.05);
    b.capacitor("bulk", "V3V3", "GND", 10e-6);
    b.resistor("feed", "V3V3", "VREF", 1.0);
    b.capacitor("c", "VREF", "GND", farads);
    b.resistor("r", "VREF", "FAR", ohms);
    b.capacitor("reservoir", "FAR", "GND", 10e-6);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("VREF")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (io("P1", PinKind::Output), Some("OUT")),
        (io("P2", PinKind::Output), Some("LED")),
    ];
    let chip = b.chip("u1", Some("VDD"), 2.0, 1.0, &pins);
    b.capacitor("cl", "OUT", "GND", 47e-12);
    b.resistor("rl", "LED", "A", 47.0);
    b.element("d", Diode, &["A", "GND"], GREEN);
    let first = b.numbers().first_pin(chip);
    let mut s = Script::default();
    s.square(first + 2, 60e-6, 100e-6, 1e6, 0.5);
    s.square(first + 3, 70e-6, 140e-6, 100e3, 0.5);
    s.at(110e-6, Change::Load(first, 0.2));
    s.at(130e-6, Change::Load(first, 0.0));
    Case::new(b, s, 150e-6)
}

/// Two supply nets with next to no capacitance that hang together through a net that
/// is none: each follows the other at once.
pub fn supplies_in_series(farads: f64, ohms: f64) -> Case {
    let mut b = Bench::new();
    b.supply("VIN", 5.0).supply("VOUT", 5.0);
    b.source("bench", "VIN", 5.0, 1.0);
    b.capacitor("near", "VIN", "GND", farads);
    b.resistor("in", "VIN", "MID", ohms);
    b.resistor("out", "MID", "VOUT", ohms);
    b.capacitor("far", "VOUT", "GND", farads);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("VOUT")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (io("P1", PinKind::Output), Some("OUT")),
        (io("P2", PinKind::Output), Some("LED")),
    ];
    let chip = b.chip("u1", Some("VDD"), 2.0, 1.0, &pins);
    b.capacitor("cl", "OUT", "GND", 47e-12);
    b.resistor("rl", "LED", "A", 47.0);
    b.element("d", Diode, &["A", "GND"], GREEN);
    let first = b.numbers().first_pin(chip);
    let mut s = Script::default();
    s.square(first + 2, 10e-6, 30e-6, 1e6, 0.5);
    s.square(first + 3, 15e-6, 45e-6, 200e3, 0.5);
    s.at(35e-6, Change::Load(first, 0.2));
    s.at(40e-6, Change::Load(first, 0.0));
    Case::new(b, s, 50e-6)
}

pub fn button() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Input), Some("BTN"))]);
    let sw = x.b.element("sw", Switch, &["BTN", "GND"], &[("ron", 0.1), ("roff", 100e6)]);
    x.b.capacitor("c", "BTN", "GND", 10e-9);
    x.s.when_on(x.chip, Change::Pull(x.first, Out::High));
    let closed = x.b.numbers().param(&x.b.design, sw, "e", "closed").unwrap();
    // It bounces.
    for (at, on) in [(2e-3, 1.0), (2.05e-3, 0.0), (2.2e-3, 1.0), (4e-3, 0.0), (4.1e-3, 1.0), (4.13e-3, 0.0)] {
        x.s.at(at, Change::Param { param: closed, value: on, until: 0.0, tuned: false });
    }
    x.case(6e-3)
}

/// 3.3 V to 5 V through a gate that is fed by 5 V.
pub fn level_shift() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Output), Some("A"))]);
    x.b.supply("V5", 5.0);
    x.b.source("host", "V5", 5.0, 0.1);
    x.b.capacitor("c5", "V5", "GND", 100e-9);
    let input =
        PinDef { vih: fixed(2.11), vil: fixed(0.8), absolute: Some(range(-0.5, 7.0)), farads: Some(2e-12), ..io("A", PinKind::Input) };
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("V5")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (input, Some("A")),
        (PinDef { drive_ohms: Some(50.0), ..io("Y", PinKind::Output) }, Some("Y")),
    ];
    let shift = x.b.chip("shift", Some("VDD"), 1.4, 1.2, &pins);
    x.b.resistor("rl", "Y", "OUT", 330.0);
    x.b.capacitor("cl", "OUT", "GND", 100e-12);
    x.s.when_on(shift, Change::Drive(x.b.numbers().first_pin(shift) + 3, Out::Low));
    let y = x.b.numbers().first_pin(shift) + 3;
    for i in 0..5 {
        let at = 100e-6 + i as f64 * 1.25e-6;
        x.s.at(at, Change::Drive(x.first, Out::High));
        x.s.at(at + 5e-9, Change::Drive(y, Out::High));
        x.s.at(at + 0.4e-6, Change::Drive(x.first, Out::Low));
        x.s.at(at + 0.405e-6, Change::Drive(y, Out::Low));
    }
    x.case(110e-6)
}

/// Both lines of a serial link go to a connector through resistors. Something at the far
/// end of each one keeps sparks away.
pub fn serial_link(guard: impl Fn(&mut Bench, &str, &str)) -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Bidir), Some("TX")), (io("P2", PinKind::Bidir), Some("RX"))]);
    for (near, far) in [("TX", "OUT"), ("RX", "IN")] {
        x.b.resistor(&format!("{near}.r"), near, far, 1e3);
        guard(&mut x.b, &format!("{near}.d"), far);
    }
    x.s.when_on(x.chip, Change::Drive(x.first, Out::High));
    x.s.when_on(x.chip, Change::Pull(x.first + 1, Out::High));
    x.s.square(x.first, 2e-3, 4e-3, 57.6e3, 0.5);
    x.case(5e-3)
}
pub fn esd_diode(b: &mut Bench, path: &str, net: &str) {
    b.element(path, Diode, &["GND", net], ESD5Z5V0);
}

/// Diodes that block most of the time: one that conducts at each falling edge behind a
/// capacitor, one on a line that is connected with 9 V now and then, and two alone on their
/// nets, which reach the breakdown on their way, one of them slowly.
pub fn diodes_that_wake() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Bidir), Some("TX"))]);
    x.b.supply("V9", 9.0);
    x.b.source("nine", "V9", 9.0, 0.1);
    x.b.capacitor("c9", "V9", "GND", 1e-6);
    x.b.resistor("r", "TX", "LINE", 1e3);
    esd_diode(&mut x.b, "line.d", "LINE");
    x.b.capacitor("c", "TX", "BELOW", 1e-9);
    x.b.resistor("below.r", "BELOW", "GND", 10e3);
    esd_diode(&mut x.b, "below.d", "BELOW");
    for (net, ohms) in [("FAST", 10e3), ("SLOW", 47e3)] {
        x.b.resistor(&format!("{net}.r"), "V9", net, ohms);
        esd_diode(&mut x.b, &format!("{net}.d"), net);
    }
    x.b.capacitor("slow.c", "SLOW", "GND", 1e-9);
    x.s.square(x.first, 2e-3, 2.5e-3, 40e3, 0.5);
    for (net, to, ohms, first) in [("LINE", "V9", 470.0, 0.0), ("FAST", "GND", 10.0, 1.0), ("SLOW", "GND", 10.0, 1.0)] {
        let values = [("ron", ohms), ("roff", 1e9), ("closed", first)];
        let part = x.b.element(&format!("{net}.sw"), Switch, &[net, to], &values);
        let param = x.b.numbers().param(&x.b.design, part, "e", "closed").unwrap();
        for i in 0..4 {
            let value = if i % 2 == 0 { 1.0 - first } else { first };
            x.s.at(2.03e-3 + i as f64 * 0.11e-3, Change::Param { param, value, until: 0.0, tuned: false });
        }
    }
    x.case(2.6e-3)
}

pub fn spark(volts: f64, farads: f64, ohms: f64, series: Option<f64>, tolerant: bool) -> Case {
    let absolute = tolerant.then_some(range(-0.3, 5.5));
    let mut x = Board::new(&[(PinDef { absolute, ..io("P1", PinKind::Bidir) }, Some(if series.is_some() { "IN" } else { "HIT" }))]);
    if let Some(r) = series {
        x.b.resistor("r", "HIT", "IN", r);
        x.b.capacitor("c", "HIT", "GND", 10e-12);
    }
    x.b.resistor("up", "IN", "V3V3", 10e3);
    if series.is_none() {
        x.b.resistor("up2", "HIT", "V3V3", 10e3);
    }
    let hit = x.b.net("HIT");
    x.s.at(100e-6, Change::Inject(hit, Injected::Discharge { volts, farads, ohms }));
    let mut c = x.case(110e-6);
    c.step = 20e-9;
    c.slack = 1e-9;
    c
}

/// Sparks into nets on which there are parts of the harness: a source with a capacitor on
/// a supply, then something of each kind on a signal. The connector is open meanwhile, and
/// the first two come while large currents flow through it.
pub fn sparks_into_connectors() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Bidir), Some("LINE"))]);
    x.b.supply("VBUS", 5.0);
    let pins = [(pin("VBUS", PinKind::Passive), Some("VBUS")), (pin("GND", PinKind::Passive), Some("GND"))];
    let inside: [Inside; 3] = [
        (Supply, &["S", "GND"], &[("volts", 5.0), ("ohms", 0.05)]),
        (Switch, &["S", "VBUS"], &[("ron", 0.05), ("roff", 1e9), ("closed", 1.0)]),
        (Capacitor, &["VBUS", "GND"], &[("farads", 10e-6), ("esr", 20e-3)]),
    ];
    x.b.assembly("host", PartClass::Harness, &pins, &inside);
    x.b.element("c2", Capacitor, &["VBUS", "GND"], &[("farads", 1e-6), ("esr", 5e-3)]);
    x.b.resistor("load", "VBUS", "GND", 50.0);
    x.b.resistor("up", "LINE", "V3V3", 1e3);
    x.b.capacitor("c", "LINE", "GND", 1e-9);
    x.b.outside("cable.c", Capacitor, &["LINE", "GND"], &[("farads", 10e-9), ("esr", 1.0)]);
    x.b.outside("cable.l", Inductor, &["LINE", "FAR"], &[("henries", 10e-6), ("dcr", 0.2)]);
    x.b.outside("far.r", Resistor, &["FAR", "GND"], &[("ohms", 330.0)]);
    x.b.outside("far.c", Capacitor, &["FAR", "GND"], &[("farads", 2e-9)]);
    x.b.outside("far.d", Diode, &["LINE", "GND"], &[("is", 2e-7), ("n", 1.05), ("rs", 0.4), ("bv", 4.0), ("rbv", 5.0)]);
    let (vbus, line) = (x.b.net("VBUS"), x.b.net("LINE"));
    let spark = |volts| Injected::Discharge { volts, farads: 150e-12, ohms: 330.0 };
    x.s.at(1.5e-6, Change::Inject(vbus, spark(8000.0)));
    x.s.at(8e-6, Change::Inject(line, spark(-4000.0)));
    x.s.at(30e-6, Change::Inject(line, spark(4000.0)));
    let mut c = x.case(60e-6);
    c.step = 20e-9;
    c.slack = 1e-9;
    c
}

/// A chip without supply is fed through the protection of its pin.
pub fn back_feeding() -> Case {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3);
    b.supply("VOFF", 3.3);
    b.source("bench", "V3V3", 3.3, 0.1);
    b.capacitor("c1", "V3V3", "GND", 10e-6);
    b.capacitor("c2", "VOFF", "GND", 1e-6);
    b.resistor("rl", "VOFF", "GND", 10e3);
    let pins = |rail, line| {
        [(pin("VDD", PinKind::PowerIn), Some(rail)), (pin("VSS", PinKind::Ground), Some("GND")), (io("P1", PinKind::Bidir), Some(line))]
    };
    let from = b.chip("u1", Some("VDD"), 2.5, 2.4, &pins("V3V3", "TX"));
    b.chip("u2", Some("VDD"), 3.0, 2.9, &pins("VOFF", "RX"));
    b.resistor("r", "TX", "RX", 470.0);
    let tx = b.numbers().first_pin(from) + 2;
    let mut s = Script::default();
    s.square(tx, 1e-3, 5e-3, 2e3, 0.5);
    s.at(6e-3, Change::Drive(tx, Out::High));
    Case::new(b, s, 10e-3)
}

/// A supply the wrong way round: current flows from ground through both halves of the
/// protection of every pin. Slowly, then at once.
pub fn reversed() -> Case {
    let mut b = Bench::new();
    b.supply("V3V3", 3.3);
    let bench = b.source("bench", "V3V3", 0.0, 1.0);
    b.capacitor("c", "V3V3", "GND", 1e-6);
    let pins = [
        (pin("VDD", PinKind::PowerIn), Some("V3V3")),
        (pin("VSS", PinKind::Ground), Some("GND")),
        (io("P1", PinKind::Bidir), Some("A")),
        (io("P2", PinKind::Input), Some("B")),
        (io("P3", PinKind::Bidir), Some("C")),
        (io("P4", PinKind::Bidir), None),
    ];
    b.chip("u1", Some("VDD"), 2.5, 2.4, &pins);
    b.capacitor("ca", "A", "GND", 100e-12);
    b.resistor("rb", "B", "V3V3", 4.7e3);
    b.element("cc", Capacitor, &["C", "GND"], &[("farads", 1e-9), ("esr", 0.1)]);
    b.element("d", Diode, &["C", "GND"], GREEN);
    let param = b.numbers().param(&b.design, bench, "e", "volts").unwrap();
    let mut s = Script::default();
    s.at(10e-6, Change::Param { param, value: -3.3, until: 100e-6, tuned: false });
    s.at(200e-6, Change::Param { param, value: 3.3, until: 0.0, tuned: false });
    s.at(300e-6, Change::Param { param, value: -3.3, until: 0.0, tuned: false });
    Case::new(b, s, 400e-6)
}

/// A tone from outside on a net with a bus pull-up, a source held against a pin, and
/// one that touches a net to which nothing is connected.
pub fn injections() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Bidir), Some("LINE")), (io("P2", PinKind::Bidir), Some("OTHER"))]);
    x.b.resistor("r1", "LINE", "V3V3", 4.7e3);
    x.b.resistor("r2", "OTHER", "GND", 10e3);
    let (line, other) = (x.b.net("LINE"), x.b.net("OTHER"));
    x.s.at(100e-6, Change::Inject(line, Injected::Sine { volts: 1.65, amplitude: 3.0, hertz: 20e3, ohms: 100.0 }));
    x.s.at(300e-6, Change::Inject(line, Injected::None));
    x.s.at(150e-6, Change::Inject(other, Injected::Source { volts: 6.0, ohms: 220.0 }));
    x.s.at(250e-6, Change::Drive(x.first + 1, Out::Low));
    x.s.at(350e-6, Change::Inject(other, Injected::Source { volts: -3.0, ohms: 220.0 }));
    let bare = x.b.net("BARE");
    x.s.at(120e-6, Change::Inject(bare, Injected::Source { volts: 5.0, ohms: 1e3 }));
    x.s.at(130e-6, Change::Inject(bare, Injected::None));
    x.case(400e-6)
}

/// A capacitor to a supply takes its net along, here a reset that starts high.
pub fn coupling() -> Case {
    let mut x = Board::new(&[(io("P1", PinKind::Input), Some("RST")), (io("P2", PinKind::Bidir), Some("LINE"))]);
    x.b.capacitor("c", "V3V3", "RST", 100e-9);
    x.b.resistor("r", "RST", "GND", 10e3);
    x.b.capacitor("cl", "V3V3", "LINE", 1e-9);
    x.b.resistor("rl", "LINE", "GND", 100e3);
    let volts = x.b.numbers().param(&x.b.design, x.b.design.part_by_path("bench").unwrap(), "e", "volts").unwrap();
    x.s.at(2e-3, Change::Param { param: volts, value: 2.8, until: 2.5e-3, tuned: false });
    x.s.at(3e-3, Change::Param { param: volts, value: 3.3, until: 0.0, tuned: false });
    x.s.at(3.5e-3, Change::Drive(x.first + 1, Out::High));
    x.s.at(3.6e-3, Change::Drive(x.first + 1, Out::Z));
    x.case(4e-3)
}

/// Warmer and colder while it runs.
pub fn warming() -> Case {
    let mut b = Bench::new();
    b.supply("V5", 5.0);
    b.source("host", "V5", 5.0, 0.05);
    b.capacitor("bulk", "V5", "GND", 1e-6);
    b.element("ntc", Resistor, &["V5", "T"], &[("ohms", 10e3), ("tc", -8e-3)]);
    b.resistor("r", "T", "GND", 10e3);
    b.resistor("rd", "V5", "A", 1e3);
    b.element("d", Diode, &["A", "GND"], D4148);
    let mut s = Script::default();
    s.at(1e-3, Change::Ambient { celsius: 85.0, until: 3e-3 });
    s.at(4e-3, Change::Ambient { celsius: 0.0, until: 6e-3 });
    Case::new(b, s, 7e-3)
}

/// Everything on the board of the example: it is plugged in, works, beeps, and is
/// unplugged while the microcontroller still draws its current.
pub fn sentinel() -> Case {
    let b = Bench::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel"));
    let n = b.numbers();
    let part = |path: &str| b.design.part_by_path(path).unwrap();
    let pin = |path: &str, name: &str| n.pin(PinRef { part: part(path), pin: b.design.def(part(path)).pin(name).unwrap() });
    let param = |path: &str, element: &str, name: &str| n.param(&b.design, part(path), element, name).unwrap();
    let gate = param("host", "gate", "closed");
    let button = param("sw", "contact", "closed");
    let at_once = |param, value| Change::Param { param, value, until: 0.0, tuned: false };
    let mut s = Script::default();
    let mcu = part("mcu");
    s.when_on(mcu, Change::Load(pin("mcu", "VDD"), 15e-3));
    s.when_on(mcu, Change::Pull(pin("mcu", "PC0"), Out::High));
    s.when_on(mcu, Change::Drive(pin("mcu", "PC3"), Out::High));
    s.when_on(mcu, Change::Drive(pin("mcu", "PD5"), Out::High));
    s.when_on(mcu, Change::Drive(pin("mcu", "PD2"), Out::Low));
    s.when_on(part("oled"), Change::Load(pin("oled", "VCC"), 8e-3));
    s.at(0.0, Change::Drive(pin("term", "TX"), Out::High));
    s.at(0.5e-3, at_once(gate, 1.0));
    s.at(3e-3, Change::Load(pin("mcu", "VDD"), 80e-3));
    s.at(3.5e-3, Change::Load(pin("mcu", "VDD"), 15e-3));
    s.at(3.8e-3, at_once(button, 1.0));
    s.at(4e-3, at_once(button, 0.0));
    s.square(pin("mcu", "PC2"), 4.1e-3, 4.15e-3, 400e3, 0.5);
    s.square(pin("mcu", "PD2"), 4.2e-3, 6.2e-3, 2700.0, 0.5);
    s.at(6.2e-3, at_once(gate, 0.0));
    let mut c = Case::new(b, s, 11e-3);
    c.step = 2e-6;
    c.ringing(RINGING, &["buzzer.bz.N"])
}
