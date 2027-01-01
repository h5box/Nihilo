//! The small form of a board against the board in full, which is the judge.

mod fake;

use nihilo_ir::{Action, Design, EventKind, Expectation, Fidelity, Frame, Scenario, SimReport, Step};
use nihilo_lang::{Found, Project, compile_machine};
use nihilo_native::build::{Image, Pieces, assemble};
use nihilo_native::small::{Apart, Quiet, Runs, apart};
use nihilo_native::{RunOptions, Session, SessionOptions, Stand, Within, build_firmware, circuit, run_scenario, small};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

fn play(image: &Image, d: &Design, sc: &Scenario) -> SimReport {
    play_with(image, d, sc, Fidelity::Fast)
}

fn play_with(image: &Image, d: &Design, sc: &Scenario, fidelity: Fidelity) -> SimReport {
    played(image, d, sc, fidelity, 0)
}

/// Every converter tells its number and `beside` steps more.
fn played(image: &Image, d: &Design, sc: &Scenario, fidelity: Fidelity, beside: i8) -> SimReport {
    let o = RunOptions { frames_every: Some(0.02), readings: true, beside, ..RunOptions::default() };
    let how = SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain };
    run_scenario(&mut Session::start(image, d, &how).unwrap(), d, sc, &o).unwrap()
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
        let all: Vec<_> = by.iter().map(|(sc, full)| s.spawn(move || apart(d, full, &play(image, d, sc), &[]))).collect();
        all.into_iter().map(|a| a.join().unwrap()).collect()
    })
}

#[test]
fn sentinel_says_and_shows_the_same() {
    let Some((d, full)) = fake::example() else { return };
    let p = fake::example_project();
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let judge = judge(&full, &d, &[]);
    assert_eq!(judge.len(), 9);
    let first = held(&small, &d, &judge);
    for a in &first {
        println!("{a:?}");
        assert!(a.wrong.is_empty(), "{}: {:#?}", a.scenario, a.wrong);
    }
    // The same input gives the same bytes.
    assert_eq!(first, held(&small, &d, &judge));
}

/// With every run that `nihilo small` would make for a scenario that is not the same at once.
fn judged_whole(full: &Image, form: &Image, d: &Design, sc: &Scenario) -> Apart {
    let (whole, small) = (play(full, d, sc), play(form, d, sc));
    let fine = play_with(full, d, sc, circuit::final_word(d));
    let moved = small::later(sc);
    let later: Vec<_> = moved.iter().map(|sc| (play(full, d, sc), play(form, d, sc))).collect();
    let later_fine: Vec<_> = moved.iter().map(|sc| play_with(full, d, sc, circuit::final_word(d))).collect();
    let beside = [1, -1].map(|by| played(full, d, sc, Fidelity::Fast, by));
    small::judged(
        d,
        &Runs { full: &whole, small: &small, fine: Some(&fine), later: &later, later_fine: &later_fine, beside: &beside, quiet: None },
    )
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
    assert_eq!(apart(&d, &run, &run, &[]).wrong, Vec::<String>::new());
    let mut late = run.clone();
    late.nodes[0].lines.values_mut().flatten().for_each(|t| *t += 2e-3);
    assert_eq!(apart(&d, &run, &late, &[]).wrong, ["something comes 2ms earlier or later than in full"]);
    let mut dark = run.clone();
    dark.nodes[0].frames.clear();
    assert!(apart(&d, &run, &dark, &[]).wrong[0].starts_with("picture 1 of oled"));
}

/// Pictures as they are seen every 20 ms. One that is being drawn is half of the one before and half of the one behind.
#[test]
fn a_picture_that_is_being_drawn_is_none() {
    let Some((d, full)) = fake::example() else { return };
    let mut run = play(&full, &d, fake::scenario(&d, "boot"));
    let last = run.nodes[0].frames.last().unwrap().clone();
    // Six grey pixels.
    let of = |at: f64, pixels: &str| Frame { at, width: 6, height: 1, channels: 1, pixels: pixels.into(), ..last.clone() };
    let (dark, half, whole, other) = ("AAAAAAAA", "AQIDAAAA", "AQIDBAUG", "BgUEAwIB");
    run.nodes[0].frames = vec![of(1.0, dark), of(1.02, whole)];
    let with = |frames| {
        let mut small = run.clone();
        small.nodes[0].frames = frames;
        apart(&d, &run, &small, &[]).wrong
    };
    assert_eq!(with(vec![of(1.0, dark), of(1.02, half), of(1.04, whole)]), Vec::<String>::new());
    // Quite another one, one that never gets ready, and one that comes too late.
    for wrong in [vec![of(1.02, other)], vec![of(1.02, half)], vec![of(1.1, whole)]] {
        let all = [vec![of(1.0, dark)], wrong].concat();
        assert!(!with(all.clone()).is_empty(), "{all:?}");
    }
}

/// A thermometer of the hand warmer that tells each voltage two steps too high.
#[test]
fn readings_off_by_two_are_refused() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let run = play(&nihilo_native::build(&p, &d).unwrap(), &d, fake::scenario(&d, "empty"));
    let off = |by: u32| {
        let mut other = run.clone();
        other.nodes[0].readings.iter_mut().flat_map(|r| &mut r.codes).for_each(|(_, code)| *code += by);
        assert!(other.nodes[0].readings.iter().any(|r| !r.codes.is_empty()));
        apart(&d, &run, &other, &[]).wrong
    };
    assert_eq!(off(1), Vec::<String>::new());
    assert!(off(2)[0].starts_with("the converter tells "), "{:?}", off(2));
}

