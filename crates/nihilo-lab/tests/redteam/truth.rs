//! What the attacks measure, against ngspice and against calculations by hand.

use crate::devices::{Case, HEALTHY, LAMP, attack, bad, tell};
use nihilo_ir::{AttackResult, Design, Severity, Verdict};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

/// What `.meas` found, by name; None when ngspice is not installed.
fn spice(name: &str, netlist: &str) -> Option<BTreeMap<String, f64>> {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.cir"));
    std::fs::write(&path, netlist).unwrap();
    let Ok(out) = Command::new("ngspice").arg("-b").arg(&path).output() else {
        eprintln!("ngspice is not installed: {name} is not compared with it");
        return None;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut seen = BTreeMap::new();
    for line in text.lines() {
        if let Some((name, rest)) = line.split_once('=')
            && let Some(value) = rest.split_whitespace().next().and_then(|v| v.parse().ok())
        {
            seen.insert(name.trim().to_string(), value);
        }
    }
    assert!(!seen.is_empty(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    Some(seen)
}

fn assert_near(what: &str, ours: f64, theirs: f64, share: f64) {
    println!("{what}: {ours:.5} here, {theirs:.5} there");
    assert!((ours - theirs).abs() <= share * theirs.abs(), "{what}: {ours} against {theirs}");
}

/// One attack alone, which therefore has waves.
fn single(case: &Case, name: &str) -> (Design, AttackResult) {
    let (p, d) = case.compile();
    let mut r = attack(&p, &d, &[name]);
    assert_eq!(r.attacks.len(), 1);
    (d, r.attacks.remove(0))
}

/// The number in the finding about a pin or part.
fn value(a: &AttackResult, subject: &str, what: &str) -> f64 {
    let about = |f: &&nihilo_ir::Diag| f.subject == [subject] && f.data["what"] == what;
    let found = a.findings.iter().find(about);
    found.unwrap_or_else(|| panic!("{subject}, {what}: {}", tell(&[a]))).data["value"].as_f64().unwrap()
}

/// Lowest and highest voltage of a net within these seconds of the attack.
fn extremes(d: &Design, a: &AttackResult, net: &str, when: std::ops::Range<f64>) -> (f64, f64) {
    let id = d.net_by_name(net).unwrap_or_else(|| panic!("{net}"));
    let w = a.waves.iter().find(|w| w.net == id).unwrap_or_else(|| panic!("no wave of {net}"));
    let then = w.points.iter().filter(|p| when.contains(&p.0)).map(|p| p.1);
    then.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)))
}

/// Without a clamp nearly all of the spark lies across the resistor behind the contact, a chip for 75 V.
/// The contact is a capacitor of 150 pF with 330 ohms, so 4.7 k in front of a protected pin get 8 kV less 330 / 5030.
#[test]
fn a_resistor_that_nobody_has_tested() {
    let told = |changes: &'static [(&'static str, &'static str)]| {
        let (_, a) = single(&Case { hardware: HEALTHY, changes, defines: &[] }, "esd +8kV on link.P3 at rest");
        a.findings.into_iter().find(|f| f.code == "R020" && f.subject == ["rrx"])
    };
    let f = told(&[("link.P3 -- trx: Smf5v0a -- GND", "")]).expect("nobody says it");
    assert_eq!(f.severity, Severity::Note);
    assert_near("across the resistor", f.data["volts"].as_f64().unwrap(), 8e3 * 4700.0 / 5030.0, 0.05);
    assert!(told(&[]).is_none());
}

