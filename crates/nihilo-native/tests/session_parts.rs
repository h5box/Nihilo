//! What parts of the registry do in a real circuit that others of their kind do not.

mod fake;

use nihilo_ir::Fidelity;
use nihilo_native::{RunOptions, Session, SessionOptions, findings, run_scenario};

const SWITCHED_OFF: &str = r#"
use power/ap2112k, passive, world/bench-supply
device Off {
    net VIN 5V
    net VOUT 3.3V
    net EN
    net GND ground
    reg: Ap2112k33
    reg.VIN -- VIN
    reg.GND -- GND
    reg.EN -- EN
    reg.VOUT -- VOUT
    VOUT -- load: Res(47k) -- GND
    VOUT -- c: Cap(10uF, 10V) -- GND
    harness {
        s: BenchSupply
        s.P -- VIN
        s.N -- GND
        en: BenchSupply
        en.P -- EN
        en.N -- GND
    }
}
scenario off for 30ms {
    at 20ms set en.volts 0V
    expect volts VOUT 3.2V..3.4V from 10ms to 20ms
    // 60 ohm and less than 10 uF: a hundredth is left after 3 ms, not after 2 s.
    expect volts VOUT ..50mV from 23ms
}
scenario unplugged for 60ms {
    at 20ms set s.volts 0V
    at 21ms set en.volts 0V
    // What the diode from output to input leaves of it.
    expect volts VOUT 0.2V.. from 25ms to 26ms
}
"#;

const HALF_ON: &str = r#"
use transistor/ao3400a, passive, world/bench-supply
device Half {
    net V 3.3V
    net G
    net D
    net GND ground
    V -- a: Res(22k) -- G
    G -- b: Res(10k) -- GND
    V -- r: Res(1k) -- D
    q: Ao3400a
    q.G -- G
    q.D -- D
    q.S -- GND
    harness { s: BenchSupply
        s.P -- V
        s.N -- GND }
}
scenario off for 100ms { at 0ms set s.volts 3.3V
 expect volts D 3V.. from 50ms }
"#;

fn findings_of(device: &str) -> Vec<String> {
    let p = fake::project(device);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let run = |sc| run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    findings(&d, &d.scenarios.iter().map(run).collect::<Vec<_>>()).0.into_iter().map(|x| format!("{}: {}", x.code, x.message)).collect()
}

const PLUGGED: &str = r#"
use power/usb-c-3v3, passive, test/cable
device Plugged {
    net VBUS 5V
    net V3V3 3.3V
    net GND ground
    usb: UsbPower
    usb.vbus -- VBUS
    usb.v3v3 -- V3V3
    usb.gnd -- GND
    V3V3 -- load: Res(1k) -- GND
    harness { c: LiveCable
        c.VBUS -- VBUS
        c.GND -- GND }
}
// The most that a source may give without a load.
scenario plug for 3ms { at 0ms set c.volts 0V
    at 1ms set c.volts 5.5V }
"#;

/// The regulator behind a USB socket stands 6.5 V. The inductance of the cable and 4.7 uF
/// alone make 7.4 V of 5.5 V. ngspice has 6.27 V with what damps them.
#[test]
fn a_cable_that_is_live_already() {
    let p = fake::project(PLUGGED);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let sc = &d.scenarios[0];
    let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    let highest = r.nodes[0].pins.iter().find(|s| d.pin_path(s.pin) == "usb.ldo.EN").unwrap().max_volts;
    assert!((6.15..6.4).contains(&highest), "{highest} V");
    assert!(findings(&d, &[r]).0.is_empty());
}

/// A regulator that is switched off empties its capacitors; one that loses its supply does not.
#[test]
fn a_regulator_switched_off() {
    assert_eq!(findings_of(SWITCHED_OFF), [""; 0]);
}

