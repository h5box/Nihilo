//! Several controllers on one board. What one of them does while the other one answers is
//! compared with what it does alone, when everything the other one did is done by hand at the
//! same moments: one core against the rest of a device is what the other tests are about.

mod fake;

use fake::Random;
use nihilo_ir::{Action, Design, SimReport, Step};
use nihilo_native::session::Seen;
use nihilo_native::{Image, RunOptions, Session};
use std::collections::BTreeMap;

/// Numbers of `nh_saw` in rt/core.h.
const EDGE: u8 = 6;
const WAKE: u8 = 12;
/// Picoseconds from a change of a pin to its edges in tests/fake/circuit.c.
const DELAY: u64 = 1000;
const LENGTH: f64 = 0.1;

/// P0 and P2 are outputs, the second one of the serial port; P1 and P3 are its inputs.
const CHIPS: [&str; 3] = ["a", "b", "c"];

fn chip(name: &str) -> String {
    format!("{name}: Chip\n{name}.VDD -- VDD\n{name}.VSS -- GND\n")
}

fn device(parts: &str, harness: &str) -> String {
    format!(
        "use test/chip, test/hands, world/bench-supply
device Many {{
    net VDD 5V
    net GND ground
    {parts}
    harness {{
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        {harness}
    }}
}}
scenario run for {}ms {{ }}
",
        LENGTH * 1e3
    )
}

/// Each one hears the next one, the last one the first.
fn ring(count: usize) -> String {
    let parts: String = CHIPS[..count].iter().map(|c| chip(c)).collect();
    let wires = (0..count).map(|i| {
        let (from, to) = (CHIPS[(i + 1) % count], CHIPS[i]);
        format!("{from}.P0 -- {to}.P1\n{from}.P2 -- {to}.P3\n")
    });
    device(&(parts + &wires.collect::<String>()), "")
}

fn chaos(seed: u64, alone: u64) -> Option<nihilo_native::build::Code> {
    Some(fake::program("chaos", &[("SEED", seed), ("ALONE", alone)]))
}

/// What there was to see, and the report.
fn run(d: &Design, image: &Image, witness: bool) -> (Vec<Seen>, SimReport) {
    let sc = fake::scenario(d, "run");
    let mut s = if witness { fake::witnessed(image, d, sc) } else { fake::start(image, d, sc) };
    s.begin(d, sc, &RunOptions::default()).unwrap();
    s.run_until(sc.duration).unwrap();
    let mut report = s.finish().unwrap();
    report.host_seconds = 0.0;
    let seen = if witness { s.seen().unwrap().remove(0) } else { Vec::new() };
    (seen, report)
}

/// Edges and wake-ups of a part: when, which kind, which pin and level.
fn events(d: &Design, seen: &[Seen], part: &str) -> Vec<(u64, u8, i32)> {
    let part = d.part_by_path(part).unwrap();
    seen.iter().filter(|e| usize::from(e.part) == part && [EDGE, WAKE].contains(&e.what)).map(|e| (e.at, e.what, e.detail)).collect()
}

/// One chip whose two inputs are moved as in `events`.
fn by_hand(code: Option<nihilo_native::build::Code>, events: &[(u64, u8, i32)]) -> (Design, Image) {
    let harness = "hands: Hands\nhands.GND -- GND\nhands.C -- a.P1\nhands.D -- a.P3\n";
    let p = fake::project(&device(&chip("a"), harness));
    let mut d = fake::compile(&p);
    let hands = d.part_by_path("hands").unwrap();
    // By moment what has become of each wire: C is bit 2, D is bit 3; A and B are let go.
    let mut turns: BTreeMap<u64, Vec<(i32, i32)>> = BTreeMap::new();
    for (at, _, detail) in events.iter().filter(|e| e.1 == EDGE && [1, 3].contains(&(e.2 / 2))) {
        turns.entry(*at - DELAY).or_default().push((detail / 2, detail % 2));
    }
    // Nobody drives anything yet. The wires are low from the start, and `a` does not pull them up
    // before the other one would have driven them.
    let mut byte = 3u8;
    turns.insert(0, Vec::new());
    let steps = turns.into_iter().map(|(at, edges)| {
        for (pin, level) in edges {
            let bit = if pin == 1 { 4 } else { 8 };
            byte = if level == 1 { byte | bit } else { byte & !bit };
        }
        Step { at: at as f64 / 1e12, node: None, action: Action::Send { part: hands, bytes: vec![byte] } }
    });
    d.scenarios[0].steps = steps.collect();
    let image = fake::build(&p, &d, code);
    (d, image)
}

fn used(d: &Design, r: &SimReport, chip: &str) -> (f64, u64, u32) {
    let id = d.part_by_path(chip).unwrap();
    let f = r.nodes[0].firmware.iter().find(|f| f.chip == id).unwrap();
    (f.busy, f.instructions, f.stack_bytes)
}

