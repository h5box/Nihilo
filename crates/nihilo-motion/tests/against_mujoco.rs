//! The engine and the reader of MJCF against MuJoCo.

mod common;

use common::*;
use nihilo_motion::*;
use serde_json::json;

const ZOO: &str = include_str!("zoo.xml");

/// Written out again: MuJoCo has to take it.
fn written(b: &Bodies) -> String {
    let (xml, said) = mjcf::write(b);
    assert!(said.0.is_empty(), "{said:?}");
    xml
}

/// Without its servos: they would add torques of their own.
fn bare(xml: &str) -> String {
    match xml.split_once("<actuator>") {
        Some((before, _)) => format!("{before}</mujoco>"),
        None => xml.into(),
    }
}

/// Largest difference as a share of the largest value.
fn apart(ours: &[f64], theirs: &[f64]) -> f64 {
    assert_eq!(ours.len(), theirs.len());
    let largest = theirs.iter().fold(1e-3f64, |m, x| m.max(x.abs()));
    ours.iter().zip(theirs).fold(0.0, |m: f64, (a, b)| m.max((a - b).abs())) / largest
}

/// Accelerations of random states: positions, speeds, torques. The worst for each robot.
fn accelerations(robots: &[(String, u64)], count: usize) -> Option<Vec<f64>> {
    let of = |(xml, seed): &(String, u64)| {
        let b = read(xml);
        let mut r = Random(*seed);
        let states: Vec<State> = (0..count).map(|_| random_state(&b, &mut r, 5.0)).collect();
        let ask = |s: &State| json!({"what": "acceleration", "qpos": s.qpos, "qvel": s.qvel, "qfrc_applied": s.torque});
        let ask: Vec<_> = states.iter().map(ask).collect();
        let script: String = states.iter().map(|s| format!("{}acceleration\n", s.script)).collect();
        (b, script, (bare(xml), json!(ask)))
    };
    let (ours, asked): (Vec<_>, Vec<_>) = robots.iter().map(of).map(|(b, script, ask)| ((b, script), ask)).unzip();
    let theirs = referees(&asked)?;
    let one = |((b, script), theirs): (&(Bodies, String), &Vec<_>)| {
        let ours = Engine::new(b).play(script);
        ours.iter().zip(theirs).fold(0.0, |m: f64, (a, b)| m.max(apart(a, &floats(b))))
    };
    Some(ours.iter().zip(&theirs).map(one).collect())
}

#[test]
fn accelerations_of_the_so101() {
    let Some(worst) = accelerations(&[(SO101.into(), 1)], 300) else { return };
    let worst = worst[0];
    println!("300 states of the SO-101: {worst:.1e}");
    assert!(worst < 1e-9, "{worst:e}");
}

#[test]
fn accelerations_of_everything_the_reader_knows() {
    let Some(worst) = accelerations(&[(ZOO.into(), 2)], 300) else { return };
    let worst = worst[0];
    println!("300 states of the zoo: {worst:.1e}");
    assert!(worst < 1e-9, "{worst:e}");
}

/// Trees put together at random, with 1 to 14 joints.
fn random_tree(r: &mut Random) -> String {
    fn body(r: &mut Random, left: &mut usize, depth: usize) -> String {
        *left -= 1;
        let number = *left;
        let three = |v: [f64; 3]| format!("{} {} {}", v[0], v[1], v[2]);
        let (at, turn) = (three(r.three(0.3)), r.turn().0.map(|x| x.to_string()).join(" "));
        let mut out = format!("<body name=\"b{number}\" pos=\"{at}\" quat=\"{turn}\">");
        let joints = if depth == 0 && r.pick(3) == 0 {
            out += "<freejoint/>";
            0
        } else {
            1 + r.pick(5) / 4
        };
        for i in 0..joints {
            let kind = if r.pick(4) == 0 { "slide" } else { "hinge" };
            let (axis, pos) = (three(r.three(1.0)), three(r.three(0.05)));
            let [damping, armature, reference] = [r.range(0.0, 0.5), r.range(0.0, 0.05), r.range(-0.2, 0.2)];
            out += &format!(
                "<joint name=\"j{number}_{i}\" type=\"{kind}\" axis=\"{axis}\" pos=\"{pos}\" damping=\"{damping}\" armature=\"{armature}\" ref=\"{reference}\"/>"
            );
        }
        let (size, at, turn) = (r.three(0.1).map(|x| (x.abs() + 0.02).to_string()).join(" "), three(r.three(0.1)), r.turn().0);
        out += &format!("<geom type=\"box\" size=\"{size}\" pos=\"{at}\" quat=\"{}\"/>", turn.map(|x| x.to_string()).join(" "));
        while *left > 0 && r.pick(4) > 0 {
            out += &body(r, left, depth + 1);
        }
        out + "</body>"
    }
    let mut left = 1 + r.pick(10);
    let mut out = String::from("<mujoco><compiler angle=\"radian\"/><worldbody>");
    while left > 0 {
        out += &body(r, &mut left, 0);
    }
    out + "</worldbody></mujoco>"
}

