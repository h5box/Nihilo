//! A machine to look at, held against what follows from its numbers by hand.

mod common;

use common::run;
use nihilo_motion::servo::Servo;
use nihilo_motion::watch::*;
use nihilo_motion::watched::Watched;
use nihilo_motion::*;
use nihilo_native::Host;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use std::path::{Path, PathBuf};
use std::process::Command;

const G: f64 = 9.81;
/// kg, and m of its centre from the axis.
const KG: f64 = 2.0;
const ARM: f64 = 0.3;

fn drive() -> Watched {
    Watched {
        delay: 0.0,
        parts: 0.0,
        wakes: 0.01,
        shorted: 4.0,
        most: 1e3,
        able: 1e3,
        warm: 100.0,
        hot: 120.0,
        fast: 100.0,
        low: 5.0,
        drops: 0.0,
        patience: 0.1,
        damping: 2.0,
        rest: 1.0,
        idle: 2.0,
        ohms: 0.05,
        // So heavy that nothing gets warm.
        housing: 1.0,
        holds: 1e9,
        winding: 0.0,
        follows: 1.0,
        dry: 0.0,
        viscous: 0.0,
    }
}

fn numbers(sort: Sort) -> Numbers {
    let within = Within { torque: 5.0, speed: 100.0, volts: [23.0, 25.0] };
    Numbers { about: "a joint of this test".into(), ratio: 10.0, sort, within, apart: Some(0.01), alone: None, stand_in: None }
}

fn joint(name: &str, link: usize, board: Option<usize>) -> Member {
    Member {
        name: name.into(),
        link,
        board,
        volts: 24.0,
        start: 0.0,
        numbers: numbers(Sort::Drive(drive())),
        stiffness: Stiffness { kp: 200.0, kd: 8.0, most: 100.0 },
        limits: [2.0, 10.0, 100.0],
        inertia: 0.0,
        weight: true,
        every: 4,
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
    fall.stiffness.kp = 5000.0;
    Show { bodies, joints: vec![joint("lift", 1, Some(1)), fall], boards, step: 5e-4, around: 25.0 }
}

/// The program `main`, one of ours, with this machine in it. Under the sanitizers of gcc if they are asked for and there.
fn built(show: &Show, main: (&'static str, &str), sanitized: bool) -> Option<PathBuf> {
    let said = show.check();
    assert!(said.0.is_empty(), "{said:?}");
    let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache")).unwrap();
    let files = show.files(main);
    let at = cc.directory(files.iter().map(|(name, text)| (name, text))).unwrap();
    let units: Vec<&str> = files.iter().map(|f| f.0).filter(|f| f.ends_with(".c")).collect();
    let sources: Vec<PathBuf> = units.into_iter().map(|f| at.join(f)).collect();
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
    let objects = cc.objects(&sources.into_iter().map(|f| (f, flags.clone())).collect::<Vec<_>>(), Key::Path).unwrap();
    let warnings: Vec<_> = objects.iter().flat_map(|b| &b.warnings.0).collect();
    assert!(warnings.is_empty(), "{warnings:#?}");
    let objects: Vec<PathBuf> = objects.into_iter().map(|b| b.path).collect();
    Some(cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap())
}

/// Its C takes nothing from the system that Windows does not have. Clang and lld say so on any system.
#[test]
fn there_is_a_program_for_windows() {
    let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
    let linker = Command::new(&clang).arg("-print-prog-name=lld-link").output().unwrap();
    if !Command::new(String::from_utf8_lossy(&linker.stdout).trim()).arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: lld-link is not installed");
        return;
    }
    let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache")).unwrap();
    let files = show().files(WATCHER);
    let at = cc.directory(files.iter().map(|(name, text)| (name, text))).unwrap();
    let mut flags = Host::Windows.flags(&cc).unwrap();
    flags.push(format!("-I{}", at.join("motion").display()));
    let units: Vec<_> = files.iter().filter(|f| f.0.ends_with(".c")).map(|f| (at.join(f.0), flags.clone())).collect();
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path).unwrap().into_iter().map(|b| b.path).collect();
    assert_eq!(&std::fs::read(Host::Windows.link(&cc, &objects).unwrap()).unwrap()[..2], b"MZ");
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

const ALL: Samples = Samples { every: 20, from: 0.0, to: 1e6 };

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
    let [force, speed, volts, state] = seen.beyond[1];
    let force = force.unwrap();
    assert!(speed.is_none() && state.is_none() && force.first < 0.01, "{force:?}");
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
    show.joints.iter_mut().for_each(|j| j.late = 0.0025);
    let late = watch(&show, &plan, fine);
    let passes = |s: &Seen| {
        let a = &s.joints[0].angle;
        let k = a.iter().position(|x| *x < -0.5).unwrap();
        s.at[k - 1] + 5e-4 * (a[k - 1] + 0.5) / (a[k - 1] - a[k])
    };
    near("later by", passes(&late) - passes(&soon), 0.0025, 5e-5);

    // The same as a way that somebody else has worked out: 40 points on the way that was just gone.
    let c = &soon.joints;
    let way = (0..=40).map(|i| (i * 100).min(soon.at.len() - 1)).map(|k| (soon.at[k] - 0.4, vec![c[0].place[k], c[1].place[k]])).collect();
    show.joints.iter_mut().for_each(|j| j.late = 0.0);
    let led = watch(&show, &Plan { seconds: 2.0, way, ..Plan::default() }, Samples { every: 1, from: 0.0, to: 2.0 });
    let apart = led.joints[0].angle.iter().zip(&c[0].angle).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(apart < 0.01, "{apart} rad");
}

