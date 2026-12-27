//! A machine to look at, held against what follows from its numbers by hand.

mod common;

use common::run;
use nihilo_motion::reduced::{REDUCED, Reduced};
use nihilo_motion::watch::*;
use nihilo_motion::*;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use std::path::{Path, PathBuf};
use std::process::Command;

const G: f64 = 9.81;
/// kg, and m of its centre from the axis.
const KG: f64 = 2.0;
const ARM: f64 = 0.3;

fn numbers(kp: f64, kd: f64) -> Numbers {
    Numbers {
        what: "a joint of this test".into(),
        made_from: "nothing".into(),
        ratio: 10.0,
        joint: Reduced { kp, kd, ..Reduced::default() },
        volts: 24.0,
        copper: 0.05,
        idle: 2.0,
        brake: 4.0,
        within: Within { torque: 5.0, speed: 100.0, volts: [23.0, 25.0] },
        apart: None,
    }
}

fn joint(name: &str, link: usize, board: Option<usize>) -> Watched {
    Watched {
        name: name.into(),
        link,
        board,
        start: 0.0,
        ratio: 10.0,
        numbers: numbers(200.0, 8.0),
        limits: [2.0, 10.0, 100.0],
        inertia: 0.0,
        weight: true,
        every: 2,
        late: 0.0,
        stops: true,
    }
}

/// An arm that is level at 0 and turns about y, so that its weight pulls it to positive angles; on a base that stands still.
fn arm() -> Link {
    let mut axis = Axis::new("lift", [0.0, 1.0, 0.0]);
    axis.motor = Some(Motor { ratio: 10.0, rotor: 1e-4, efficiency: 1.0, efficiency_back: 1.0, ..Motor::default() });
    Link {
        name: "arm".into(),
        parent: Some(0),
        pose: Pose::NONE,
        joint: Joint::Hinge(axis),
        mass: Mass { kg: KG, centre: [ARM, 0.0, 0.0], inertia: [1e-3, 1e-3, 1e-3, 0.0, 0.0, 0.0] },
        solids: Vec::new(),
    }
}

/// A sledge that falls along z.
fn sledge() -> Link {
    let mut axis = Axis::new("fall", [0.0, 0.0, 1.0]);
    axis.motor = Some(Motor { ratio: 10.0, rotor: 1e-6, efficiency: 1.0, efficiency_back: 1.0, ..Motor::default() });
    Link { name: "sledge".into(), joint: Joint::Slide(axis), pose: Pose::NONE.moved([1.0, 0.0, 0.0]), ..arm() }
}

fn show() -> Show {
    let base = Link { name: "base".into(), parent: None, joint: Joint::Fixed, ..arm() };
    let bodies = Bodies { name: "test".into(), gravity: [0.0, 0.0, -G], links: vec![base, arm(), sledge()], ..Bodies::default() };
    // A source, and one board behind the other.
    let boards = vec![
        Board { before: None, ohms: 0.0, volts: 24.0 },
        Board { before: Some(0), ohms: 0.4, volts: 0.0 },
        Board { before: Some(1), ohms: 0.7, volts: 0.0 },
    ];
    let mut fall = joint("fall", 2, Some(2));
    fall.numbers.joint.kp = 5000.0;
    Show { bodies, joints: vec![joint("lift", 1, Some(1)), fall], boards, step: 1e-3 }
}

/// The program `main`, one of ours, with this machine in it. Under the sanitizers of gcc if they are asked for and there.
fn built(show: &Show, main: (&str, &str), sanitized: bool) -> Option<PathBuf> {
    let said = show.check();
    assert!(said.0.is_empty(), "{said:?}");
    let cc = Cc::new(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache")).unwrap();
    let own = [("machine.c", show.bodies.table("machine")), ("watched.c", show.table("watched"))];
    let files = ENGINE.iter().chain(MATH).chain(REDUCED).chain(WATCH).chain([&main]).map(|(n, t)| (*n, t.to_string()));
    let at = cc.directory(files.chain(own)).unwrap();
    let units =
        ["nh_bodies.c", "nh_math.c", "nh_reduced.c", "motion/motion.c", "foc/foc.c", "nh_watch.c", main.0, "machine.c", "watched.c"];
    let sources = units.map(|f| at.join(f));
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).chain([format!("-I{}", at.join("motion").display())]).collect();
    if sanitized {
        let exe = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("watched-{}", std::process::id()));
        let more = ["-fsanitize=address,undefined", "-fno-sanitize-recover=all", "-g", "-O1", "-lm", "-o"];
        let out = Command::new("gcc").args(flags).args(sources).args(more).arg(&exe).output().ok()?;
        let said = String::from_utf8_lossy(&out.stderr);
        if said.contains("asan") {
            return None;
        }
        assert!(out.status.success(), "{said}");
        return Some(exe);
    }
    let objects = cc.objects(&sources.map(|f| (f, flags.clone())), Key::Path).unwrap();
    let warnings: Vec<_> = objects.iter().flat_map(|b| &b.warnings.0).collect();
    assert!(warnings.is_empty(), "{warnings:#?}");
    let objects: Vec<PathBuf> = objects.into_iter().map(|b| b.path).collect();
    Some(cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap())
}

