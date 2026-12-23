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
    capacitor_to_a_moving_supply: coupling();
    warmer_and_colder: warming();
    sentinel_board: sentinel();
}

/// Circuits put together at random. `NIHILO_SEEDS=0..300` chooses others than usual.
#[test]
fn random_circuits() {
    if !referee() {
        return;
    }
    let chosen = std::env::var("NIHILO_SEEDS").unwrap_or("0..24".into());
    let (from, to) = chosen.split_once("..").expect("NIHILO_SEEDS is a range");
    let (from, to): (u64, u64) = (from.parse().unwrap(), to.parse().unwrap());
    let next = std::sync::atomic::AtomicU64::new(from);
    let bad = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|threads| {
        for _ in 0..3 {
            threads.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= to {
                        break;
                    }
                    for fidelity in [Fidelity::Exact, Fidelity::Fast] {
                        let said = match compare(&format!("random-{seed}"), &random::circuit(seed), fidelity) {
                            Ok(c) if c.share() <= 1.0 => format!("agrees {:.3} {}", c.share(), c.worst().what),
                            Ok(c) => {
                                bad.lock().unwrap().push(seed);
                                format!("differs {:.3} {}\n{}", c.share(), c.worst().what, c.table())
                            }
                            Err(e) if e.starts_with("the referee gave up") => format!("not judged: {e}"),
                            Err(e) => {
                                bad.lock().unwrap().push(seed);
                                format!("fails: {e}")
                            }
                        };
                        println!("random {seed} {fidelity:?} {said}");
                    }
                }
            });
        }
    });
    let bad = bad.into_inner().unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
