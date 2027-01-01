//! What parts of the registry do in a real circuit that others of their kind do not.

mod fake;

use nihilo_ir::Fidelity;
use nihilo_lang::Package;
use nihilo_native::{Injection, RunOptions, Session, SessionOptions, findings, run_scenario};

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
use crystal/smd3225, crystal/yxc-3225, mcu/ch32v003, passive, switch/ts1187a, transistor/bipolar, world/bench-supply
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

const SLEEPS: &str = r#"
#include "board.h"
#include "hal.h"
#include "hal_sleep.h"
int main(void) {
    hal_init();
    static const hal_pin all[] = {HAL_PA1, HAL_PA2, HAL_PC0, HAL_PC1, HAL_PC2, HAL_PC3, HAL_PC4, HAL_PC5, HAL_PC6,
                                  HAL_PC7, HAL_PD0, HAL_PD2, HAL_PD3, HAL_PD4, HAL_PD5, HAL_PD6};
    for (int i = 0; i < 16; i++)
        hal_pin_mode(all[i], HAL_IN_PULLDOWN);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    OTHER;
    hal_sleep_deep(5000);
    for (;;)
        ;
}
"#;

/// The datasheet of the CH32V003 promises 9 uA in standby. The project ch32fun writes of the real chip: "Floating input pin
/// will cause 100uA standby current."
#[test]
fn an_input_that_hangs_while_the_chip_sleeps() {
    let run = |more: &str, other: &str, amps: &str| {
        let promise = format!("expect current mcu {amps} from 50ms");
        let source = PRESSED.replace("// more", more).replace("at 20ms press sw for 10ms", &promise);
        let source = source.replace("runs for 50ms", "runs for 150ms");
        let mut p = fake::project(&source);
        p.manifest.device.firmware = vec!["main.c".into()];
        p.overlay.insert("main.c".into(), SLEEPS.replace("OTHER", other));
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r])
            .0
            .into_iter()
            .filter(|x| !matches!(x.code.as_str(), "S006" | "S017"))
            .map(|x| format!("{}: {}", x.code, x.message))
            .collect::<Vec<_>>()
    };
    // What the datasheet lets the pins leak comes on top, 3 uA at that of the button.
    let calm = |more: &str, other: &str| assert_eq!(run(more, other, "9uA..15uA"), [""; 0], "{more} {other}");
    let hangs = |more: &str, other: &str, what: &str| {
        let found = run(more, other, "100uA..106uA");
        let text = format!("S031: mcu.{what} between the levels while the chip is in deep sleep in `runs`");
        assert!(found.len() == 1 && found[0].starts_with(&text), "{more} {other}: {found:?}");
    };
    // Every pin has its pull, or its input is off, or it drives.
    calm("", "");
    calm("", "hal_pin_mode(HAL_PC4, HAL_ANALOG)");
    calm("", "hal_pin_mode(HAL_PC4, HAL_OUT)");
    // Without a wire, or with one that leads to nothing.
    hangs("", "hal_pin_mode(HAL_PC4, HAL_IN)", "PC4 hangs");
    let free = |more: &str| format!("mcu.PC4 -- FREE\n    net FREE\n    {more}");
    hangs(
        &free("net FAR\n    FREE -- r: Res(10k) -- FAR"),
        "hal_pin_mode(HAL_PC4, HAL_IN); hal_pin_mode(HAL_PC3, HAL_IN)",
        "PC3, mcu.PC4 hang",
    );
    // 1 Mohm holds it, two of them hold it in the middle.
    calm(&free("V -- up: Res(1M) -- FREE"), "hal_pin_mode(HAL_PC4, HAL_IN)");
    hangs(&free("V -- up: Res(1M) -- FREE\n    FREE -- down: Res(1M) -- GND"), "hal_pin_mode(HAL_PC4, HAL_IN)", "PC4 hangs");
    // Between a crystal that rests and its capacitors nothing holds a level.
    hangs(&free("xtal: Crystal3225(8MHz)\n    xtal.X1 -- FREE\n    xtal.GND -- GND"), "hal_pin_mode(HAL_PC4, HAL_IN)", "PC4 hangs");
    // Whether a bipolar transistor holds it is not asked.
    let silent = |more: &str| run(more, "hal_pin_mode(HAL_PC4, HAL_IN)", "9uA..15uA");
    assert_eq!(silent(&free("q: Mmbt3904\n    q.C -- FREE\n    q.B -- GND\n    q.E -- GND")), [""; 0]);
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