/// `NIHILO_SEEDS` is how many trees.
#[test]
fn accelerations_of_random_trees() {
    let count: u64 = std::env::var("NIHILO_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(24);
    let trees: Vec<(String, u64)> = (0..count).map(|seed| (random_tree(&mut Random(seed)), seed)).collect();
    let Some(off) = accelerations(&trees, 20) else { return };
    for ((xml, seed), off) in trees.iter().zip(&off) {
        assert!(*off < 1e-9, "seed {seed}: {off:e}\n{xml}");
    }
    let worst = off.iter().copied().fold(0.0, f64::max);
    println!("{count} trees: {worst:.1e}");
}

/// What we write MuJoCo accelerates like the file it came from, and it reads back as the same robot.
#[test]
fn written_robots_accelerate_alike() {
    let mut robots = vec![SO101.to_string(), ZOO.to_string()];
    robots.extend((0..16).map(|seed| random_tree(&mut Random(500 + seed))));
    let mut asked = Vec::new();
    for (n, xml) in robots.iter().enumerate() {
        let b = read(xml);
        let new = written(&b);
        let again = read(&new);
        let names = |b: &Bodies| b.axes().map(|(_, a)| a.name.clone()).chain(b.frames.iter().map(|f| f.name.clone())).collect::<Vec<_>>();
        assert_eq!(names(&again).len(), names(&b).len(), "{new}");
        written(&again);
        let mut r = Random(n as u64);
        let ask: Vec<_> = (0..20).map(|_| random_state(&b, &mut r, 5.0)).collect();
        let ask = json!(
            ask.iter()
                .map(|s| json!({"what": "acceleration", "qpos": s.qpos, "qvel": s.qvel, "qfrc_applied": s.torque}))
                .collect::<Vec<_>>()
        );
        asked.push((bare(xml), ask.clone()));
        asked.push((bare(&new), ask));
    }
    let Some(theirs) = referees(&asked) else { return };
    let mut worst = 0f64;
    for (both, asked) in theirs.chunks(2).zip(asked.chunks(2)) {
        for (old, new) in both[0].iter().zip(&both[1]) {
            let off = apart(&floats(new), &floats(old));
            assert!(off < 1e-9, "{off:e}\n{}", asked[1].0);
            worst = worst.max(off);
        }
    }
    println!("{} robots written: {worst:.1e}", robots.len());
}

/// A written arm, its elbow behind a gear that gives way and has play, moves in MuJoCo as in the
/// engine. MuJoCo uses the file as it is, but for contacts.
#[test]
fn a_written_robot_moves_alike() {
    let mut b = read(SO101);
    let elbow = b.joint("elbow_flex").unwrap();
    let m = b.links[elbow].joint.axis_mut().unwrap().motor.as_mut().unwrap();
    // 50:1, one degree of play
    let gear = Gear { stiffness: 300.0, damping: 0.3, backlash: 0.0175 };
    *m = Motor {
        ratio: 50.0,
        rotor: 0.01 / 2500.0,
        friction: 0.02,
        damping: 0.1,
        torque: Some(0.06),
        gear: Some(gear),
        servo: Some(Servo { kp: 200.0, kd: 2.0 }),
        ..m.clone()
    };
    let mut qpos = Vec::new();
    let mut ctrl = Vec::new();
    let mut script = String::new();
    let start = [0.3, -0.5, 0.4, 0.2, -0.3, 0.6];
    let goal = [-0.5, 0.3, -0.6, 0.9, 0.7, 0.1];
    for (((i, a), q), to) in b.axes().zip(start).zip(goal) {
        let m = a.motor.as_ref().unwrap();
        let s = m.servo.unwrap();
        script += &format!("place {i} {q} 0\nservo {i} {} {} {to} {}\n", s.kp, s.kd, m.torque.unwrap() * m.ratio);
        qpos.extend(m.gear.map(|_| q));
        qpos.push(q);
        ctrl.push(to * m.ratio);
    }
    let ask = json!([{"what": "path", "qpos": qpos, "ctrl": ctrl, "step": 1e-4, "every": 500, "points": 20}]);
    let Some(theirs) = referee(&written(&b), ask) else { return };
    script += &"step 500 1e-4\nangles\n".repeat(20);
    let ours = Engine::new(&b).play(&script);
    let mut worst = 0f64;
    for (o, t) in ours.iter().zip(theirs[0].as_array().unwrap()) {
        let mut t = floats(t).into_iter();
        for (i, a) in b.axes() {
            if a.motor.as_ref().unwrap().gear.is_some() {
                t.next();
            }
            let t = t.next().unwrap();
            worst = worst.max((o[i] - t).abs() / DEGREE);
        }
    }
    println!("a second of a written arm: {worst:.3} degrees");
    assert!(worst < 0.1, "{worst}");
}

/// Robots written as URDF: MuJoCo reads the same out of them as our reader, and all but rotors and
/// springs is still there.
#[test]
fn urdf_in_both_directions() {
    let mut robots = vec![read(SO101), read(ZOO)];
    robots.extend((0..16).map(|seed| read(&random_tree(&mut Random(700 + seed)))));
    let mut asked = Vec::new();
    let mut scripts = Vec::new();
    for (n, b) in robots.iter_mut().enumerate() {
        for l in &mut b.links {
            let Some(a) = l.joint.axis_mut() else { continue };
            a.spring = 0.0;
            // Without a rotor links without mass would have nothing.
            a.motor = Some(Motor { torque: Some(2.0), ..Default::default() });
        }
        b.gravity = [0.0, 0.0, -9.81];
        let (xml, _) = urdf::write(b);
        let (again, said) = urdf::read("robot.urdf", &xml);
        let again = again.unwrap_or_else(|| panic!("{said:#?}\n{xml}"));
        let names = |b: &Bodies| b.axes().map(|(_, a)| a.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&again), names(b));
        // Angles from the same state, so numbers of links do not matter.
        let states = |b: &Bodies| (0..20).map(|i| random_state(b, &mut Random((100 * n + i) as u64), 5.0)).collect::<Vec<_>>();
        let play = |b: &Bodies| {
            let script: String = states(b).iter().map(|s| format!("{}acceleration\n", s.script)).collect();
            Engine::new(b).play(&script)
        };
        let ask = states(&again);
        let ask: Vec<_> =
            ask.iter().map(|s| json!({"what": "acceleration", "qpos": s.qpos, "qvel": s.qvel, "qfrc_applied": s.torque})).collect();
        asked.push((xml, json!(ask)));
        scripts.push((play(b), play(&again)));
    }
    let theirs = referees(&asked);
    // Twelve digits and a thousandth of a milligram for links without mass stand between the two.
    let (mut kept, mut read_alike) = (0f64, 0f64);
    for (n, (old, new)) in scripts.iter().enumerate() {
        for i in 0..20 {
            kept = kept.max(apart(&new[i], &old[i]));
            assert!(kept < 1e-8, "{kept:e}\n{}", asked[n].0);
            if let Some(theirs) = &theirs {
                read_alike = read_alike.max(apart(&new[i], &floats(&theirs[n][i])));
                assert!(read_alike < 1e-9, "{read_alike:e}\n{}", asked[n].0);
            }
        }
    }
    println!("{} robots as URDF: {kept:.1e} from the original, {read_alike:.1e} from MuJoCo", robots.len());
}