/// The transceiver of this board drives a bus that a surge pulls to -44 V. The gates between it and its supply took an old voltage of
/// that supply for the one of the step before, and a current flowed that nobody sent.
#[test]
fn a_supply_that_moves_leaves_no_current_behind() {
    alike("blind/busbar-thermometer", "frames");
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

/// Within the first nanoseconds both inputs of an LM2903 are above what its supply has reached so far. That is no mistake of the
/// circuit; two inputs that stay there once the supply is up are one, and are told of.
#[test]
fn a_comparator_judges_its_inputs_once_its_supply_is_up() {
    let p = fake::copied("../../registry/analog/lm2903/test");
    let d = fake::compile(&p);
    let mut sc = fake::scenario(&d, "compares").clone();
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let full = nihilo_native::build(&p, &d).unwrap();
    let told = |image: &Image, sc: &Scenario| -> Vec<f64> {
        let log = play(image, &d, sc).nodes[0].log.clone();
        log.iter().filter(|l| l.text.starts_with("both inputs of channel 1 ")).map(|l| l.at).collect()
    };
    for image in [&full, &form] {
        assert_eq!(told(image, &sc), Vec::<f64>::new());
    }
    sc.expects.clear();
    let part = |name| d.part_by_path(name).unwrap();
    let volts = |name, value| Action::Set { part: part(name), stimulus: "volts".into(), value, over: 0.0 };
    sc.steps.extend([volts("p11", 4.5), volts("n11", 4.6)].map(|action| Step { at: 4.5e-3, node: None, action }));
    for image in [&full, &form] {
        let told = told(image, &sc);
        assert!(told.len() == 1 && (4.5e-3..4.52e-3).contains(&told[0]), "{told:?}");
    }
}

/// The converter of a scale tells 27 nV apart, and nobody had told the small form that a package that measures reads anything: its
/// reference was off by 12 uV while the flash of the controller was written, which is two of its steps.
#[test]
fn a_scale_weighs_as_in_full() {
    let p = fake::copied("../../examples/blind/honey-scale");
    let d = fake::compile(&p);
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let judge = judge(&nihilo_native::build(&p, &d).unwrap(), &d, &["other-weights"]);
    let a = held(&small, &d, &judge).remove(0);
    println!("{a:?}");
    assert!(a.wrong.is_empty(), "{:?}", a.wrong);
    assert!(a.readings.all > 10000, "{:?}", a.readings);
}

/// What a load that changes leaves behind in the filter before a converter of 24 bits it reads for some 20 ms. Held against the full run that is
/// solved as exactly as can be, for with the usual tolerances that one is off by 62 steps itself. 16 steps of 1.5 nV are half of what the
/// inputs of the converter say that they tell apart.
#[test]
fn a_scale_settles_as_exactly_as_can_be() {
    let p = fake::copied("../../examples/blocks/scale");
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let full = nihilo_native::build(&p, &d).unwrap();
    let sc = small::later(fake::scenario(&d, "ends")).pop().unwrap();
    let codes = |r: SimReport| r.nodes[0].readings.iter().flat_map(|r| r.codes.clone()).collect::<Vec<_>>();
    let (exact, small) = (codes(play_with(&full, &d, &sc, Fidelity::Exact)), codes(play(&form, &d, &sc)));
    let off: Vec<(f64, i64)> = exact.iter().zip(&small).map(|(a, b)| (a.0, i64::from(b.1) - i64::from(a.1))).collect();
    println!("{:?}", off.iter().filter(|o| o.1 != 0).collect::<Vec<_>>());
    assert!(exact.len() == small.len() && exact.len() > 100, "{} and {}", exact.len(), small.len());
    assert!(off.iter().all(|o| o.1.abs() <= 16), "{off:?}");
}

/// What an ear beside the device says of the current that it feels may differ by the last digit, what the firmware prints may not:
/// 0.013505 and 0.013469 W are 0.014 and 0.013. The amplifier hears 5 uV and says so, or its tone would be 3 % louder.
#[test]
fn an_ear_may_be_one_last_digit_off() {
    let one = |package: &str, name: &str| {
        let p = fake::copied(&format!("../../registry/{package}/test"));
        let d = fake::compile(&p);
        let [full, form] = [nihilo_native::build(&p, &d).unwrap(), small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap()];
        let runs = [full, form].map(|i| play(&i, &d, fake::scenario(&d, name)));
        (d, runs)
    };
    let (d, [full, form]) = one("amplifier/lm386", "whistles");
    assert_eq!(apart(&d, &full, &form, &[]).wrong, Vec::<String>::new());
    let said = |part: &str, text: &str| {
        let mut other = full.clone();
        *other.nodes[0].consoles.get_mut(part).unwrap() = text.to_string();
        other
    };
    let heard = full.nodes[0].consoles["ls"].clone();
    let watts = heard.split_whitespace().rev().nth(1).unwrap();
    let by = |digits: i32| {
        let behind = watts.len() - 2;
        let last = 0.1f64.powi(behind as i32);
        let (before, after) = heard.rsplit_once(watts).unwrap();
        said("ls", &format!("{before}{:.behind$}{after}", watts.parse::<f64>().unwrap() + f64::from(digits) * last))
    };
    assert_eq!(apart(&d, &full, &by(1), &[]).wrong, Vec::<String>::new());
    assert!(apart(&d, &full, &by(2), &[]).wrong[0].contains("ls reads"));

    let (d, [full, _]) = one("power/ch224a", "twelve");
    let mut other = full.clone();
    let term = other.nodes[0].consoles.get_mut("term").unwrap();
    assert!(term.contains("mA=3000"), "{term}");
    *term = term.replace("mA=3000", "mA=3001");
    assert!(apart(&d, &full, &other, &[]).wrong[0].contains("term reads"));
}

/// The converter of the hand warmer looks at two dividers of the same supply in turn, one behind a filter and one without.
/// The one without was read 1 mV too low once the filter had heard of the supply first: one step, by which the
/// program heated 4 ms longer, so that the next reading of the other was off by two.
#[test]
fn a_divider_hears_of_its_supply_beside_a_filter() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let (full, sc) = (nihilo_native::build(&p, &d).unwrap(), fake::scenario(&d, "no-burn"));
    // It prints one step as 4 mV and its power with two digits, so the full runs say themselves how far a step or a moment moves
    // its numbers.
    let a = judged_whole(&full, &small, &d, sc);
    println!("{a:?}");
    assert!(a.wrong.is_empty(), "{:?}", a.wrong);
    assert!(a.readings.all > 1000 && a.readings.most <= 1.0, "{:?}", a.readings);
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

/// Four boards and their reader on one line: 24 V, two wires of a bus, and every board hears every byte. What stands on the display in the
/// small form of all six is what stands there in full, at the same moment.
#[test]
fn boards_on_one_line_answer_as_in_full() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/busbars/four");
    let Ok(Found::Machine(p)) = Found::load(&root) else { panic!("{} is no machine", root.display()) };
    let c = compile_machine(&p);
    let (m, projects) = (c.machine.as_ref().unwrap(), c.devices.iter().map(|u| &u.project).collect::<Vec<_>>());
    let stand = Stand::build(m, &root, &projects).unwrap();
    let whole = &stand.whole;
    let form = Stand::small(m, &root, &projects).unwrap().image;
    let mut sc = whole.scenario(m.scenarios.iter().find(|s| s.name == "all").unwrap()).unwrap();
    // All four have answered after 0.8 s.
    sc.duration = 1.0;
    sc.expects.retain(|e| matches!(e.check, Expectation::Received { .. }));
    for e in &mut sc.expects {
        if let Expectation::Received { by, .. } = &mut e.check {
            *by = sc.duration;
        }
    }
    assert_eq!(sc.expects.len(), 2);
    let [full, small] = [&stand.image, &form].map(|image| play(image, &whole.design, &sc));
    assert!(full.passed && small.passed, "{:?}", small.checks);
    let differs = apart(&whole.design, &full, &small, &[]);
    assert!(differs.wrong.is_empty(), "{:?}", differs.wrong);
    let [a, b] = [&full, &small].map(|r| r.nodes[0].supply.avg_amps);
    println!("{a} A in full, {b} A in the small form");
    assert!((b / a - 1.0).abs() < 0.01, "{a} A in full, {b} A in the small form");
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
    let line = lines.lines().find(|l| l.contains("V=4.95")).unwrap_or_else(|| panic!("{lines}"));
    let volts = |mut run: SimReport, volts: &str| {
        let other = line.replacen("V=4.95", volts, 1);
        *run.nodes[0].consoles.get_mut("term").unwrap() = lines.replace(line, &other);
        run
    };
    let figure = |run: SimReport| volts(run, "V=4.94");
    let wrong = |other: &SimReport, others: &[&SimReport]| apart(&d, &run, other, others).wrong;
    let readings = apart(&d, &run, &run, &[]).readings;
    assert!(readings.all > 0 && readings.different == 0, "{readings:?}");

    assert_eq!(wrong(&off(1), &[]), Vec::<String>::new());
    let two = wrong(&off(2), &[]);
    assert!(two.iter().any(|w| w.starts_with("the converter tells ")), "{two:?}");
    // The full runs differ by as much among themselves.
    assert_eq!(wrong(&off(2), &[&off(2)]), Vec::<String>::new());

    assert_eq!(wrong(&figure(off(1)), &[]), Vec::<String>::new());
    assert!(wrong(&figure(run.clone()), &[])[0].starts_with("term reads "));
    // Two of its last digits are too many, if the full run does not say as much with one step more.
    assert!(wrong(&volts(off(1), "V=4.93"), &[])[0].starts_with("term reads "));
    let judged = |small: &SimReport, beside: &[SimReport]| {
        let a = small::judged(&d, &Runs { full: &run, small, fine: None, later: &[], later_fine: &[], beside, quiet: None });
        (a.wrong.is_empty(), a.by_a_step)
    };
    assert_eq!(judged(&volts(off(1), "V=4.93"), &[]), (false, false));
    assert_eq!(judged(&volts(off(1), "V=4.93"), &[volts(off(1), "V=4.94")]), (true, true));
    // That holds for numbers in a text and not for readings.
    assert_eq!(judged(&off(2), &[off(1)]), (false, false));
    assert_eq!(judged(&off(1), &[off(1)]), (true, false));
    // Behind it nothing comes later either, but behind a number that is a character longer.
    let from = lines.lines().position(|l| l == line).unwrap();
    let later = |mut run: SimReport| {
        run.nodes[0].lines.get_mut("term").unwrap().iter_mut().skip(from).for_each(|t| *t += 1.5e-3);
        run
    };
    assert_eq!(wrong(&later(figure(off(1))), &[]), ["something comes 1.5ms earlier or later than in full"]);
    let mut long = later(off(1));
    let other = lines.replace(line, &line.replacen("V=4.95", "V=4.950", 1));
    *long.nodes[0].consoles.get_mut("term").unwrap() = other;
    assert_eq!(wrong(&long, &[]), Vec::<String>::new());
    // Words are never another one.
    let mut other = off(1);
    let text = other.nodes[0].consoles.get_mut("term").unwrap();
    *text = text.replacen("V=", "W=", 1);
    assert!(wrong(&other, &[])[0].starts_with("term reads "));
}

/// A run in which each converter tells a step more, or a step less, and the firmware hears it.
#[test]
fn a_converter_can_be_asked_for_the_step_beside() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let (image, sc) = (nihilo_native::build(&p, &d).unwrap(), fake::scenario(&d, "alive"));
    let [low, right, high] = [-1, 0, 1].map(|by| played(&image, &d, sc, Fidelity::Fast, by));
    let first = |r: &SimReport| r.nodes[0].readings.iter().map(|r| r.codes[0].1).collect::<Vec<_>>();
    println!("{:?} {:?} {:?}", first(&low), first(&right), first(&high));
    assert!(!first(&right).is_empty());
    for (i, code) in first(&right).into_iter().enumerate() {
        assert_eq!((first(&low)[i], first(&high)[i]), (code.saturating_sub(1), code + 1));
    }
    assert_ne!(right.nodes[0].consoles, high.nodes[0].consoles);
}