/// Shorted windings let a weight down at the speed at which they brake as much as it pulls. Let go, it holds where it is.
#[test]
fn an_emergency_stop_lets_it_down_slowly() {
    let mut show = show();
    // At 100 N its cable would break down.
    show.joints[1].stiffness = Stiffness { kp: 5000.0, kd: 100.0, most: 40.0 };
    // Without a stop below, and behind another gear: twice the ratio, four times the brake.
    show.joints[1].numbers = show.joints[1].numbers.behind(20.0);
    assert!(show.joints[1].numbers.apart.is_none(), "nobody has measured that one");
    show.bodies.links[2].joint.axis_mut().unwrap().motor.as_mut().unwrap().ratio = 20.0;
    let plan = Plan { seconds: 4.0, stops: vec![(0.5, true), (2.5, false)], ..Plan::default() };
    let seen = watch(&show, &plan, ALL);
    let c = &seen.joints[1];
    near("before", c.angle[50], 0.0, 1e-4);
    near("falls with", c.speed[240], -KG * G / (4.0 * 4.0), 1e-3);
    assert_eq!(c.amps[240], 0.0);
    assert!((c.angle[400] - c.angle[250]).abs() < 0.03 && c.speed[400].abs() < 1e-4, "{} {}", c.angle[250], c.angle[400]);
}

/// Until the contacts have fallen back nothing holds it: a weight falls as weights do.
#[test]
fn a_brake_that_comes_late_lets_it_fall_so_long() {
    let mut show = show();
    show.joints[1].stiffness = Stiffness { kp: 5000.0, kd: 100.0, most: 40.0 };
    let Sort::Drive(d) = &mut show.joints[1].numbers.sort else { panic!() };
    d.drops = 0.1;
    let plan = Plan { seconds: 2.0, stops: vec![(0.5, true)], ..Plan::default() };
    let c = &watch(&show, &plan, ALL).joints[1];
    near("falls", c.speed[58] - c.speed[52], -G * 0.06, 0.01);
    // Then 4 N s/m act on 2 kg: at 1 m/s a fifth of what pulls.
    let slower = c.speed[68] - c.speed[62];
    near("held back", slower, -(G + 4.0 / KG * c.speed[65]) * 0.06, 0.01);
}