/// Positions and directions of all bodies, and of the sites.
#[test]
fn poses() {
    for xml in [SO101, ZOO] {
        let b = read(xml);
        let states: Vec<State> = (0..50).map(|i| random_state(&b, &mut Random(100 + i), 1.0)).collect();
        let Some(theirs) = referee(xml, json!(states.iter().map(|s| json!({"what": "poses", "qpos": s.qpos})).collect::<Vec<_>>())) else {
            return;
        };
        let script: String = states.iter().map(|s| format!("{}poses\n", s.script)).collect();
        let ours = Engine::new(&b).play(&script);
        // Links that stand for the bodies of the file, not for one of several joints.
        let bodies: Vec<usize> = (0..b.links.len()).filter(|&i| !b.links[i].name.contains('/')).collect();
        for ((o, t), s) in ours.iter().zip(&theirs).zip(&states) {
            let pose =
                |i: usize| Pose { at: [o[7 * i], o[7 * i + 1], o[7 * i + 2]], turn: Turn(std::array::from_fn(|k| o[7 * i + 3 + k])) };
            for (n, &i) in bodies.iter().enumerate() {
                let origin = b.frames.iter().find(|f| f.name == format!("{}/origin", b.links[i].name)).map_or([0.0; 3], |f| f.pose.at);
                assert!(apart(&pose(i).apply(origin), &floats(&t["at"][n])) < 1e-12);
                // q and -q are the same direction.
                let (a, b) = (pose(i).turn.0, floats(&t["turn"][n]));
                let cos: f64 = a.iter().zip(&b).map(|(a, b)| a * b).sum();
                assert!((cos.abs() - 1.0).abs() < 1e-12);
            }
            let sites: Vec<&Frame> = b.frames.iter().filter(|f| !f.name.ends_with("/origin")).collect();
            for (n, f) in sites.iter().enumerate() {
                assert!(apart(&pose(f.link.unwrap()).apply(f.pose.at), &floats(&t["sites"][n])) < 1e-12);
            }
            // The same in Rust, but for what flies.
            if !b.links.iter().any(|l| l.joint == Joint::Free) {
                let mut q = s.qpos.iter();
                let angles: Vec<f64> = b.links.iter().map(|l| l.joint.axis().map_or(0.0, |_| *q.next().unwrap())).collect();
                for (i, p) in b.poses(&angles).iter().enumerate() {
                    assert!(apart(&p.at, &pose(i).at) < 1e-12);
                }
            }
        }
    }
}

