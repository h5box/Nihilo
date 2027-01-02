//! What a report says, and where it has it from.

mod fake;

use nihilo_ir::{
    Beside, Design, EventKind, Fidelity, Fight, Loose, NetStress, PartStress, PinRef, PinStress, Read, SimReport, SupplyUse, Together,
};
use nihilo_native::build::{Pieces, assemble};
use nihilo_native::{Image, RunOptions, Session, SessionOptions, run_scenario};

const DEVICE: &str = r#"
use test/chip, test/terminal, test/button, passive, world/bench-supply
device Bench {
    net VDD 5V
    net GND ground
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    chip.P1 -- key: Button -- GND
    chip.P0 -- led: Res(1k) -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        term: Terminal
        term.GND -- GND
        term.RX -- chip.P2
        term.TX -- chip.P3
    }
}
scenario press for 100ms {
    at 10ms press key for 5ms
    at 30ms press key for 5ms
    expect term "abcd" by 40ms
    expect volts VDD 4.9V..5.1V from 1ms
}
"#;

fn alone(d: &Design, image: &Image) -> Session {
    Session::start(image, d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap()
}

/// The whole way, once: a text, a design, an image, a session, a report.
#[test]
fn from_a_text_to_a_report() {
    let (d, image) = fake::bench(DEVICE, Some(fake::program("poll", &[])));
    let r = run_scenario(&mut alone(&d, &image), &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    assert_eq!((r.scenario.as_str(), r.fidelity, r.passed, r.seconds), ("press", Fidelity::Fast, true, 0.1));
    let checks: Vec<(&str, u32, bool, &str)> =
        r.checks.iter().map(|c| (c.text.as_str(), c.span.as_ref().unwrap().line, c.passed, c.measured.as_str())).collect();
    let expected = [("expect term \"abcd\" by 40ms", 24, true, "at 35.084ms"), ("expect volts VDD 4.9V..5.1V from 1ms", 25, true, "5V")];
    assert_eq!(checks, expected);
    let n = &r.nodes[0];
    // The model of the chip could say something as well.
    let said = [("chip".to_string(), String::new()), ("term".to_string(), "abcd".to_string())];
    assert_eq!((r.nodes.len(), &n.consoles), (1, &said.into()));
    // The end of the line has not come yet.
    let ends = [("chip".to_string(), vec![]), ("term".to_string(), vec![r.checks[0].at.unwrap()])];
    assert_eq!(n.lines, ends.into());
    assert!(n.log.is_empty() && n.frames.is_empty() && n.waves.is_empty());
    assert_eq!((n.parts.len(), n.nets.len()), (d.parts.len(), d.nets.len()));
    let f = n.firmware[0];
    assert_eq!((f.flash_bytes, f.flash_total, f.ram_total), (1024, 16384, 2048));
    // It survives its own file format.
    let text = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<SimReport>(&text).unwrap().checks, r.checks);
}

/// Every number of the circuit arrives under its own name and at the thing it
/// belongs to: here they are labels, 100 for the number of the thing and 1 for the
/// place in rt/nh_circuit.h.
#[test]
fn every_number_in_its_place() {
    let p = fake::project(DEVICE);
    let d = fake::compile(&p);
    let circuit = fake::circuit(&d).replace("fake_labelled = false", "fake_labelled = true");
    let image = assemble(&p, &d, &Pieces { circuit_files: fake::CIRCUIT, circuit, code: Vec::new(), bodies: None }).unwrap();
    let mut s = alone(&d, &image);
    s.run_until(0.25).unwrap();
    s.begin(&d, &d.scenarios[0], &RunOptions::default()).unwrap();
    // No time has passed, so there is no average but the last value.
    let n = &s.report().unwrap()[0];
    assert_eq!((n.supply.avg_amps, n.parts[1].avg_amps, n.parts[1].avg_watts, n.nets[1].avg_volts), (0.0, 0.0, 0.0, 104.0));
    s.run_until(0.75).unwrap();
    let n = &s.report().unwrap()[0];
    assert_eq!(
        n.supply,
        SupplyUse { avg_amps: 1.0 / 0.5, peak_amps: 2.0, joules: 3.0, peak_at: (4.0 - 0.25e12) / 1e12, ..SupplyUse::default() }
    );
    for (i, part) in n.parts.iter().enumerate() {
        let at = |place: usize| (100 * i + place) as f64;
        let expected = PartStress {
            avg_amps: at(1) / 0.5,
            peak_amps: at(2),
            peak_volts: at(3),
            avg_watts: at(4) / 0.5,
            peak_watts: at(5),
            together: Some(Together { times: at(6) as u64, with: i, seconds: at(8), amps: at(9), watts: at(10) / 0.5 }),
            loose: Some(Loose { seconds: at(11), from: (at(12) - 0.25e12) / 1e12, volts: at(13), across: at(14), on: true }),
            gate_volts: Some(at(16)),
            beside: Some(Beside { avg_amps: at(17) / 0.5, peak_amps: at(18), peak_volts: at(19), second_amps: 0.0 }),
            ..PartStress::default()
        };
        assert_eq!(*part, expected);
    }
    // Of the real parts, the pins that are neither ground nor passive nor loose.
    let names: Vec<&str> = n.pins.iter().map(|p| d.def(p.pin.part).pins[p.pin.pin].name.as_str()).collect();
    assert_eq!(names, ["P0", "P1", "P2", "P3", "VDD"]);
    for p in &n.pins {
        let before: usize = d.parts[..p.pin.part].iter().map(|part| part.pins.len()).sum();
        let number = before + p.pin.pin;
        let at = |place: usize| (100 * number + place) as f64;
        let expected = PinStress {
            pin: p.pin,
            min_volts: at(1),
            max_volts: at(2),
            over_supply_volts: at(3),
            drive_amps: at(4),
            clamp_amps: at(5),
            clamp_sustained_amps: at(6),
            clamp_coulombs: at(7),
            doubtful: at(8) as u64,
            held: p.held,
            read: (number > 0).then(|| Read { apart: at(9), from: (number > 1).then_some(PinRef { part: 0, pin: 0 }) }),
        };
        assert_eq!(*p, expected);
    }
    assert_eq!(n.nets.len(), d.nets.len());
    for (i, net) in n.nets.iter().enumerate() {
        let at = |place: usize| (100 * i + place) as f64;
        let seen = |v: f64| (i > 0).then_some(v);
        let expected = NetStress {
            min_volts: at(1),
            max_volts: at(2),
            held_min_volts: at(23),
            held_max_volts: at(24),
            avg_volts: at(3) / 0.5,
            final_volts: at(4),
            // In seconds since the scenario began.
            settled_at: seen(at(5) - 0.25),
            settled_min_volts: at(6),
            settled_max_volts: at(7),
            lowest_high: seen(at(8)),
            highest_low: seen(at(9)),
            rise_seconds: at(10),
            fall_seconds: at(11),
            edges: (at(12) + at(13)) as u64,
            swings: at(19) as u64,
            fastest: 0.0,
            // Pins 0 and 1 of the first part.
            fight: (i > 0).then(|| Fight {
                times: at(15) as u64,
                seconds: at(16),
                longest: at(17),
                from: (at(18) - 0.25e12) / 1e12,
                high: PinRef { part: 0, pin: i.min(1) },
                low: PinRef { part: 0, pin: 0 },
                volts: at(21),
                amps: at(22),
            }),
        };
        assert_eq!(*net, expected);
    }
}

const TALKATIVE: &str = r#"
use test/witness, test/rogue, world/bench-supply
device Talkative {
    net VDD 5V
    net GND ground
    w: Witness(1us)
    w.VDD -- VDD
    w.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        rogue: Rogue
        rogue.X -- w.OUT
        rogue.GND -- GND
    }
}
scenario talk for 15ms {
    at 12ms set rogue.mood 22
}
"#;