/// A supply that is lower for 100 ns was lower: only what lasts less than 10 ps is the charge of a track.
/// Behind 50 mohm the regulator has its 1 uF, 0.86 uF of it left at 5 V: 3 V + 2 V exp(-100 ns / 43 ns) = 3.195 V.
#[test]
fn a_supply_that_sags_for_a_moment() {
    let from = SWITCHED_OFF.find("scenario off").unwrap();
    let source = format!(
        "{}scenario sags for 20ms {{ at 0ms set en.volts 5V\n at 10ms pulse s.volts 3V for 100ns\n expect volts VIN 4V.. from 5ms }}",
        &SWITCHED_OFF[..from]
    );
    let p = fake::project(&source);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let r = fake::run(&image, &d, "sags");
    assert!(!r.checks[0].passed && r.checks[0].measured.starts_with("3.19"), "{:?}", r.checks);
}

/// 1.03 V at the gate: off with the threshold of the model, on with a lower one.
#[test]
fn a_gate_between_on_and_off() {
    let found = findings_of(HALF_ON);
    assert!(found.len() == 1 && found[0].starts_with("S002") && found[0].contains("the gate rests at 1.03 V"), "{found:?}");
}

/// Whoever opens a contact in a scenario wants to see what follows: that is a warning, and no reason to fail. The same gate
/// behind a contact that nobody has touched is an error.
#[test]
fn a_wire_that_the_scenario_opens() {
    let found = |volts: &str, story: &str| {
        let device = HALF_ON.replace("world/bench-supply", "world/bench-supply, world/bench-touch");
        let device = device.replace("harness {", "harness { w: Source\n w.P -- G\n w.N -- GND\n");
        let p = fake::project(
            &device
                .replace("at 0ms", &format!("at 0ms set w.volts {volts}\n {story}\n at 0ms"))
                .replace("expect volts D 3V.. from 50ms", ""),
        );
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let run = |sc| run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &d.scenarios.iter().map(run).collect::<Vec<_>>()).0
    };
    assert_eq!(found("0V", "").len(), 0);
    let cut = found("0V", "at 40ms set w.plugged 0");
    assert!(cut.len() == 1 && cut[0].code == "S002" && !cut[0].is_error(), "{cut:?}");
    assert!(cut[0].message.ends_with("; the scenario has opened `w.plugged` in front of it before"), "{cut:?}");
    // It opens too late to be the reason, or is closed again.
    for story in ["at 90ms set w.plugged 0", "at 1ms set w.plugged 0\n at 2ms set w.plugged 1"] {
        let whole = found("1.03V", story);
        assert!(whole.len() == 1 && whole[0].is_error(), "{story}: {whole:?}");
    }
}

/// A computer finds a voltage on its cable that the device has from a signal, not from a supply.
#[test]
fn what_feeds_the_cable() {
    let device = GATED.replace("world/bench-supply", "world/bench-supply, world/usb-host").replace("at 0ms set sensor.volts VOLTS", "");
    let device = device.replace("sensor: BenchSupply\n        sensor.P -- VS\n        sensor.N -- GND", "");
    let device = device.replace("harness {", "harness { pc: UsbHost\n pc.VBUS -- VS\n pc.GND -- GND");
    let p = fake::project(&device);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let run = |sc| run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    let found = findings(&d, &d.scenarios.iter().map(run).collect::<Vec<_>>()).0;
    let fed = found.iter().find(|x| x.code == "S002").unwrap();
    assert!(fed.message.contains("feeds VBUS from behind"), "{fed:?}");
    let help = fed.help.as_deref().unwrap();
    assert!(help.contains("uA from SDA through the protection of env.SDA"), "{help}");
}

const GATED: &str = r#"
use sensor/sht40, passive, world/bench-supply
device Gated {
    net V 3.3V
    net VS 3.3V
    net SDA
    net SCL
    net GND ground
    V -- a: Res(1k) -- SDA
    V -- b: Res(1k) -- SCL
    env: Sht40
    env.VDD -- VS
    env.VSS -- GND
    env.SDA -- SDA
    env.SCL -- SCL
    VS -- c: Cap(100nF, 16V) -- GND
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
        sensor: BenchSupply
        sensor.P -- VS
        sensor.N -- GND
    }
}
scenario off for 300ms {
    at 0ms set s.volts 3.3V
    at 0ms set sensor.volts VOLTS
}
"#;