const ROWS: (&str, &str) = ("rows.c", include_str!("common/rows.c"));

fn watch(show: &Show, plan: &Plan, samples: Samples) -> Seen {
    let program = built(show, WATCHER, false).unwrap();
    let mut child = Command::new(program).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let asked = show.ask(plan, samples);
    let out = std::thread::scope(|s| {
        s.spawn(move || std::io::Write::write_all(&mut stdin, &asked).unwrap());
        child.wait_with_output().unwrap()
    });
    assert!(out.status.success());
    assert!(show.hear(plan, samples, &out.stdout[..out.stdout.len() - 8]).is_none(), "an answer that is cut off is no answer");
    show.hear(plan, samples, &out.stdout).unwrap()
}

fn near(what: &str, a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{what}: {a}, and by hand {b}");
}

const ALL: Samples = Samples { every: 10, from: 0.0, to: 1e6 };

#[test]
fn what_is_held_up_costs_volts_at_the_end_of_the_cable() {
    let show = show();
    let plan = Plan { seconds: 3.0, goals: vec![(0.5, vec![Some(-1.0), None])], ..Plan::default() };
    let seen = watch(&show, &plan, ALL);
    assert_eq!(seen.unsolved, 0);
    let (lift, fall) = (&seen.joints[0], &seen.joints[1]);
    let last = seen.at.len() - 1;
    near("seconds", seen.at[last], 3.0, 1e-9);
    // The order bears the weight, so that nothing is left for the spring.
    near("where it is", lift.angle[last], -1.0, 1e-4);
    near("the other one", fall.angle[last], 0.0, 1e-4);
    let (at_rest, up) = (KG * G * ARM * 1f64.cos(), KG * G);
    near("torque", lift.torque[last], -at_rest, 1e-3 * at_rest);
    near("force", fall.torque[last], up, 1e-3 * up);
    // Watts of copper and electronics, amperes of both through the first cable, of one through the second.
    let watts = [0.05 * at_rest * at_rest + 2.0, 0.05 * up * up + 2.0];
    let (mut one, mut two) = (24.0, 24.0);
    for _ in 0..100 {
        let (a, b) = (watts[0] / one, watts[1] / two);
        one = 24.0 - 0.4 * (a + b);
        two = one - 0.7 * b;
    }
    near("volts at the first", lift.volts[last], one, 1e-2);
    near("volts at the second", fall.volts[last], two, 1e-2);
    near("amperes", fall.amps[last], watts[1] / two, 1e-2);
    // 19.6 N of 5, from the first step on, and the volts below 23.
    let [force, speed, volts] = seen.beyond[1];
    let force = force.unwrap();
    assert!(speed.is_none() && force.first < 0.01, "{force:?}");
    assert!((force.worst - up / 5.0).abs() < 0.3 * up / 5.0, "{force:?}");
    near("volts beyond", volts.unwrap().worst, 23.0 / two, 0.1);
}