/// Behind 330 ohm the 150 pF of the spark share their charge with what hangs at the contact. Nothing conducts there, so the
/// voltage follows from the capacitances alone, and the oxide of a gate for 12 V is pierced.
#[test]
fn a_spark_into_a_gate() {
    const USE: (&str, &str) = ("use passive\n", "use passive\nuse transistor/ao3400a\n");
    macro_rules! gate {
        () => {
            "link.P3 -- csmall: Cap(330pF, volts: 50V) -- GND\n    q: Ao3400a\n    q.G -- link.P3\n    q.S -- GND\n    V3V3 -- rq: Res(10k) -- q.D"
        };
    }
    const BARE: Case = Case { hardware: HEALTHY, changes: &[USE, ("link.P3 -- trx: Smf5v0a -- GND", gate!())], defines: &[] };
    const HELD: Case = Case {
        hardware: HEALTHY,
        changes: &[USE, ("link.P3 -- trx: Smf5v0a -- GND", concat!("link.P3 -- trx: Smf5v0a -- GND\n    ", gate!()))],
        defines: &[],
    };
    let told = |case: &Case| single(case, "esd +8kV on link.P3 at rest").1;
    let a = told(&BARE);
    assert_eq!(a.verdict, Verdict::Damaged, "{}", tell(&[&a]));
    let volts = value(&a, "q", "voltage between gate and source while a spark strikes");
    // The gate itself has 816 pF to the source and 120 pF to the drain.
    assert_near("at the gate, V", volts, 8e3 * 150.0 / (150.0 + 330.0 + 936.0), 0.1);
    // Some capacitors for 50 V bear that, others do not.
    let unknown = a.findings.iter().find(|f| f.code == "R020" && f.subject == ["csmall"]).expect("nobody says it");
    assert_eq!(unknown.severity, Severity::Note);
    // The same with a clamp at the contact.
    let a = told(&HELD);
    assert_ne!(a.verdict, Verdict::Damaged, "{}", tell(&[&a]));
}

/// From 12 V the same swing goes beyond what a capacitor for 16 V bears by several volts.
#[test]
fn a_plug_under_more_voltage() {
    const HIGH: Case = Case {
        hardware: LAMP,
        changes: &[
            (
                "    harness {",
                "    net VMOT 12V\n    plug.P4 -- VMOT\n    VMOT -- cmot: Cap(10uF, volts: 16V) -- GND\n    VMOT -- rmot: Res(1k) -- GND\n    harness {",
            ),
            ("power.N -- GND", "power.N -- GND\n        motor: BenchSupply\n        motor.P -- plug.P4\n        motor.N -- GND"),
            ("shine for 200ms {", "shine for 200ms {\n    set motor.volts 12V"),
        ],
        defines: &[],
    };
    let (_, a) = single(&HIGH, "supply motor plugged in under voltage");
    assert_eq!(a.verdict, Verdict::Damaged, "{}", tell(&[&a]));
    assert!(value(&a, "cmot", "voltage") > 18.0, "{}", tell(&[&a]));
}

/// The same board without a resistor across the capacitor keeps its charge for minutes. Whoever plugs
/// it in the next morning finds an empty one all the same.
#[test]
fn a_plug_on_the_next_morning() {
    const HIGH: Case = Case {
        hardware: LAMP,
        changes: &[
            ("    harness {", "    net VMOT 12V\n    plug.P4 -- VMOT\n    VMOT -- cmot: Cap(10uF, volts: 16V) -- GND\n    harness {"),
            ("power.N -- GND", "power.N -- GND\n        motor: BenchSupply\n        motor.P -- plug.P4\n        motor.N -- GND"),
            ("shine for 200ms {", "shine for 200ms {\n    set motor.volts 12V"),
        ],
        defines: &[],
    };
    let (_, a) = single(&HIGH, "supply motor plugged in under voltage");
    assert_eq!(a.verdict, Verdict::Damaged, "{}", tell(&[&a]));
    assert!(value(&a, "cmot", "voltage") > 18.0, "{}", tell(&[&a]));
}

/// 150 pF at `volts` behind 330 ohm into a contact; 470 ohm to a pin with 2 ohm to
/// the supply from 0.65 V above it, and to ground from 0.65 V below it. Every end of a
/// track has 2 pF, the pin 5 pF.
fn spark(volts: f64, clamp: &str, model: &str) -> String {
    format!(
        "* contact discharge\n\
         Cgun gun 0 150p ic={volts}\n\
         Rgun gun contact 330\n\
         Ccontact contact 0 6p\n\
         {clamp}\n\
         Rrx contact pin 470\n\
         Cpin pin 0 9p\n\
         Vsense pin inner 0\n\
         Vdd vdd 0 3.3\n\
         Bup inner vdd I = V(inner,vdd) > 0.65 ? (V(inner,vdd) - 0.65) / 2 : 0\n\
         Bdown inner 0 I = V(inner) < -0.65 ? (V(inner) + 0.65) / 2 : 0\n\
         {model}\n\
         .options method=gear reltol=1e-4\n\
         .tran 0.05n 3u 0 0.05n uic\n\
         .control\n\
         run\n\
         let size = abs(i(Vsense))\n\
         let far = abs(v(contact))\n\
         meas tran amps max size\n\
         meas tran coulombs integ size\n\
         meas tran volts max far\n\
         .endc\n\
         .end\n"
    )
}