/// A chip that stands on two grounds: what is at a side counts from the ground of that side, and nothing leads from one to the other.
#[test]
fn a_chip_between_two_grounds() {
    let source = "use test/two-grounds, world/bench-supply
device Apart {
    net V 5V
    net GND ground
    net FAR
    net TOP
    net OUT
    u: Isolates
    u.VCC1 -- V
    u.GND1 -- GND
    u.VCC2 -- TOP
    u.GND2 -- FAR
    u.OUT2 -- OUT
    harness {
        near: BenchSupply
        near.P -- V
        near.N -- GND
        lift: BenchSupply
        lift.P -- FAR
        lift.N -- GND
        far: BenchSupply
        far.P -- TOP
        far.N -- FAR
    }
}
scenario runs for 20ms { }
";
    let p = fake::project(source);
    let mut d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let mut run = |lift: f64, far: f64| {
        let set = |part: &str, value: f64| nihilo_ir::Step {
            at: 0.0,
            node: None,
            action: nihilo_ir::Action::Set { part: d.part_by_path(part).unwrap(), stimulus: "volts".into(), value, over: 1e-3 },
        };
        d.scenarios[0].steps = vec![set("near", 5.0), set("lift", lift), set("far", far)];
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let out = d.nets.iter().position(|n| n.name == "OUT").unwrap();
        let volts = r.nodes[0].nets[out].final_volts;
        // What the far side takes goes back to its own supply, and none of it through the one that lifts its ground.
        let of = |part: &str| r.nodes[0].parts[d.part_by_path(part).unwrap()].avg_amps;
        assert!(
            (0.028..0.031).contains(&of("far")) && of("lift").abs() < 1e-4 && of("near").abs() < 1e-4,
            "{} {} {}",
            of("far"),
            of("lift"),
            of("near")
        );
        (volts, findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S003").map(|x| x.message).collect::<Vec<_>>())
    };
    let (volts, told) = run(25.0, 5.0);
    assert!((volts - 30.0).abs() < 0.01 && told.is_empty(), "{volts} {told:?}");
    let (_, told) = run(5.0, 12.0);
    assert!(told.iter().any(|m| m.contains("u.VCC2: voltage of 12V") && m.contains("the limit is 6V")), "{told:?}");
    assert!(!told.iter().any(|m| m.contains("VCC1")), "{told:?}");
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

/// A leg between 3.3 V and ground whose program lets both transistors overlap by some instructions, or
/// keeps a pause.
#[test]
fn a_leg_that_conducts_as_a_whole() {
    let source = "use mcu/ch32v003, passive, transistor/ao3400a, transistor/ao3401a, world/bench-supply
device Leg {
    net V 3.3V
    net MID
    net GND ground
    mcu: Ch32v003
    mcu.VDD -- V
    mcu.VSS -- GND
    mcu.out(high) -- upper.G
    mcu.out(low) -- lower.G
    upper: Ao3401a
    upper.S -- V
    upper.D -- MID
    lower: Ao3400a
    lower.S -- GND
    lower.D -- MID
    MID -- load: Res(100ohm) -- GND
    V -- c1: Cap(22uF) -- GND
    V -- c2: Cap(22uF) -- GND
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
    }
}
scenario runs for 20ms { at 0ms set s.volts 3.3V }
";
    let found = |up: &str, down: &str| {
        let mut p = fake::project(source);
        p.manifest.device.firmware = vec!["main.c".into()];
        let main = format!(
            "#include \"board.h\"\n#include \"hal.h\"\nint main(void) {{\nhal_init();\nhal_pin_write(BOARD_HIGH, 1);\n\
             hal_pin_mode(BOARD_HIGH, HAL_OUT);\nhal_pin_mode(BOARD_LOW, HAL_OUT);\nfor (;;) {{\n\
             {up}\nhal_delay_us(20);\n{down}\nhal_delay_us(20);\n}}\n}}\n"
        );
        p.overlay.insert("main.c".into(), main);
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S028").map(|x| x.message).collect::<Vec<_>>()
    };
    let [high, low] = ["HIGH", "LOW"].map(|pin| move |on: u8| format!("hal_pin_write(BOARD_{pin}, {on});"));
    // The upper one conducts while its gate is low.
    let pause = "hal_delay_us(2);";
    assert_eq!(found(&(low(0) + pause + &high(0)), &(high(1) + pause + &low(1))), [""; 0]);
    let both = found(&(high(0) + &low(0)), &(low(1) + &high(1)));
    assert!(both.len() == 1 && both[0].starts_with("upper and lower conducted together "), "{both:?}");
    println!("{}", both[0]);
}

/// Two outputs of 40 ohm on one net, or two that let go before the other one drives.
#[test]
fn two_outputs_that_work_against_each_other() {
    let source = "use mcu/ch32v003, passive, world/bench-supply
device Both {
    net V 3.3V
    net LINE
    net GND ground
    mcu: Ch32v003
    mcu.VDD -- V
    mcu.VSS -- GND
    mcu.out(one) -- LINE
    mcu.out(two) -- LINE
    LINE -- load: Res(100kohm) -- GND
    V -- c1: Cap(22uF) -- GND
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
    }
}
scenario runs for 20ms { at 0ms set s.volts 3.3V }
";
    let found = |body: &str| {
        let mut p = fake::project(source);
        p.manifest.device.firmware = vec!["main.c".into()];
        let main = format!(
            "#include \"board.h\"\n#include \"hal.h\"\n#define ONE(on) hal_pin_write(BOARD_ONE, on)\n#define TWO(on) hal_pin_write(BOARD_TWO, on)\n\
             #define MODE(pin, mode) hal_pin_mode(BOARD_##pin, HAL_##mode)\nint main(void) {{\nhal_init();\n{body}\nfor (;;) {{}}\n}}\n"
        );
        p.overlay.insert("main.c".into(), main);
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let line = d.nets.iter().position(|n| n.name == "LINE").unwrap();
        let said = findings(&d, std::slice::from_ref(&r)).0.into_iter().filter(|x| x.code == "S037").map(|x| x.message);
        (r.nodes[0].nets[line].fight, said.collect::<Vec<_>>())
    };
    let start = "ONE(1); TWO(0); MODE(ONE, OUT);";
    // Half the supply between two equal stages, and 3.3 V over both.
    let (fight, said) = found(&format!("{start} MODE(TWO, OUT); hal_delay_us(100); MODE(TWO, IN);"));
    let f = fight.unwrap();
    assert!(f.times == 1 && (100e-6..120e-6).contains(&f.seconds) && f.longest == f.seconds, "{f:?}");
    assert!((f.volts - 1.65).abs() < 0.01 && (f.amps - 3.3 / 80.0).abs() < 0.3e-3, "{f:?}");
    assert!(said.len() == 1 && said[0].contains("drives LINE high") && said[0].contains("41"), "{said:?}");
    println!("{}", said[0]);
    // One that never ends, too.
    let (fight, said) = found(&format!("{start} MODE(TWO, OUT);"));
    let f = fight.unwrap();
    assert!(said.len() == 1 && (f.from + f.seconds - 20e-3).abs() < 1e-9, "{f:?} {said:?}");
    // Short ones add up.
    let often = "for (int i = 0; i < 100; i++) { MODE(TWO, OUT); MODE(TWO, IN); }";
    let (fight, said) = found(&format!("{start} {often}"));
    assert!(fight.unwrap().times == 100 && said.len() == 1, "{fight:?} {said:?}");
    // Both to the same side, open drain, and one after the other.
    for quiet in [
        "ONE(1); TWO(1); MODE(ONE, OUT); MODE(TWO, OUT); hal_delay_us(100);",
        "ONE(1); TWO(0); MODE(ONE, OUT_OPEN_DRAIN); MODE(TWO, OUT); hal_delay_us(100);",
        "ONE(1); TWO(0); MODE(ONE, OUT); hal_delay_us(100); MODE(ONE, IN); MODE(TWO, OUT); hal_delay_us(100);",
    ] {
        assert_eq!(found(quiet), (None, Vec::new()), "{quiet}");
    }
}

