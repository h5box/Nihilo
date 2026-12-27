//! The small form of a board against the board in full, which is the judge.

mod fake;

use nihilo_ir::{Design, EventKind, Fidelity, Frame, Scenario, SimReport};
use nihilo_native::build::{Image, Pieces, assemble};
use nihilo_native::small::{Apart, Quiet, Runs, apart};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, circuit, run_scenario, small};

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
    assert_eq!(judge.len(), 8);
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
    let later: Vec<_> = small::later(sc).iter().map(|sc| (play(full, d, sc), play(form, d, sc))).collect();
    let beside = [1, -1].map(|by| played(full, d, sc, Fidelity::Fast, by));
    small::judged(d, &Runs { full: &whole, small: &small, fine: Some(&fine), later: &later, beside: &beside, quiet: None })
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
        let a = small::judged(&d, &Runs { full: &run, small, fine: None, later: &[], beside, quiet: None });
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
    assert!(wrong.len() == 1 && wrong[0].contains(" A in full and "), "{wrong:?}");
}

/// A form holds for what it has been tried with. Here it was tried with `boot` alone: the same again is within that, but not a buzzer,
/// nor a supply of 5.5 V, nor a day of 60 °C.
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

/// The runs without noise in full and in the small form, and those in full that measure.
fn quiet_runs(full: &Image, form: &Image, d: &Design, sc: &Scenario) -> (Vec<(SimReport, SimReport)>, Vec<SimReport>) {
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
        let runs = pairs.into_iter().map(|[a, b]| (a.join().unwrap(), b.join().unwrap())).collect();
        (runs, measure.into_iter().map(|r| r.join().unwrap()).collect())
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
                let (quiet, measure) = quiet_runs(full, form, d, sc);
                noise_is_the_same([whole, small], [&quiet[0].0, &quiet[0].1]);
                // As `nihilo small` judges it.
                let judged = |small| {
                    small::judged(
                        d,
                        &Runs {
                            full: whole,
                            small,
                            fine: Some(fine),
                            later,
                            beside: &[],
                            quiet: Some(Quiet { runs: &quiet, measure: &measure }),
                        },
                    )
                };
                let a = judged(small);
                assert_eq!(a.wrong, Vec::<String>::new(), "{name}");
                let mut weak = small.clone();
                let shown = whole.nodes[0].nets[torque].held_max_volts;
                weak.nodes[0].nets[torque].avg_volts -= 0.03 * shown;
                let wrong = judged(&weak).wrong;
                assert_eq!(wrong.iter().any(|w| w.contains("TORQUE")), shown > 0.0, "{name}: {wrong:?}");
                assert_eq!(shown > 1.0, name == "silence", "{shown}");
            });
        }
        s.spawn(|| drains_as_in_full(&d, &full, &form));
    });
}