/// The supply of a sensor is switched off, that of the pull-ups on its bus is not: (3.3 V - 0.6 V) / 1 kohm.
#[test]
fn a_sensor_fed_by_its_bus() {
    let found = findings_of(&GATED.replace("VOLTS", "0V"));
    assert!(found.len() == 2 && found.iter().all(|f| f.starts_with("S016")), "{found:?}");
    let amps: f64 = found[0].split("mA").next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
    assert!((2.5..3.0).contains(&amps), "{found:?}");
    assert_eq!(findings_of(&GATED.replace("VOLTS", "3.3V")), [""; 0]);
}

const PRESSED: &str = r#"
use mcu/ch32v003, passive, switch/ts1187a, crystal/smd3225, world/bench-supply
device Pressed {
    net V 3.3V
    net BTN
    net GND ground
    mcu: Ch32v003
    mcu.VDD -- V
    mcu.VSS -- GND
    mcu.in(button) -- BTN
    sw: Button
    sw.A -- BTN
    sw.B -- GND
    // more
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
    }
}
scenario runs for 50ms {
    at 0ms set s.volts 3.3V
    at 20ms press sw for 10ms
}
"#;
const READS: &str = r#"
#include "board.h"
#include "hal.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_BUTTON, MODE);
    for (;;)
        hal_pin_read(BOARD_BUTTON);
}
"#;

/// A button to ground needs something that holds its net while nobody presses it.
#[test]
fn a_button_that_floats() {
    let found = |more: &str, mode: &str| {
        let mut p = fake::project(&PRESSED.replace("// more", more));
        p.manifest.device.firmware = vec!["main.c".into()];
        p.overlay.insert("main.c".into(), READS.replace("MODE", mode));
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r]).0.into_iter().map(|x| format!("{}: {}", x.code, x.message)).collect::<Vec<_>>()
    };
    let bare = found("", "HAL_IN");
    assert!(bare.len() == 1 && bare[0].starts_with("S017: nothing has held the level of BTN at mcu."), "{bare:?}");
    assert_eq!(found("", "HAL_IN_PULLUP"), [""; 0]);
    assert_eq!(found("V -- up: Res(10k) -- BTN", "HAL_IN"), [""; 0]);
    // A resistor that leads to nothing holds nothing.
    assert_eq!(found("net FAR\n    FAR -- up: Res(10k) -- BTN", "HAL_IN").len(), 1);
    // The oscillator of the chip holds both ends of its crystal.
    assert_eq!(found("net FAR\n    y: Crystal8M\n    y.X1 -- BTN\n    y.X2 -- FAR\n    y.CASE -- GND", "HAL_IN"), [""; 0]);
}

/// The first promise that breaks says that the firmware drives a pin without a wire; a pin that is kept low because nobody
/// uses it is no news.
#[test]
fn an_output_that_leads_nowhere() {
    let source = PRESSED.replace("mcu.in(button) -- BTN", "mcu.out(lamp) -- BTN\n    mcu.out(spare) -- x: Res(1k) -- GND");
    let source = source.replace("at 20ms press sw for 10ms", "expect volts BTN 3V..3.4V from 40ms\n    expect volts V 1V..2V from 40ms");
    let mut p = fake::project(&source);
    p.manifest.device.firmware = vec!["main.c".into()];
    let main = r#"
#include "hal.h"
int main(void) {
    hal_init();
    hal_pin_mode(HAL_PC3, HAL_OUT);
    hal_pin_write(HAL_PC3, true);
    hal_pin_mode(HAL_PC4, HAL_OUT);
    hal_pin_write(HAL_PC4, false);
    for (;;)
        hal_sleep_ms(1);
}
"#;
    p.overlay.insert("main.c".into(), main.into());
    let d = fake::compile(&p);
    let mcu = d.part_by_path("mcu").unwrap();
    for name in ["PC3", "PC4"] {
        let pin = d.def(mcu).pins.iter().position(|x| x.name == name).unwrap();
        assert_eq!(d.parts[mcu].pins[pin], None, "{name} was to be free");
    }
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let sc = &d.scenarios[0];
    let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    let broken: Vec<String> = findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S001").map(|x| x.message).collect();
    let nowhere: Vec<bool> = broken.iter().map(|m| m.ends_with("; the firmware drives mcu.PC3, which leads nowhere")).collect();
    assert_eq!(nowhere, [true, false], "{broken:?}");
}