/// Forces on a body and a mass hung on it.
#[test]
fn pushed_and_loaded() {
    let b = read(SO101);
    let hand = b.link("gripper").unwrap();
    let mut r = Random(7);
    let mut s = random_state(&b, &mut r, 3.0);
    let (force, moment) = (r.three(5.0), r.three(1.0));
    let list = |v: &[f64]| v.iter().map(f64::to_string).collect::<Vec<_>>().join(" ");
    let push = [force, moment].concat();
    let ask = json!([{"what": "acceleration", "qpos": s.qpos, "qvel": s.qvel, "qfrc_applied": s.torque, "push": {"gripper": push}}]);
    let Some(theirs) = referee(&bare(SO101), ask) else { return };
    // MuJoCo pushes at the centre of mass.
    let centre = b.links[hand].mass.centre;
    s.script += &format!("push {hand} {} {} {}\nacceleration\n", list(&force), list(&centre), list(&moment));
    let ours = Engine::new(&b).play(&s.script);
    assert!(apart(&ours[0], &floats(&theirs[0])) < 1e-9);

    let hung = SO101.replace(
        "<body name=\"moving_jaw_so101_v1\"",
        "<body name=\"load\" pos=\"0.01 0.02 -0.09\"><inertial pos=\"0 0 0\" mass=\"0.4\" diaginertia=\"1e-15 1e-15 1e-15\"/></body><body name=\"moving_jaw_so101_v1\"",
    );
    let s = random_state(&b, &mut r, 3.0);
    let ask = json!([{"what": "acceleration", "qpos": s.qpos, "qvel": s.qvel, "qfrc_applied": s.torque}]);
    let theirs = referee(&bare(&hung), ask).unwrap();
    let ours = Engine::new(&b).play(&format!("{}load {hand} 0.4 0.01 0.02 -0.09\nacceleration\n", s.script));
    assert!(apart(&ours[0], &floats(&theirs[0])) < 1e-9);
}