/// The healthy device without its clamp at the contact, and with too small a resistor.
const BARE: Case = Case {
    hardware: HEALTHY,
    changes: &[("link.P3 -- trx: Smf5v0a -- GND", ""), ("rrx: Res(4.7k)", "rrx: Res(470)"), ("rbleed: Res(3.3k)", "rbleed: Res(330)")],
    defines: &[],
};

#[test]
fn a_spark_into_a_pin() {
    for (sign, volts) in [("+", 8e3), ("-", -8e3)] {
        let (d, a) = single(&BARE, &format!("esd {sign}8kV on link.P3 at rest").replace("--", "-"));
        let ours = value(&a, "mcu.PD6", "peak current of a spark through the protection");
        // By hand: everything the capacitor holds goes through 330 + 470 + 2 ohm.
        assert_near("by hand, A", ours, (8e3 - 4.0) / 802.0, 0.1);
        let Some(there) = spice(&format!("spark{sign}"), &spark(volts, "", "")) else { return };
        assert_near("current, A", ours, there["amps"], 0.1);
        let (low, high) = extremes(&d, &a, "link.P3", 0.0..5e-6);
        assert_near("voltage at the contact, V", high.max(-low), there["volts"], 0.1);
        // All of 150 pF at 8 kV goes through the resistor in front of the pin.
        let charge = (integral(&d, &a, "link.P3", 5e-6) - integral(&d, &a, pin_net(&d, "mcu", "PD6"), 5e-6)) / 470.0;
        assert_near("charge, uC", 1e6 * charge.abs(), 1.2, 0.1);
        assert_near("charge, uC", 1e6 * charge.abs(), 1e6 * there["coulombs"], 0.1);
    }
}

/// A bridge for motors with its outputs on screws, that is held still. Below ground a diode of its own conducts, above its supply another.
macro_rules! bridge {
    ($at_the_screw:literal) => {
        &[
            ("use passive", "use passive\nuse motor-driver/h-bridge\nuse diode/tvs\nuse inductor/ilhb1206"),
            (
                "    harness {",
                concat!(
                    "    net VMOT 12V\n    plug.P4 -- VMOT\n    VMOT -- cmot: Cap(10uF, volts: 25V) -- GND\n    VMOT -- cfast: Cap(100nF) -- GND\n",
                    "    bridge: Drv8870\n    bridge.VM -- VMOT\n    bridge.GND -- GND\n    bridge.PAD -- GND\n    bridge.VREF -- V3V3\n",
                    "    bridge.IN1 -- GND\n    bridge.IN2 -- GND\n    bridge.ISEN -- rsense: Res(1) -- GND\n",
                    "    screws: Header4\n    bridge.OUT2 -- screws.P2\n    ",
                    $at_the_screw,
                    "\n    harness {"
                ),
            ),
            ("power.N -- GND", "power.N -- GND\n        motor: BenchSupply\n        motor.P -- plug.P4\n        motor.N -- GND"),
            ("shine for 200ms {", "shine for 200ms {\n    set motor.volts 12V"),
        ]
    };
}