/// A converter that sits in another chip and speaks over a bus tells its numbers as one of the controller does.
#[test]
fn a_converter_on_a_bus_is_one_too() {
    let p = fake::copied("../../registry/monitor/ina226/test");
    let d = fake::compile(&p);
    let r = play(&nihilo_native::build(&p, &d).unwrap(), &d, &d.scenarios[0]);
    let told = |r: &SimReport| {
        r.nodes[0].readings.iter().filter(|q| d.def(q.pin.part).name == "Ina226").map(|q| q.codes.len()).collect::<Vec<_>>()
    };
    assert!(told(&r).len() == 2 && told(&r).iter().all(|n| *n > 1), "{:?}", told(&r));
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let small = play(&form, &d, &d.scenarios[0]);
    assert_eq!(told(&small), told(&r));
    let high = played(&form, &d, &d.scenarios[0], Fidelity::Fast, 1);
    let first = |r: &SimReport| r.nodes[0].readings.iter().find(|q| d.def(q.pin.part).name == "Ina226").unwrap().codes[0].1;
    assert_eq!(first(&high), first(&small) + 1);
}

/// The supply gives nothing to a device that runs on its cell, and nothing is always equal to nothing.
#[test]
fn the_current_of_a_cell_is_compared() {
    let p = fake::copied("../../examples/blind/hand-warmer");
    let d = fake::compile(&p);
    let sc = d.scenarios.iter().find(|s| s.name == "alive").unwrap();
    let run = play(&nihilo_native::build(&p, &d).unwrap(), &d, sc);
    let mut other = run.clone();
    assert!(run.nodes[0].batteries[0].amps > 0.0);
    other.nodes[0].batteries[0].amps *= 1.04;
    assert_eq!(apart(&d, &run, &other, &[]).wrong, Vec::<String>::new());
    other.nodes[0].batteries[0].amps *= 1.04;
    let wrong = apart(&d, &run, &other, &[]).wrong;
    assert!(wrong.len() == 1 && wrong[0].contains("A in full and "), "{wrong:?}");
}

/// A form holds for what it has been tried with. Here it was tried with `boot` alone: the same again is within that, but not a buzzer,
/// nor a supply of 5.5 V, nor a day of 60 °C.
const LAMP: &str = r#"
use passive
use battery/cells
use connector/jst-ph
use connector/screw-terminal
use connector/usb-c
use diode/schottky
use transistor/ao3401a
use world/appliance
use world/usb-host
device Trial {
    brief "A cell feeds a lamp, beside a socket"
    net VBUS 5V amps 0.5A
    net CELL 4.2V amps 0.5A
    net OUT 5V amps 0.5A
    net GND ground
    j: PhSide2
    j.P1 -- CELL
    j.P2 -- GND
    cell: Lp503035
    cell.PLUS -- j.P1
    cell.MINUS -- j.P2
    out: Screw2
    OUT -- out.P1
    out.P2 -- GND
    usb: UsbC
    usb.VBUS -- VBUS
    usb.GND -- GND
    usb.SHELL -- GND
    usb.CC1 -- rcc1: Res(5.1k) -- GND
    usb.CC2 -- rcc2: Res(5.1k) -- GND
    q: Ao3401a
    q.D -- CELL
    q.S -- OUT
    q.G -- VBUS
    VBUS -- roff: Res(10k) -- GND
    VBUS -- dplug: Schottky(1A) -- OUT
    harness {
        host: UsbHost
        host.cable -- usb.usb
        lamp: Appliance(82ohm)
        lamp.P -- out.P1
        lamp.N -- out.P2
    }
    board { size 40mm x 40mm }
    limits { quantity 5; ambient 0C..40C }
}
scenario feeds for 50ms {
    set host.connected 0
    set cell.charge 0.6
}
"#;

/// A cell feeds a lamp of 82 ohm through a transistor that nothing holds open. What flows through the lamp comes out of the cell, whichever
/// form reckons.
#[test]
fn a_cell_gives_what_the_lamp_takes() {
    let p = fake::project(LAMP);
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &[]).unwrap();
    let r = play(&form, &d, fake::scenario(&d, "feeds"));
    let out = d.nets.iter().position(|n| n.name == "OUT").unwrap();
    let cell = d.parts.iter().position(|p| p.path == "cell").unwrap();
    let (gives, takes) = (r.nodes[0].parts[cell].avg_amps, r.nodes[0].nets[out].avg_volts / 82.0);
    assert!((gives - takes).abs() < 0.01 * takes, "the cell gives {gives} A, the lamp takes {takes} A");
}

const STEP_UP: &str = r#"
use passive
use inductor/fxl0630
use battery/cells
use connector/jst-ph
use connector/screw-terminal
use power/tps61023
use world/appliance
device Up {
    brief "A cell makes 5 V"
    net CELL 4.2V amps 2A
    net V5 5V amps 1A
    net GND ground
    j: PhSide2
    j.P1 -- CELL
    j.P2 -- GND
    cell: Lp503035
    cell.PLUS -- j.P1
    cell.MINUS -- j.P2
    out: Screw2
    V5 -- out.P1
    out.P2 -- GND
    u: Tps61023
    u.VIN -- CELL
    u.EN -- CELL
    u.GND -- GND
    CELL -- cin: Cap(22uF, volts: 25V) -- GND
    CELL -- l: PowerInductor(1uH) -- u.SW
    u.VOUT -- V5
    V5 -- c1: Cap(22uF, volts: 25V) -- GND
    V5 -- c2: Cap(22uF, volts: 25V) -- GND
    V5 -- rup: Res(75k) -- u.FB -- rlow: Res(10k) -- GND
    harness {
        lamp: Appliance(25ohm)
        lamp.P -- out.P1
        lamp.N -- out.P2
    }
    board { size 40mm x 40mm }
    limits { quantity 5; ambient 0C..40C }
}
scenario feeds for 20ms {
    set cell.charge 0.6
}
"#;

/// The converter works in bursts, and each microsecond cuts a step short that its coil has told the cell of. What the cell gives goes into the
/// coil and into the chip, none of it to and fro, and it is what it gives in full.
#[test]
fn a_step_up_takes_what_its_cell_gives() {
    // Longer with little load: the first burst, which fills the output, is most of what flows.
    for (load, lasts) in [("25ohm", 20e-3), ("1kohm", 40e-3)] {
        let p = fake::project(&STEP_UP.replace("25ohm", load));
        let d = fake::compile(&p);
        let sc = Scenario { duration: lasts, ..fake::scenario(&d, "feeds").clone() };
        let runs = [nihilo_native::build(&p, &d).unwrap(), small::build(&p, &d, &[]).unwrap()].map(|i| play(&i, &d, &sc));
        let amps = |r: &SimReport, path: &str| r.nodes[0].parts[d.parts.iter().position(|p| p.path == path).unwrap()].avg_amps;
        let [full, small] = runs.each_ref().map(|r| amps(r, "cell"));
        // Besides, a capacitor is charged and the switches ring; in both alike.
        let [rest, left] = runs.each_ref().map(|r| amps(r, "cell") - amps(r, "l") - amps(r, "u"));
        println!(
            "{load}: the cell gives {full} A in full and {small} A in the small form, and {rest} A and {left} A go past the coil and the chip"
        );
        assert!((left - rest).abs() < 0.02 * full, "{left} {rest}");
        assert!((small - full).abs() < 0.03 * full, "{small} {full}");
    }
}

const FULL: &str = r#"
use passive
use battery/cells
use battery/tp4056
use connector/jst-ph
use connector/screw-terminal
use connector/usb-c
use diode/schottky
use transistor/ao3401a
use world/appliance
use world/usb-host
device Trial {
    brief "A cell is charged through a transistor"
    net VBUS 5V amps 0.5A
    net CELL 4.2V amps 0.5A
    net OUT 5V amps 0.5A
    net GND ground
    j: PhSide2
    net BATT 4.2V amps 0.5A
    j.P1 -- BATT
    qr: Ao3401a
    qr.D -- BATT
    qr.S -- CELL
    qr.G -- rg: Res(10k) -- GND
    chg: Tp4056
    chg.VCC -- VBUS
    chg.GND -- GND; chg.EP -- GND; chg.TEMP -- GND; chg.CE -- VBUS
    chg.BAT -- CELL
    chg.PROG -- rprog: Res(4.7k) -- GND
    VBUS -- cin: Cap(10uF, volts: 25V) -- GND
    CELL -- cb: Cap(10uF, volts: 25V) -- GND
    j.P2 -- GND
    cell: Lp503035
    cell.PLUS -- j.P1
    cell.MINUS -- j.P2
    out: Screw2
    OUT -- out.P1
    out.P2 -- GND
    usb: UsbC
    usb.VBUS -- VBUS
    usb.GND -- GND
    usb.SHELL -- GND
    usb.CC1 -- rcc1: Res(5.1k) -- GND
    usb.CC2 -- rcc2: Res(5.1k) -- GND
    q: Ao3401a
    q.D -- CELL
    q.S -- OUT
    q.G -- VBUS
    VBUS -- roff: Res(10k) -- GND
    VBUS -- dplug: Schottky(1A) -- OUT
    harness {
        host: UsbHost
        host.cable -- usb.usb
        lamp: Appliance(82ohm)
        lamp.P -- out.P1
        lamp.N -- out.P2
    }
    board { size 40mm x 40mm }
    limits { quantity 5; ambient 0C..40C }
}
scenario full for 1500ms {
    set cell.charge 1
    expect current cell ..3uA from 1s
}
"#;

