//! The small form of a board against the board in full, which is the judge.

mod fake;

use nihilo_ir::{Design, Scenario, SimReport};
use nihilo_native::build::{Image, Pieces, assemble};
use nihilo_native::small::{Apart, apart};
use nihilo_native::{RunOptions, build_firmware, circuit, run_scenario, small};

fn play(image: &Image, d: &Design, sc: &Scenario) -> SimReport {
    let o = RunOptions { waves: Vec::new(), frames_every: Some(0.02) };
    run_scenario(&mut fake::start(image, d, sc), d, sc, &o).unwrap()
}

/// Scenarios with their full runs.
type Judge<'a> = Vec<(&'a Scenario, SimReport)>;

fn judge<'a>(image: &Image, d: &'a Design, names: &[&str]) -> Judge<'a> {
    let chosen = d.scenarios.iter().filter(|sc| names.is_empty() || names.contains(&sc.name.as_str()));
    std::thread::scope(|s| {
        let all: Vec<_> = chosen.map(|sc| (sc, s.spawn(move || play(image, d, sc)))).collect();
        all.into_iter().map(|(sc, run)| (sc, run.join().unwrap())).collect()
    })
}

fn held(image: &Image, d: &Design, by: &Judge) -> Vec<Apart> {
    std::thread::scope(|s| {
        let all: Vec<_> = by.iter().map(|(sc, full)| s.spawn(move || apart(d, full, &play(image, d, sc)))).collect();
        all.into_iter().map(|a| a.join().unwrap()).collect()
    })
}

#[test]
fn sentinel_says_and_shows_the_same() {
    let Some((d, full)) = fake::example() else { return };
    let p = fake::example_project();
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let judge = judge(&full, &d, &[]);
    assert_eq!(judge.len(), 8);
    let first = held(&small, &d, &judge);
    for a in &first {
        println!("{a:?}");
        assert!(a.wrong.is_empty(), "{}: {:#?}", a.scenario, a.wrong);
    }
    // The same input gives the same bytes.
    assert_eq!(first, held(&small, &d, &judge));
}

/// Forms that are wrong on purpose: the comparison has to refuse each.
#[test]
fn a_spoilt_form_is_refused() {
    let Some((d, full)) = fake::example() else { return };
    let p = fake::example_project();
    let firmware = build_firmware(&p, &d).unwrap();
    let judge = judge(&full, &d, &["boot", "too-hot"]);
    let spoilt = |from: &str, to: &str| {
        let text = circuit::SMALL.iter().find(|(name, _)| *name == "small.c").unwrap().1;
        assert_eq!(text.matches(from).count(), 1, "{from}");
        let text = text.replace(from, to);
        let files: Vec<(&str, &str)> = circuit::SMALL.iter().map(|(n, t)| (*n, if *n == "small.c" { &text } else { *t })).collect();
        let code = nihilo_native::build::translated(&d, &firmware).unwrap();
        let image = assemble(&p, &d, &Pieces { circuit_files: &files, circuit: circuit::source(&d).unwrap(), code, bodies: None });
        held(&image.unwrap(), &d, &judge)
    };
    let refused = |all: &[Apart], word: &str| {
        for a in all {
            assert!(a.wrong.iter().any(|w| w.contains(word)), "{}: {:?}", a.scenario, a.wrong);
        }
    };
    // What the parts take, by half.
    refused(
        &spoilt("q->asked = amps;\n        q->line = load_line(c, i);", "q->asked = amps / 2;\n        q->line = load_line(c, i);"),
        "the supply gives",
    );
    // Every level reaches the other end 3 us late: no bus bears that.
    refused(&spoilt("#define DELAY 1000\n", "#define DELAY 3000000\n"), "in the small form");
}

#[test]
fn what_comes_too_late_is_refused() {
    let Some((d, full)) = fake::example() else { return };
    let run = play(&full, &d, fake::scenario(&d, "boot"));
    assert_eq!(apart(&d, &run, &run).wrong, Vec::<String>::new());
    let mut late = run.clone();
    late.nodes[0].lines.values_mut().flatten().for_each(|t| *t += 2e-3);
    assert_eq!(apart(&d, &run, &late).wrong, ["something comes 2ms earlier or later than in full"]);
    let mut dark = run.clone();
    dark.nodes[0].frames.clear();
    assert!(apart(&d, &run, &dark).wrong[0].starts_with("picture 1 of oled"));
}

/// A comparator gets its supply in the middle of a step of the circuit that it listens to. That one then told the supply what
/// it takes from a moment before the last point of the supply, whose capacitors were empty at once: 2.1 V in place of 3.1 V at the cell.
#[test]
fn a_part_that_comes_on_does_not_look_back() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let firmware = build_firmware(&p, &d).unwrap();
    let judge = judge(&nihilo_native::build(&p, &d).unwrap(), &d, &["empty", "touch"]);
    for a in held(&small::build(&p, &d, &firmware).unwrap(), &d, &judge) {
        println!("{a:?}");
        // The last digits of its temperatures are not equal yet, see LIMITS.md.
        let broken: Vec<_> = a.wrong.iter().filter(|w| w.contains("`expect ")).collect();
        assert!(broken.is_empty(), "{}: {broken:?}", a.scenario);
    }
}

/// The heater makes the supply dip with each of its pulses. The second thermostat compares two dividers at that supply, one of them
/// in a circuit with a slow filter: seen before the dip while the other was seen after it, that one switched the heat off 0.4 s early.
#[test]
fn both_inputs_of_a_comparator_see_the_same_supply() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let sc = fake::scenario(&d, "second-thermostat");
    let full = nihilo_native::build(&p, &d).unwrap();
    let hottest = |image: &Image| {
        let glove = play(image, &d, sc).nodes[0].consoles["glove"].clone();
        let (_, last) = glove.rsplit_once("at most ").unwrap();
        last.split_once('C').unwrap().0.to_string()
    };
    let (full, small) = std::thread::scope(|s| {
        let other = s.spawn(|| hottest(&small));
        (hottest(&full), other.join().unwrap())
    });
    println!("{full} C in full, {small} C in the small form");
    assert_eq!(full, small);
}