/// Beyond the volts of its table a pin with a diode of the chip's own is where every spark puts it: what counts is how much it carries,
/// as at any other pin. The DRV8870 is rated for 6 kV of the human body model, 4 A and 0.6 uC.
#[test]
fn a_spark_into_the_output_of_a_bridge() {
    const BARE: Case = Case { hardware: LAMP, changes: bridge!("bridge.OUT1 -- screws.P1"), defines: &[] };
    const HELD: Case = Case {
        hardware: LAMP,
        changes: bridge!("bridge.OUT1 -- lout: Ilhb1206 -- screws.P1\n    screws.P1 -- dout: Tvs(16V) -- GND"),
        defines: &[],
    };
    // From the screw through the chip: below ground through the resistor that measures the current, above it into the 12 V.
    for (sign, volts, rest) in [("+", 8e3, 12.0), ("-", -8e3, 0.0)] {
        let name = format!("esd {sign}8kV on screws.P1 at rest").replace("--", "-");
        let (_, a) = single(&BARE, &name);
        assert_eq!(a.verdict, Verdict::Damaged, "{}", tell(&[&a]));
        let ours = value(&a, "bridge.OUT1", "peak current of a spark through the protection");
        let help = a.findings.iter().find(|f| f.subject == ["bridge.OUT1"]).and_then(|f| f.help.clone()).unwrap();
        assert!(help.contains("ferrite bead") && !help.contains("resistor"), "{help}");
        assert_near("by hand, A", ours, (8e3 - rest) / 330.0, 0.05);
        let (_, a) = single(&HELD, &name);
        assert_ne!(a.verdict, Verdict::Damaged, "{}", tell(&[&a]));
        let netlist = format!(
            "* the same\n\
             Cgun gun 0 150p ic={volts}\n\
             Rgun gun screw 330\n\
             Cscrew screw 0 4p\n\
             Vsense screw out 0\n\
             Vmot vm 0 12\n\
             Dup out vm own\n\
             Ddown sense out own\n\
             Rsense sense 0 1\n\
             .model own d(is=1e-12 rs=0.086)\n\
             .options method=gear reltol=1e-4\n\
             .tran 0.05n 3u 0 0.05n uic\n\
             .control\n\
             run\n\
             let size = abs(i(Vsense))\n\
             meas tran amps max size\n\
             .endc\n\
             .end\n"
        );
        let Some(there) = spice(&format!("bridge{sign}"), &netlist) else { return };
        assert_near("current, A", ours, there["amps"], 0.05);
    }
}

/// The zero of the TPS26600, `RTN`, follows a supply that is the wrong way round at once, and its pins some 0.1 us later through their
/// resistors. Its sheet (SLVSDG2) shows it with such resistors on the first page and promises -60 V: 2 mA for so long are nothing to a
/// pin that is rated for 1 kV of the human body model, 0.67 A and 0.1 uC.
#[test]
fn a_fuse_the_wrong_way_round() {
    const FUSED: Case = Case {
        hardware: LAMP,
        changes: &[
            ("use passive", "use passive\nuse power/tps26600"),
            (
                "    harness {",
                concat!(
                    "    net VMOT 24V\n    net RTN\n    plug.P4 -- VMOT\n    fuse: Tps26600\n    fuse.IN -- VMOT\n    fuse.UVLO -- VMOT\n",
                    "    fuse.RTN -- RTN\n    fuse.POWERPAD -- RTN\n    fuse.GND -- GND\n    fuse.OVP -- rovp: Res(4.7k) -- RTN\n",
                    "    fuse.ILIM -- rlim: Res(10k) -- RTN\n    fuse.OUT -- rout: Res(10k) -- GND\n    fuse.OUT -- cout: Cap(100nF, volts: 50V) -- GND\n",
                    "    harness {"
                ),
            ),
            ("power.N -- GND", "power.N -- GND\n        motor: BenchSupply\n        motor.P -- plug.P4\n        motor.N -- GND"),
            ("shine for 200ms {", "shine for 200ms {\n    set motor.volts 24V"),
        ],
        defines: &[],
    };
    let (d, a) = single(&FUSED, "supply motor reversed");
    assert!(a.findings.iter().all(|f| f.code != "R003"), "{}", tell(&[&a]));
    // The wires are open for a moment before they are right.
    let (_, between) = extremes(&d, &a, "VMOT", 0.5..1.9);
    let (_, right) = extremes(&d, &a, "VMOT", 2.1..3.0);
    assert!(between < 0.1 && (right - 24.0).abs() < 0.5, "{between} V, then {right} V");
}

fn pin_net<'d>(d: &'d Design, part: &str, pin: &str) -> &'d str {
    let p = d.part_by_path(part).unwrap();
    &d.nets[d.parts[p].pins[d.def(p).pin(pin).unwrap()].unwrap()].name
}

/// Of the voltage of a net from the beginning of the attack on, in volt seconds.
fn integral(d: &Design, a: &AttackResult, net: &str, until: f64) -> f64 {
    let id = d.net_by_name(net).unwrap_or_else(|| panic!("{net}"));
    let w = a.waves.iter().find(|w| w.net == id).unwrap_or_else(|| panic!("no wave of {net}"));
    let within = w.points.windows(2).filter(|p| p[0].0 >= 0.0 && p[1].0 <= until);
    within.map(|p| (p[1].0 - p[0].0) * (p[0].1 + p[1].1) / 2.0).sum()
}