/// A bar of 1 mV/V gives 0.55 mV for 500 g of its 3 kg at 3.3 V, and a CS1237 at its gain of 128 tells 27 nV apart. If its
/// package does not say so, the nets are as exact as those of a lamp.
#[test]
fn a_converter_that_does_not_say_how_finely_it_reads() {
    const BAR: &str = "package \"1.0.0\"\nbrief \"A weighing bar of 1 mV/V at a sixth of its load\"\n
part Bar {\n class harness\n brief \"Bar\"\n pin 1 EP passive\n pin 2 SP passive\n pin 3 SN passive\n pin 4 EN passive\n model {
 resistor r1 EP SP ohms 999.833ohm\n resistor r2 SP EN ohms 1000.167ohm
 resistor r3 EP SN ohms 1000.167ohm\n resistor r4 SN EN ohms 999.833ohm\n }\n}\n";
    let source = "use mcu/ch32v003, passive, world/bench-supply, analog/load-cell, lab/bar
device Scale {
    net V 3.3V
    net GND ground
    mcu: Ch32v003
    mcu.VDD -- V
    mcu.VSS -- GND
    V -- c1: Cap(22uF) -- GND
    adc: Cs1237
    adc.VDD -- V
    adc.GND -- GND
    adc.REFIN -- V
    mcu.out(sclk) -- adc.SCLK
    mcu.in(dout) -- adc.\"DRDY/DOUT\"
    adc.AINP -- cd: Cap(2.2nF) -- adc.AINN
    adc.AINP -- rp: Res(1k) -- SP
    adc.AINN -- rn: Res(1k) -- SN
    net SP
    net SN
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
        bar: Bar
        bar.EP -- V
        bar.SP -- SP
        bar.SN -- SN
        bar.EN -- GND
    }
}
scenario runs for 1s { at 0ms set s.volts 3.3V }
";
    let main = "#include \"board.h\"\n#include \"cs1237_drv.h\"\n#include \"hal.h\"\nint main(void) {\ncs1237 chip;\n\
                cs1237_init(&chip, BOARD_SCLK, BOARD_DOUT);\ncs1237_set(&chip, CS1237_40_SPS, CS1237_X128);\n\
                for (;;) {\nint32_t r;\nif (cs1237_ready(&chip))\ncs1237_read(&chip, &r);\nhal_idle();\n}\n}\n";
    let found = |says: bool| {
        let mut p = fake::project(source);
        p.manifest.device.firmware = vec!["main.c".into()];
        p.overlay.insert("main.c".into(), main.into());
        p.registry.insert(Package { path: "lab/bar".into(), files: [("package.nhl".to_string(), BAR.as_bytes().into())].into() });
        let mut files = p.registry.get("analog/load-cell").unwrap().files.clone();
        let text = String::from_utf8(files["package.nhl"].to_vec()).unwrap();
        assert!(text.contains("AINN analog supply VDD resolution 27nV"));
        if !says {
            files.insert("package.nhl".into(), text.replace("resolution 27nV ", "").into_bytes().into());
            p.registry.insert(Package { path: "analog/load-cell".into(), files });
        }
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S039").map(|x| x.message).collect::<Vec<_>>()
    };
    let said = found(false);
    assert!(said.len() == 1 && said[0].starts_with("adc.AIN") && said[0].contains("against adc.AIN"), "{said:?}");
    println!("{}", said[0]);
    assert_eq!(found(true), [""; 0]);
}

/// A Zener diode of 12 V holds 12 V and a little more. That is no overload, too much current through it is one.
#[test]
fn a_zener_diode_that_does_its_work() {
    let source = "use diode/zener, passive, world/bench-supply
device Holds {
    net V 24V
    net MID
    net GND ground
    V -- r: Res(OHMS) -- MID
    MID -- z: Zener(12V) -- GND
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
    }
}
scenario runs for 20ms { at 0ms set s.volts 24V }
";
    let found = |ohms: &str| {
        let p = fake::project(&source.replace("OHMS", ohms));
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let peak = r.nodes[0].parts[d.part_by_path("z").unwrap()].peak_volts;
        assert!(peak > 12.0, "{peak}");
        findings(&d, &[r]).0.into_iter().filter(|x| x.message.starts_with("z: ")).map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(found("1k"), [""; 0]);
    let more = found("220");
    assert!(more.iter().any(|m| m.starts_with("z: average current")) && !more.iter().any(|m| m.contains("voltage")), "{more:?}");
}