/// Without friction and stops a step is the same as MuJoCo's own semi-implicit one.
#[test]
fn a_step_is_the_step_of_mujoco() {
    // MuJoCo takes a spring at the beginning of the step, the engine at its end.
    let xml = ZOO.replace("<option ", "<option integrator=\"Euler\" ").replace("range=\"-90 90\"", "").replace("stiffness=\"1.5\"", "");
    let mut b = read(&xml);
    for l in &mut b.links {
        if let Some(a) = l.joint.axis_mut() {
            // In MuJoCo a servo is no part of the torques applied.
            a.motor.iter_mut().for_each(|m| m.servo = None);
        }
    }
    let s = random_state(&b, &mut Random(3), 2.0);
    let ask = json!([{"what": "path", "qpos": s.qpos, "qvel": s.qvel, "qfrc_applied": s.torque, "step": 1e-3, "every": 100, "points": 2}]);
    let Some(theirs) = referee(&bare(&xml), ask) else { return };
    let ours = Engine::new(&b).play(&format!("{}step 100 1e-3\nangles\nstep 100 1e-3\nangles\nunsolved\n", s.script));
    for (o, t) in ours.iter().zip(theirs[0].as_array().unwrap()) {
        let mut q = floats(t).into_iter();
        for (l, angle) in b.links.iter().zip(o) {
            match l.joint {
                Joint::Fixed => {}
                Joint::Free => q.by_ref().take(7).for_each(drop),
                _ => {
                    let t = q.next().unwrap();
                    assert!((t - angle).abs() < 1e-7, "{} {t} {angle}", l.name);
                }
            }
        }
    }
    assert_eq!(ours[2], [0.0]);
}

/// The whole arm for a second: servos of limited torque swing it, dry friction brakes it, two joints
/// run into their stops.
#[test]
fn a_second_of_the_so101_with_friction_and_stops() {
    let b = read(SO101);
    let mut script = String::new();
    let mut cases = Vec::new();
    let mut r = Random(11);
    let axes: Vec<(usize, Axis)> = b.axes().map(|(i, a)| (i, a.clone())).collect();
    for case in 0..6 {
        let mut qpos = Vec::new();
        let mut ctrl = Vec::new();
        script += "start\n";
        for (n, (i, a)) in axes.iter().enumerate() {
            let (low, high) = a.range.unwrap();
            let q = r.range(low, high);
            // MuJoCo keeps the command within the range; the first two are thrown at the stops.
            let to = if case % 2 == 1 && n < 2 { q } else { r.range(low, high) };
            let speed = if case % 2 == 1 && n < 2 { 6.0 } else { 0.0 };
            script += &format!("place {i} {q} {speed}\nservo {i} 998.22 2.731 {to} 2.94\n");
            qpos.push(q);
            ctrl.push((to, speed));
        }
        let (to, speed): (Vec<f64>, Vec<f64>) = ctrl.into_iter().unzip();
        cases.push(json!({"what": "path", "qpos": qpos, "qvel": speed, "ctrl": to, "step": 2e-5, "every": 2500, "points": 20, "stops": [0.00005, 6.0]}));
        script += &"step 2500 2e-5\nangles\n".repeat(20);
        script += "unsolved\n";
    }
    let Some(theirs) = referee(SO101, json!(cases)) else { return };
    let ours = Engine::new(&b).play(&script);
    let mut worst = 0f64;
    for (o, t) in ours.chunks(21).zip(&theirs) {
        assert_eq!(o[20], [0.0]);
        for (at, (o, t)) in o.iter().zip(t.as_array().unwrap()).enumerate() {
            for ((i, a), t) in axes.iter().zip(floats(t)) {
                let off = (o[*i] - t).abs() / DEGREE;
                worst = worst.max(off);
                assert!(off < 0.1, "{} after {} ms: {} and {t}", a.name, 50 * (at + 1), o[*i]);
            }
        }
    }
    println!("6 seconds of the SO-101: {worst:.4} degrees");
}

/// Falls against its stops without any motor: friction and stops alone.
#[test]
fn a_second_of_falling() {
    let b = read(SO101);
    let s: Vec<f64> = vec![0.5, -0.4, 0.7, 0.2, -0.3, 0.6];
    let axes: Vec<usize> = b.axes().map(|(i, _)| i).collect();
    // Friction of the original would hold it.
    let weak = |xml: &str| xml.replace("damping=\"0.60\" frictionloss=\"0.052\"", "damping=\"0.02\" frictionloss=\"0.02\"");
    let ask = json!([{"what": "path", "qpos": s, "step": 2e-5, "every": 2500, "points": 20, "stops": [0.0002, 6.0]}]);
    let Some(theirs) = referee(&bare(&weak(SO101)), ask) else { return };
    let mut script: String = axes.iter().zip(&s).map(|(i, q)| format!("place {i} {q} 0\n")).collect();
    script += &"step 500 1e-4\nangles\n".repeat(20);
    let ours = Engine::new(&read(&weak(SO101))).play(&script);
    let mut worst = 0f64;
    for (o, t) in ours.iter().zip(theirs[0].as_array().unwrap()) {
        worst = axes.iter().zip(floats(t)).fold(worst, |w, (i, t)| w.max((o[*i] - t).abs() / DEGREE));
    }
    println!("a second of falling: {worst:.4} degrees");
    assert!(worst < 0.1, "{worst}");
}

