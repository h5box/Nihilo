//! Two boards of different devices, a cable between them, and firmware of its own on each.

mod machines;

use machines::{Made, cut, made, written};
use nihilo_ir::machine::{MachineAction, MachineExpect, MachineExpectation, Motion as Quantity, Thing};
use nihilo_ir::{Fidelity, Range};
use nihilo_lang::Project;
use nihilo_native::{Played, RunOptions, Session, SessionOptions};
use std::path::Path;
use std::sync::LazyLock;

static LEVER: LazyLock<Made> = LazyLock::new(|| made(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever")));

fn heard(p: &Played) -> &str {
    &p.report.nodes[0].consoles["hub/term"]
}
fn touched(more: &[(f64, MachineAction)]) -> Played {
    LEVER.play(&LEVER.with("touched", more), Fidelity::Fast, &["tip/V5"])
}
/// Volts at the tip at some moment.
fn at_the_tip(p: &Played, t: f64) -> f64 {
    p.report.nodes[0].waves[0].points.iter().take_while(|x| x.0 <= t).last().unwrap().1
}

#[test]
fn the_hub_hears_the_tip() {
    for f in [Fidelity::Fast, Fidelity::Exact] {
        let p = LEVER.play(&LEVER.with("touched", &[]), f, &[]);
        println!("{f:?}: {} s for 1 s", p.report.host_seconds);
        assert!(p.report.passed, "{:#?}", p.checks);
        // Its own number, given by the machine.
        assert_eq!(heard(&p), "tip 7 touched\n");
        assert_eq!(p.checks.iter().map(|c| c.as_ref().map(|c| c.passed)).collect::<Vec<_>>(), [Some(true)]);
    }
}

/// It leans, falls on its stop and stays there; until then as a pendulum of the same inertia does by itself.
#[test]
fn the_lever_falls() {
    let p = LEVER.play(&LEVER.with("falls", &[]), Fidelity::Fast, &[]);
    println!("{} s for 3 s", p.report.host_seconds);
    let (at, angle) = (&p.motion.at, &p.motion.links[LEVER.stand.moving.joints[0]].angle);
    assert_eq!((at[0], *at.last().unwrap(), at.len()), (0.0, 3.0, 6001));
    assert_eq!(p.motion.unsolved, 0);
    // On its stop in time, and at rest there.
    assert!(p.report.passed && p.checks.iter().all(|c| c.as_ref().is_some_and(|c| c.passed)), "{:#?}", p.checks);
    assert!((angle[0].to_degrees() - 10.0).abs() < 1e-9);
    for (t, a) in at.iter().zip(angle).step_by(200) {
        println!("{t} {}", a.to_degrees());
    }
    assert!((angle[6000].to_degrees() - 60.0).abs() < 0.1, "{}", angle[6000].to_degrees());

    // Its film has 100 pictures a second, and between them what was between them.
    let film = LEVER.stand.film(&p.motion);
    let bodies = &LEVER.stand.moving.bodies;
    for t in [0.0, 0.31, 0.6, 3.0] {
        let mut angles = vec![0.0; bodies.links.len()];
        angles[LEVER.stand.moving.joints[0]] = p.motion.read_at(angle, t);
        for (seen, is) in film.poses(t).iter().zip(bodies.poses(&angles)) {
            let off = (0..3).map(|i| (seen.at[i] - is.at[i]).abs()).fold(0.0, f64::max);
            assert!(off < 2e-5, "{off} m at {t} s");
        }
    }
}

/// It falls on something 20 mm thick before its stop. By the energy that it has there, less what friction took, a spring of k gives way by d:
/// k r^2 d^2 / 2 = E + (m g l sin a - friction) d. As hard as wood or as steel, with the same steps of the circuits.
#[test]
fn the_lever_falls_on_something() {
    for stiffness in [1e4, 1e6, 1e8] {
        let thing = Thing { thick: 0.02, closed: 60f64.to_radians(), lever: 0.18, stiffness };
        let mut sc = LEVER.with("falls", &[(0.0, MachineAction::Pinch { joint: 0, thing, hold: None })]);
        let of = |range| MachineExpectation::Motion { joint: 0, what: Quantity::Pinch, range, from: 0.0, to: 3.0 };
        sc.expects = vec![MachineExpect { check: of(Range::new(f64::NEG_INFINITY, 1.0)), text: String::new(), origin: None }];
        let p = LEVER.play(&sc, Fidelity::Fast, &[]);
        let link = &p.motion.links[LEVER.stand.moving.joints[0]];
        let most = link.pinch.iter().copied().fold(0.0, f64::max);
        let (from, touches) = (10f64.to_radians(), LEVER.machine.touches(0, &thing).0);
        // The bar of 129.6 g has its middle at 100 mm, the board of 12 g stands at 180 mm.
        let (turns, friction) = (9.81 * (0.1296 * 0.1 + 0.012 * 0.18), 0.02);
        let energy = turns * (from.cos() - touches.cos()) - friction * (touches - from);
        let (k, more) = (stiffness * 0.18 * 0.18, turns * touches.sin() - friction);
        let theirs = (more + (more * more + 2.0 * k * energy).sqrt()) / 0.18;
        println!("{stiffness} N/m: {most} N, by hand {theirs}; {} s for 3 s", p.report.host_seconds);
        assert!((most / theirs - 1.0).abs() < 0.03, "{stiffness}: {most} N, by hand {theirs}");
        let told = p.checks[0].as_ref().unwrap();
        assert!(!told.passed && told.measured.starts_with("0N..") && p.motion.unsolved == 0, "{told:?}");
    }
}

/// What does not come true fails the scenario, with what was there instead.
#[test]
fn a_joint_that_breaks_its_promise() {
    let mut sc = LEVER.with("falls", &[]);
    let range = |a: f64, b: f64| Range::new(a.to_radians(), b.to_radians());
    let of = |check| MachineExpect { check, text: String::new(), origin: None };
    sc.expects = vec![
        of(MachineExpectation::Rest { joint: None, by: 0.2 }),
        of(MachineExpectation::Rest { joint: Some(0), by: 2.8 }),
        of(MachineExpectation::Motion { joint: 0, what: Quantity::Angle, range: range(0.0, 45.0), from: 0.0, to: 3.0 }),
        of(MachineExpectation::Motion { joint: 0, what: Quantity::Angle, range: range(0.0, 45.0), from: 0.0, to: 0.1 }),
        of(MachineExpectation::MotionBy { joint: 0, what: Quantity::Angle, range: range(-60.0, 0.0), from: 0.0, by: 3.0 }),
        // It begins at 10 degrees, and does not come back.
        of(MachineExpectation::MotionBy { joint: 0, what: Quantity::Angle, range: range(5.0, 15.0), from: 0.0, by: 3.0 }),
        of(MachineExpectation::MotionBy { joint: 0, what: Quantity::Angle, range: range(5.0, 15.0), from: 2.0, by: 3.0 }),
    ];
    let p = LEVER.play(&sc, Fidelity::Fast, &[]);
    let checks: Vec<_> = p.checks.iter().flatten().map(|c| (c.passed, c.measured.as_str())).collect();
    assert_eq!(checks.iter().map(|c| c.0).collect::<Vec<_>>(), [false, true, false, true, false, true, false], "{checks:?}");
    assert!(checks[0].1.starts_with("pivot moved until ") && checks[4].1 == "at the nearest 10deg at 0s", "{checks:?}");
    assert!(!p.report.passed);
}

/// In the order of the source: supply, signal, ground.
#[test]
fn a_wire_that_is_cut() {
    let whole = touched(&[]);
    assert!(at_the_tip(&whole, 0.9) > 4.9);
    for (wire, feeds) in [(Some(0), false), (Some(1), true), (Some(2), false), (None, false)] {
        let p = touched(&[(0.1, cut(0, wire, None))]);
        assert_eq!(heard(&p), "", "wire {wire:?}");
        assert!(!p.report.passed);
        assert_eq!(at_the_tip(&p, 0.9) > 4.9, feeds, "wire {wire:?}: {} V", at_the_tip(&p, 0.9));
    }
}

#[test]
fn a_wire_with_a_bad_contact() {
    // Whole again before the press, and cut after it.
    for more in [vec![(0.05, cut(0, None, Some(0.05)))], vec![(0.3, cut(0, None, None))]] {
        let p = touched(&more);
        assert_eq!(heard(&p), "tip 7 touched\n", "{more:?}");
    }
    // Two cuts at once: the later one says until when.
    let p = touched(&[(0.05, cut(0, Some(0), None)), (0.06, cut(0, Some(0), Some(0.04)))]);
    assert_eq!(heard(&p), "tip 7 touched\n");
}

/// A run that is continued from a snapshot, also in another process, ends like one without.
#[test]
fn a_machine_in_a_snapshot() {
    let sc = LEVER.stand.whole.scenario(&LEVER.with("touched", &[(0.4, cut(0, Some(0), Some(0.1)))])).unwrap();
    let d = &LEVER.stand.whole.design;
    let ends = |s: &mut nihilo_native::Session| {
        s.run_until(sc.duration).unwrap();
        let mut r = s.finish().unwrap();
        r.host_seconds = 0.0;
        r
    };
    let mut one = LEVER.stand.start(Fidelity::Fast).unwrap();
    one.begin(d, &sc, &Default::default()).unwrap();
    one.run_until(0.21).unwrap();
    let there = one.snapshot().unwrap();
    let straight = ends(&mut one);
    let mut other = LEVER.stand.start(Fidelity::Fast).unwrap();
    other.restore(&there).unwrap();
    assert!(straight.passed && straight == ends(&mut other));
}

/// A device on its own does the same as in a machine that has nothing else: to the last bit of every
/// voltage, current and letter, in both ways of running it.
#[test]
fn a_device_without_neighbours() {
    let lever = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
    let of = |path: &str| std::fs::read_to_string(lever.join(path)).unwrap();
    let source = "use tip\nmachine Only { tip: Tip }\nscenario touched for 500ms {\nat 100ms press tip/touch for 100ms\n\
                  expect tip/term \"tip 0 touched\\n\" by 300ms\n}\n";
    let (toml, board, code) = (of("tip/nihilo.toml"), of("tip/hw/main.nhl"), of("tip/fw/main.c"));
    let root = written(
        "alone",
        &[
            ("nihilo.toml", "[machine]\nname = \"only\"\n"),
            ("hw/main.nhl", source),
            ("tip/nihilo.toml", toml.as_str()),
            ("tip/hw/main.nhl", board.as_str()),
            ("tip/fw/main.c", code.as_str()),
        ],
    );
    let only = made(&root);
    let project = Project::load(&root.join("tip")).unwrap();
    let design = nihilo_lang::compile(&project).design.unwrap();
    let image = nihilo_native::build(&project, &design).unwrap();
    let sc = design.scenarios.iter().find(|s| s.name == "touched").unwrap();
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let options = SessionOptions { fidelity, nodes: 1, chain: None };
        let mut alone = Session::start(&image, &design, &options).unwrap();
        let alone = nihilo_native::run_scenario(&mut alone, &design, sc, &RunOptions::default()).unwrap();
        let within = only.play(&only.with("touched", &[]), fidelity, &[]).report;
        assert!(alone.passed && within.passed);
        assert_eq!(alone.checks.iter().map(|c| c.at).collect::<Vec<_>>(), within.checks.iter().map(|c| c.at).collect::<Vec<_>>());
        let (a, w) = (&alone.nodes[0], &within.nodes[0]);
        assert_eq!((&a.consoles["term"], &a.lines["term"]), (&w.consoles["tip/term"], &w.lines["tip/term"]));
        assert_eq!(a.supply, w.supply);
        assert_eq!(a.firmware.len(), 1);
        let whole = &only.stand.whole.design;
        for (mine, net) in design.nets.iter().enumerate() {
            // All grounds of a machine are one.
            let there = if mine == design.ground { Some(whole.ground) } else { whole.net_by_name(&format!("tip/{}", net.name)) };
            let there = there.unwrap_or_else(|| panic!("{} is gone", net.name));
            assert_eq!(a.nets[mine], w.nets[there], "{}", net.name);
        }
    }
}

/// Whoever listens hears where a run is, may end it, and changes nothing by listening.
#[test]
fn a_run_that_somebody_watches() {
    let sc = LEVER.with("falls", &[]);
    let heard = std::cell::RefCell::new(Vec::new());
    let play = |most: f64| {
        heard.borrow_mut().clear();
        let mut s = LEVER.stand.start(Fidelity::Fast).unwrap();
        LEVER.stand.play_while(&mut s, &sc, &RunOptions::default(), &|at| {
            heard.borrow_mut().push(at);
            if at > most { Err(nihilo_ir::Diag::error("T011", "enough")) } else { Ok(()) }
        })
    };
    assert_eq!(play(1.0).unwrap_err().message, "enough");
    assert!(heard.borrow().last().is_some_and(|at| (1.0..1.2).contains(at)), "{heard:?}");
    let watched = play(f64::INFINITY).unwrap();
    assert!(heard.borrow().len() > 20 && heard.borrow().is_sorted());
    // In one go, as a session is run by hand.
    let mut s = LEVER.stand.start(Fidelity::Fast).unwrap();
    s.begin_moving(
        &LEVER.stand.whole.design,
        &LEVER.stand.whole.scenario(&sc).unwrap(),
        &RunOptions::default(),
        &LEVER.stand.moves(&sc).unwrap(),
    )
    .unwrap();
    s.run_until(sc.duration).unwrap();
    let nodes = s.finish().unwrap().nodes;
    assert_eq!((&nodes[0].nets, &nodes[0].consoles), (&watched.report.nodes[0].nets, &watched.report.nodes[0].consoles));
    assert_eq!(LEVER.stand.motion(&mut s).unwrap().links[1].angle, watched.motion.links[1].angle);
}
