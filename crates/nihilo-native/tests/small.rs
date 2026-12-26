//! The small form of a board against the board in full, which is the judge.

mod fake;

use nihilo_ir::{Design, Scenario, SimReport};
use nihilo_native::build::{Image, Pieces, assemble};
use nihilo_native::small::{Apart, apart};
use nihilo_native::{RunOptions, build_firmware, circuit, run_scenario, small};

fn play(image: &Image, d: &Design, sc: &Scenario) -> SimReport {
    let o = RunOptions { waves: Vec::new(), frames_every: Some(0.02), readings: true };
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
        let all: Vec<_> = by.iter().map(|(sc, full)| s.spawn(move || apart(d, full, &play(image, d, sc), None))).collect();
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
    assert_eq!(apart(&d, &run, &run, None).wrong, Vec::<String>::new());
    let mut late = run.clone();
    late.nodes[0].lines.values_mut().flatten().for_each(|t| *t += 2e-3);
    assert_eq!(apart(&d, &run, &late, None).wrong, ["something comes 2ms earlier or later than in full"]);
    let mut dark = run.clone();
    dark.nodes[0].frames.clear();
    assert!(apart(&d, &run, &dark, None).wrong[0].starts_with("picture 1 of oled"));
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
        assert!(a.wrong.is_empty(), "{}: {:?}", a.scenario, a.wrong);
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

/// The converter of the hand warmer looks at two dividers of the same supply in turn, one behind a filter and one without.
/// The one without was read 1 mV too low once the filter had heard of the supply first: one step, by which the
/// program heated 4 ms longer, so that the next reading of the other was off by two.
#[test]
fn a_divider_hears_of_its_supply_beside_a_filter() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let judge = judge(&nihilo_native::build(&p, &d).unwrap(), &d, &["no-burn"]);
    let a = held(&small, &d, &judge).remove(0);
    println!("{a:?}");
    assert!(a.wrong.is_empty(), "{:?}", a.wrong);
    assert!(a.readings.all > 1000, "{:?}", a.readings);
}

/// One scenario of an example that has nothing else to be told about.
fn alike(example: &str, scenario: &str) -> Apart {
    let p = fake::copied(&format!("../../examples/{example}"));
    let d = fake::compile(&p);
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let judge = judge(&nihilo_native::build(&p, &d).unwrap(), &d, &[scenario]);
    let a = held(&small, &d, &judge).remove(0);
    println!("{a:?}");
    assert!(a.wrong.is_empty(), "{:?}", a.wrong);
    a
}

/// The pull-ups of a bus take 0.3 us for an edge, and a controller waits for it: without that every word to the sensor ended some
/// microseconds early. The radio is ready when a resistor has charged its enable pin, and within the same 0.1 ms the firmware asks
/// for it the first time.
#[test]
fn slow_edges_come_in_time() {
    let a = alike("room-climate", "unplugged");
    assert!(a.late < 5e-6, "{}", a.late);
}

/// What goes into a piezo disc comes out again: its current counts whichever way it flows, or it would be nothing.
#[test]
fn a_current_that_turns_around_counts() {
    alike("blind/freezer-door", "hot-and-empty");
}

/// A comparator that is far from turning is told by the circuit when to look again. It had looked every 5 us, and a supply was solved
/// each time. The work is counted by the circuits, so it is the same on every computer.
#[test]
fn who_waits_costs_nothing() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let sc = fake::scenario(&d, "no-burn");
    let work = |image: &Image| {
        let mut s = fake::start(image, &d, sc);
        run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
        s.pace().unwrap()
    };
    let small = work(&small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap());
    println!("{small:.0} per second");
    assert!(small < 1.2e5, "{small}");
}

/// Two voltages that are as near as one likes may lie at both sides of an edge between two steps of a converter: one step is
/// allowed, and a number in a text only behind it.
#[test]
fn a_converter_may_be_one_step_off_and_not_two() {
    let Some((d, full)) = fake::example() else { return };
    let run = play(&full, &d, fake::scenario(&d, "boot"));
    let off = |by: u32| {
        let mut other = run.clone();
        other.nodes[0].readings.iter_mut().flat_map(|r| &mut r.codes).for_each(|(_, code)| *code += by);
        other
    };
    let term = |run: &SimReport| run.nodes[0].consoles["term"].clone();
    let lines = term(&run);
    let line = lines.lines().find(|l| l.contains("V=4.9")).unwrap_or_else(|| panic!("{lines}"));
    let figure = |mut run: SimReport| {
        let other = line.replacen("V=4.9", "V=4.8", 1);
        *run.nodes[0].consoles.get_mut("term").unwrap() = lines.replace(line, &other);
        run
    };
    let wrong = |other: &SimReport, fine: Option<&SimReport>| apart(&d, &run, other, fine).wrong;
    let readings = apart(&d, &run, &run, None).readings;
    assert!(readings.all > 0 && readings.different == 0, "{readings:?}");

    assert_eq!(wrong(&off(1), None), Vec::<String>::new());
    let two = wrong(&off(2), None);
    assert!(two.iter().any(|w| w.starts_with("the converter tells ")), "{two:?}");
    // The full runs differ by as much among themselves.
    assert_eq!(wrong(&off(2), Some(&off(2))), Vec::<String>::new());

    assert_eq!(wrong(&figure(off(1)), None), Vec::<String>::new());
    assert!(wrong(&figure(run.clone()), None)[0].starts_with("term reads "));
    // Behind it nothing comes later either, but behind a number that is a character longer.
    let from = lines.lines().position(|l| l == line).unwrap();
    let later = |mut run: SimReport| {
        run.nodes[0].lines.get_mut("term").unwrap().iter_mut().skip(from).for_each(|t| *t += 1.5e-3);
        run
    };
    assert_eq!(wrong(&later(figure(off(1))), None), ["something comes 1.5ms earlier or later than in full"]);
    let mut long = later(off(1));
    let other = lines.replace(line, &line.replacen("V=4.9", "V=14.9", 1));
    *long.nodes[0].consoles.get_mut("term").unwrap() = other;
    assert_eq!(wrong(&long, None), Vec::<String>::new());
    // Words are never another one.
    let mut other = off(1);
    let text = other.nodes[0].consoles.get_mut("term").unwrap();
    *text = text.replacen("V=", "W=", 1);
    assert!(wrong(&other, None)[0].starts_with("term reads "));
}
