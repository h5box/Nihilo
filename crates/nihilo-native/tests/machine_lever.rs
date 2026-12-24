//! Two boards of different devices, a cable between them, and firmware of its own on each.

mod machines;

use machines::{Made, cut, made};
use nihilo_ir::Fidelity;
use nihilo_ir::machine::MachineAction;
use nihilo_native::Played;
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