/// 12 V through 22 ohm for half a second: a program that hangs would leave that on.
#[test]
fn a_heater_without_a_watchdog() {
    let source = PRESSED
        .replace("switch/ts1187a", "transistor/ao3400a")
        .replace("mcu.in(button) -- BTN", "mcu.out(heat) -- BTN")
        .replace("    sw: Button\n    sw.A -- BTN\n    sw.B -- GND\n", "    q: Ao3400a\n    q.G -- BTN\n    q.S -- GND\n    q.D -- HOT\n")
        .replace("net BTN\n", "net BTN\n    net HOT\n    net P12 12V\n    P12 -- heater: Res(22ohm) -- HOT\n")
        .replace("harness {\n", "harness {\n        big: BenchSupply\n        big.P -- P12\n        big.N -- GND\n")
        .replace("s.volts 3.3V\n", "s.volts 3.3V\n    at 0ms set big.volts 12V\n")
        .replace("for 50ms", "for 1s")
        .replace("    at 20ms press sw for 10ms\n", "");
    let found_in = |source: &str, start: &str, amps: bool| {
        let mut p = fake::project(source);
        p.manifest.device.firmware = vec!["main.c".into()];
        let main = format!(
            "#include \"board.h\"\n#include \"hal.h\"\nint main(void) {{\nhal_init();\n{start}\nhal_pin_mode(BOARD_HEAT, HAL_OUT);\nhal_pin_write(BOARD_HEAT, {amps});\nfor (;;) {{\nhal_sleep_ms(5);\nhal_watchdog_feed();\n}}\n}}\n"
        );
        p.overlay.insert("main.c".into(), main);
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r]).0.into_iter().map(|x| format!("{}: {}", x.code, x.message)).filter(|x| x.starts_with("S018")).collect::<Vec<_>>()
    };
    let found = |start: &str, amps: bool| found_in(&source, start, amps);
    let bare = found("", true);
    assert!(bare.len() == 1 && bare[0].starts_with("S018: no watchdog runs, and `q` switches 53"), "{bare:?}");
    assert_eq!(found("hal_watchdog_start(100);", true), [""; 0]);
    // As long as nothing gets warm there is nothing to end.
    assert_eq!(found("", false), [""; 0]);
    // 120 mA heat nothing. With a diode across the load they pull a coil: a valve, and water runs until somebody comes.
    let small = source.replace("Res(22ohm)", "Res(100ohm)");
    assert_eq!(found_in(&small, "", true), [""; 0]);
    let valve = small.replace("transistor/ao3400a", "transistor/ao3400a, diode/schottky");
    let valve = valve.replace("    q: Ao3400a\n", "    q: Ao3400a\n    HOT -- off: Schottky(1A, volts: 40V) -- P12\n");
    let bare = found_in(&valve, "", true);
    assert!(bare.len() == 1 && bare[0].starts_with("S018: no watchdog runs, and `q` switches 1"), "{bare:?}");
    assert!(bare[0].contains(" through a coil: it goes on"), "{bare:?}");
    assert_eq!(found_in(&valve, "", false), [""; 0]);
}