/// A full cell and the charger that holds the same 4.2 V meet through 50 milliohm of a transistor: some microvolts between two solutions
/// would be ten times the 2.5 uA that the charger takes back out of the cell.
#[test]
fn a_full_cell_hardly_gives_anything() {
    let p = fake::project(FULL);
    let d = fake::compile(&p);
    let r = play(&small::build(&p, &d, &[]).unwrap(), &d, fake::scenario(&d, "full"));
    let said = &r.checks[0].measured;
    let amps: f64 = said.strip_suffix("uA").unwrap_or_else(|| panic!("{said}")).parse().unwrap();
    assert!((amps - 2.5).abs() < 0.1, "{said}");
}

const STEADY: &str = r#"
use passive
use world/bench-load
use world/bench-supply
device Trial {
    brief "A load behind one ohm that is switched on once and for all"
    net V5 5V amps 1A
    net GND ground
    net OUT
    V5 -- r: Res(1) -- OUT
    V5 -- c: Cap(10uF, volts: 25V) -- GND
    harness {
        bench: BenchSupply
        bench.P -- V5
        bench.N -- GND
        load: BenchLoad
        load.P -- OUT
        load.N -- GND
    }
    board { size 20mm x 20mm }
    limits { supply-current 1A }
}
scenario steady for 900ms {
    at 0ms set bench.volts 5V
    at 100ms set load.amps 10.86mA
}
"#;

/// What is taken was counted whenever it changed, and so a current that goes on to the end counted for nothing.
#[test]
fn a_current_that_never_changes_is_taken_all_the_same() {
    let p = fake::project(STEADY);
    let d = fake::compile(&p);
    let (image, sc) = (small::build(&p, &d, &[]).unwrap(), fake::scenario(&d, "steady"));
    let net = d.nets.iter().position(|n| n.name == "V5").unwrap();
    let tried = play(&image, &d, sc).nodes[0].tried.clone().unwrap();
    let amps = tried.amps.iter().find(|a| a.0 == net).unwrap().1;
    assert!((amps - 10.86e-3).abs() < 1e-6, "{amps} A");

    let within = vec![Within { net, low: -1.0, high: 6.0, amps: 5e-3 }];
    let o = RunOptions { within, ..RunOptions::default() };
    let run = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &o).unwrap();
    let left = run.nodes[0].tried.as_ref().unwrap().left.unwrap();
    assert!(left.taken && left.net == net && (left.number - 10.86e-3).abs() < 1e-6, "{left:?}");
}

#[test]
fn who_leaves_the_range_says_so() {
    let Some((d, _)) = fake::example() else { return };
    let p = fake::example_project();
    let small = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let boot = fake::scenario(&d, "boot");
    let range = small::Range::of(&d, &[play(&small, &d, boot)]).unwrap();
    println!("{range:?}");
    // All on a day like that of `boot`.
    let left = |sc: &Scenario| {
        let o = RunOptions { within: range.within(&d), ..RunOptions::default() };
        let run = run_scenario(&mut fake::start(&small, &d, sc), &d, sc, &o).unwrap();
        range.left(&d, sc, &run)
    };
    assert_eq!(left(boot), None);

    let (at, words) = left(&Scenario { ambient_c: boot.ambient_c, ..fake::scenario(&d, "beep").clone() }).unwrap();
    println!("{at} {words}");
    assert!(words.contains("are taken from"), "{words}");

    let mut more = boot.clone();
    let host = d.parts.iter().position(|p| p.path == "host").unwrap();
    let step = |action| nihilo_ir::Step { at: 1.5, node: None, action };
    more.steps = vec![step(nihilo_ir::Action::Set { part: host, stimulus: "volts".into(), value: 5.5, over: 0.0 })];
    let (at, words) = left(&more).unwrap();
    println!("{at} {words}");
    assert!((1.5..1.501).contains(&at), "{at}");
    assert!(words.contains(" is at 5."), "{words}");

    more.steps = vec![step(nihilo_ir::Action::Ambient { celsius: 60.0, over: 0.0 })];
    assert_eq!(left(&more), Some((1.5, "it is 60 °C around it, and it was tried from 23 to 23 °C".into())));
}

/// Unplugged at 170 ms, the joint lives on its capacitors, and the charge in them adds up what its regulator takes. Of the energy that is
/// gone half a second after the start 0.5 % may differ: 1 % was missing while the regulator, asleep between two looks, held what it
/// takes for that of its last ones, which all fall into the same part of the firmware's loop.
fn drains_as_in_full(d: &Design, full: &Image, form: &Image) {
    let mut sc = fake::scenario(d, "remembers").clone();
    sc.duration = 0.5;
    sc.steps.retain(|s| s.at < sc.duration);
    sc.expects.clear();
    let net = d.net_called("VBUS").unwrap();
    let o = RunOptions { waves: vec![net], ..RunOptions::default() };
    let gone = |image| {
        let how = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
        let r = run_scenario(&mut Session::start(image, d, &how).unwrap(), d, &sc, &o).unwrap();
        let points = &r.nodes[0].waves.iter().find(|w| w.net == net).unwrap().points;
        let at = |t: f64| points[points.partition_point(|p| p.0 < t) - 1].1;
        at(0.171).powi(2) - at(0.499).powi(2)
    };
    let (whole, small) = (gone(full), gone(form));
    println!("V^2 that are gone: {whole} in full, {small} in the small form");
    assert!(whole > 300.0 && (small / whole - 1.0).abs() < 0.005, "{small} {whole}");
}

/// From where readings are counted. In `stop` the joint begins to turn, and somebody hits the emergency stop. That the bridge pulses is known
/// from the pulse train that its driver is told of; `runtime_report` has one that sees edges.
#[test]
fn a_bridge_begins_and_stops() {
    let p = fake::copied("../../examples/joint24");
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let full = nihilo_native::build(&p, &d).unwrap();
    let sc = fake::scenario(&d, "stop");
    let hit = sc.steps.last().unwrap().at;
    let events = |image, fidelity| {
        let r = play_with(image, &d, sc, fidelity);
        r.nodes[0].events.iter().filter(|e| e.at > 0.0).copied().collect::<Vec<_>>()
    };
    for (what, all) in [("full", events(&full, Fidelity::Fast)), ("small", events(&form, Fidelity::Fast))] {
        println!("{what}: {all:?}");
        assert!(all.is_sorted_by(|a, b| a.at <= b.at));
        let bridge: Vec<_> = all.iter().filter(|e| matches!(e.what, EventKind::Pulses | EventKind::Gates(_))).collect();
        assert_eq!(bridge.iter().map(|e| e.what).collect::<Vec<_>>(), [EventKind::Pulses, EventKind::Gates(0)], "{what}");
        assert!(bridge[0].at < hit && (hit..hit + 1e-3).contains(&bridge[1].at), "{what}: hit at {hit}");
        assert!(all.iter().any(|e| e.at == hit && matches!(e.what, EventKind::Jolted(_))), "{what}");
    }
}

/// The runs without noise in full and in the small form, those in full that measure, and the first one in full with fine tolerances.
fn quiet_runs(full: &Image, form: &Image, d: &Design, sc: &Scenario) -> (Vec<(SimReport, SimReport)>, Vec<SimReport>, SimReport) {
    let sc = small::quiet(d, sc);
    std::thread::scope(|s| {
        let moments: Vec<Scenario> = [sc.clone()].into_iter().chain(small::later(&sc)).collect();
        let pairs: Vec<_> = moments
            .into_iter()
            .map(|sc| {
                [full, form].map(|image| {
                    s.spawn({
                        let sc = sc.clone();
                        move || play(image, d, &sc)
                    })
                })
            })
            .collect();
        let measure: Vec<_> = small::measuring(&sc).into_iter().map(|sc| s.spawn(move || play(full, d, &sc))).collect();
        let fine = s.spawn(|| play_with(full, d, &sc, Fidelity::Fine));
        let runs = pairs.into_iter().map(|[a, b]| (a.join().unwrap(), b.join().unwrap())).collect();
        (runs, measure.into_iter().map(|r| r.join().unwrap()).collect(), fine.join().unwrap())
    })
}

/// Of one pin.
type Codes = Vec<(f64, u32)>;

