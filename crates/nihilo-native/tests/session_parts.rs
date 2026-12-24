//! What parts of the registry do in a real circuit that others of their kind do not.

mod fake;

use nihilo_native::{RunOptions, findings, run_scenario};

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

/// 1.03 V at the gate: off with the threshold of the model, on with a lower one.
#[test]
fn a_gate_between_on_and_off() {
    let found = findings_of(HALF_ON);
    assert!(found.len() == 1 && found[0].starts_with("S002") && found[0].contains("the gate rests at 1.03 V"), "{found:?}");
}