/// A chip on the minus of a cell: its limits count from its own ground.
#[test]
fn a_chip_with_a_ground_of_its_own() {
    let source = "use comms/rs485, world/bench-supply
device Floats {
    net TOP 3.3V
    net CELLN
    net GND ground
    u: Sn65hvd75
    u.VCC -- TOP
    u.GND -- CELLN
    u.RE -- CELLN
    u.DE -- CELLN
    u.D -- CELLN
    harness {
        cell: BenchSupply
        cell.P -- GND
        cell.N -- CELLN
        s: BenchSupply
        s.P -- TOP
        s.N -- GND
    }
}
scenario runs for 20ms { }
";
    let p = fake::project(source);
    let mut d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let mut found = |cell: f64, top: f64| {
        let set = |part: &str, value: f64| nihilo_ir::Step {
            at: 0.0,
            node: None,
            action: nihilo_ir::Action::Set { part: d.part_by_path(part).unwrap(), stimulus: "volts".into(), value, over: 1e-3 },
        };
        d.scenarios[0].steps = vec![set("cell", cell), set("s", top)];
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S003").map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(found(3.3, 0.0), [""; 0]);
    // No capacitor beside the chip and supplies that take a millisecond: a jump would lift the ground of the
    // chip through what lies between its pins. As it is that ground goes from 0 V down to -3.3 V, and of the
    // 15.3 V that there are in the end the extremes of both nets prove 12 V - 0 V.
    let more = found(3.3, 12.0);
    assert!(more.iter().any(|m| m.contains("u.VCC: voltage of 12V") && m.contains("the limit is 5V")), "{more:?}");
}

/// Of three sources around it a device draws from one: the others feed a neighbour, and an input that is measured.
#[test]
fn the_current_of_the_device_alone() {
    let source = "use passive, fuse/ptc-1210, world/bench-supply, world/bench-load
device Draws {
    net IN
    net V 5V
    net SENSE
    net HALF
    net GND ground
    IN -- @INLET -- V
    V -- load: Res(1k) -- GND
    SENSE -- upper: Res(1k) -- HALF -- lower: Res(1k) -- GND
    harness {
        s: BenchSupply
        s.P -- IN
        s.N -- GND
        neighbour: BenchSupply
        neighbour.P -- other.P
        neighbour.N -- GND
        other: BenchLoad
        other.N -- GND
        cell: BenchSupply
        cell.P -- SENSE
        cell.N -- GND
    }
}
scenario runs for 100ms {
    at 0ms { set s.volts 5V; set neighbour.volts 5V; set cell.volts 4V; set other.amps 22mA }
}
";
    let drawn = |source: &str| {
        let p = fake::project(source);
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap().nodes[0].supply.avg_amps
    };
    // 5 V at 1 kohm behind a fuse or a coil, and nothing of the 24 mA beside that.
    for inlet in ["f: Ptc1210", "r: Res(2.2ohm)"] {
        let amps = drawn(&source.replace("@INLET", inlet));
        assert!((amps - 5e-3).abs() < 0.1e-3, "{inlet}: {amps}");
    }
    // Where no source reaches a supply of the board nobody can tell them apart.
    let amps = drawn(&source.replace("@INLET", "r: Res(2.2ohm)").replace("s.P -- IN", "s.P -- HALF"));
    assert!(amps > 22e-3, "{amps}");
}

/// 100 ohm and 56 uF from 3.3 V. A window that opens after 5.55 ms sees nothing of what was before, however long the step
/// of the solver is in which it opens.
#[test]
fn a_window_opens_within_a_step() {
    let source = "use passive, capacitor/hybrid, world/bench-supply
device Bulk {
    net VIN 3.3V
    net TOP 3.3V
    net GND ground
    VIN -- r: Res(100ohm) -- TOP
    TOP -- c: Hybrid(56uF) -- GND
    harness {
        s: BenchSupply
        s.P -- VIN
        s.N -- GND
    }
}
scenario fills for 60ms {
    at 0s set s.volts 3.3V
    expect volts TOP 0V..1V from 5.55ms to 5.65ms
    expect volts TOP 0V..1V from 10ms to 10.1ms
}
";
    let p = fake::project(source);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let sc = &d.scenarios[0];
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
        for (c, from) in r.checks.iter().zip([5.55e-3, 10e-3]) {
            let (low, high) = c.measured.split_once("V..").unwrap();
            let seen = [low, high.trim_end_matches('V')].map(|v| v.parse::<f64>().unwrap());
            let formula = [from, from + 0.1e-3].map(|t: f64| 3.3 * (1.0 - (-t / 5.6e-3).exp()));
            assert!(seen.iter().zip(formula).all(|(a, b)| (a - b).abs() < 5e-3), "{fidelity:?}: {seen:?}, not {formula:?}");
        }
    }
}