/// A ripple of 10 kHz through a capacitor for 1.6 A. The numbers are those of a source behind a resistor, a series resistance and a
/// capacitance: 1.7 A of effective current have a mean magnitude of 1.53 A, which was all that was looked at.
#[test]
fn a_capacitor_is_judged_by_its_effective_current() {
    let source = r"use passive/hybrid, passive, world/bench-supply
device Ripples {
    net V 10V
    net GND ground
    V -- bulk: Hybrid100u50 -- GND
    V -- r: Res(10k) -- GND
    harness { idle: BenchSupply
    idle.P -- r2.A
    idle.N -- GND }
    net FAR
    FAR -- r2: Res(10k) -- V
}
scenario runs for 200ms { at 0ms set idle.volts 10V }
";
    let p = fake::project(source);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let (sc, bulk) = (&d.scenarios[0], d.part_by_path("bulk").unwrap());
    let found = |amps: f64| {
        const OHMS: f64 = 0.1;
        let reactance = 1.0 / (std::f64::consts::TAU * 10e3 * 100e-6);
        let volts = amps * 2f64.sqrt() * (OHMS + 0.028f64).hypot(reactance);
        let mut s = fake::start(&image, &d, sc);
        s.begin(&d, sc, &RunOptions::default()).unwrap();
        s.inject(None, d.net_by_name("V").unwrap(), Injection::Sine { offset: 10.0, amplitude: volts, hertz: 10e3, ohms: OHMS }).unwrap();
        s.run_until(0.05).unwrap();
        // Without what filled it.
        s.reset_stats().unwrap();
        s.run_until(0.15).unwrap();
        let nodes = s.report().unwrap();
        let r = nihilo_ir::SimReport { nodes, ..s.finish().unwrap() };
        let effective = (r.nodes[0].parts[bulk].avg_watts / 0.028).sqrt();
        assert!((effective / amps - 1.0).abs() < 0.01, "{effective} for {amps}");
        findings(&d, &[r]).0.into_iter().filter(|x| x.message.starts_with("bulk: ")).map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(found(1.5), [""; 0]);
    let more = found(1.7);
    assert!(matches!(&more[..], [one] if one.starts_with("bulk: effective current of 1.7") && one.contains("1.6A")), "{more:?}");
}

/// The documents allow 12 V at CELL of a MAX17048, which is no more than a terminal, and -6 V at an input of an INA240,
/// which lets the voltage in as it is. No protection leads anything away there, so it is the voltage that counts.
#[test]
fn a_pin_that_nothing_protects() {
    let source = r"use battery/max17048, monitor/ina240, passive, world/bench-supply
device Bare {
    net VBAT 4V
    net CELL
    net UNDER
    net GND ground
    gauge: Max17048
    gauge.VDD -- VBAT
    gauge.CELL -- CELL
    gauge.CTG -- GND; gauge.GND -- GND
    gauge.QSTRT -- GND; gauge.SCL -- GND; gauge.SDA -- GND
    shunt: Ina240a1
    shunt.VS -- VBAT
    shunt.GND -- GND; shunt.REF1 -- GND; shunt.REF2 -- GND
    shunt.IN_P -- UNDER; shunt.IN_N -- UNDER
    shunt.OUT -- load: Res(100k) -- GND
    harness {
        cell: BenchSupply; cell.P -- VBAT; cell.N -- GND
        high: BenchSupply; high.P -- CELL; high.N -- GND
        low: BenchSupply; low.P -- GND; low.N -- UNDER
    }
}
scenario runs for 10ms { at 0ms set cell.volts 4V; at 0ms set high.volts HIGH; at 0ms set low.volts LOW }
";
    let found = |high: &str, low: &str| {
        let p = fake::project(&source.replace("HIGH", high).replace("LOW", low));
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let of = |x: &nihilo_ir::Diag| ["gauge", "shunt"].iter().any(|n| x.message.starts_with(n));
        findings(&d, &[r]).0.into_iter().filter(of).map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(found("11.9V", "5.9V"), [""; 0]);
    let more = found("24V", "24V");
    let told = |pin: &str, volts: &str| more.iter().any(|m| m.starts_with(pin) && m.contains(volts));
    assert!(told("gauge.CELL", "24V") && told("shunt.IN_P", "-24V") && told("shunt.IN_N", "-24V"), "{more:?}");
}

/// An AMS1117-ADJ makes 1.25 V (1 + R2/R1) + 55 uA R2 by its document: 3.34 V with 120 and 200 ohm, 4.39 V with 300 ohm.
#[test]
fn a_supply_that_is_not_what_is_written() {
    let source = r"use power/ams1117, passive, world/bench-supply
device Named {
    net VIN 9V
    net VOUT WRITTEN
    net ADJ
    net GND ground
    reg: Ams1117Adj
    reg.VIN -- VIN; reg.VOUT -- VOUT; reg.ADJ_GND -- ADJ
    VOUT -- r1: Res(120ohm) -- ADJ -- r2: Res(LOWER) -- GND
    VOUT -- c: Cap(22uF, 10V) -- GND
    VIN -- ci: Cap(10uF, 25V) -- GND
    harness { s: BenchSupply; s.P -- VIN; s.N -- GND }
}
scenario runs for 30ms { at 0ms set s.volts FED }
";
    let found = |written: &str, lower: &str, fed: &str| {
        let p = fake::project(&source.replace("WRITTEN", written).replace("LOWER", lower).replace("FED", fed));
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S040").map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(found("3.3V", "200ohm", "9V"), [""; 0]);
    let more = found("3.3V", "300ohm", "9V");
    assert!(matches!(&more[..], [one] if one.starts_with("VOUT is written down as 3.3V and has 4.3")), "{more:?}");
    assert_eq!(found("4.4V", "300ohm", "9V"), [""; 0]);
    assert_eq!(found("3V..5V", "300ohm", "9V"), [""; 0]);
    // Nobody can blame the board for what it does with a third of its voltage, or with nothing.
    assert_eq!(found("3.3V", "200ohm", "3V"), [""; 0]);
    assert_eq!(found("3.3V", "300ohm", "0V"), [""; 0]);
}

/// The upper supply of an IR2104S may lie 25 V above the middle of its bridge, whatever it has against ground.
#[test]
fn a_pin_that_counts_from_another() {
    let source = r"use gate-driver/half-bridge, passive, world/bench-supply
device Boot {
    net VCC 12V
    net TOP
    net MIDDLE
    net GND ground
    u: PART
    u.VCC -- VCC; u.COM -- GND
    u.IN -- GND; u.SD -- GND
    u.VB -- TOP
    u.VS -- MIDDLE
    TOP -- c: Cap(1uF, 50V) -- MIDDLE
    harness {
        s: BenchSupply; s.P -- VCC; s.N -- GND
        middle: BenchSupply; middle.P -- MIDDLE; middle.N -- GND
        top: BenchSupply; top.P -- TOP; top.N -- MIDDLE
    }
}
scenario runs for 10ms { at 0ms set s.volts 12V; at 0ms set middle.volts 10V; at 0ms set top.volts UP }
";
    let found = |up: &str| {
        let p = fake::project(&source.replace("PART", "Ir2104s").replace("UP", up));
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r]).0.into_iter().filter(|x| x.message.starts_with("u.")).map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(found("24V"), [""; 0]);
    let more = found("30V");
    assert!(matches!(&more[..], [one] if one.starts_with("u.VB: voltage above its supply of 30V, the limit is 25V")), "{more:?}");
}

/// The second transistor of an AO4606, the second diode of a BAT54C and the second lever of a switch have the limits of the
/// first: 30 V, 200 mA and 25 mA. Here the first of each has nothing to do.
#[test]
fn the_second_in_one_body() {
    let source = r"use diode/bat54c, passive, switch/dip, transistor/mosfet, world/bench-supply
device Twins {
    net VIN 5V
    net HIGH
    net GND ground
    fets: Ao4606
    fets.S1 -- GND; fets.G1 -- GND; fets.D1 -- GND
    fets.S2 -- GND; fets.G2 -- GND; fets.D2 -- HIGH
    diodes: Bat54c
    VIN -- diodes.A2
    diodes.K -- r1: Res(R1) -- GND
    levers: Dip4
    VIN -- levers.A2
    levers.B2 -- r2: Res(R2) -- GND
    harness {
        s: BenchSupply; s.P -- VIN; s.N -- GND
        high: BenchSupply; high.P -- HIGH; high.N -- VIN
    }
}
scenario runs for 10ms { at 0ms set s.volts 5V; at 0ms set high.volts V1; at 0ms set levers.number 2 }
";
    let report = |r1: &str, r2: &str, high: &str| {
        let p = fake::project(
            &source.replace("(R1)", &format!("({r1})")).replace("(R2)", &format!("({r2})")).replace("V1;", &format!("{high};")),
        );
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let ours = |x: &nihilo_ir::Diag| ["fets", "diodes", "levers"].iter().any(|n| x.message.starts_with(&format!("{n}:")));
        let told = findings(&d, std::slice::from_ref(&r)).0.into_iter().filter(ours).map(|x| x.message).collect::<Vec<_>>();
        let beside = |part: &str| r.nodes[0].parts[d.part_by_path(part).unwrap()].beside.unwrap();
        (told, beside("fets").peak_volts, beside("diodes").avg_amps, beside("levers").avg_amps)
    };
    let (told, volts, diode, lever) = report("33ohm", "220ohm", "24V");
    assert_eq!(told, [""; 0]);
    // By Ohm's law, with the drop of 0.4 V to 0.9 V that the page of the diode allows.
    assert!((volts - 29.0).abs() < 0.01 && (0.12..0.14).contains(&diode) && (lever - 5.0 / 220.05).abs() < 1e-4, "{volts} {diode} {lever}");
    let (told, ..) = report("10ohm", "100ohm", "30V");
    for (part, what) in [("fets", "voltage of 3"), ("diodes", "average current of"), ("levers", "average current of 4")] {
        assert!(told.iter().any(|m| m.starts_with(&format!("{part}: {what}"))), "{part}: {told:?}");
    }
}

/// The stop of a panel cuts the wire that holds the gate up, and nothing pulls it down: the heater stays on.
#[test]
fn a_gate_that_is_let_go() {
    let source = r#"use connector/jst-xh, passive, transistor/ao3400a, world/bench-supply
part Contact {
    class harness
    brief "Contact that opens"
    pin 1 A passive
    pin 2 B passive
    stimulus closed 1 0..1 "1 while it is closed"
    model { switch s A B ron 10mohm roff 1Gohm closed closed }
}
device Heats {
    net V 5V
    net G
    net OUT
    net GND ground
    j: Xh2
    j.P1 -- V
    j.P2 -- G
    q: Ao3400a
    q.G -- G
    q.S -- GND
    q.D -- OUT
    V -- heats: Res(1k) -- OUT
    // more
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
        SWITCH
    }
}
scenario pressed for 300ms {
    at 0ms set s.volts 5V
    at 100ms set stop.closed 0
    expect volts OUT 4V..6V from 200ms
}
"#;
    let found = |more: &str| {
        let source = source.replace("// more", more).replace("SWITCH", "stop: Contact\n        stop.A -- j.P1\n        stop.B -- j.P2");
        let p = fake::project(&source);
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r])
            .0
            .into_iter()
            .filter(|x| matches!(x.code.as_str(), "S001" | "S027"))
            .map(|x| format!("{} {}", x.code, x.message))
            .collect::<Vec<_>>()
    };
    let bad = found("");
    println!("{bad:?}");
    assert!(bad.len() == 2 && bad[0].starts_with("S001"), "{bad:?}");
    assert_eq!(
        bad[1],
        "S027 nothing holds G at the gate of q from 100ms of `pressed` on for 200ms, and it goes on conducting with 4.999V there"
    );
    assert_eq!(found("G -- down: Res(100k) -- GND"), [""; 0]);
}