/// Ten thousand notes are enough for anyone, but no kind of fault is lost, and none for another that is only like it.
#[test]
fn a_log_that_is_full() {
    let (d, image) = fake::bench(TALKATIVE, None);
    let r = run_scenario(&mut alone(&d, &image), &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    let log = &r.nodes[0].log;
    let on: u64 = log[0].text.strip_prefix("power 1 @").unwrap().parse().unwrap();
    for (i, line) in log[..10_000].iter().enumerate().skip(1) {
        assert_eq!(line.text, format!("wake {i} @{}", on + 1_000_000 * i as u64));
    }
    let faults: Vec<(&str, bool)> = log[10_000..].iter().map(|l| (l.text.as_str(), l.fault)).collect();
    // The rogue says three times that it is still here.
    let notes = 1 + (15_000_000_000 - on) / 1_000_000 + 3;
    let rest = format!("{} more notes are not shown", notes - 10_000);
    let more = "2 more like these, with other numbers or names, are not shown";
    let want = ["complaint 0", "complaint 1", "something else", "complaint 2", "complaint 3", more].map(|text| (text, true));
    assert_eq!(faults[..6], want);
    assert_eq!(faults[6..], [(rest.as_str(), false)]);
    assert_eq!((log[10_002].at, log[10_003].at, log[10_006].at), (0.012000001, 0.013000001, 0.015));
}

/// What a bridge does is known from the edges at the input of its driver, here behind a resistor: ten pulses of 50 us every 100 us, then
/// high for 10 ms, then low. And what the scenario does: a finger comes at once and goes again, a supply that rises for a millisecond does not.
#[test]
fn events_from_which_readings_are_counted() {
    let source = DEVICE.replace("test/button,", "test/button, test/stage,").replace(
        "chip.P0 -- led: Res(1k) -- GND",
        "chip.P0 -- series: Res(100) -- stage.IN\n    stage: Stage\n    stage.VDD -- VDD\n    stage.VSS -- GND",
    );
    let begin = source.find("scenario press").unwrap();
    let source = source[..begin].to_string()
        + "scenario moves for 20ms {\n    at 1ms set power.volts 5V\n    at 2ms set power.volts 4.9V over 1ms\n    at 10ms press key for 5ms\n}\n";
    let (d, image) = fake::bench(&source, Some(fake::program("burst", &[])));
    let run =
        |readings| run_scenario(&mut alone(&d, &image), &d, &d.scenarios[0], &RunOptions { readings, ..RunOptions::default() }).unwrap();
    let events = run(true).nodes[0].events.clone();
    let bridge: Vec<_> = events.iter().filter(|e| matches!(e.what, EventKind::Pulses | EventKind::Gates(_))).copied().collect();
    let what: Vec<_> = bridge.iter().map(|e| e.what).collect();
    assert_eq!(what, [EventKind::Pulses, EventKind::Gates(1), EventKind::Gates(0)]);
    let near = |a: f64, b: f64, by: f64| (a - b).abs() < by;
    assert!(near(bridge[1].at - bridge[0].at, 10.0 * 100e-6, 20e-6) && near(bridge[2].at - bridge[1].at, 10e-3, 20e-6), "{bridge:?}");
    let asked: Vec<_> = events.iter().filter(|e| !bridge.contains(e)).map(|e| (e.at, matches!(e.what, EventKind::Jolted(_)))).collect();
    assert_eq!(asked, [(1e-3, false), (2e-3, false), (10e-3, true), (15e-3, true)]);
    assert!(run(false).nodes[0].events.is_empty());
}