/// Numbers are compared without noise, so that of the small form has to be that of the device: the same function of the number of the
/// reading, as large as the 0.59 steps of the datasheet and what rounding adds: 0.66 for a voltage in the middle
/// of a step, sqrt(0.59^2 + 1/12), and 0.83 for one between two, whose number without noise is half a step beside.
fn noise_is_the_same(loud: [&SimReport; 2], quiet: [&SimReport; 2]) {
    let of = |loud: &SimReport, quiet: &SimReport| -> Vec<Vec<i64>> {
        let begins = loud.nodes[0].events.iter().find(|e| e.what == EventKind::Pulses).map_or(f64::INFINITY, |e| e.at);
        let codes = |r: &SimReport| r.nodes[0].readings.iter().map(|r| r.codes.clone()).collect::<Vec<_>>();
        let noise = |(a, b): (Codes, Codes)| {
            a.iter().zip(&b).filter(|(a, _)| (0.16..begins).contains(&a.0)).map(|(a, b)| i64::from(a.1) - i64::from(b.1)).collect()
        };
        codes(loud).into_iter().zip(codes(quiet)).map(noise).collect()
    };
    let (full, small) = (of(loud[0], quiet[0]), of(loud[1], quiet[1]));
    for (a, b) in full.iter().zip(&small).filter(|(a, _)| a.len() > 500) {
        let rms = |x: &[i64]| (x.iter().map(|v| (v * v) as f64).sum::<f64>() / x.len() as f64).sqrt();
        println!("noise of {} readings: {:.3} steps in full, {:.3} in the small form", a.len(), rms(a), rms(b));
        assert!((0.60..0.86).contains(&rms(a)) && (rms(a) / rms(b) - 1.0).abs() < 0.1);
        // The small form may be a reading or two ahead, and a voltage a hundredth of a step beside the other rounds to the next number.
        let same = |ahead: usize, a: &[i64], b: &[i64]| a[ahead..].iter().zip(b).filter(|(a, b)| a == b).count();
        let most = (0..3).flat_map(|ahead| [same(ahead, a, b), same(ahead, b, a)]).max().unwrap();
        assert!(most as f64 > 0.95 * a.len() as f64, "{most} of {}", a.len());
    }
}

/// With the noise switched off a shaft that stands still is told as one number, whenever it is asked. The noise of the encoder itself was no
/// stimulus and stayed on: a step of its 14 bits is 26 steps of the position that the joint sends.
#[test]
fn without_noise_a_shaft_at_rest_stands_still() {
    let p = fake::copied("../../examples/joint24");
    let d = fake::compile(&p);
    let full = nihilo_native::build(&p, &d).unwrap();
    let sc = small::quiet(&d, &Scenario { duration: 0.17, expects: Vec::new(), ..fake::scenario(&d, "silence").clone() });
    let told = |sc: &Scenario| -> Vec<String> {
        let r = play(&full, &d, sc);
        let lines = r.nodes[0].consoles.values().flat_map(|text| text.lines());
        // Four bytes of the position and two of the speed; behind them come volts.
        lines.filter(|l| l.starts_with("181##")).map(|l| l[10..22].to_string()).collect()
    };
    let first = told(&sc);
    assert_eq!(first, ["0".repeat(12)]);
    for sc in small::later(&sc).iter().chain(&small::measuring(&sc)) {
        assert_eq!(told(sc), first);
    }
}

/// A joint of an arm: three half bridges, their driver, a motor on a bench and the loop of the firmware that reads its currents. In
/// `wakes` the plug closes: a wire that rings with some picofarads behind a diode leaves -2 V there, and by how much the slow start of
/// the supply begins with that decides when the controller does. `silence` begins to turn: a step of 1 us in the first pulses was 12 %
/// of the current. The torque is held to 2 %.
#[test]
fn a_joint_turns_as_in_full() {
    let p = fake::copied("../../examples/joint24");
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let full = nihilo_native::build(&p, &d).unwrap();
    let torque = d.net_called("TORQUE").unwrap();
    std::thread::scope(|s| {
        for name in ["wakes", "silence"] {
            let (d, form, full) = (&d, &form, &full);
            s.spawn(move || {
                let sc = fake::scenario(d, name);
                let moved = small::later(sc);
                let runs = std::thread::scope(|s| {
                    let run = |image, sc, fidelity| s.spawn(move || play_with(image, d, sc, fidelity));
                    let later: Vec<_> = moved.iter().map(|sc| [full, form].map(|image| run(image, sc, Fidelity::Fast))).collect();
                    let first = [run(full, sc, Fidelity::Fast), run(full, sc, Fidelity::Fine), run(form, sc, Fidelity::Fast)];
                    let done = |[a, b]: [std::thread::ScopedJoinHandle<_>; 2]| (a.join().unwrap(), b.join().unwrap());
                    (first.map(|r| r.join().unwrap()), later.into_iter().map(done).collect::<Vec<_>>())
                });
                let ([whole, fine, small], later) = &runs;
                let (quiet, measure, hushed) = quiet_runs(full, form, d, sc);
                noise_is_the_same([whole, small], [&quiet[0].0, &quiet[0].1]);
                // As `nihilo small` judges it.
                let judged_by = |small, quiet: &[(SimReport, SimReport)]| {
                    small::judged(
                        d,
                        &Runs {
                            full: whole,
                            small,
                            fine: Some(fine),
                            later,
                            later_fine: &[],
                            beside: &[],
                            quiet: Some(Quiet { runs: quiet, measure: &measure, fine: Some(&hushed) }),
                        },
                    )
                };
                let judged = |small| judged_by(small, &quiet);
                let a = judged(small);
                assert_eq!(a.wrong, Vec::<String>::new(), "{name}");
                let mut weak = small.clone();
                let shown = whole.nodes[0].nets[torque].held_max_volts;
                weak.nodes[0].nets[torque].avg_volts -= 0.03 * shown;
                let wrong = judged(&weak).wrong;
                assert_eq!(wrong.iter().any(|w| w.contains("TORQUE")), shown > 0.0, "{name}: {wrong:?}");
                assert_eq!(shown > 1.0, name == "silence", "{shown}");
                // The supply is the same to 0.1 mV, 0.01 mV in truth, and lies where the converter goes from one number to the next, which are
                // 12.7 mV apart. So a run may read either, and never anything else. In the frame, in 10 mV, they are 23.98 V and 24.00 V. 24.02 V
                // is neither.
                if name == "silence" {
                    let volts = |r: &SimReport| {
                        let said = r.nodes[0].consoles["hub"].lines().find(|l| l.starts_with("181##10")).unwrap().to_string();
                        u32::from_str_radix(&format!("{}{}", &said[28..30], &said[26..28]), 16).unwrap()
                    };
                    println!(
                        "{} in full, {} with fine tolerances, {} in the small form",
                        volts(&quiet[0].0),
                        volts(&hushed),
                        volts(&quiet[0].1)
                    );
                    let runs = [&quiet[0].0, &hushed, &quiet[0].1];
                    let (vbus, pin) = (d.net_called("VBUS").unwrap(), d.net_called("supply").unwrap());
                    let held = runs.map(|r| r.nodes[0].nets[vbus].final_volts);
                    println!("VBUS at the end: {held:?} V");
                    assert!(held.iter().all(|v| (v - held[1]).abs() < 1e-4), "{held:?}");
                    let codes =
                        runs.map(|r| &r.nodes[0].readings.iter().find(|q| d.pins_on(pin).any(|(at, _)| at == q.pin)).unwrap().codes);
                    for c in codes {
                        assert_eq!(c.len(), codes[1].len());
                        assert!(c.iter().zip(codes[1]).all(|(a, b)| a.1.abs_diff(b.1) <= 1));
                    }
                    assert!(runs.iter().all(|r| matches!(volts(r), 2398..=2400)));
                    let mut off = quiet.clone();
                    let text = off[0].1.nodes[0].consoles.get_mut("hub").unwrap();
                    let (first, rest) = text.split_once("181##10").unwrap();
                    *text = format!("{first}181##10{}6209{}", &rest[..19], &rest[23..]);
                    assert_eq!(volts(&off[0].1), 2402);
                    let wrong = judged_by(small, &off).wrong;
                    assert!(wrong.iter().any(|w| w.contains("hub reads")), "{wrong:?}");
                }
            });
        }
        s.spawn(|| drains_as_in_full(&d, &full, &form));
    });
}
/// A controller counts its beats from the end of its reset, and what comes over a wire meets one beat or the next. So the reset must not end
/// some other time for coarse tolerances than for fine ones.
#[test]
fn the_first_reading_comes_in_time() {
    let p = fake::copied("../../examples/joint24");
    let d = fake::compile(&p);
    let mut sc = small::quiet(&d, fake::scenario(&d, "wakes"));
    sc.expects.clear();
    sc.duration = 23e-3;
    let first = |image: &Image, fidelity| play_with(image, &d, &sc, fidelity).nodes[0].readings[0].codes[0].0;
    let full = nihilo_native::build(&p, &d).unwrap();
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let (fine, coarse, small) = (first(&full, Fidelity::Exact), first(&full, Fidelity::Fast), first(&form, Fidelity::Fast));
    println!("first reading: {fine} s, with coarse tolerances {coarse} s, in the small form {small} s");
    assert!((coarse - fine).abs() < 2e-6, "{coarse} {fine}");
    assert!((small - fine).abs() < 3e-6, "{small} {fine}");
}

/// A regulator that starts gives the more current the higher its output is, so what is a little off at first is much
/// off when the controller behind it wakes up. How soon that is decides which moment of an edge a converter sees.
#[test]
fn a_supply_rises_as_in_full() {
    let p = fake::copied("../../registry/monitor/ina226/test");
    let d = fake::compile(&p);
    let sc = Scenario { duration: 0.18, expects: Vec::new(), ..fake::scenario(&d, "measures").clone() };
    let line = |image: &Image, fidelity| play_with(image, &d, &sc, fidelity).nodes[0].lines["term"][0];
    let full = line(&nihilo_native::build(&p, &d).unwrap(), Fidelity::Exact);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let small = line(&form, Fidelity::Fast);
    println!("first line: {full} s, in the small form {small} s");
    assert!((small - full).abs() < 0.3e-6, "{small} {full}");
}

