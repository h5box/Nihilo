//! Several devices side by side, each talking to the next.

mod fake;

use nihilo_ir::{Expectation, SimReport};
use nihilo_native::session::Tweaks;
use nihilo_native::{Injection, RunOptions, Session};

const RELAY: &str = r#"
use test/chip, test/terminal, test/display, passive, world/bench-supply
device Relays {
    net VDD 5V
    net GND ground
    net TAP
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    sign: Sign
    sign.VDD -- VDD
    sign.VSS -- GND
    VDD -- rtop: Res(1k) -- TAP -- rlow: Res(10k) -- GND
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
// Each device passes on what it hears with a `+` at the end.
scenario relay for 40ms {
    nodes 3 chain term
    at 1ms node 0 send term "a line\n"
    at 9ms node 1 send term "two\n"
    at 12ms node 1 set sign.lamps 5
    at 13ms node 2 pulse power.volts 3V for 10ms
    expect node 0 term "a line+\n" by 10ms
    expect node 1 term "a line++\n" by 20ms
    expect node 2 term "a line+++\n" by 20ms
    expect node 1 term "two+\n"
    expect node 2 term "two++\n"
    expect term never "two+++"
    expect lit sign 5..5
    expect volts VDD 5V..5V from 1ms
}
scenario alone for 40ms { nodes 3 }
scenario counted for 2ms {
    nodes 3
    at 1ms set sign.numbered 1
    expect lit sign 1..3
}
"#;

/// Of `nh_saw` in rt/core.h.
const TYPE: u8 = 3;
const WAKE: u8 = 12;
const LINK_DELAY: f64 = 100e-6;

fn relayed(image: &nihilo_native::Image, d: &nihilo_ir::Design, tweaks: Tweaks) -> (SimReport, Vec<u8>, Session) {
    let sc = fake::scenario(d, "relay");
    let mut s = Session::start_with(image, d, &fake::options(sc), &tweaks).unwrap();
    let r = nihilo_native::run_scenario(&mut s, d, sc, &RunOptions::default()).unwrap();
    let state = s.snapshot().unwrap().bytes().unwrap().to_vec();
    (SimReport { host_seconds: 0.0, ..r }, state, s)
}

#[test]
fn three_devices_pass_on_text() {
    let (d, image) = fake::bench(RELAY, Some(fake::program("relay", &[])));
    let (r, _, mut s) = relayed(&image, &d, Tweaks { witness: true, ..Tweaks::default() });
    let said: Vec<&str> = r.nodes.iter().map(|n| n.consoles["term"].as_str()).collect();
    assert_eq!(said, ["a line+\n", "a line++\ntwo+\n", "a line+++\ntwo++\n"]);
    // Expectations for all devices have a result for each, in the order of the source.
    let results: Vec<(usize, bool, &str)> = r.checks.iter().map(|c| (c.node, c.passed, c.measured.as_str())).collect();
    assert!(results[..5].iter().zip([0, 1, 2, 1, 2]).all(|(r, node)| r.0 == node && r.1), "{results:?}");
    let rest = [
        (0, true, "not received"),
        (1, true, "not received"),
        (2, true, "not received"),
        (0, false, "0 pixels"),
        (1, true, "5 pixels"),
        (2, false, "0 pixels"),
        (0, true, "5V"),
        (1, true, "5V"),
        (2, false, "3V..5V"),
    ];
    assert_eq!(results[5..], rest);

    // Each line has the moment in which it was complete.
    let lines: Vec<&[f64]> = r.nodes.iter().map(|n| &n.lines["term"][..]).collect();
    let decided = |i: usize| r.checks[i].at.unwrap();
    assert_eq!(lines, [&[decided(0)][..], &[decided(1), decided(3)], &[decided(2), decided(4)]]);

    // What one terminal shows, the next one types 100 us later.
    let seen = s.seen().unwrap();
    let typed: Vec<Vec<u64>> = seen.iter().map(|n| n.iter().filter(|e| e.what == TYPE).map(|e| e.at).collect()).collect();
    assert_eq!(typed.iter().map(Vec::len).collect::<Vec<_>>(), [7, 8 + 4, 9 + 5]);
    for (check, letter) in [(0, 7), (1, 8)] {
        let shown = (r.checks[check].at.unwrap() + LINK_DELAY) * 1e12;
        assert_eq!(typed[check + 1][letter], shown.round() as u64);
    }
}

#[test]
fn neither_order_nor_threads_matter() {
    // At 91 MHz an instruction begins at 100 us, where the core is waiting.
    for clock in [&[][..], &[("CYCLE", 11_000_000), ("BAUD", 789)]] {
        let (d, image) = fake::bench(RELAY, Some(fake::program("relay", clock)));
        let run = |backwards| {
            let (r, state, _) = relayed(&image, &d, Tweaks { backwards, ..Tweaks::default() });
            (r, state)
        };
        let one = run(false);
        assert_eq!(one.0.nodes[2].consoles["term"], "a line+++\ntwo++\n");
        std::thread::scope(|scope| {
            let others: Vec<_> = (0..8).map(|i| scope.spawn(move || run(i % 2 == 1))).collect();
            for other in others {
                assert!(other.join().unwrap() == one);
            }
        });
    }
}

#[test]
fn one_of_several_is_touched() {
    let (d, image) = fake::bench(RELAY, Some(fake::program("relay", &[])));
    let (tap, term) = (d.nets.iter().position(|n| n.name == "TAP").unwrap(), d.part_by_path("term").unwrap());
    let mut s = fake::start(&image, &d, fake::scenario(&d, "alone"));
    s.run_until(1e-3).unwrap();
    let volts = |s: &mut Session| [0, 1, 2].map(|node| s.volts(node, tap).unwrap());
    s.inject(Some(1), tap, Injection::Source { volts: 2.0, ohms: 0.0 }).unwrap();
    s.run_until(2e-3).unwrap();
    assert_eq!(volts(&mut s), [5.0, 2.0, 5.0]);
    s.inject(None, tap, Injection::Source { volts: 1.0, ohms: 0.0 }).unwrap();
    s.run_until(3e-3).unwrap();
    assert_eq!(volts(&mut s), [1.0; 3]);
    s.inject(None, tap, Injection::None).unwrap();
    s.param(Some(2), d.part_by_path("rtop").unwrap(), "r", "ohms", 20e3).unwrap();
    s.run_until(4e-3).unwrap();
    assert_eq!(volts(&mut s), [5.0, 5.0, 0.0]);
    s.hold_core(Some(0), true).unwrap();
    s.send(None, term, b"?").unwrap();
    s.run_until(10e-3).unwrap();
    // Without a chain nobody hears the others.
    let said: Vec<String> = s.report().unwrap().iter().map(|n| n.consoles["term"].clone()).collect();
    assert_eq!(said, ["", "?", "?"]);
}

/// Models may ask which one they belong to.
#[test]
fn each_has_its_number() {
    let (d, image) = fake::bench(RELAY, Some(fake::program("relay", &[])));
    let r = fake::run(&image, &d, "counted");
    let lit: Vec<&str> = r.checks.iter().map(|c| c.measured.as_str()).collect();
    assert_eq!(lit, ["1 pixels", "2 pixels", "3 pixels"]);
}

/// Terminals that say something as soon as they are on, while the one behind them
/// has yet to come on and to read what was typed before.
#[test]
fn words_at_power_up() {
    let source = RELAY.replace("term: Terminal", "term: Terminal(115200baud, 5V, 3)");
    let (d, image) = fake::bench(&source, Some(fake::program("relay", &[])));
    let mut sc = fake::scenario(&d, "alone").clone();
    sc.chain = d.part_by_path("term");
    let step = |node, at, text: &str| nihilo_ir::Step {
        node: Some(node),
        at,
        action: nihilo_ir::Action::Send { part: sc.chain.unwrap(), bytes: text.into() },
    };
    sc.steps = vec![step(1, 0.0, "a\n"), step(2, 0.0, "b\n"), step(1, 99e-6, "c\n")];
    let tweaks = Tweaks { witness: true, ..Tweaks::default() };
    let mut s = Session::start_with(&image, &d, &fake::options(&sc), &tweaks).unwrap();
    nihilo_native::run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
    let typed: Vec<(u64, u8)> = s.seen().unwrap()[1].iter().filter(|e| e.what == TYPE).map(|e| (e.at, e.detail as u8)).collect();
    // In the order of time: what the scenario typed at 0 and at 99 us, then the
    // greeting of the neighbour, which takes 100 us.
    assert_eq!(typed[..4], [(1, b'a'), (1, b'\n'), (99_000_000, b'c'), (99_000_000, b'\n')]);
    assert_eq!(typed[4..7], [(100_000_000, b'!'); 3]);
}

/// A letter takes 100 us, and devices go on in turns that are a little shorter: here
/// its reader wakes up at the very moment when it arrives.
#[test]
fn a_letter_after_the_end_of_a_turn() {
    let source = RELAY.replace("term: Terminal", "term: Terminal(115200baud, 5V, 1)");
    // The supply shows after 1 ns.
    let source = source.replace("    harness {", "    w: Witness(99.999us)\n    w.VDD -- VDD\n    w.VSS -- GND\n    harness {");
    let (d, image) = fake::bench(&source.replace("use test/chip", "use test/witness, test/chip"), None);
    let mut sc = fake::scenario(&d, "alone").clone();
    sc.chain = d.part_by_path("term");
    for backwards in [false, true] {
        let tweaks = Tweaks { witness: true, backwards, ..Tweaks::default() };
        let mut s = Session::start_with(&image, &d, &fake::options(&sc), &tweaks).unwrap();
        nihilo_native::run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
        for seen in &s.seen().unwrap()[1..] {
            let then: Vec<u8> = seen.iter().filter(|e| e.at == 100_000_000).map(|e| e.what).collect();
            // The letter, the terminal that sends it on, and the witness.
            assert_eq!(then, [TYPE, WAKE, WAKE], "backwards: {backwards}");
        }
    }
}

/// A core may stand right where a turn ends, with nothing else to come for long: at
/// 1 GHz an instruction begins at most multiples of 100 us.
#[test]
fn a_core_at_the_end_of_a_turn() {
    let (d, image) = fake::bench(RELAY, Some(fake::program("blink", &[("CYCLE", 1_000_000)])));
    let mut sc = fake::scenario(&d, "alone").clone();
    (sc.chain, sc.duration) = (d.part_by_path("term"), 2e-3);
    let run = |backwards| {
        let tweaks = Tweaks { backwards, patience: 1.0, ..Tweaks::default() };
        let mut s = Session::start_with(&image, &d, &fake::options(&sc), &tweaks).unwrap();
        nihilo_native::run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
        s.snapshot().unwrap()
    };
    assert_eq!(run(false).bytes().unwrap(), run(true).bytes().unwrap());
}

/// A chain of the length that a scenario may have.
#[test]
fn a_long_chain() {
    let (d, image) = fake::bench(RELAY, Some(fake::program("relay", &[])));
    let mut sc = fake::scenario(&d, "relay").clone();
    (sc.nodes, sc.duration) = (64, 0.6);
    sc.steps.truncate(1);
    let text = "a line".to_string() + &"+".repeat(64) + "\n";
    sc.expects.truncate(1);
    sc.expects[0].node = Some(63);
    let Expectation::Received { text: t, by, .. } = &mut sc.expects[0].check else { panic!() };
    (*t, *by) = (text, 0.6);
    let r = nihilo_native::run_scenario(&mut fake::start(&image, &d, &sc), &d, &sc, &RunOptions::default()).unwrap();
    assert!(r.passed, "{:?}", r.checks);
}