/// The clamp leaves a few volts of eight thousand.
#[test]
fn a_spark_into_a_clamp() {
    let clamped = Case { changes: &[("rrx: Res(4.7k)", "rrx: Res(470)"), ("rbleed: Res(3.3k)", "rbleed: Res(330)")], ..Case::healthy() };
    let (d, a) = single(&clamped, "esd +8kV on link.P3 at rest");
    assert!(a.findings.iter().all(|f| !f.is_error()), "{}", tell(&[&a]));
    let (_, high) = extremes(&d, &a, "link.P3", 0.0..5e-6);
    // In breakdown the diode has 0.1 ohm, and there are 24 A.
    let model = ".model tvs D(IS=1.74e-11 N=1.36 RS=0.101 CJO=500p M=0 BV=6.7 IBV=1m)";
    let Some(there) = spice("clamp", &spark(8e3, "Dtvs 0 contact tvs", model)) else { return };
    assert_near("voltage at the clamp, V", high, there["volts"], 0.1);
}

/// The terminal feeds the device through its input when the supply is gone. Only without
/// any cable the voltage falls all the way, here to 8 % of 3.3 V.
#[test]
fn a_supply_that_falls_to_any_level() {
    const LONG: &str = "power-loss host at rest for 1s";
    const DEEP: &str = "power-loss all cables out at rest until V3V3 is at 264mV";
    const BOUNCE: &str = "supply host bounces while it is plugged in";
    let (p, d) = Case::healthy().compile();
    let r = attack(&p, &d, &[LONG, DEEP, BOUNCE]);
    assert!(bad(&r).is_empty(), "{}", tell(&bad(&r)));
    let lowest = |name: &str| extremes(&d, r.attacks.iter().find(|a| a.name == name).unwrap(), "V3V3", 0.0..f64::INFINITY).0;
    assert!((0.9..1.1).contains(&lowest(LONG)), "{}", lowest(LONG));
    assert_near("lowest supply, V", lowest(DEEP), 0.264, 0.1);
    assert!(lowest(BOUNCE) < 0.8, "{}", lowest(BOUNCE));
}

/// 3.3 V through 40 ohm of the driver, the resistor and the wire.
#[test]
fn a_short_circuit() {
    let case = Case { changes: &[("rtx: Res(2.2k)", "rtx: Res(22)")], ..Case::healthy() };
    let (_, a) = single(&case, "miswire link.P2 to GND for good");
    assert_near("current, A", value(&a, "mcu.PD5", "driven current"), 3.3 / 62.1, 0.03);
}

/// 5 V through 470 ohm into the protection of a chip without supply, whose own
/// consumption holds the supply down: what the resistor lets through at the most.
#[test]
fn a_voltage_at_an_input_without_supply() {
    let (_, a) = single(&BARE, "miswire link.P3 to VBUS (5V) without supply");
    let amps = value(&a, "mcu.PD6", "current through the protection");
    assert!(amps > 4e-3 && amps < (5.0 - 0.65) / 472.0, "{amps}");
}

const REVERSED: Case =
    Case { hardware: LAMP, changes: &[("plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN", "plug.P2 -- VIN")], defines: &[] };

/// The protection of the enable pin takes all the current the supply gives. The
/// regulator has a diode from output to input, so its output follows.
#[test]
fn a_reversed_supply() {
    let (d, a) = single(&REVERSED, "supply power reversed");
    let netlist = "* reversed supply at a regulator\n\
         Vsupply in 0 PWL(0 0 1u -5)\n\
         Rsupply in vin 0.05\n\
         Cin vin 0 1u\n\
         Vsense vin en 0\n\
         Ben en 0 I = V(en) < -0.65 ? (V(en) + 0.65) / 2 : 0\n\
         Dback out vin back\n\
         Ren vin 0 3meg\n\
         Cout out 0 1u\n\
         Rled out led 1k\n\
         Dled led 0 green\n\
         .model back D(IS=1e-12 N=1 RS=0.3)\n\
         .model green D(IS=GREEN)\n\
         .tran 10u 1 0 10u uic\n\
         .control\nrun\n\
         meas tran input min v(vin)\n\
         meas tran amps min i(Vsense)\n\
         meas tran output find v(out) at=0.9\n\
         .endc\n.end\n"
        .replace("IS=GREEN", LED);
    let volts = value(&a, "ldo.VIN", "voltage");
    let amps = value(&a, "ldo.EN", "current through the protection");
    assert_near("by hand, A", amps, (5.0 - 0.65) / 2.05, 0.01);
    let Some(there) = spice("reversed", &netlist) else { return };
    assert_near("input, V", volts, there["input"], 0.02);
    assert_near("current, A", amps, -there["amps"], 0.02);
    let (low, _) = extremes(&d, &a, "V3V3", 0.0..0.95);
    assert_near("output, V", low, there["output"], 0.1);
}

