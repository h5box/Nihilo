//! What a report says, and where it has it from.

mod fake;

use nihilo_ir::{Design, Fidelity, Fight, Loose, NetStress, PartStress, PinRef, PinStress, SimReport, SupplyUse, Together};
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
            ..PartStress::default()
        };
        assert_eq!(*part, expected);
    }
    // Of the real parts, the pins that are neither ground nor passive nor loose.
    let names: Vec<&str> = n.pins.iter().map(|p| d.def(p.pin.part).pins[p.pin.pin].name.as_str()).collect();
    assert_eq!(names, ["P0", "P1", "P2", "P3", "VDD"]);
    for p in &n.pins {
        let before: usize = d.parts[..p.pin.part].iter().map(|part| part.pins.len()).sum();
        let at = |place: usize| (100 * (before + p.pin.pin) + place) as f64;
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

/// Ten thousand notes are enough for anyone, but no fault is lost.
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
    assert_eq!(
        faults,
        [
            ("complaint 0", true),
            ("complaint 1", true),
            ("something else", true),
            ("complaint 2", true),
            ("complaint 3", true),
            ("complaint 4", true),
            ("complaint 5", true),
            (&rest, false),
        ]
    );
    assert_eq!((log[10_002].at, log[10_007].at), (0.012000001, 0.015));
}

/// 08-17: nh_fault() tells messages apart by what they say rather than by their format string,
/// keeps exact duplicates quiet, and caps a flood of one kind with a count of what was left out.
#[test]
fn distinct_faults_with_one_format_are_kept_and_floods_are_capped() {
    let device = TALKATIVE.replace("w: Witness(1us)", "w: Witness(1s)").replace("mood 22", "mood 26");
    let (d, image) = fake::bench(&device, None);
    let r = run_scenario(&mut alone(&d, &image), &d, &d.scenarios[0], &RunOptions::default()).unwrap();
    let rogue: Vec<(&str, bool)> = r.nodes[0].log.iter().filter(|l| l.part == "rogue").map(|l| (l.text.as_str(), l.fault)).collect();
    let mut expected: Vec<(String, bool)> = vec![("alpha is not modelled".into(), true), ("beta is not modelled".into(), true)];
    for i in 0..10 {
        expected.push((format!("address 0x{:04x} is not modelled", 0x1000 + 4 * i), true));
    }
    expected.push(("10 more of the same kind are not shown (like: address 0x1000 is not modelled)".into(), false));
    let got: Vec<(String, bool)> = rogue.into_iter().map(|(s, f)| (s.to_string(), f)).collect();
    assert_eq!(got, expected);
}