/// The row that a page gets, by a program that asks for nothing but memory once; twice the same.
#[test]
fn a_page_gets_one_row() {
    let show = show();
    let script = "step 1000 go -1 nan push 1 0 0 -10 0.3 0 0 step 5000 row start row stop 1 step 1 row ";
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

const SERVO: &str = include_str!("../../../examples/arm6/hub/servo.json");

/// The servo of the arm behind a gear of `k`, at an arm of `kg`, whose centre is `ARM` from the axis.
fn with_a_servo(k: f64, kg: f64) -> (Show, Servo) {
    let mut show = show();
    show.bodies.links.truncate(2);
    show.joints.truncate(1);
    show.bodies.links[1].mass.kg = kg;
    let axis = show.bodies.links[1].joint.axis_mut().unwrap();
    axis.motor = Some(Motor { ratio: k, rotor: 0.023423, efficiency: 1.0, efficiency_back: 1.0, ..Motor::default() });
    let j = &mut show.joints[0];
    j.numbers = Numbers::read("servo.json", SERVO).unwrap().behind(k);
    (j.board, j.volts, j.every, j.late, j.limits) = (None, 12.0, 20, 0.0005, [1.0 / k, 5.0 / k, 100.0 / k]);
    let Sort::Servo(servo) = j.numbers.sort else { panic!("a servo") };
    (show, servo)
}

/// A servo hears a place alone. What it gives lies as far from the load as its gears rub, no further, and its winding takes that current.
#[test]
fn a_servo_gives_way_to_its_load() {
    let (show, servo) = with_a_servo(1.0, 0.3);
    let plan = Plan { seconds: 4.0, stops: vec![(3.0, true)], ..Plan::default() };
    let seen = watch(&show, &plan, ALL);
    let c = &seen.joints[0];
    let load = 0.3 * G * ARM * c.angle[290].cos();
    let amps = |share: f64| share * share * 12.0 / servo.ohms;
    let motor = servo.kt * ((c.amps[290] - servo.idle) * servo.ohms / 12.0).sqrt() * 12.0 / servo.ohms;
    let rubs =
        servo.friction + load * (servo.by_load + servo.still_by_load) + servo.gear * motor.powf(1.5) + servo.still_by_load2 * load * load;
    assert!(motor > 0.05 && motor < load && load - motor <= rubs, "{motor} against {load}, {rubs}");
    // The spring is bent by what the motor gives: its share of the supply for each radian.
    let bent = motor * servo.ohms / (servo.kt * 12.0) / servo.gain;
    near("sinks by", c.angle[290], bent, 2.0 * std::f64::consts::PI / servo.steps);
    near("amperes", c.amps[290], servo.idle + amps(servo.gain * bent), 1e-9);
    near("carries", c.torque[290], -load, 1e-3);
    // Without its supply its gears let the arm down, slower than it would fall.
    let angle = c.angle[330] - c.angle[299];
    let falls = 0.5 * load / (0.3 * ARM * ARM + 0.023423 + 1e-3) * (0.31f64).powi(2);
    assert!(c.amps[330] == 0.0 && angle > 0.05 && angle < 0.9 * falls, "{angle} {falls}");
    // A tenth of that weight does not turn them at all.
    let light = watch(&with_a_servo(1.0, 0.03).0, &plan, ALL);
    assert_eq!(light.joints[0].speed[399], 0.0);
}

/// Behind a gear of 4 everything is four times as slow and as strong: an arm with sixteen times the inertia goes a fourth as far. By a power of
/// two, so that rounding is the same and both look at the same steps of the encoder.
#[test]
fn a_servo_behind_a_gear_is_the_same_servo() {
    let way = |k: f64| {
        let (mut show, _) = with_a_servo(k, 0.0);
        show.bodies.gravity = [0.0; 3];
        show.bodies.links[1].mass = Mass {
            kg: 1.0,
            centre: [0.0; 3],
            inertia: [0.02 * k * k; 3].into_iter().chain([0.0; 3]).collect::<Vec<_>>().try_into().unwrap(),
        };
        let plan = Plan { seconds: 2.0, goals: vec![(0.1, vec![Some(0.8 / k)])], ..Plan::default() };
        let c = watch(&show, &plan, ALL).joints.remove(0);
        (c.angle, c.torque, c.amps)
    };
    let (one, two) = (way(1.0), way(4.0));
    assert!((one.0[199] - 0.8).abs() < 0.01 && one.1.iter().any(|x| x.abs() > 0.1), "{}", one.0[199]);
    for i in 0..one.0.len() {
        near("angle", 4.0 * two.0[i], one.0[i], 1e-6);
        near("torque", 0.25 * two.1[i], one.1[i], 1e-3);
        near("amperes", two.2[i], one.2[i], 1e-3);
    }
}

/// A drive that its cable starves gives up, and that is told as a state and not as a number.
#[test]
fn a_drive_that_gives_up_is_named() {
    let mut show = show();
    show.boards[0].volts = 4.0;
    let seen = watch(&show, &Plan { seconds: 1.0, ..Plan::default() }, ALL);
    let state = seen.beyond[0][3].unwrap();
    assert!(state.worst == 1.0 && state.first < 0.01, "{state:?}");
    // It comes near the speed at which its brake holds the weight, in the way that both say.
    let seconds = seen.at[90];
    near("brakes", seen.joints[1].speed[90], -KG * G / 4.0 * (1.0 - (-seconds * 4.0 / KG).exp()), 1e-2);
}

#[test]
fn a_file_of_numbers_says_what_is_wrong_with_it() {
    let refused = |good: &str, field: &str, value: serde_json::Value| {
        let mut bad: serde_json::Value = serde_json::from_str(good).unwrap();
        match field.split_once('.') {
            Some((outer, inner)) => bad[outer][inner] = value,
            None => bad[field] = value,
        }
        let d = Numbers::read("kind.json", &bad.to_string()).unwrap_err();
        assert!(d.code == "B011" && d.message.contains("kind.json"), "{field}: {d:?}");
    };
    let drive = include_str!("../../../examples/joint24/watched.json");
    assert!(matches!(Numbers::read("a", drive).unwrap().sort, Sort::Drive(_)));
    assert!(matches!(Numbers::read("a", SERVO).unwrap().sort, Sort::Servo(_)));
    for (field, value) in [("ratio", 0.0), ("numbers.most", 0.0), ("numbers.idle", -1.0), ("tried.speed", 0.0), ("more", 1.0)] {
        refused(drive, field, value.into());
    }
    for (field, value) in [("numbers.kt", 0.0), ("numbers.idle", -1.0), ("ratio", 1.0), ("more", 1.0), ("tried.torque", 0.0)] {
        refused(SERVO, field, value.into());
    }
}