/// All arrive together, no faster than their limits, and an order that is under way for longer arrives later by that.
#[test]
fn it_goes_as_it_is_told_and_as_late() {
    let mut show = show();
    let goals = vec![(0.5, vec![Some(-1.0), Some(0.2)])];
    let plan = Plan { seconds: 2.5, goals, ..Plan::default() };
    let fine = Samples { every: 1, from: 0.4, to: 2.5 };
    let soon = watch(&show, &plan, fine);
    near("the first sample", soon.at[0], 0.4, 1e-9);
    let fastest = |c: &Course| c.pace.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    assert!(fastest(&soon.joints[0]) <= 2.0 + 1e-6 && fastest(&soon.joints[0]) > 1.5);
    assert!(fastest(&soon.joints[1]) < 0.3 * fastest(&soon.joints[0]), "the shorter way goes slower");
    show.joints.iter_mut().for_each(|j| j.late = 0.0125);
    let late = watch(&show, &plan, fine);
    let passes = |s: &Seen| {
        let a = &s.joints[0].angle;
        let k = a.iter().position(|x| *x < -0.5).unwrap();
        s.at[k - 1] + 1e-3 * (a[k - 1] + 0.5) / (a[k - 1] - a[k])
    };
    near("later by", passes(&late) - passes(&soon), 0.0125, 2e-4);

    // The same as a way that somebody else has worked out: 40 points on the way that was just gone.
    let c = &soon.joints;
    let way = (0..=40).map(|i| (i * 50).min(soon.at.len() - 1)).map(|k| (soon.at[k] - 0.4, vec![c[0].place[k], c[1].place[k]])).collect();
    show.joints.iter_mut().for_each(|j| j.late = 0.0);
    let led = watch(&show, &Plan { seconds: 2.0, way, ..Plan::default() }, Samples { every: 1, from: 0.0, to: 2.0 });
    let apart = led.joints[0].angle.iter().zip(&c[0].angle).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(apart < 0.01, "{apart} rad");
}

/// Shorted windings let a weight down at the speed at which they brake as much as it pulls. Let go, it holds where it is.
#[test]
fn an_emergency_stop_lets_it_down_slowly() {
    let mut show = show();
    // Without a stop below, and behind another gear: twice the ratio, four times the brake.
    show.joints[1].ratio = 20.0;
    show.bodies.links[2].joint.axis_mut().unwrap().motor.as_mut().unwrap().ratio = 20.0;
    let plan = Plan { seconds: 4.0, stops: vec![(0.5, true), (2.5, false)], ..Plan::default() };
    let seen = watch(&show, &plan, ALL);
    let c = &seen.joints[1];
    near("before", c.angle[50], 0.0, 1e-4);
    near("falls with", c.speed[240], -KG * G / (4.0 * 4.0), 1e-3);
    assert_eq!(c.amps[240], 0.0);
    assert!((c.angle[400] - c.angle[250]).abs() < 0.03 && c.speed[400].abs() < 1e-4, "{} {}", c.angle[250], c.angle[400]);
}

/// The row that a page gets, by a program that asks for nothing but memory once; twice the same.
#[test]
fn a_page_gets_one_row() {
    let show = show();
    let script = "step 500 go -1 nan push 1 0 0 -10 0.3 0 0 step 2500 row start row stop 1 step 1 row ";
    let program = built(&show, ROWS, false).unwrap();
    let said = run(&program, &[], script);
    assert_eq!(said, run(&program, &[], script));
    let rows: Vec<Vec<f64>> = said.lines().map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect();
    assert_eq!(rows[0].len(), 7 + 7 * 3 + 6 * 2);
    let (head, rest) = rows[0].split_at(7);
    near("time", head[0], 3.0, 1e-6);
    // The push makes 10 N at 0.3 m more, which the spring of 200 N m/rad bears.
    let sinks = 10.0 * ARM * 1f64.cos() / 200.0;
    let lift = &rest[21..27];
    near("angle", lift[0], -1.0 + sinks, 2e-3);
    near("torque", lift[2], -(KG * G + 10.0) * ARM * 1f64.cos(), 0.1);
    near("its share", lift[3], lift[2].abs() / 5.0, 1e-6);
    let pose = show.bodies.poses(&[0.0, lift[0], rest[27]])[1];
    for (a, b) in rest[7..14].iter().zip(pose.at.into_iter().chain(pose.turn.0)) {
        near("pose of the arm", *a, b, 1e-6);
    }
    assert_eq!([head[3], head[4], head[5]], [0.0, 0.0, 0.0], "the first beyond its numbers, by torque: {head:?}");
    assert_eq!([rows[1][0], rows[1][4], rows[2][3]], [0.0, -1.0, 1.0]);
    match built(&show, ROWS, true) {
        Some(program) => assert_eq!(run(&program, &[], script).lines().count(), 3),
        None => println!("not looked at: gcc has no sanitizers here"),
    }
}

#[test]
fn a_file_of_numbers_says_what_is_wrong_with_it() {
    let good = serde_json::to_value(numbers(1.0, 0.0)).unwrap();
    assert!(Numbers::read("a", &good.to_string()).is_ok());
    for (field, value) in [("volts", 0.0.into()), ("copper", (-1.0).into()), ("ratio", 0.0.into()), ("more", 1.0.into())] {
        let mut bad = good.clone();
        bad[field] = value;
        let d = Numbers::read("kind.json", &bad.to_string()).unwrap_err();
        assert!(d.code == "B011" && d.message.contains("kind.json"), "{d:?}");
    }
}