/// The supply of a sensor is switched off, and its bus is still pulled up beside the switch: it goes on with less than a volt
/// missing, on some microamperes that no limit of a pin forbids.
#[test]
fn a_sensor_that_lives_on_its_pull_ups() {
    let source = r#"use passive, sensor/sht30, world/bench-supply
part Contact {
    class harness
    brief "Switches a supply"
    pin 1 A passive
    pin 2 B passive
    stimulus closed 1 0..1 "1 while it is closed"
    model { switch s A B ron 10mohm roff 1Gohm closed closed }
}
device Rests {
    net V3 3.3V
    net VS 3.3V
    net GND ground
    env: Sht30
    env.VDD -- VS
    env.VSS -- GND
    env.EP -- GND
    env.ADDR -- GND
    env.nRESET -- VS
    VS -- c: Cap(100nF) -- GND
    env.SDA -- r1: Res(10k) -- @UP
    env.SCL -- r2: Res(10k) -- @UP
    harness {
        s: BenchSupply
        s.P -- V3
        s.N -- GND
        q: Contact
        q.A -- V3
        q.B -- VS
    }
}
scenario sleeps for 2s {
    at 0ms set s.volts 3.3V
    at 100ms set q.closed 0
}
"#;
    let found = |source: &str| {
        let p = fake::project(source);
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        println!("{:?} {:?}", r.nodes[0].nets[d.net_by_name("VS").unwrap()], r.nodes[0].pins);
        findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S016").map(|x| x.message).collect::<Vec<_>>()
    };
    let kept = found(&source.replace("@UP", "V3"));
    println!("{kept:?}");
    assert!(kept.len() == 1 && kept[0].starts_with("`env` still has ") && kept[0].contains("env.SDA"), "{kept:?}");
    // At a supply that is lower than its signals, but there, nothing is wrong. The controller takes more than they give.
    let lower = source.replace("set q.closed 0", "set s.volts 3V").replace("@UP", "HIGH").replace("net GND", "net HIGH\n    net GND");
    let lower = lower.replace("q: Contact", "h: BenchSupply\n        h.P -- HIGH\n        h.N -- GND\n        q: Contact");
    let lower = lower.replace("env: Sht30", "mcu: Ch32v003\n    mcu.VDD -- VS\n    mcu.VSS -- GND\n    env: Sht30");
    let lower = lower
        .replace("use passive", "use mcu/ch32v003, passive")
        .replace("at 0ms set", "at 0ms { set h.volts 3.3V; set s.volts 0V }\n    at 20ms set");
    assert_eq!(found(&lower), [""; 0]);
    // With the pull-ups behind the switch it is dark.
    assert_eq!(found(&source.replace("@UP", "VS")), [""; 0]);
}