/// Boards with nothing on them that listens: only the promises look at their outputs. A regulator that starts without a load must not go
/// beyond its voltage, for nothing brings it back, and behind the resistance of a switch a load that comes on shows at once.
#[test]
fn what_a_promise_looks_at_is_as_in_full() {
    for (package, scenario) in [("power/ap2112k", "regulates"), ("power/ref35", "loaded"), ("power/lm66100", "takeover")] {
        let p = fake::copied(&format!("../../registry/{package}/test"));
        let d = fake::compile(&p);
        let sc = fake::scenario(&d, scenario);
        let full = play(&nihilo_native::build(&p, &d).unwrap(), &d, sc);
        let form = play(&small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap(), &d, sc);
        assert!(full.passed, "{package}");
        assert_eq!(apart(&d, &full, &form, &[]).wrong, Vec::<String>::new(), "{package}");
    }
}

fn packages_are_as_in_full(cases: &[(&str, &[&str])]) {
    for (package, scenarios) in cases {
        let p = fake::copied(&format!("../../registry/{package}/test"));
        let d = fake::compile(&p);
        let [full, form] = [nihilo_native::build(&p, &d).unwrap(), small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap()];
        for name in *scenarios {
            let sc = fake::scenario(&d, name);
            let [full, form] = [&full, &form].map(|i| play(i, &d, sc));
            assert!(full.passed, "{package} {name}");
            assert_eq!(apart(&d, &full, &form, &[]).wrong, Vec::<String>::new(), "{package} {name}");
        }
    }
}

/// Between two words the data line of a sensor belongs to nobody and falls or rises within a millisecond. Whoever pulls it then is heard at once and not
/// only when the line would have come there by itself: the first two bits of an answer were wrong.
#[test]
fn a_line_that_was_let_go_is_pulled_at_once() {
    packages_are_as_in_full(&[("encoder/magnetic", &["tells-the-angle"]), ("imu/six-axis", &["another-clock"])]);
}

/// A step-up converter that gets more than it shall make lets the input through as soon as its output has come down to it. In the small form it slept until
/// 5 V were left, and went up and down between 5.0 and 5.46 V for ever.
#[test]
fn a_converter_that_waits_lets_its_input_through() {
    packages_are_as_in_full(&[("power/tps61023", &["through"])]);
}

/// Only what leaks charges the collector of a transistor that is off. Where it comes to rest it is after seconds, and no solution was found before.
#[test]
fn a_transistor_that_leaks_finds_its_rest() {
    packages_are_as_in_full(&[("transistor/bc807l", &["conducts"])]);
}

/// Two supplies that somebody turns on are there after some 20 ns. Steps of 1 us saw them come one after the other, and a sensor that measures how fast
/// its supply comes told another number.
#[test]
fn supplies_come_as_fast_as_in_full() {
    packages_are_as_in_full(&[("logic/translator", &["levels"])]);
}

/// The arc of a contact that opens lasts a millisecond and is no state in which a cluster could rest: 6 V of 12 V stayed at the load for ever.
#[test]
fn an_arc_goes_out_as_in_full() {
    packages_are_as_in_full(&[("relay/hf2150", &["switches"])]);
}

/// Converters that go by the mean of their pulses. What a model reads at its coil when a pulse begins says how large that is. With a
/// capacitor beside the upper resistor of the divider FB falls before its share of the output does, and the network at COMP takes a
/// hundred microseconds though it is some pF. And one that rests between two looks still sees that its input slides, takes what its
/// load takes, and nothing at all once it is off.
/// Another knows from the current at two moments when its pulse has to end.
#[test]
fn converters_are_as_in_full() {
    let cases = [
        ("power/tlv62569", &["little", "sag"][..]),
        ("power/tps54202", &["stepped", "slow-rise"]),
        ("power/ap63205", &["efficient"]),
        ("power/mp1584", &["loads", "sag"]),
        ("power/tps54560b", &["shorted"]),
        ("power/tps61070", &["converts"]),
        ("power/tps61040", &["heavy"]),
        ("power/tps61023", &["stepped"]),
    ];
    packages_are_as_in_full(&cases);
}

/// The output of a regulator that is off empties itself down to 0 V, and by what a long step is off, below. It gives nothing then: 5 uA went into the last
/// 0.2 uV, thousands of times what the chip takes.
#[test]
fn a_regulator_that_is_off_gives_nothing() {
    packages_are_as_in_full(&[("power/xc6220", &["dropout-and-off"]), ("power/tps7a91", &["dropout-and-off"])]);
}

/// While its gate falls a transistor stands still, and is off all at once: what it has let go of does not take 6 us to come back. A port that looks at
/// VBUS every 7 us saw 0.67 A on average for 0.43, and switched off.
#[test]
fn a_transistor_that_goes_off_lets_go_at_once() {
    packages_are_as_in_full(&[("world/usb-host", &["pulses-below"])]);
}

/// Who asks to be called when an input moves hears of it although the circuit has it where it goes already, and not later because the step
/// ahead was made while nobody listened: a comparator did not see its supply fall, and was 50 us late behind 10 kohm and 10 nF. And what only
/// capacitors hold keeps its share of a jump.
#[test]
fn who_waits_at_an_input_is_called() {
    packages_are_as_in_full(&[("analog/comparator", &["charge"][..]), ("crystal/fc-135", &["blocks"])]);
}

/// What a divider makes of a supply that drifts has gone with it all along, and is no jump at the end of each word that is told of the
/// supply: FB of a converter then lay behind by all of the way, and its output 30 mV too high. And who turns at a voltage of such a
/// divider does so when it is there, and not at the next word: a charger that breaks raises its 5 V by 50 mV in each microsecond.
#[test]
fn a_divider_goes_along_with_its_supply() {
    packages_are_as_in_full(&[("power/tps63802", &["start", "stepped"][..]), ("block/usb-c-5v", &["broken-charger"])]);
}

/// The coil of a cable swings with the capacitors behind the plug, and a resistor with a capacitor, or two diodes that stand against each
/// other, take that from it within a microsecond. Solved apart from the supply they came too late: 50 V in place of 32 V.
#[test]
fn a_plug_swings_as_in_full() {
    packages_are_as_in_full(&[("block/input-24v", &["live-plug", "too-much", "reversed"]), ("block/higher-of-two", &["reversed"])]);
}

/// What a supply tells is the mean since its last word. When that was a nanosecond ago a step that comes out a little otherwise weighs
/// thousands of volts there, and a converter in front of a motor that brakes got them: 1.9 kV at its resistor.
#[test]
fn a_mean_lies_where_the_supply_was() {
    packages_are_as_in_full(&[("block/motor-brake", &["feeds-back"])]);
}

/// Inputs are above the supply of their chip until that is there. After its first word it said nothing for a microsecond, and a tenth of an
/// ampere went into each of them meanwhile.
#[test]
fn a_supply_that_is_plugged_in_is_there_for_its_inputs() {
    packages_are_as_in_full(&[("logic/sn74hc00", &["decides"]), ("motor-driver/tmc2240", &["counts"])]);
}

/// A load of some microamperes moves no supply, and is taken from it all the same.
#[test]
fn what_moves_no_volts_is_counted() {
    packages_are_as_in_full(&[("monitor/tps3823", &["dips"])]);
}

/// On a straight line over the first microsecond a bus that is solved with a supply or with the coil of its cable came to its level up to
/// half a microsecond too late, and each beat of its clock was as much longer.
#[test]
fn a_bus_beside_a_supply_keeps_its_time() {
    packages_are_as_in_full(&[("power/ch224a", &["silent"]), ("block/shaft-encoder", &["unplugged"])]);
}

const LET_GO: &str = r#"
use passive
use block/stop-two-channels
use block/valve
use connector/jst-xh
use connector/screw-terminal
use world/bench-touch
use world/coil
use world/stop-button
device Trial {
    brief "A valve behind a stop, with 0.2 uF at its supply"
    net VIN 24V amps 1.8A
    net LET 24V amps 1.8A
    net GND ground
    net ON
    net PLUS amps 1.5A
    net MINUS amps 1.5A
    net SEEN
    plug: Screw2
    plug.P1 -- VIN
    plug.P2 -- GND
    lets: StopTwoChannels
    lets.vin -- VIN
    lets.gnd -- GND
    lets.vout -- LET
    lets.run -- ON
    ON -- r_closed: Res(10k) -- lets.closed
    contacts: Xh4
    contacts.P1 -- lets.a_out
    contacts.P2 -- lets.a_in
    contacts.P3 -- lets.b_out
    contacts.P4 -- lets.b_in
    LET -- c: Cap(100nF, volts: 50V) -- GND
    x: Valve
    x.vin -- LET
    x.gnd -- GND
    x.on -- ON
    x.plus -- PLUS
    x.minus -- MINUS
    out: Screw2
    out.P1 -- PLUS
    out.P2 -- MINUS
    harness {
        s: Source(50mohm)
        s.P -- plug.P1
        s.N -- plug.P2
        pin: Touch(50ohm)
        pin.P -- ON
        pin.N -- GND
        stop: StopButton
        stop.A1 -- contacts.P1
        stop.A2 -- contacts.P2
        stop.B1 -- contacts.P3
        stop.B2 -- contacts.P4
        valve: Coil(24ohm)
        valve.P -- out.P1
        valve.N -- out.P2
        valve.SEEN -- SEEN
        valve.GND -- GND
    }
    board { size 90mm x 60mm; place plug edge left; place out edge right; place contacts edge bottom }
}
scenario lets-go for 50.7ms {
    at 0s set pin.volts 3.3V
    at 1ms set pin.touching 1
    at 50ms { set stop.a 0; set stop.b 0 }
}
"#;