/// The same with a cell whose minus comes back through an ohm. That ohm carries the current as well, wherever the cell is turned.
#[test]
fn a_reversed_cell_behind_an_ohm() {
    const CELL: &str = "part Cell {
    class battery
    pin 1 PLUS power-out
    pin 2 MINUS passive
    model { battery b PLUS MINUS v0 5V v20 5V v40 5V v60 5V v80 5V v100 5V ohms 0.3ohm coulombs 1e6 charge 1 }
    footprint \"X\" { pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm }
    body 1mm x 1mm x 1mm
}

device Lamp {";
    const CHANGES: &[(&str, &str)] = &[
        ("device Lamp {", CELL),
        (
            "    plug: Header4\n    plug.P1 -- GND\n",
            "    net NEG\n    cell: Cell\n    cell.MINUS -- NEG\n    NEG -- rback: Res(1ohm) -- GND\n",
        ),
        ("    plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN\n", "    cell.PLUS -- VIN\n"),
        ("    harness {\n", ""),
        ("        power: BenchSupply\n        power.P -- plug.P2\n        power.N -- GND\n", ""),
        ("    }\n\n    board", "\n    board"),
    ];
    let (_, a) = single(&Case { hardware: LAMP, changes: CHANGES, defines: &[] }, "supply cell reversed");
    // Two ohm in the protection, and metal on metal four times.
    let amps = (5.0 - 0.65) / (0.3 + 1.0 + 2.0 + 0.04);
    assert_near("current, A", value(&a, "ldo.EN", "current through the protection"), amps, 0.02);
    assert_near("input, V", value(&a, "ldo.VIN", "voltage"), -0.65 - 2.0 * amps, 0.02);
}

/// Parameters of the green light, `led/indicator`.
const LED: &str = "IS=2.935e-10 N=6.0058 RS=14.682";

/// The diode at the input charges the capacitor at every crest, and the lamp empties
/// it between them. The capacitor that the regulator asks for has 1 uF, of which 71 %
/// are left at 4.57 V: half is at 7.15 V.
#[test]
fn ripple_at_a_regulator() {
    let case = Case { hardware: LAMP, changes: &[], defines: &[] };
    let (d, a) = single(&case, "supply power with ripple of 10kHz");
    let (low, high) = extremes(&d, &a, "VIN", 0.05..0.19);
    let netlist = "* ripple behind a diode\n\
         Vsupply in 0 SIN(5 0.25 10k)\n\
         Rsupply in a 22.05\n\
         Din a vin small\n\
         Cin vin 0 0.71u\n\
         Vldo out 0 3.3\n\
         Rled out led 1k\n\
         Dled led 0 green\n\
         Fload vin 0 Vldo -1\n\
         Iquiet vin 0 55u\n\
         Ren vin 0 3meg\n\
         .model small D(IS=1.06e-8 N=1.997 RS=1.076 CJO=0.78p)\n\
         .model green D(IS=GREEN)\n\
         .tran 0.2u 20m 10m 0.2u\n\
         .control\nrun\n\
         meas tran low min v(vin)\n\
         meas tran high max v(vin)\n\
         .endc\n.end\n"
        .replace("IS=GREEN", LED);
    let Some(there) = spice("ripple", &netlist) else { return };
    assert_near("crest, V", high, there["high"], 0.02);
    assert_near("ripple, V", high - low, there["high"] - there["low"], 0.1);
}