/// An enable that is compared with one voltage and draws 21 uA until it is above, from datasheets of supplies: a net that
/// only rises passes the 2.5 V of the LM5069 once, and one that only falls passes them once. The levels are those where
/// the net stays: 3.3 V, and 0 V within what the hysteresis makes of 1 kohm.
#[test]
fn an_enable_with_one_threshold_is_passed_once() {
    for farads in ["", "UV -- c: Cap(1nF) -- GND"] {
        let source = format!(
            r#"
use power/lm5069, passive, world/bench-source
device Enabled {{
    net VIN 24V
    net GND ground
    net UVIN
    net UV
    u: Lm5069
    u.VIN -- VIN
    u.SENSE -- VIN
    u.GND -- GND
    u.UVLO -- UV
    u.OVLO -- GND
    u.TIMER -- time: Cap(100nF) -- GND
    u.PWR -- power: Res(100k) -- GND
    u.OUT -- out: Res(1k) -- GND
    UVIN -- r: Res(1k) -- UV
    {farads}
    harness {{ s: BenchSource(0.05ohm)
        s.P -- VIN
        s.N -- GND
        knob: BenchSource(1ohm)
        knob.P -- UVIN
        knob.N -- GND }}
}}
scenario steps for 15ms {{
    set s.volts 24V
    set knob.volts 0V
    at 5ms set knob.volts 3.3V
    at 9ms set knob.volts 0V
    at 12ms set knob.volts 3.3V
}}
"#
        );
        let p = fake::project(&source);
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        for fidelity in [Fidelity::Fast, Fidelity::Exact] {
            let sc = &d.scenarios[0];
            let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
            let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
            let n = &r.nodes[0].nets[d.nets.iter().position(|n| n.name == "UV").unwrap()];
            assert_eq!(n.edges, 3, "{farads} {fidelity:?}: {n:?}");
            assert!((n.lowest_high.unwrap() - 3.3).abs() < 5e-3, "{farads} {fidelity:?}: {n:?}");
            assert!(n.highest_low.unwrap().abs() < 5e-3, "{farads} {fidelity:?}: {n:?}");
            let doubts: Vec<_> = findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S006").map(|x| x.message).collect();
            assert_eq!(doubts, [""; 0], "{farads} {fidelity:?}");
        }
    }
}

/// Boards that do what their datasheets say, each in a run that a judgement might take for more than it is: the outputs of
/// bridges, on which their source writes the most that they get; capacitors that are filled or emptied once, late in a short
/// run; 3.9 V for less than 1 ns at the 0.2 ohm of a stepper driver, the charge of the node of its output; and what flows there
/// in the microseconds that a chip takes to end a short circuit, or to see that its limit is reached.
#[test]
fn boards_that_are_sound() {
    let boards = [
        ("block/buck-3a", "", "S040"),
        ("block/three-bridges", "unplugged", ""),
        ("block/half-bridge", "unplugged", "S003"),
        ("motor-driver/stepper", "places", "S003"),
        ("motor-driver/stepper", "short", "S003"),
        ("motor-driver/h-bridge", "held-at-the-limit", "S003"),
    ];
    for (package, scenario, code) in boards {
        let test = format!("{}/../../registry/{package}/test", env!("CARGO_MANIFEST_DIR"));
        let p = nihilo_lang::Project::load(std::path::Path::new(&test)).unwrap();
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{package}: {}", diags.render(&Default::default())));
        let sc = d.scenarios.iter().find(|s| scenario.is_empty() || s.name == scenario).unwrap();
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let blamed: Vec<String> = findings(&d, &[r]).0.into_iter().filter(|x| x.code.contains(code)).map(|x| x.message).collect();
        assert_eq!(blamed, [""; 0], "{package}");
    }
}

/// What a scenario sets at 0 s reaches `stimulus()` of a part without a supply, once, and what it leaves alone does not.
#[test]
fn a_part_hears_what_is_set_at_the_start() {
    const PACK: &str = "package \"1.0.0\"\npart Pack { class harness\n pin 1 P passive\n pin 2 N passive
 stimulus asleep 0 0..1 \"it is asleep\"\n stimulus cold 0 0..1 \"it is cold\"
 model { supply cell P N volts 5V ohms 1ohm }\n behavior \"pack.c\" { symbol pack } }\n";
    // Each call takes a volt away, and one for the cold two more.
    const MODEL: &str = "#include \"nh_model.h\"
typedef struct { double volts; } state;
static void power(nh_part *p, void *s, bool on) { (void)p; ((state *)s)->volts = on ? 5 : 0; }
static void stimulus(nh_part *p, void *s, int index, double value) {
    state *q = s;
    q->volts -= 1 + 2 * index + (value != 1);
    nh_tune(p, ELEM_CELL_VOLTS, q->volts);
}
const nh_model pack = {.name = \"pack\", .state_size = sizeof(state), .power = power, .stimulus = stimulus};
";
    let volts = |steps: &str| {
        let mut p = fake::project(&format!(
            "use lab/pack, passive\ndevice Asleep {{ net V 5V\n net GND ground\n V -- r: Res(10k) -- GND
 harness {{ u: Pack\n u.P -- V\n u.N -- GND }} }}\nscenario rests for 2ms {{ {steps} }}\n"
        ));
        let files = [("package.nhl", PACK), ("pack.c", MODEL)].map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into()));
        p.registry.insert(Package { path: "lab/pack".into(), files: files.into() });
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        r.nodes[0].nets[d.net_by_name("V").unwrap()].avg_volts.round()
    };
    assert_eq!(volts("expect volts V 0V..6V"), 5.0);
    assert_eq!(volts("at 0s set u.asleep 1"), 4.0);
    assert_eq!(volts("set u.asleep 1\n set u.cold 1"), 1.0);
}

/// Runs the test board of a converter with other steps, and tells what S003 says of `u`, the mean of what the converter takes
/// and of what its coil carries. `peak` stands in its rating as some makers give it: the most that a load may take for a moment.
fn converting(
    package: &str,
    peak: Option<f64>,
    sets: &[(f64, &str, &str, f64)],
    seconds: f64,
    fidelity: Fidelity,
) -> (Vec<String>, f64, f64) {
    let test = format!("{}/../../registry/power/{package}/test", env!("CARGO_MANIFEST_DIR"));
    let p = nihilo_lang::Project::load(std::path::Path::new(&test)).unwrap();
    let mut d = fake::compile(&p);
    let u = d.parts.iter().find(|p| p.path == "u").unwrap().def;
    d.defs[u].ratings.peak_amps = peak;
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let part = |name: &str| d.parts.iter().position(|p| p.path == name).unwrap();
    let mut sc = d.scenarios[0].clone();
    let set = |&(at, part_name, stimulus, value): &(f64, &str, &str, f64)| nihilo_ir::Step {
        at,
        node: None,
        action: nihilo_ir::Action::Set { part: part(part_name), stimulus: stimulus.into(), value, over: 0.0 },
    };
    (sc.steps, sc.duration, sc.expects) = (sets.iter().map(set).collect(), seconds, Vec::new());
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
    let r = run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
    let (takes, gives) = (r.nodes[0].parts[part("u")].avg_amps, r.nodes[0].parts[part("coil")].avg_amps);
    let told = findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S003" && x.message.starts_with("u:"));
    (told.map(|x| x.message).collect(), takes, gives)
}

