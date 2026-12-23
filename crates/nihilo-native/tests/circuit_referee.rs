//! The circuit against ngspice.

#[path = "circuit/bench.rs"]
#[allow(dead_code)]
mod bench;
#[path = "circuit/cases.rs"]
mod cases;
#[path = "circuit/compare.rs"]
#[allow(dead_code)]
mod compare;
#[path = "circuit/device.rs"]
#[allow(dead_code)]
mod device;
#[path = "circuit/script.rs"]
#[allow(dead_code)]
mod script;
mod spice;

use cases::*;
use compare::*;

/// Both fidelities, at every net and thousands of points.
fn check(name: &str, case: Case) {
    if !referee() {
        return;
    }
    let mut bad = Vec::new();
    for fidelity in [Fidelity::Exact, Fidelity::Fast] {
        match compare(name, &case, fidelity) {
            Ok(c) => {
                println!("{name} {fidelity:?}: {:.3} of what is allowed, {} points\n{}", c.share(), c.points, c.table());
                if !(c.share() <= 1.0) {
                    bad.push(format!("{name} {fidelity:?}\n{}", c.table()));
                }
            }
            Err(e) => bad.push(format!("{name} {fidelity:?}: {e}")),
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

macro_rules! cases {
    ($($name:ident: $case:expr;)*) => {
        $(#[test]
        fn $name() {
            check(stringify!($name), $case);
        })*
    };
}

cases! {
    charging_of_a_capacitor: charging();
    divider_with_a_capacitor: divider();
    light_on_a_pin: light();
    diode_at_0: diode(0.0);
    diode_at_25: diode(25.0);
    diode_at_85: diode(85.0);
    nmos_and_resistor: low_side(HEATER, 1e-3, 5e3);
    nmos_and_coil: low_side(COIL, 1e-3, 5e3).ringing(RINGING, &["D", "G", "DRV"]);
    pmos_and_resistor: high_side(HEATER, 1e-3, 5e3);
    pmos_and_coil: high_side(COIL, 1e-3, 5e3).ringing(RINGING, &["D", "G"]);
    diodes_in_transistors: body_diodes();
    regulator_starts: start_up();
    regulator_into_a_short: short_circuit();
    regulator_drops_out: dropout();
    regulator_enabled_slowly: enable();
    capacitance_under_bias: bias();
    buzzer_at_2700_hertz: buzzer().ringing(RINGING, &["N", "G", "TONE"]);
    pull_ups_of_a_bus: bus();
    button_that_bounces: button();
    level_shifter: level_shift();
    spark_into_a_pin: spark(4000.0, 100e-12, 1500.0, None, false);
    spark_behind_470_ohms: spark(8000.0, 150e-12, 330.0, Some(470.0), true);
    negative_spark: spark(-8000.0, 150e-12, 330.0, Some(470.0), true);
    chip_fed_through_a_pin: back_feeding();
    sources_from_outside: injections();
    warmer_and_colder: warming();
    sentinel_board: sentinel();
}
