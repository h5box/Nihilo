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

use bench::{Bench, io, pin};
use device::{Device, ps};
use nihilo_ir::{ElementKind, PinKind};
use script::{Change, Out, Script};
use std::time::Instant;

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

/// 60 chips with 20 pins each on 400 nets and 3 supplies, with resistors in series and
/// to a supply, capacitors and transistors. One pin on every other net drives it.
#[test]
#[ignore = "measures time"]
fn large_board() {
    let mut b = Bench::new();
    for (name, volts) in [("V5", 5.0), ("V3V3", 3.3), ("V1V8", 1.8)] {
        b.supply(name, volts);
        b.source(&format!("{name}.source"), name, volts, 0.05);
        b.capacitor(&format!("{name}.bulk"), name, "GND", 22e-6);
    }
    let names: Vec<String> = (0..400).map(|i| format!("N{i}")).collect();
    let net = |i: usize| names[i % names.len()].as_str();
    let mut chips = Vec::new();
    for i in 0..60 {
        let supply = if i % 3 == 0 { "V1V8" } else { "V3V3" };
        let mut pins = vec![(pin("VDD", PinKind::PowerIn), Some(supply)), (pin("VSS", PinKind::Ground), Some("GND"))];
        for j in 0..18 {
            pins.push((io(&format!("P{j}"), PinKind::Bidir), Some(net(18 * i + 23 * j))));
        }
        chips.push(b.chip(&format!("u{i}"), Some("VDD"), 1.6, 1.5, &pins));
        b.element(&format!("c{i}"), ElementKind::Capacitor, &[supply, "GND"], &[("farads", 100e-9), ("esr", 0.02)]);
    }
    for i in 0..100 {
        b.resistor(&format!("rs{i}"), net(i), net(i + 200), 33.0);
        b.resistor(&format!("rp{i}"), net(i + 100), "V3V3", 10e3);
        b.capacitor(&format!("cn{i}"), net(i + 300), "GND", 1e-9);
    }
    for i in 0..20 {
        b.element(&format!("q{i}"), ElementKind::Nmos, &[net(7 * i), net(7 * i + 100), "GND"], &[("vto", 1.6), ("kp", 0.4), ("rds", 1.0)]);
    }
    let begun = Instant::now();
    let source = nihilo_native::circuit::source(&b.design).unwrap();
    let made = begun.elapsed();
    let d = Device::of(&b);
    let ready = begun.elapsed() - made;
    let mut s = Script::default();
    for i in (0..names.len()).step_by(2) {
        let net = d.net(&names[i]);
        let first = d.design.nets[net].pins.iter().find(|p| chips.contains(&p.part)).unwrap();
        s.square(d.numbers.pin(*first), 1e-3 + i as f64 * 10e-9, 1.1e-3, 100e3, 0.5);
    }
    println!(
        "{} parts, {} nets, {} pins: {:.0} ms for {} lines, {:.1} s to translate them",
        d.design.parts.len(),
        d.design.nets.len(),
        d.numbers.pin_count(),
        made.as_secs_f64() * 1e3,
        source.lines().count(),
        ready.as_secs_f64()
    );
    for fidelity in ["fast", "exact"] {
        let mut before = 0.0;
        for (what, until) in [("ms from plugging in", 1e-3), ("ms with 100 kHz on 200 nets", 1.02e-3)] {
            let run = d.run(&format!("{}{} end\n", s.text(), ps(until)), &[fidelity, "time"]).time();
            println!(
                "{fidelity:>5}, up to {} {what}: {:.0} ms, {:.0} events, {:.0} calls of a solver",
                until * 1e3,
                (run.seconds - before) * 1e3,
                run.events,
                run.solves
            );
            before = run.seconds;
        }
    }
}