/// What a step-down converter may give is judged by what flows into its coil, not by what it takes: at 12 V one of 3 A takes
/// 1.7 A for 3.8 A at 5 V. In the mean the coil carries the load, and in `exact` nothing else than in `fast`.
#[test]
fn what_a_converter_gives_is_judged() {
    let run = |amps: f64, fidelity| {
        let (told, takes, gives) =
            converting("tps5430", None, &[(0.0, "main", "volts", 12.0), (8e-3, "load", "amps", amps)], 80e-3, fidelity);
        // It rests for a tenth of the time, and takes less than it gives.
        assert!(takes < amps / 2.0 && (gives / (amps * 0.9) - 1.0).abs() < 0.03, "{takes} A and {gives} A of {amps} A, {fidelity:?}");
        told.into_iter().filter(|x| x.contains("into its coil")).collect::<Vec<_>>()
    };
    assert_eq!(run(3.0, Fidelity::Fast), [""; 0]);
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let told = run(3.8, fidelity);
        assert!(told.len() == 1 && told[0].contains("into its coil of 3.4") && told[0].contains("the limit is 3A"), "{told:?}");
    }
    // This one feeds its switches at another pin than its logic.
    let (told, ..) = converting(
        "tps62130",
        None,
        &[(0.0, "main", "volts", 12.0), (0.0, "enable", "volts", 3.0), (3e-3, "load", "amps", 3.4)],
        60e-3,
        Fidelity::Fast,
    );
    assert!(told.iter().any(|x| x.contains("into its coil of 3.") && x.contains("the limit is 3A")), "{told:?}");
}

/// Into a short a converter begins again and again, each time up to the current where it stops itself. Some sheets name
/// beside it a smaller peak that a load may take, and a short does the chip no harm. A load above what it may give for good does.
#[test]
fn a_converter_that_stops_itself_is_not_overloaded() {
    // It starts within 5 ms, and rests for 33 between two attempts.
    let short = [(0.0, "main", "volts", 12.0), (10e-3, "load", "shorted", 1.0)];
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let (told, _, gives) = converting("tps54202", Some(2.5), &short, 60e-3, fidelity);
        assert!(told.is_empty() && gives > 0.1, "{fidelity:?}, {gives} A: {told:?}");
    }
    let much = [(0.0, "main", "volts", 12.0), (8e-3, "load", "amps", 2.6)];
    let (told, ..) = converting("tps54202", Some(2.5), &much, 80e-3, Fidelity::Fast);
    assert!(told.iter().any(|x| x.contains("into its coil of 2.") && x.contains("the limit is 2A")), "{told:?}");
}

/// Where a chip measures the current of its own transistors a few microseconds beyond what the pin bears are its own way of
/// working. What lasts is not, however often it is cut short.
#[test]
fn a_chip_that_ends_its_current_bears_microseconds() {
    const CHIP: &str = "package \"1.0.0\"\npart Low { class logic\n brief \"a switch\"
 pin 1 OUT passive\n pin 2 SENSE passive absolute -0.5V..0.5V\n
 stimulus on 0 0..1 \"it conducts\"\n model { switch low OUT SENSE ron 10mohm roff 100Mohm closed on }\n FOOTPRINT }\n";
    let blamed = |seconds: f64| {
        let mut p = fake::project(&format!(
            "use lab/low, passive, world/bench-supply
device Ends {{
    net V 5V
    net OUT
    net SENSE
    net GND ground
    V -- r: Res(2.2ohm) -- OUT
    u: Low
    u.OUT -- OUT
    u.SENSE -- SENSE
    SENSE -- rs: Res(1ohm) -- GND
    harness {{
        s: BenchSupply
        s.P -- V
        s.N -- GND
    }}
}}
scenario conducts for 2ms {{ at 0ms set s.volts 5V
 at 1ms set u.on 1
 at {:.4}ms set u.on 0 }}
",
            1.0 + seconds * 1e3
        ));
        let pads = (1..3).map(|i| format!("pad {i} rect 0.6mm x 0.6mm at {i}mm 0mm\n")).collect::<String>();
        let text = CHIP.replace("FOOTPRINT", &format!("footprint \"X\" {{\n{pads}}}\n body 5mm x 2mm x 1mm"));
        p.registry.insert(Package { path: "lab/low".into(), files: [("package.nhl".to_string(), text.into_bytes().into())].into() });
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        findings(&d, &[r])
            .0
            .into_iter()
            .filter(|x| x.code == "S003" && x.message.contains("u.SENSE"))
            .map(|x| x.message)
            .collect::<Vec<_>>()
    };
    assert_eq!(blamed(3e-6), [""; 0]);
    let long = blamed(20e-6);
    assert!(long.len() == 1 && long[0].contains("voltage of 1.5"), "{long:?}");
}

/// A regulator that is switched off takes nothing in its model, though its sheet says 0.1 to 1 uA for the like of it, and
/// another 28 uA: a promise of 40 uA for the cupboard says nothing then, also when it is switched on later. One of 10 mA does, and so does a model that knows it.
#[test]
fn a_chip_that_takes_nothing_when_it_is_off() {
    const REGULATOR: &str = "package \"1.0.0\"\npart Silent { class regulator\n brief \"3.3 V when EN is high\"
 pin 1 VIN power-in operating 2.5V..6V absolute -0.3V..6.5V\n pin 2 GND ground\n pin 3 EN input supply VIN vih 1.5V vil 0.4V\n pin 4 VOUT power-out operating 3.3V..3.3V
 model {\n ldo reg VIN VOUT GND EN volts 3.3V dropout_ohms 0.4ohm limit 700mA iq 50uA en_volts 1V\nMORE }\n FOOTPRINT }\n";
    let found = |more: &str, enable: f64, promise: &str| {
        let mut p = fake::project(&format!(
            "use lab/silent, passive, world/bench-supply
device Cupboard {{
    net V 5V
    net OUT 3.3V
    net EN
    net GND ground
    u: Silent
    u.VIN -- V
    u.GND -- GND
    u.EN -- EN
    u.VOUT -- OUT
    OUT -- c: Cap(1uF) -- GND
    harness {{
        s: BenchSupply
        s.P -- V
        s.N -- GND
        e: BenchSupply
        e.P -- EN
        e.N -- GND
    }}
}}
scenario rests for 1200ms {{ at 0ms set s.volts 5V
 at 0ms set e.volts {enable}V
 at 1s set e.volts 5V
 expect current s {promise} from 100ms to 900ms }}
"
        ));
        let pads = (1..5).map(|i| format!("pad {i} rect 0.6mm x 0.6mm at {i}mm 0mm\n")).collect::<String>();
        let text = REGULATOR.replace("MORE", more).replace("FOOTPRINT", &format!("footprint \"X\" {{\n{pads}}}\n body 5mm x 2mm x 1mm"));
        p.registry.insert(Package { path: "lab/silent".into(), files: [("package.nhl".to_string(), text.into_bytes().into())].into() });
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
        let sc = &d.scenarios[0];
        let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        assert!(r.checks.iter().all(|c| c.passed), "{:?}", r.checks);
        findings(&d, &[r]).0.into_iter().filter(|x| x.code == "S041").map(|x| x.message).collect::<Vec<_>>()
    };
    let said = found("", 0.0, "..40uA");
    println!("{said:?}");
    assert!(said.len() == 1 && said[0].starts_with("u is supplied in `rests`") && said[0].contains("..40uA"), "{said:?}");
    // 10 mA leave room for whatever it takes.
    assert_eq!(found("", 0.0, "..10mA"), [""; 0]);
    // On, it takes its 50 uA.
    assert_eq!(found("", 5.0, "..80uA"), [""; 0]);
    // The package says it.
    assert_eq!(found(" load off VIN GND amps 1uA\n", 0.0, "..40uA"), [""; 0]);
}