/// A supply behind a switch that has just opened hangs on its capacitors alone. A bridge that takes 1 A out of 0.2 uF there switches itself off at
/// 6.1 V within 4 us. Taken for as stiff as before, the supply was 1.4 V too low by then, or 80 mV, or nothing, as the moment would have it, and
/// stayed there.
#[test]
fn a_supply_that_was_let_go_gives_way() {
    let p = fake::project(LET_GO);
    let d = fake::compile(&p);
    let forms = [nihilo_native::build(&p, &d).unwrap(), small::build(&p, &d, &[]).unwrap()];
    let net = d.nets.iter().position(|n| n.name == "LET").unwrap();
    for by in [0.0, 7.3e-6, 21.9e-6, 51.1e-6] {
        let mut sc = fake::scenario(&d, "lets-go").clone();
        sc.steps.iter_mut().filter(|s| s.at > 0.04).for_each(|s| s.at += by);
        let [full, form] = forms.each_ref().map(|image| {
            let how = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };
            let o = RunOptions { waves: vec![net], ..RunOptions::default() };
            let r = run_scenario(&mut Session::start(image, &d, &how).unwrap(), &d, &sc, &o).unwrap();
            r.nodes[0].waves[0].points.last().unwrap().1
        });
        assert!(full > 5.0 && full < 6.1 && (full - form).abs() < 0.02, "{by} s later {full} V in full, {form} V in the small form");
    }
}

const COUPLER: &str = r#"
use isolator/ltv817s
use passive
use world/bench-supply
device Trial {
    brief "The light of a coupler comes on, and its transistor has to carry 17 mA"
    net V5 5V
    net GND ground
    net OUT
    net SLOW
    fast: Ltv817s
    V5 -- r1: Res(680) -- fast.A
    fast.K -- GND
    V5 -- r2: Res(100) -- OUT
    fast.C -- OUT
    fast.E -- GND
    full: Ltv817s
    V5 -- r3: Res(680) -- full.A
    full.K -- GND
    V5 -- r4: Res(10k) -- SLOW
    full.C -- SLOW
    full.E -- GND
    harness {
        supply: BenchSupply
        supply.P -- V5
        supply.N -- GND
    }
}
scenario lights for 3ms {
    set supply.volts 5V
    expect volts OUT 3.2V..3.32V from 1ms
    expect volts SLOW 0.02V..0.2V from 1ms
}
"#;

/// Where a transistor that was off is told to carry all that its load gives, Newton's rounds went to and fro between two voltages, from where it was and
/// from nothing: the small form said S020, and in full nothing is wrong. Both ends lie on the curves of the maker.
#[test]
fn a_transistor_that_comes_on_finds_its_rest() {
    let p = fake::project(COUPLER);
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &[]).unwrap();
    let r = play(&form, &d, fake::scenario(&d, "lights"));
    assert!(r.passed, "{:?}", r.checks);
}

/// A pin that hangs on nothing but its clamp: ITERM of a charger that is left open. The current of that small junction jumped by all of its 1e-14 A
/// at 0 V, and no voltage was found for the pin.
#[test]
fn a_pin_may_hang_on_its_clamp_alone() {
    let p = fake::copied("../../examples/blocks/cell-light");
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let run = play(&form, &d, &d.scenarios[0]);
    assert!(run.passed, "{:?}", run.checks.iter().filter(|c| !c.passed).collect::<Vec<_>>());
}

/// A surge that rises and falls again: the current of a clamp bends where it begins to conduct, and its two ends say nothing of that.
#[test]
fn a_surge_leaves_what_it_does_in_full() {
    packages_are_as_in_full(&[("diode/tvs-both", &["surge", "surge-reversed"])]);
}

/// A pump that hangs its capacitor now on one supply and now on the other moves both while the charge flows. Told of it a microsecond
/// later, it took twice the current from the one while it rested, and was 0.14 V short at the other with 60 mA.
#[test]
fn a_pump_moves_both_of_its_supplies() {
    packages_are_as_in_full(&[("power/tps60403", &["loaded", "little", "fed-back"])]);
}

/// The gate of a transistor takes 30 ns to its level, and was there at once when a supply moved in the same moment.
#[test]
fn a_gate_takes_its_time() {
    let p = fake::copied("../../registry/gate-driver/half-bridge/test");
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    // What the datasheets of nine drivers say of their delays.
    let run = play(&form, &d, fake::scenario(&d, "delays"));
    assert!(run.passed, "{:?}", run.checks.iter().filter(|c| !c.passed).collect::<Vec<_>>());
}

/// A source that comes down in a millisecond moves no voltage behind a clamp or a regulator, while its current goes from all to nothing. Counted from
/// the two ends of a long step, that lifted the output of the regulator by a millivolt, and a delay ended 2 ms off.
#[test]
fn what_a_supply_gives_is_as_smooth_as_its_volts() {
    packages_are_as_in_full(&[("capacitor/hybrid", &["fills"]), ("block/stop-two-channels", &["lowest"])]);
    // And not only where the button happens to meet the loop of the firmware.
    let p = fake::copied("../../registry/block/stop-two-channels/test");
    let d = fake::compile(&p);
    let [full, form] = [nihilo_native::build(&p, &d).unwrap(), small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap()];
    for sc in small::later(fake::scenario(&d, "lowest")) {
        let [full, form] = [&full, &form].map(|i| play(i, &d, &sc));
        assert_eq!(apart(&d, &full, &form, &[]).wrong, Vec::<String>::new(), "with all later: {:?}", sc.steps);
    }
}

/// A button with 10 k and 100 nF: for a millisecond its voltage is on its way to where an input turns, by 0.7 V in each. A program that looks every
/// 2 ms sees it one turn earlier if it comes 10 us early, so it has to be as exact beside supplies as on its own.
#[test]
fn a_button_is_as_slow_beside_supplies() {
    let p = fake::copied("../../registry/block/stop-two-channels/test");
    let d = fake::compile(&p);
    let start = d.net_by_name("START").unwrap();
    let sc = Scenario { expects: Vec::new(), ..fake::scenario(&d, "lowest").clone() };
    let volts = |image: &Image, fidelity| {
        let how = SessionOptions { fidelity, nodes: 1, chain: None };
        let mut s = Session::start(image, &d, &how).unwrap();
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        [200.5e-3, 201e-3, 201.4e-3, 201.8e-3, 202.2e-3, 203e-3].map(|at| {
            s.run_until(at).unwrap();
            s.volts(0, start).unwrap()
        })
    };
    let full = volts(&nihilo_native::build(&p, &d).unwrap(), Fidelity::Exact);
    let small = volts(&small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap(), Fidelity::Fast);
    println!("{full:?} V, in the small form {small:?} V");
    assert!(full[0] > 2.5 && full[5] < 0.7, "{full:?}");
    // 2 mV are 3 us there.
    for (a, b) in full.iter().zip(&small) {
        assert!((a - b).abs() < 2e-3, "{full:?} {small:?}");
    }
}

/// What flows from one supply to the other through a small resistance hangs on some millivolts between them.
#[test]
fn what_flows_between_two_supplies_is_as_in_full() {
    packages_are_as_in_full(&[("block/stop-two-channels", &["first-has-failed", "start-is-held"])]);
}

/// The BQ76952 has two regulators of its own. What is taken from a supply inside of a chip says nothing of a board.
#[test]
fn a_supply_inside_of_a_chip_has_no_range() {
    let p = fake::copied("../../registry/battery/bq76952/test");
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let range = small::Range::of(&d, &[play(&form, &d, &d.scenarios[0])]).unwrap();
    assert!(range.nets.values().any(|s| s.amps.is_some()), "{range:?}");
    assert!(range.nets.keys().all(|name| d.nets.iter().any(|n| n.name == *name)), "{range:?}");
}

/// The full run is the judge: there the driver of the bridge sees every edge of the timer, and does not take the short way of the small form.
#[test]
fn the_judge_looks_at_the_edges() {
    let p = fake::copied("../../examples/joint24");
    let d = fake::compile(&p);
    let sc = Scenario { duration: 0.22, expects: Vec::new(), ..fake::scenario(&d, "silence").clone() };
    let net = d.net_of(d.part_by_path("drv").unwrap(), "INHA").unwrap();
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    let [full, small] = [nihilo_native::build(&p, &d).unwrap(), form].map(|i| play(&i, &d, &sc).nodes[0].nets[net].edges);
    // 20 kHz for some 30 ms are two edges each 50 us.
    println!("{full} edges in full, {small} in the small form");
    assert!(full > 1000 && small < full / 4, "{full} {small}");
}

