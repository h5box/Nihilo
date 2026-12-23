//! How fast the circuit is. Prints, and judges nothing, because that depends on the
//! machine and on what else it does:
//!
//!     cargo test -p nihilo-native --test circuit_speed -- --ignored --nocapture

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
#[path = "circuit/script.rs"]
#[allow(dead_code)]
mod script;
#[allow(dead_code)]
mod spice;

use bench::Bench;
use device::{Device, ps};
use script::{Change, Out, Script};

/// The fastest of some runs of `seconds`, less what the first `skipped` take.
fn time(name: &str, bench: &Bench, script: &Script, skipped: f64, seconds: f64) {
    let d = Device::of(bench);
    for fidelity in ["fast", "exact"] {
        let best = |until: f64| {
            let text = format!("{}{} end\n", script.text(), ps(until));
            let runs = (0..5).map(|_| d.run(&text, &[fidelity, "time"]).time());
            runs.min_by(|a, b| a.seconds.total_cmp(&b.seconds)).unwrap()
        };
        let (start, all) = (best(skipped), best(seconds));
        let took = all.seconds - start.seconds;
        let (events, solves) = (all.events - start.events, all.solves - start.solves);
        println!(
            "{name:>8} {fidelity:>5}: {:7.2} x real time; {:.0} events, {:.0} ns each; {:.0} calls of a solver, {:.0} ns each",
            (seconds - skipped) / took,
            events,
            took / events * 1e9,
            solves,
            took / solves * 1e9
        );
    }
    println!("{:>15} {}", "", d.program().display());
}

#[test]
#[ignore = "measures time"]
fn speed() {
    // 400 kHz on two pull-ups, with data that changes at every other clock.
    let mut bus = cases::bus();
    let (scl, sda) = (bus.pin("u1.SCL"), bus.pin("u1.SDA"));
    bus.script = Script::default();
    let mut dice = 1u32;
    for i in 0..4000 {
        let t = 100e-6 + i as f64 * 2.5e-6;
        bus.script.at(t, Change::Drive(scl, Out::Low));
        dice = dice.wrapping_mul(1664525).wrapping_add(1013904223);
        bus.script.at(t + 0.2e-6, Change::Drive(sda, if dice >> 31 == 1 { Out::High } else { Out::Low }));
        bus.script.at(t + 1.3e-6, Change::Drive(scl, Out::High));
    }
    time("bus", &bus.bench, &bus.script, 100e-6, 10.1e-3);

    let mut buzzer = cases::buzzer();
    let tone = buzzer.pin("u1.P1");
    buzzer.script = Script::default();
    buzzer.script.square(tone, 100e-6, 40e-3, 2700.0, 0.5);
    time("buzzer", &buzzer.bench, &buzzer.script, 100e-6, 37.137e-3);

    // From plugging in to unplugging, with everything the board has.
    let board = cases::sentinel();
    time("sentinel", &board.bench, &board.script, 0.0, board.seconds);
}