/// The currents out of a supply count as their mean once they change often between two steps. In steps of a picosecond
/// there is no mean: every other one was taken with it and the ones between without, 17 mA apart, and the time stood still.
/// The lamps at the converter make the first short step, and the cable of the cell keeps it alone.
#[test]
fn a_converter_on_a_cable_goes_on_after_short_steps() {
    let bench = r#"
package "1.0.0"
brief "What stands around"

part Coil {
    class harness
    brief "Coil"
    pin 1 A passive
    pin 2 B passive
    param henries inductance
    model { inductor l A B henries henries dcr 10mohm }
}

part Plug {
    class harness
    brief "Contacts"
    pin 1 A passive
    pin 2 B passive
    param ohms resistance
    model { resistor r A B ohms ohms }
}
"#;
    let source = r#"
use lab/bench, passive, battery/ip5306, led/indicator, switch/ts1187a, world/bench-supply, world/bench-load, world/battery-pack
device Pocket {
    net VIN 5V
    net BAT 3.7V
    net CELL 3.7V
    net VOUT 5V
    net SW
    net KEY
    net PRESSED
    net L1
    net L2
    net L3
    net GND ground

    u: Ip5306
    u.VIN -- VIN
    u.BAT -- BAT
    u.SW -- SW
    u.VOUT -- VOUT
    u.GND -- GND
    u.KEY -- KEY -- r1: Res(10k) -- PRESSED
    s1: Button
    s1.A -- PRESSED
    s1.B -- GND
    u.LED1 -- L1
    u.LED2 -- L2
    u.LED3 -- L3
    d1: Led(red)
    d1.A -- L1
    d1.K -- L3
    d2: Led(red)
    d2.A -- L3
    d2.K -- L1
    d3: Led(red)
    d3.A -- L2
    d3.K -- L3
    d4: Led(red)
    d4.A -- L3
    d4.K -- L2
    VOUT -- c4: Cap(22uF, volts: 25V) -- GND
    VOUT -- c5: Cap(22uF, volts: 25V) -- GND

    harness {
        coil: Coil(1uH)
        coil.A -- BAT
        coil.B -- SW
        cell: LithiumPack(1, amp_hours: 5, lead: 0.05m)
        plug: Plug(40mohm)
        cell.P -- CELL
        CELL -- plug.A
        plug.B -- BAT
        cell.N -- GND
        port: BenchSupply
        port.P -- VIN
        port.N -- GND
        load: BenchLoad
        load.P -- VOUT
        load.N -- GND
    }
}
scenario works for 68ms {
    set port.volts 0V
    set cell.charge 0.6
    set load.amps 1A
    at 1ms pulse s1.pressed 1 for 60ms
    // Its datasheet: 5.0 V to 5.25 V.
    expect volts VOUT 5.0V..5.25V from 65ms
}
"#;
    let mut p = fake::project(source);
    p.registry.insert(Package { path: "lab/bench".into(), files: [("package.nhl".to_string(), bench.as_bytes().into())].into() });
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let options = SessionOptions { fidelity: Fidelity::Exact, nodes: 1, chain: None };
    let mut s = Session::start(&image, &d, &options).unwrap();
    let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    assert!(r.passed, "{:?}", r.checks);
}

/// Two gates of a 74HC00 as a latch, on a supply that takes 20 ms. They wake up on the way, and for some 50 ns the output has the 1.7 V that
/// the gate has itself; then it stays low. That is no high level of a net at 3.3 V, and it was told as the lowest one.
#[test]
fn a_pulse_below_the_supply_is_no_level() {
    let p = fake::project(
        r#"
use logic/sn74hc00
use passive
use world/bench-supply
device Latch {
    net V3V3 3.3V
    net GND ground
    net FRESH
    net CUT
    net FREE
    net TRIPPED
    V3V3 -- r_f: Res(100k) -- FRESH -- c_f: Cap(100nF) -- GND
    V3V3 -- r_t: Res(10k) -- TRIPPED
    V3V3 -- c1: Cap(100nF) -- GND
    gates: Sn74hc00("SN74HC00PWR")
    V3V3 -- gates.VCC
    GND -- gates.GND
    TRIPPED -- gates.1A
    FREE -- gates.1B
    gates.1Y -- CUT
    FRESH -- gates.2A
    CUT -- gates.2B
    gates.2Y -- FREE
    GND -- gates.3A
    GND -- gates.3B
    GND -- gates.4A
    GND -- gates.4B
    harness {
        supply: BenchSupply
        supply.P -- V3V3
        supply.N -- GND
    }
}
scenario on for 50ms {
    set supply.volts 0V
    at 10ms set supply.volts 3.3V over 20ms
}
"#,
    );
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        let r = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap();
        let n = &r.nodes[0].nets[d.net_called("CUT").unwrap()];
        // The latch has decided before its supply was there, and the pulse is what this is about.
        assert!((1.0..2.0).contains(&n.max_volts) && n.final_volts < 0.1, "{fidelity:?}: {n:?}");
        assert_eq!(n.lowest_high, None, "{fidelity:?}: {n:?}");
    }
}