/// Springs between places on any two links, and belts over joints: there as tendons, here as rods and gears.
#[test]
fn accelerations_with_rods_and_belts() {
    let mut asked = Vec::new();
    let mut ours = Vec::new();
    let mut belts = 0;
    for seed in 700..724 {
        let mut r = Random(seed);
        let mut b = read(&random_tree(&mut r));
        let links = b.links.len();
        for i in 0..1 + r.pick(3) {
            let one = r.pick(links);
            let other = Some(r.pick(links)).filter(|o| *o != one);
            let at = [r.three(0.2), r.three(0.2)];
            let (stiffness, damping) = (r.range(50.0, 500.0), r.range(0.0, 5.0));
            let mut rod = Rod { name: format!("r{i}"), link: [Some(one), other], at, length: 0.0, stiffness, damping, radius: None };
            // As a source has it: what lies between its ends at the beginning. The states below draw it far out.
            rod.length = rod.drawn(&b, &b.poses(&b.at_start())).0;
            b.rods.push(rod);
        }
        // The outermost joint that another one carries.
        let carried =
            |i: usize| std::iter::successors(b.links[i].parent, |p| b.links[*p].parent).find(|p| b.links[*p].joint.axis().is_some());
        if let Some((i, over)) = (0..links).rev().filter(|i| b.links[*i].joint.axis().is_some()).find_map(|i| Some((i, carried(i)?))) {
            let gear = Gear { stiffness: r.range(10.0, 100.0), damping: r.range(0.0, 1.0), backlash: 0.0 };
            let by = r.range(-2.0, 2.0);
            let motor = Motor { rotor: 0.02, gear: Some(gear), over: vec![(over, by)], ..Motor::default() };
            b.links[i].joint.axis_mut().unwrap().motor = Some(motor);
            belts += 1;
        }
        let mut xml = written(&b);
        // Springs for what holds its length there.
        let (before, rest) = xml.split_once("<equality>").unwrap();
        xml = before.to_string() + rest.split_once("</equality>").unwrap().1;
        for s in &b.rods {
            let (head, of) = (format!("<spatial name=\"{}\"", s.name), (s.stiffness, s.damping, s.length));
            xml = xml.replace(&head, &format!("{head} stiffness=\"{}\" damping=\"{}\" springlength=\"{}\"", of.0, of.1, of.2));
        }
        // The rotor stands before the link that it turns.
        let (mut script, mut ask) = (String::new(), Vec::new());
        for _ in 0..10 {
            let s = random_state(&b, &mut r, 3.0);
            let (mut qpos, mut qvel) = (Vec::new(), Vec::new());
            let (mut q, mut v) = (s.qpos.iter(), s.qvel.iter());
            let mut more = String::new();
            for (i, l) in b.links.iter().enumerate() {
                match &l.joint {
                    Joint::Fixed => {}
                    Joint::Free => {
                        qpos.extend(q.by_ref().take(7));
                        qvel.extend(v.by_ref().take(6));
                    }
                    Joint::Hinge(a) | Joint::Slide(a) => {
                        if a.motor.as_ref().is_some_and(|m| m.gear.is_some()) {
                            let (angle, speed) = (r.range(-1.0, 1.0), r.range(-1.0, 1.0));
                            qpos.push(angle);
                            qvel.push(speed);
                            more = format!("rotor {i} {angle} {speed}\n");
                        }
                        qpos.extend(q.next());
                        qvel.extend(v.next());
                    }
                }
            }
            script += &format!(
                "{}{more}{}acceleration\n",
                s.script,
                "motor ".to_string() + &(0..links).map(|i| format!("{i} 0\n")).collect::<Vec<_>>().join("motor ")
            );
            ask.push(json!({"what": "acceleration", "qpos": qpos, "qvel": qvel}));
        }
        asked.push((bare(&xml), json!(ask)));
        ours.push((b, script));
    }
    assert!(belts > 10, "{belts}");
    let Some(theirs) = referees(&asked) else { return };
    let mut worst = 0f64;
    for (((b, script), theirs), (xml, _)) in ours.iter().zip(&theirs).zip(&asked) {
        for (ours, theirs) in Engine::new(b).play(script).iter().zip(theirs) {
            // Ours has a rotor behind its joint.
            let mut theirs = floats(theirs);
            if let Some(i) = b.links.iter().position(|l| l.joint.axis().and_then(|a| a.motor.as_ref()).is_some_and(|m| m.gear.is_some())) {
                let dof = |l: &Link| match l.joint {
                    Joint::Fixed => 0,
                    Joint::Free => 6,
                    _ => 1,
                };
                let first: usize = b.links[..i].iter().map(dof).sum();
                theirs.swap(first, first + 1);
            }
            let off = apart(ours, &theirs);
            assert!(off < 1e-7, "{off:e}\n{ours:?}\n{theirs:?}\n{xml}");
            worst = worst.max(off);
        }
    }
    println!("accelerations with rods and belts: {worst:.1e}");
}