/// What is spoilt on purpose in the small form of the joint: values of the parts, a scenario that is not the one played in full, a relay and
/// a firmware of its own.
struct Spoilt {
    name: &'static str,
    d: Design,
    form: Image,
    late: f64,
}

fn spoilt_joints(p: &Project, d: &Design) -> Vec<Spoilt> {
    let form = |p: &Project, d: &Design| small::build(p, d, &build_firmware(p, d).unwrap()).unwrap();
    let as_it_is = form(p, d);
    let values = |change: &dyn Fn(&str, &str, &str, &mut f64)| {
        let mut d = d.clone();
        for part in &mut d.parts {
            part.params.iter_mut().for_each(|(name, v)| change(&part.path, "", name, &mut v.value));
            for e in &mut part.elements {
                e.params.iter_mut().for_each(|(name, v)| change(&part.path, &e.name, name, v));
            }
        }
        assert_ne!(serde_json::to_string(&d.parts).unwrap(), serde_json::to_string(&fake::compile(p).parts).unwrap());
        d
    };
    let bridge = ["hu", "hv", "hw", "lu", "lv", "lw"];
    let mut relay = p.clone();
    let packages = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("slow-relay");
    let own = packages.join("relay/grk");
    std::fs::create_dir_all(&own).unwrap();
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/relay/grk");
    for file in std::fs::read_dir(from).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(own.join(file.file_name().unwrap()), text.replace("(10 * NH_MS)", "(20 * NH_MS)")).unwrap();
    }
    relay.registry.add_dir(&packages);
    let mut firmware = p.clone();
    let text = std::fs::read_to_string(p.root.join("fw/main.c")).unwrap();
    let on = "    if (out.on != on) {\n        on = out.on;\n";
    assert_eq!(text.matches(on).count(), 1);
    let held = "    static int held;\n    held = out.on ? held + 1 : 0;\n    if ((held > 2) != on) {\n        on = held > 2;\n";
    firmware.overlay.insert("fw/main.c".into(), text.replace(on, held));
    let same = |name, d, late| Spoilt { name, d, form: as_it_is.clone(), late };
    vec![
        same("nothing", d.clone(), 0.0),
        same(
            "half the resistance of the transistors",
            values(&|part, element, name, v| match name {
                "rds" if element == "m" && bridge.contains(&part) => *v /= 2.0,
                "kp" if element == "m" && bridge.contains(&part) => *v *= 2.0,
                _ => {}
            }),
            0.0,
        ),
        Spoilt { name: "relays that take twice as long", d: d.clone(), form: form(&relay, d), late: 0.0 },
        same(
            "2 % less of the current is measured",
            values(&|part, element, name, v| {
                if part.starts_with("shunt_") && (name == "ohms" || name == "value") {
                    *v *= if element.is_empty() && name == "ohms" { 1.0 } else { 0.98 };
                }
            }),
            0.0,
        ),
        same(
            "3 % less torque for an ampere",
            values(&|part, _, name, v| {
                if part == "m" && name == "kt" {
                    *v *= 0.97
                }
            }),
            0.0,
        ),
        same("a message 2 ms late", d.clone(), 2e-3),
        Spoilt { name: "a motor two beats late", d: d.clone(), form: form(&firmware, d), late: 0.0 },
        same(
            "a tenth less inductance",
            values(&|part, _, name, v| {
                if part == "m" && name == "henries" {
                    *v *= 0.9
                }
            }),
            0.0,
        ),
    ]
}

/// Which of them a scenario has to refuse, and the begin of what is said then. What is not spoilt is refused by none of the first two; by
/// the last it is as yet, for a number in a message (docs/LIMITS.md), but not for this.
const REFUSED: [(&str, &[&str], &str); 3] = [
    (
        "silence",
        &[
            "nothing",
            "relays that take twice as long",
            "a message 2 ms late",
            "a motor two beats late",
            "2 % less of the current is measured",
            "3 % less torque for an ampere",
        ],
        "",
    ),
    // The currents reach their end sooner, which shows while they change much.
    ("stall", &["nothing", "a tenth less inductance"], ""),
    ("phase-to-ground", &["nothing", "half the resistance of the transistors"], "`drv: overcurrent"),
];

/// The comparison is worth what it refuses. Each of these is refused in one scenario at least, and what is not spoilt is not.
#[test]
fn spoilt_joints_are_refused() {
    let p = fake::copied("../../examples/joint24");
    let d = fake::compile(&p);
    let full = nihilo_native::build(&p, &d).unwrap();
    let all = spoilt_joints(&p, &d);
    let listed = REFUSED.iter().flat_map(|(_, names, _)| names.iter()).filter(|n| **n != "nothing").count();
    assert_eq!(all.len() - 1, listed);
    for (name, forms, why) in REFUSED {
        let spoilt: Vec<&Spoilt> = forms.iter().map(|n| all.iter().find(|s| s.name == *n).unwrap()).collect();
        let sc = fake::scenario(&d, name);
        let moments = |sc: &Scenario| -> Vec<Scenario> { [sc.clone()].into_iter().chain(small::later(sc)).collect() };
        let hushed = small::quiet(&d, sc);
        let as_played = || moments(sc).into_iter().chain(moments(&hushed));
        let mut jobs: Vec<(&Image, &Design, Scenario, Fidelity)> = Vec::new();
        as_played().chain(small::measuring(&hushed)).for_each(|sc| jobs.push((&full, &d, sc, Fidelity::Fast)));
        jobs.push((&full, &d, hushed.clone(), Fidelity::Fine));
        for s in &spoilt {
            for mut sc in as_played() {
                let last = sc.steps.iter().map(|s| s.at).fold(0.0, f64::max);
                sc.steps.iter_mut().filter(|s| s.at == last).for_each(|step| step.at += s.late);
                jobs.push((&s.form, &s.d, sc, Fidelity::Fast));
            }
        }
        // Each thread takes the next one.
        let (next, done) = (AtomicUsize::new(0), Mutex::new(vec![None; jobs.len()]));
        std::thread::scope(|threads| {
            for _ in 0..std::thread::available_parallelism().unwrap().get() {
                threads.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some((image, d, sc, fidelity)) = jobs.get(i) else { return };
                        let r = play_with(image, d, sc, *fidelity);
                        done.lock().unwrap()[i] = Some(r);
                    }
                });
            }
        });
        let runs: Vec<SimReport> = done.into_inner().unwrap().into_iter().map(Option::unwrap).collect();
        for (i, s) in spoilt.iter().enumerate() {
            let own = &runs[13 + 8 * i..][..8];
            let pairs = |a: &[SimReport], b: &[SimReport]| a.iter().cloned().zip(b.iter().cloned()).collect::<Vec<_>>();
            let (loud, quiet) = (pairs(&runs[1..4], &own[1..4]), pairs(&runs[4..8], &own[4..]));
            let quiet = Some(Quiet { runs: &quiet, measure: &runs[8..12], fine: Some(&runs[12]) });
            let a =
                small::judged(&d, &Runs { full: &runs[0], small: &own[0], fine: None, later: &loud, later_fine: &[], beside: &[], quiet });
            println!("{name}, {}: {:?}\n    {:#?}", s.name, a.measured, a.wrong);
            assert_eq!(a.wrong.iter().any(|w| w.starts_with(why)), s.name != "nothing", "{name}, {}: {:#?}", s.name, a.wrong);
        }
    }
}

/// What firmware reads of a current in the first periods behind a jump of the duty, when it changes the most, is what it reads in full: an
/// amplifier whose chip looked at it once in a period told that of 1.7 us before, three steps of the converter beside.
#[test]
fn currents_that_change_are_read_as_in_full() {
    let p = fake::copied("../../examples/joint24");
    let d = fake::compile(&p);
    let form = small::build(&p, &d, &build_firmware(&p, &d).unwrap()).unwrap();
    // The joint holds until nobody has spoken to it for 100 ms.
    let sc = Scenario { duration: 0.2906, expects: Vec::new(), ..small::quiet(&d, fake::scenario(&d, "silence")) };
    let [full, small] = [&nihilo_native::build(&p, &d).unwrap(), &form].map(|image| play(image, &d, &sc));
    for pin in ["amps_v", "amps_w"] {
        let last = |r: &SimReport| -> Vec<u32> {
            let of = |pin: nihilo_ir::PinRef| d.parts[pin.part].pins[pin.pin];
            let codes = &r.nodes[0].readings.iter().find(|r| of(r.pin) == d.net_called(pin)).unwrap().codes;
            codes.iter().filter(|(t, _)| *t > 0.2901).map(|(_, code)| *code).collect()
        };
        let (full, small) = (last(&full), last(&small));
        assert!(full.iter().max().unwrap() - full.iter().min().unwrap() > 200, "{pin} changes: {full:?}");
        assert_eq!(full.len(), small.len());
        assert!(full.iter().zip(&small).all(|(a, b)| a.abs_diff(*b) <= 1), "{pin}: {full:?} in full, {small:?}");
    }
}
