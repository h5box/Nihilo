//! Pins that may come off: the switches before them change neither what a board does nor, by much, how much work it is.

use nihilo_ir::{Design, Fidelity, NetStress, NodeReport, PinRef, Switch, switched};
use nihilo_lang::{Found, Project, compile};
use nihilo_native::{Firmware, RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::Path;

/// What the board does, and how much work it was. It is counted, so it is the same on every machine.
fn played(p: &Project, d: &Design, firmware: &[Firmware]) -> (NodeReport, f64) {
    let image = build_with(p, d, firmware).unwrap();
    let mut s = Session::start(&image, d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    let sc = d.scenarios.iter().find(|s| s.name == "measures").unwrap();
    let r = run_scenario(&mut s, d, sc, &RunOptions::default()).unwrap();
    (r.nodes[0].clone(), s.worked().unwrap().0)
}

/// An INA226 with a switch before its supply or its ground took 150 to 210 times the work: no capacitor is on the net behind that, which was
/// no supply therefore, and every edge of the bus was solved with all supplies of the board.
#[test]
fn a_supply_behind_a_wire_is_a_supply() {
    let Ok(Found::Device(p)) = Found::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/monitor/ina226/test")) else {
        panic!("the board of the INA226")
    };
    let d = compile(&p).design.unwrap();
    let firmware = build_firmware(&p, &d).unwrap();
    let part = d.part_by_path("d").unwrap();
    let (sound, usual) = played(&p, &d, &firmware);
    assert!(sound.consoles["term"].contains("uA=200"), "{:?}", sound.consoles);
    for cut in [&["VS"][..], &["GND"], &["SDA"], &["VS", "GND"], &["VS", "GND", "SDA", "SCL", "ALERT"]] {
        let pins = cut.iter().map(|name| Switch::Cut(PinRef { part, pin: d.def(part).pin(name).unwrap() })).collect();
        let (with, work) = played(&p, &switched(&d, pins, "(faults)").design, &firmware);
        let moved = |(a, b): (&NetStress, &NetStress)| (a.avg_volts - b.avg_volts).abs();
        let moved = sound.nets.iter().zip(&with.nets).map(moved).fold(0.0, f64::max);
        println!("{cut:?}: {:.2} times the work, {moved:.1e} V", work / usual);
        assert_eq!(with.consoles, sound.consoles, "{cut:?}");
        // In the mean of the whole run, in which the 5 V of the cable come up at some ten microseconds more or less.
        assert!(moved < 5e-4, "{cut:?}: {moved} V");
        assert!(work < 2.0 * usual, "{cut:?}: {} times the work", work / usual);
    }
}