/// Whoever does what the finding says is rid of it.
#[test]
fn advice_that_helps() {
    const WRONG: &str = "miswire link.P3 to VBUS (5V) without supply";
    let of = |ohms: &str| {
        let ohms = Box::leak(format!("rrx: Res({ohms})").into_boxed_str());
        let changes: &[(&str, &str)] = Box::leak(Box::new([("link.P3 -- trx: Smf5v0a -- GND", ""), ("rrx: Res(4.7k)", ohms)]));
        let mut r = Case { hardware: HEALTHY, changes, defines: &[] }.attacked(&[WRONG]);
        r.attacks.remove(0).findings.into_iter().find(|f| f.code == "R003").and_then(|f| f.help)
    };
    let help = of("470").expect("470 ohm are too little");
    // 4.35 V minus what is left on the supply, over 80 % of 4 mA.
    assert_eq!(help, "raise rrx from 470Ω to 1.2kΩ or more: it limits what link.P3 drives into mcu.PD6");
    assert_eq!(of("1.2k"), None);
}

/// A ceramic capacitor of the design for a netlist, with its charge and its series resistance.
fn ceramic(d: &Design, part: &str, net: &str) -> String {
    let p = d.part_by_path(part).unwrap_or_else(|| panic!("{part}"));
    let of = |name: &str| d.parts[p].elements.iter().find_map(|e| e.params.get(name).copied()).unwrap();
    let (farads, esr, half, floor) = (of("farads"), of("esr"), of("v_half"), of("floor"));
    let (v, bent) = (format!("(v({net})-v({part}))"), (1.0 - floor) * half);
    format!("C{part} {net} {part} Q='{farads:e}*({floor}*{v}+{bent}*atan({v}/{half}))'\nR{part} {part} 0 {esr}\n")
}

/// A cable has 1 uH. The ceramic capacitor behind it, 10 uF, is so large that the regulator takes
/// next to nothing meanwhile, and it swings to more than
/// twice the supply, since it loses half of its capacitance at 5 V. Application note 88 of
/// Linear Technology measured the same: 57 V with 1 uH and 10 uF at a supply of 24 V.
#[test]
fn a_plug_under_voltage() {
    const BARE: Case = Case {
        hardware: LAMP,
        changes: &[("plug.P2 -- rin: Res(22) -- din: Diode4148 -- VIN", "plug.P2 -- VIN\n    VIN -- cbulk: Cap(10uF) -- GND")],
        defines: &[],
    };
    let (d, a) = single(&BARE, "supply power plugged in under voltage");
    let volts = value(&a, "ldo.VIN", "voltage");
    // No datasheet says what some microseconds do, and boards for 5 V are built like this.
    assert!(a.verdict <= Verdict::Recovered, "{}", tell(&[&a]));
    assert!(a.findings.iter().all(|f| f.severity <= Severity::Warning), "{}", tell(&[&a]));
    let (_, high) = extremes(&d, &a, "VIN", 0.99..1.1);
    assert_near("as the finding says, V", high, volts, 0.05);
    // What draws from it sleeps below half a volt, and yet by the next morning the capacitors are empty.
    let (rest, _) = extremes(&d, &a, "VIN", 0.995..1.0);
    assert!(rest.abs() < 1e-3, "{rest}");
    let near = d.parts.iter().find(|p| p.path != "cbulk" && on_supply(&d, p)).expect("the regulator needs a capacitor");
    // The regulator fills 1 uF to 3.3 V within its soft start of 20 us, from 1 V on.
    let netlist = format!(
        "* cable, capacitor and nothing that damps\n\
         Vsupply in 0 PWL(0 {rest} 1n {rest} 1.01n 5)\n\
         Rsupply in a 0.06\n\
         Lcable a vin 1u\n\
         {}{}\
         Ildo vin 0 PWL(0 0 2.1u 0 2.2u 0.165)\n\
         .tran 5n 15u 0 5n\n\
         .control\nrun\n\
         meas tran high max v(vin)\n\
         .endc\n.end\n",
        ceramic(&d, "cbulk", "vin"),
        ceramic(&d, &near.path, "vin"),
    );
    let Some(there) = spice("hot-plug", &netlist) else { return };
    // The solver damps the swing a little: with a hundredth of its tolerance they agree within 5 %.
    assert_near("crest, V", volts, there["high"], 0.06);
}

/// Whether a part is a capacitor from `VIN` to ground.
fn on_supply(d: &Design, p: &nihilo_ir::Part) -> bool {
    let ends = [d.net_by_name("VIN"), Some(d.ground)];
    p.elements.iter().any(|e| e.kind == nihilo_ir::ElementKind::Capacitor) && ends.iter().all(|n| p.pins.contains(n))
}