/// The ankle of a humanoid: a foot on a cross, moved by two cranks with a rod each. Let go, it swings as with MuJoCo's tendons of one length.
#[test]
fn an_ankle_on_two_rods_swings_alike() {
    let hinge = |name: &str, along: [f64; 3]| Joint::Hinge(Axis { damping: 2e-3, ..Axis::new(name, along) });
    let link = |name: &str, parent: Option<usize>, at: [f64; 3], joint: Joint, kg: f64, centre: [f64; 3], inertia: f64| {
        let mass = Mass { kg, centre, inertia: [inertia, inertia, inertia, 0.0, 0.0, 0.0] };
        Link { name: name.into(), parent, pose: Pose::NONE.moved(at), joint, mass, solids: Vec::new() }
    };
    let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let crank = |side: f64| [0.0, 0.03 * side, 0.2];
    let links = vec![
        link("crank_l", None, crank(1.0), hinge("left", y), 0.03, [-0.02, 0.0, 0.0], 1e-5),
        link("crank_r", None, crank(-1.0), hinge("right", y), 0.03, [-0.02, 0.0, 0.0], 1e-5),
        link("cross", None, [0.0; 3], hinge("pitch", y), 0.02, [0.0; 3], 2e-6),
        link("foot", Some(2), [0.0; 3], hinge("roll", x), 0.6, [0.04, 0.0, -0.05], 1e-3),
    ];
    let rod = |i: usize, side: f64| Rod {
        name: format!("rod{i}"),
        link: [Some(i), Some(3)],
        at: [[-0.04, 0.0, 0.0], [-0.04, 0.03 * side, 0.01]],
        length: 0.19,
        stiffness: 2e7,
        damping: 0.0,
        radius: None,
    };
    let b = Bodies { name: "ankle".into(), gravity: [0.0, 0.0, -9.81], links, rods: vec![rod(0, 1.0), rod(1, -1.0)], ..Bodies::default() };
    let mut angles = vec![0.5, 0.1, 0.0, 0.0];
    b.close(&mut angles, &[true, true, false, false]).unwrap();
    // The one crank more than the other: the foot rolls too.
    assert!(angles[3].abs() > 0.1 && angles[2].abs() > 0.1, "{angles:?}");
    let places: String = angles.iter().enumerate().map(|(i, a)| format!("place {i} {a} 0\n")).collect();
    let script = places + &"step 400 2.5e-5\nangles\n".repeat(40);
    let ask = json!([{"what": "path", "qpos": angles, "step": 2.5e-5, "points": 40, "every": 400}]);
    let Some(theirs) = referee(&written(&b), ask) else { return };
    let ours = Engine::new(&b).play(&script);
    let (mut worst, mut far) = (0f64, 0f64);
    for (ours, theirs) in ours.iter().zip(theirs[0].as_array().unwrap()) {
        for ((a, t), from) in ours.iter().zip(floats(theirs)).zip(&angles) {
            worst = worst.max((a - t).abs());
            far = far.max((a - from).abs());
        }
    }
    println!("ankle on two rods after 0.4 s: {worst:.1e} rad of {far:.2}");
    assert!(far > 0.3 && worst < 3e-3, "{worst} of {far}");
}