/// Programs that do everything, depend on what they read, and wake each other.
#[test]
fn each_one_as_if_it_were_alone() {
    let mut r = Random(0xc04e5);
    for round in 0..fake::rounds(6) {
        let count = 2 + round as usize % 2;
        let seeds: Vec<u64> = (0..count).map(|_| r.below(1 << 32) | 1).collect();
        let p = fake::project(&ring(count));
        let d = fake::compile(&p);
        let image = fake::build_all(&p, &d, seeds.iter().map(|s| chaos(*s, 0)).collect());
        let (seen, report) = run(&d, &image, true);
        // Nobody looks on, so chips are told of edges while they are on their way.
        assert!(run(&d, &image, false).1 == report, "round {round}: with and without a witness");
        // Programs that leave for everything instead of letting others have their turns.
        let leaving = fake::build_all(&p, &d, seeds.iter().map(|s| chaos(*s, 1)).collect());
        assert!(run(&d, &leaving, true) == (seen.clone(), report.clone()), "round {round}: on the way and one after the other");
        for (i, seed) in seeds.iter().enumerate() {
            let here = events(&d, &seen, CHIPS[i]);
            let heard = here.iter().filter(|e| e.1 == EDGE && [2, 3, 6, 7].contains(&e.2)).count();
            assert!(heard > 100, "round {round}: `{}` heard {heard} edges", CHIPS[i]);
            let (single, image) = by_hand(chaos(*seed, 0), &here);
            let (seen, alone) = run(&single, &image, true);
            let there = events(&single, &seen, "a");
            let differs = here.iter().zip(&there).position(|(x, y)| x != y);
            assert_eq!(differs.map(|i| (here[i], there[i])), None, "round {round}, `{}`", CHIPS[i]);
            assert_eq!(here.len(), there.len());
            assert_eq!(used(&d, &report, CHIPS[i]), used(&single, &alone, "a"), "round {round}, `{}`", CHIPS[i]);
        }
    }
}

/// Where a run is cut changes nothing, and neither do a snapshot and what came after it.
#[test]
fn cuts_and_snapshots() {
    let p = fake::project(&ring(3));
    let d = fake::compile(&p);
    let image = fake::build_all(&p, &d, vec![chaos(0x1234567, 0), chaos(0x7654321, 0), chaos(0xabcdef1, 0)]);
    let (seen, whole) = run(&d, &image, true);
    let sc = fake::scenario(&d, "run");
    let end = |s: &mut Session| {
        s.run_until(sc.duration).unwrap();
        let mut report = s.finish().unwrap();
        report.host_seconds = 0.0;
        (report, s.snapshot().unwrap().bytes().unwrap().to_vec())
    };
    let begun = || {
        let mut s = fake::start(&image, &d, sc);
        s.begin(&d, sc, &RunOptions::default()).unwrap();
        s
    };
    let at_once = end(&mut begun());
    assert!(at_once.0 == whole);
    let mut r = Random(0x5eed);
    for round in 0..fake::rounds(4) {
        let mut stops: Vec<f64> =
            (0..2000).map(|_| (r.pick(&seen).at as f64 + r.below(3) as f64 - 1.0) * 1e-12).filter(|t| (0.0..LENGTH).contains(t)).collect();
        stops.sort_by(f64::total_cmp);
        let mut s = begun();
        let half = stops.len() / 2;
        stops[..half].iter().for_each(|t| s.run_until(*t).unwrap());
        let kept = s.snapshot().unwrap();
        stops[half..].iter().for_each(|t| s.run_until(*t).unwrap());
        assert!(end(&mut s) == at_once, "round {round}: cut");
        s.restore(&kept).unwrap();
        assert!(end(&mut s) == at_once, "round {round}: from a snapshot");
    }
}

/// Two of a type with the same program have it once; one without a program does nothing.
#[test]
fn one_program_for_two_and_none_for_the_third() {
    let p = fake::project(&ring(3));
    let d = fake::compile(&p);
    let image = fake::build_all(&p, &d, vec![chaos(5, 0), None, chaos(5, 0)]);
    let (seen, report) = run(&d, &image, true);
    let chips: Vec<&str> = report.nodes[0].firmware.iter().map(|f| d.parts[f.chip].path.as_str()).collect();
    assert_eq!(chips, ["a", "c"]);
    assert!(events(&d, &seen, "c").len() > 1000);
    // All that `a` hears of `b` is that nobody pulls P1 down when it pulls it up itself.
    let heard = |pin: i32| events(&d, &seen, "a").iter().filter(|e| e.1 == EDGE && e.2 / 2 == pin).count();
    assert_eq!((heard(1), heard(3)), (1, 0));
}
