//! Joints found again from records of machines whose values are known.

mod common;

use common::*;
use nihilo_motion::identify::*;
use nihilo_motion::reduced::REDUCED;
use nihilo_motion::*;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use serde_json::json;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The program that plays records to a machine.
struct Replay(PathBuf);

impl Replay {
    fn new(b: &Bodies) -> Replay {
        let cache = std::env::var_os("NIHILO_CACHE").map_or(Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache"), PathBuf::from);
        let cc = Cc::new(&cache).unwrap();
        let mut files: Vec<(&str, String)> = ENGINE.iter().chain(REDUCED).chain([&REPLAY]).map(|(n, t)| (*n, t.to_string())).collect();
        files.push(("nh_math.h", include_str!("../../nihilo-native/rt/nh_math.h").into()));
        files.push(("nh_math.c", include_str!("../../nihilo-native/rt/nh_math.c").into()));
        files.push(("machine.c", b.table("machine")));
        let at = cc.directory(files).unwrap();
        let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
        let units: Vec<_> =
            ["nh_bodies.c", "nh_math.c", "nh_reduced.c", "replay.c", "machine.c"].map(|f| (at.join(f), flags.clone())).into();
        let built = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{d:#?}"));
        assert!(built.iter().all(|b| b.warnings.0.is_empty()));
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        Replay(cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|d| panic!("{d:#?}")))
    }
    fn play(&self, question: &[u8]) -> Option<Vec<u8>> {
        let mut child = Command::new(&self.0).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let out = std::thread::scope(|s| {
            s.spawn(move || stdin.write_all(question));
            child.wait_with_output().unwrap()
        });
        out.status.success().then_some(out.stdout)
    }
}

/// Where joint `j` is told to go: steps, slow ways and fast waves.
fn order(t: f64, j: usize) -> f64 {
    let t = t + 0.37 * j as f64;
    let size = [0.8, 0.5, 0.6, 0.7, 0.9, 0.5][j % 6];
    if t < 0.6 + 0.37 * j as f64 {
        return 0.0;
    }
    match t % 8.0 {
        t if t < 2.5 => size * if t % 1.7 < 0.8 { 1.0 } else { -0.4 },
        t if t < 5.0 => size * (0.9 * (t - 2.5)).sin(),
        t => 0.3 * size * ((3.0 + 2.0 * j as f64 + 3.0 * (t - 5.0)) * (t - 5.0)).sin(),
    }
}

struct Truth {
    kp: f64,
    kd: f64,
    friction: f64,
    rotor: f64,
}

/// The SO-101 without gears that lose, and with a servo at each joint that is another one. `most`: N m that the angle asks
/// for at most.
fn arm(most: Option<f64>) -> (Bodies, Vec<Truth>) {
    let mut b = read(SO101);
    let truths: Vec<Truth> = (0..6)
        .map(|j| {
            let j = j as f64;
            Truth {
                kp: 12.0 + 4.0 * j,
                kd: 0.5 + 0.15 * j,
                friction: 0.04 + 0.02 * ((3.0 * j) % 4.0),
                rotor: 0.012 + 0.004 * ((2.0 * j) % 5.0),
            }
        })
        .collect();
    for (l, t) in b.links.iter_mut().filter_map(|l| l.joint.axis_mut()).zip(&truths) {
        l.range = None;
        let kd = if most.is_some() { 0.0 } else { t.kd };
        l.damping = t.kd - kd;
        l.friction = t.friction;
        l.motor = Some(Motor { rotor: t.rotor, servo: Some(Servo { kp: t.kp, kd }), torque: most, ..Motor::default() });
    }
    (b, truths)
}

/// How sure it is counts, too: nothing is off by more than four times what it says.
fn near(what: &str, found: Known, truth: f64, share: f64) {
    println!("  {what}: {:.5} +- {:.5}, is {truth:.5}: {:.1} sigma", found.value, found.sigma, (found.value - truth) / found.sigma);
    assert!((found.value - truth).abs() < share * truth, "{what}: {found:?} instead of {truth}");
    assert!((found.value - truth).abs() < 4.0 * found.sigma, "{what}: {found:?} instead of {truth}");
}

/// MuJoCo moves the arm, an encoder of 4096 steps looks at it fifty times a second, and nothing but that is known.
fn found(b: &Bodies) -> Option<(Vec<Shown>, nihilo_ir::Diags)> {
    let (every, points) = (0.02, 801);
    let commands: Vec<Vec<f64>> = (0..points).map(|i| (0..6).map(|j| order(i as f64 * every, j)).collect()).collect();
    let (xml, _) = mjcf::write(b);
    let ask = json!([{"what": "path", "step": 5e-5, "points": points, "every": 400, "commands": commands, "stops": [1e-4, 1.0]}]);
    let said = referee(&xml, ask)?;
    let seen: Vec<Vec<f64>> = said[0].as_array().unwrap().iter().map(floats).collect();
    let step = std::f64::consts::TAU / 4096.0;
    let mut record = Record { joints: b.axes().map(|(_, a)| a.name.clone()).collect(), ..Record::default() };
    for i in 0..points {
        record.time.push(i as f64 * every);
        record.command.push(commands[i].clone());
        // MuJoCo tells where the arm is after the command has acted for 20 ms.
        let angle = if i == 0 { vec![0.0; 6] } else { seen[i - 1].clone() };
        record.angle.push(angle.iter().map(|a| (a / step).round() * step).collect());
    }
    // The program that fits knows the links and none of the joints.
    let mut blank = b.clone();
    for a in blank.links.iter_mut().filter_map(|l| l.joint.axis_mut()) {
        (a.damping, a.friction, a.motor) = (0.0, 0.0, None);
    }
    let replay = Replay::new(&blank);
    let begun = std::time::Instant::now();
    let (joints, said) = identify(&blank, &record, &|q| replay.play(q)).unwrap_or_else(|d| panic!("{d:#?}"));
    println!("{:.1?}, {said:#?}", begun.elapsed());
    Some((joints, said))
}

/// Motors whose supply gives out while a step of the command is far ahead.
#[test]
fn finds_what_the_motors_give_at_most() {
    let (b, truths) = arm(Some(2.0));
    let Some((joints, _)) = found(&b) else { return };
    // Those that carry something, and then the limit shows by itself.
    for (s, t) in joints.iter().zip(&truths).take(4) {
        println!("{}: {:.5} rad apart, rate {:?}, change {:?}", s.joint, s.apart, s.rate, s.change);
        assert!(s.apart < 1e-3 && s.rate.is_none() && s.change.is_none(), "{s:?}");
        // Its uncertainty is a little too small here, see docs/LIMITS.md, so only the values are looked at.
        for (what, found, truth, share) in [
            ("most", s.most.unwrap(), 2.0, 0.01),
            ("kp", s.kp, t.kp, 0.01),
            ("damping", s.damping, t.kd, 0.01),
            ("friction", s.friction, t.friction, 0.05),
            ("rotor", s.rotor, t.rotor, 0.01),
        ] {
            println!("  {what}: {:.5} +- {:.5}, is {truth:.5}", found.value, found.sigma);
            assert!((found.value - truth).abs() < share * truth, "{what}: {found:?} instead of {truth}");
        }
    }
    let again = b.shown(&joints);
    let lift = again.links[again.joint("shoulder_lift").unwrap()].joint.axis().unwrap();
    assert!((lift.motor.as_ref().unwrap().torque.unwrap() - 2.0).abs() < 0.1 && lift.motor.as_ref().unwrap().damping > 0.5, "{lift:?}");
}

#[test]
fn finds_the_joints_of_an_arm_that_mujoco_moved() {
    let (b, truths) = arm(None);
    let Some((joints, said)) = found(&b) else { return };
    // Next to nothing hangs on the jaw: only stiffness over damping shows, and that is said.
    // The roll of the wrist is at the edge of that.
    let doubts: Vec<&str> = said.0.iter().map(|d| d.message.as_str()).collect();
    let jaw = doubts.last().unwrap();
    assert!(
        said.0.iter().all(|d| d.code == "B008") && doubts.len() <= 2 && doubts[0].contains("wrist_roll") | (doubts.len() == 1),
        "{said:?}"
    );
    assert!(jaw.contains("the stiffness, the damping") && jaw.contains("`gripper`"), "{said:?}");
    let (jaw, truth) = (&joints[5], &truths[5]);
    near("kp / damping", Known { value: jaw.kp.value / jaw.damping.value, sigma: 0.3 }, truth.kp / truth.kd, 0.02);
    assert!((jaw.kp.value - truth.kp).abs() < 3.0 * jaw.kp.sigma && jaw.kp.sigma > 0.2 * jaw.kp.value, "{jaw:?}");
    for (s, t) in joints.iter().zip(&truths).take(5) {
        println!("{}: {:.5} rad apart, rate {:?}, change {:?}", s.joint, s.apart, s.rate, s.change);
        println!("  delay {:.4} +- {:.4}", s.delay.value, s.delay.sigma);
        assert!(s.delay.value < 1e-4 && s.rate.is_none() && s.change.is_none() && s.most.is_none(), "{s:?}");
        near("kp", s.kp, t.kp, 0.05);
        near("damping", s.damping, t.kd, 0.05);
        near("friction", s.friction, t.friction, 0.1);
        near("rotor", s.rotor, t.rotor, 0.1);
    }
}

/// The arm of `examples/arm-driver` as `nihilo step` played it: its firmware, its board, the bus and six models of the STS3215,
/// sent about by packets of LeRobot every 20 ms, and seen through its encoders every 10 ms. That servo is a model of its own
/// which knows nothing of this one: `registry/servo/sts3215` says where its values come from.
#[test]
fn finds_the_servos_of_an_arm_with_its_firmware() {
    let b = read(SO101);
    let record = Record::from_csv("so101-servos.csv", include_str!("so101-servos.csv")).unwrap();
    let replay = Replay::new(&b);
    let begun = std::time::Instant::now();
    let (joints, _) = identify(&b, &record, &|q| replay.play(q)).unwrap_or_else(|d| panic!("{d:#?}"));
    println!("{:.1?}", begun.elapsed());
    // At 12 V, cold: the loop gives 0.1733 of the supply for each radian and each step of P, which is 16, and at most 0.97 of it.
    let (ohms, constant, viscous) = (4.0618, 2.2262, 0.03853);
    let per_volt = constant / ohms;
    let truths = [
        ("kp", 0.1733 * 16.0 * 12.0 * per_volt, 0.1),
        ("damping", constant * per_volt + viscous, 0.1),
        ("friction", 0.2, 0.15),
        ("rotor", 0.02798, 0.2),
        ("loss", 0.523, 0.1),
        ("change", 254.0 * 100.0 * std::f64::consts::TAU / 4096.0, 0.03),
        ("most", 0.97 * 12.0 * per_volt, 0.12),
    ];
    for s in &joints {
        let found = [Some(s.kp), Some(s.damping), Some(s.friction), Some(s.rotor), s.loss, s.change, s.most];
        println!("{}: {:.3} deg apart, delay {:?}, rate {:?}", s.joint, s.apart.to_degrees(), s.delay, s.rate);
        for ((what, truth, _), f) in truths.iter().zip(found) {
            println!("  {what} {f:.4?}, is {truth:.4}");
        }
    }
    // Next to nothing hangs on the roll and the jaw. The pan carries nothing at rest.
    for s in &joints[1..4] {
        assert!(s.apart < 0.15f64.to_radians() && s.delay.value < 1e-3, "{s:?}");
        for ((what, truth, share), found) in
            truths.iter().zip([Some(s.kp), Some(s.damping), Some(s.friction), Some(s.rotor), s.loss, s.change, s.most])
        {
            // The whole supply is at a motor only for moments, which most of these joints do not show.
            if *what == "most" && found.is_none() && s.joint != "elbow_flex" {
                continue;
            }
            let found = found.unwrap_or_else(|| panic!("{} shows no {what}", s.joint)).value;
            // The wrist carries less, so all its torques together are less sure.
            let share = if s.joint == "wrist_flex" { share + 0.05 } else { *share };
            assert!((found / truth - 1.0).abs() < share, "{what} of {}: {found} instead of {truth}", s.joint);
        }
    }
}

#[test]
fn reads_a_table() {
    let text = "\u{feff}time, \"elbow.command_deg\",note,elbow.angle_deg,slide.angle,slide.command\r\n0,90,x,45,0.1,0.2\r\n\r\n0.02,-90,,0,0.3,0.4\r\n";
    let r = Record::from_csv("arm.csv", text).unwrap();
    let right = std::f64::consts::FRAC_PI_2;
    assert_eq!((r.joints, r.time), (vec!["elbow".to_string(), "slide".into()], vec![0.0, 0.02]));
    assert_eq!((r.command, r.angle), (vec![vec![right, 0.2], vec![-right, 0.4]], vec![vec![right / 2.0, 0.1], vec![0.0, 0.3]]));
}

#[test]
fn says_what_is_wrong_with_a_record() {
    let head = "time,a.command,a.angle\n";
    for (text, says) in [
        (String::new(), ":1: the record is empty"),
        ("t,a.command,a.angle\n0,1,1".into(), "no column `time`"),
        ("time,a.command\n0,1".into(), "no joint has a column of angles"),
        ("time,a.angle\n0,1".into(), "no column `a.command`"),
        ("time,a.command,a.angle,a.angle_deg\n0,1,1,1".into(), "angles twice"),
        (format!("{head}0,1,1\n1,1"), ":3: `` in the column `a.angle` is not a number"),
        (format!("{head}0,nan,1"), "`nan`"),
        ("time,a.command,a.angle,a.volts\n0,1,1,1".into(), "no column `a.amps`"),
        (format!("{head}0,1,1\n0,1,1"), ":3: the time 0 s does not come after"),
    ] {
        let said = Record::from_csv("arm.csv", &text).unwrap_err();
        assert!(said.0.len() == 1 && said.0[0].code == "B007" && said.0[0].help.is_some(), "{said:?}");
        assert!(said.0[0].message.contains(says), "{says}: {said:?}");
    }

    let b = read(SO101);
    let names: Vec<String> = b.axes().map(|(_, a)| a.name.clone()).collect();
    let moving = |n: usize| (0..n).map(|i| vec![(i as f64 * 0.1).sin(); 6]).collect::<Vec<_>>();
    let time = |n: usize| (0..n).map(|i| i as f64 * 0.02).collect::<Vec<_>>();
    let good = Record { joints: names.clone(), time: time(100), command: moving(100), angle: moving(100), motor: Vec::new() };
    let mut stuck = good.clone();
    stuck.angle.iter_mut().for_each(|a| a[2] = 0.0);
    let mut other = good.clone();
    other.joints[1] = "knee".into();
    let mut fewer = good.clone();
    fewer.joints.pop();
    let short = Record { time: time(10), command: moving(10), angle: moving(10), ..good.clone() };
    for (record, says) in [
        (stuck, "`elbow_flex` never moves"),
        (other, "no joint `knee`"),
        (fewer, "where the joint `gripper` was"),
        (short, "10 moments is too short"),
        // The program that plays it fails.
        (good, "could not be played"),
    ] {
        let said = identify(&b, &record, &|_| None).unwrap_err();
        assert!(said.0.len() == 1 && said.0[0].code == "B007" && said.0[0].message.contains(says), "{says}: {said:?}");
    }
}
