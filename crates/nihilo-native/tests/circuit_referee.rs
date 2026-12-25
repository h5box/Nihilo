//! The circuit against ngspice.

#[path = "circuit/bench.rs"]
#[allow(dead_code)]
mod bench;
#[path = "circuit/cases.rs"]
#[allow(dead_code)]
mod cases;
#[path = "circuit/compare.rs"]
#[allow(dead_code)]
mod compare;
#[path = "circuit/device.rs"]
#[allow(dead_code)]
mod device;
#[allow(dead_code)]
#[path = "circuit/random.rs"]
mod random;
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
                println!(
                    "{name} {fidelity:?}: {:.3} of what is allowed, {} points, reltol {:e}\n{}",
                    c.share(),
                    c.points,
                    c.reltol,
                    c.table()
                );
                if !c.agrees() {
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
    switched_supply: load_switch(10e-3, 10e-6, 47e-6, 1e-9);
    switched_supply_without_capacitors: load_switch(1e-3, 1e-12, 100e-9, 100e-12);
    diodes_in_transistors: body_diodes();
    regulator_starts: start_up();
    regulator_into_a_short: short_circuit();
    regulator_drops_out: dropout();
    switch_with_a_limit: limited_switch();
    regulator_enabled_slowly: enable();
    capacitance_under_bias: bias();
    buzzer_at_2700_hertz: buzzer().ringing(RINGING, &["N", "G", "TONE"]);
    pull_ups_of_a_bus: bus();
    supply_with_10_nanofarads: little_capacitance(10e-9);
    supply_with_1_nanofarad: little_capacitance(1e-9);
    supply_with_100_picofarads: little_capacitance(100e-12);
    weak_supply_with_100_nanofarads: weak_supply(1e3, 100e-9);
    weak_supply_with_1_nanofarad: weak_supply(1e3, 1e-9);
    weak_supply_with_100_picofarads: weak_supply(10e3, 100e-12);
    reservoir_behind_100_milliohms: remote_reservoir(100e-12, 0.1);
    reservoir_behind_1_milliohm: remote_reservoir(10e-9, 1e-3);
    supplies_in_series_over_100_milliohms: supplies_in_series(100e-12, 0.1);
    supplies_in_series_over_1_milliohm: supplies_in_series(1e-12, 1e-3);
    button_that_bounces: button();
    level_shifter: level_shift();
    spark_into_a_pin: spark(4000.0, 100e-12, 1500.0, None, false);
    spark_behind_470_ohms: spark(8000.0, 150e-12, 330.0, Some(470.0), true);
    negative_spark: spark(-8000.0, 150e-12, 330.0, Some(470.0), true);
    sparks_into_open_connectors: sparks_into_connectors();
    chip_fed_through_a_pin: back_feeding();
    supply_the_wrong_way_round: reversed();
    diodes_that_block_and_do_not: diodes_that_wake();
    serial_link_against_sparks: serial_link(esd_diode);
    sources_from_outside: injections();
    capacitor_to_a_moving_supply: coupling();
    warmer_and_colder: warming();
    sentinel_board: sentinel();
    a_supply_in_between: supply_in_between(0.0, 20e-6, 2e-3);
}

/// A dozen as they come, and some in which something was wrong once.
const USUAL: [u64; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 71, 86, 106, 109, 146, 148, 264, 304, 1000, 1008, 1010, 1036, 1041, 1102, 2001, 2003, 2167, 2300,
    2358, 2361,
];

/// What there is to say about one circuit, and whether it is bad.
fn judge(seed: u64, fidelity: Fidelity) -> (String, bool) {
    match compare(&format!("random-{seed}"), &random::circuit(seed), fidelity) {
        Ok(c) if c.agrees() => (format!("agrees {:.3} {} reltol {:e}", c.share(), c.worst().what, c.reltol), false),
        Ok(c) => (format!("differs {:.3} {}\n{}", c.share(), c.worst().what, c.table()), true),
        Err(e) if e.starts_with("the referee gave up") => (format!("not judged: {e}"), false),
        Err(e) => (format!("fails: {e}"), true),
    }
}

/// Circuits put together at random. `NIHILO_SEEDS=0..300` chooses others than usual.
#[test]
fn random_circuits() {
    if !referee() {
        return;
    }
    let seeds = random::seeds(&USUAL);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let bad = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|threads| {
        for _ in 0..3 {
            threads.spawn(|| {
                while let Some(&seed) = seeds.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    for fidelity in [Fidelity::Exact, Fidelity::Fast] {
                        let (said, wrong) = judge(seed, fidelity);
                        println!("random {seed} {fidelity:?} {said}");
                        if wrong {
                            bad.lock().unwrap().push(format!("{seed} {fidelity:?} {said}"));
                        }
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
