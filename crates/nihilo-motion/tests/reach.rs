//! Where a machine can go, what it touches there and what it has to hold.

mod common;

use common::*;
use nihilo_motion::space::*;
use nihilo_motion::*;
use serde_json::json;
use std::collections::BTreeSet;
use std::f64::consts::PI;

const ZOO: &str = include_str!("zoo.xml");

/// Angles anywhere within the ranges.
fn anywhere(b: &Bodies, r: &mut Random) -> Vec<f64> {
    let one = |l: &Link| {
        let otherwise = match l.joint {
            Joint::Hinge(_) => (-PI, PI),
            Joint::Slide(_) => (-0.2, 0.2),
            _ => return 0.0,
        };
        let (low, high) = l.joint.axis().and_then(|a| a.range).unwrap_or(otherwise);
        r.range(low, high)
    };
    b.links.iter().map(one).collect()
}

/// Joint angles as MuJoCo keeps them; a free link stays where the file puts it.
fn positions(b: &Bodies, angles: &[f64]) -> Vec<f64> {
    let one = |(l, &angle): (&Link, &f64)| match l.joint {
        Joint::Fixed => Vec::new(),
        Joint::Free => l.pose.at.iter().chain(&l.pose.turn.0).copied().collect(),
        _ => vec![angle],
    };
    b.links.iter().zip(angles).flat_map(one).collect()
}

#[test]
fn distances_are_those_of_mujoco() {
    let mut r = Random(11);
    let mut said: Vec<Solid> = Vec::new();
    for i in 0..160 {
        let [a, b, c] = std::array::from_fn(|_| r.range(0.02, 0.3));
        let shape = match i % 5 {
            0 => Shape::Box { half: [a, b, c] },
            1 => Shape::Ball { radius: a },
            2 => Shape::Cylinder { radius: a, half: b },
            3 => Shape::Capsule { radius: a, half: b },
            _ => Shape::Ellipsoid { half: [a, b, c] },
        };
        said.push(Solid { name: format!("s{i}"), pose: Pose { at: r.three(0.45), turn: r.turn() }, shape, hard: true, colour: None });
    }
    // Each of the first five against all others.
    let robots: Vec<_> = (0..5)
        .map(|first| {
            let mut solids = said.clone();
            solids.swap(0, first);
            let b = Bodies { name: "solids".into(), gravity: [0.0; 3], around: solids, ..Bodies::default() };
            (b.around.clone(), (mjcf::write(&b).0, json!([{"what": "distances"}])))
        })
        .collect();
    let (ours, asked): (Vec<_>, Vec<_>) = robots.into_iter().unzip();
    let Some(theirs) = referees(&asked) else { return };
    let (mut worst, mut apart, mut inside) = (0f64, 0, 0);
    for (solids, theirs) in ours.iter().zip(&theirs) {
        for (other, theirs) in solids[1..].iter().zip(floats(&theirs[0])) {
            let ours = touch::distance(&solids[0], Pose::NONE, other, Pose::NONE);
            worst = worst.max((ours - theirs.max(0.0)).abs());
            assert!((ours - theirs.max(0.0)).abs() < 1e-6, "{ours} {theirs}\n{:?}\n{other:?}", solids[0]);
            if theirs > 0.0 { apart += 1 } else { inside += 1 }
        }
    }
    println!("{apart} pairs apart, {inside} in each other: {worst:.1e} m");
    assert!(apart > 100 && inside > 100);
}

#[test]
fn links_touch_where_mujoco_says_so() {
    let b = read(SO101);
    let mut r = Random(12);
    let states: Vec<Vec<f64>> = (0..400).map(|_| anywhere(&b, &mut r)).collect();
    let ask: Vec<_> = states.iter().map(|s| json!({"what": "touching", "qpos": positions(&b, s)})).collect();
    let Some(theirs) = referee(SO101, json!(ask)) else { return };
    let touch = Touch::new(&b);
    let in_order = |mut pair: [String; 2]| {
        pair.sort();
        pair
    };
    let mut some = 0;
    for (angles, theirs) in states.iter().zip(&theirs) {
        let name = |l: Option<usize>| l.map_or("world".into(), |l| b.links[l].name.clone());
        let ours: BTreeSet<_> = touch.clashes(&b.poses(angles)).iter().map(|c| in_order(c.links.map(name))).collect();
        let theirs: Vec<[String; 2]> = serde_json::from_value(theirs.clone()).unwrap();
        let theirs: BTreeSet<_> = theirs.into_iter().map(in_order).collect();
        assert_eq!(ours, theirs, "{angles:?}");
        assert_eq!(touch.clear(&b.poses(angles)), theirs.is_empty());
        some += usize::from(!theirs.is_empty());
    }
    println!("something touches in {some} of 400 poses");
    assert!(some > 20 && some < 380);
}

#[test]
fn holding_is_what_mujoco_needs() {
    for xml in [SO101, ZOO] {
        let b = read(xml);
        let mut r = Random(13);
        let states: Vec<Vec<f64>> = (0..100).map(|_| anywhere(&b, &mut r)).collect();
        let ask: Vec<_> = states.iter().map(|s| json!({"what": "held", "qpos": positions(&b, s)})).collect();
        let Some(theirs) = referee(xml, json!(ask)) else { return };
        let mut worst = 0f64;
        for (angles, theirs) in states.iter().zip(&theirs) {
            let held = b.holding(angles);
            let theirs = floats(theirs);
            let mut dof = 0;
            for (l, ours) in b.links.iter().zip(held) {
                match l.joint {
                    Joint::Fixed => {}
                    Joint::Free => dof += 6,
                    _ => {
                        worst = worst.max((ours - theirs[dof]).abs());
                        dof += 1;
                    }
                }
            }
            assert_eq!(dof, theirs.len());
        }
        println!("{}: held to {worst:.1e} N m", b.name);
        assert!(worst < 1e-12, "{worst:e}");
    }
}

/// Two rods with weights at their ends, turning in a vertical plane.
fn two_rods() -> Bodies {
    let rod = |name: &str, parent, at, range| {
        let motor = Motor { ratio: 10.0, efficiency: 0.8, lasting: Some(0.5), ..Motor::default() };
        let axis = Axis { range, friction: 0.1, motor: Some(motor), ..Axis::new(&format!("{name} joint"), [0.0, 1.0, 0.0]) };
        Link {
            name: name.into(),
            parent,
            pose: Pose::NONE.moved(at),
            joint: Joint::Hinge(axis),
            mass: Mass { kg: 1.0, centre: [0.3, 0.0, 0.0], inertia: [1e-6, 1e-6, 1e-6, 0.0, 0.0, 0.0] },
            solids: Vec::new(),
        }
    };
    Bodies {
        name: "two rods".into(),
        gravity: [0.0, 0.0, -9.81],
        links: vec![rod("upper", None, [0.0; 3], None), rod("lower", Some(0), [0.3, 0.0, 0.0], Some((-2.5, 2.5)))],
        frames: vec![Frame { name: "tip".into(), link: Some(1), pose: Pose::NONE.moved([0.3, 0.0, 0.0]) }],
        ..Bodies::default()
    }
}

#[test]
fn two_rods_by_hand() {
    let b = two_rods();
    assert!(b.check().0.is_empty());
    let hard = b.hardest();
    // Stretched out level: g (1 kg 0.3 m + 1 kg 0.6 m), and g 1 kg 0.3 m for the second.
    for (h, wanted) in hard.iter().zip([0.9 * 9.81, 0.3 * 9.81]) {
        assert!((h.torque - wanted).abs() < 1e-12, "{h:?}");
        let shaft = (wanted + 0.1) / 0.8 / 10.0;
        assert!((h.shaft.unwrap() - shaft).abs() < 1e-12 && (h.share.unwrap() - shaft / 0.5).abs() < 1e-12);
        assert!((b.holding(&h.angles)[h.joint].abs() - h.torque).abs() < 1e-12);
    }
    let tip = b.frame("tip").unwrap();
    let reach = b.reach(tip, [0.0; 3]);
    assert!((reach.farthest - 0.6).abs() < 1e-12, "{reach:?}");
    let near = |a: V3, b: V3| norm(sub(a, b)) < 1e-9;
    assert!(near(reach.low, [-0.6, 0.0, -0.6]) && near(reach.high, [0.6, 0.0, 0.6]), "{reach:?}");
    // 1 kg more in the hand.
    let held = b.loaded(1, Mass { kg: 1.0, centre: [0.3, 0.0, 0.0], inertia: [0.0; 6] }).hardest();
    assert!((held[0].torque - 1.5 * 9.81).abs() < 1e-12 && (held[1].torque - 0.6 * 9.81).abs() < 1e-12);
    // The law of cosines gives the elbow for a tip 0.4 m away.
    let goal = Goal { at: [0.4, 0.0, 0.0], turn: Way::Any };
    let found = b.bring(tip, &goal, &[0.1, 0.5]);
    let elbow = PI - ((0.09 + 0.09 - 0.16) / 0.18f64).acos();
    assert!(found.there() && (found.angles[1] - elbow).abs() < 1e-5, "{found:?} {elbow}");
    // Out of reach: as near as it gets.
    let found = b.bring(tip, &Goal { at: [1.0, 0.0, 0.0], turn: Way::Any }, &[0.1, 0.5]);
    assert!(!found.there() && (found.off - 0.4).abs() < 1e-6, "{found:?}");
}

/// A spring is a part of what a joint holds: the greatest of g m l cos q + k q.
#[test]
fn a_spring_moves_the_hardest_pose() {
    let mut b = two_rods();
    b.links.truncate(1);
    b.frames.clear();
    let a = b.links[0].joint.axis_mut().unwrap();
    (a.spring, a.range) = (1.0, Some((-0.5, 3.0)));
    let h = &b.hardest()[0];
    let mgl = 0.3 * 9.81;
    let brute = (0..=350_000).map(|i| -0.5 + i as f64 * 1e-5).map(|q| (q - mgl * q.cos()).abs()).fold(0.0, f64::max);
    assert!((h.torque - brute).abs() < 1e-8, "{h:?} {brute}");
}

#[test]
fn nothing_is_harder_than_the_hardest() {
    for xml in [SO101, ZOO] {
        let b = read(xml);
        let hard = b.hardest();
        for h in &hard {
            assert!((b.holding(&h.angles)[h.joint].abs() - h.torque).abs() < 1e-9);
        }
        let tip = b.frames.iter().find(|f| f.name.contains("grip") || f.name == "tip").unwrap();
        let reach = b.reach(tip, [0.1, 0.2, 0.3]);
        let mut r = Random(14);
        let mut nearly = vec![0f64; hard.len()];
        for _ in 0..20_000 {
            let mut angles = anywhere(&b, &mut r);
            for (q, l) in angles.iter_mut().zip(&b.links) {
                if matches!(&l.joint, Joint::Slide(a) if a.range.is_none()) {
                    *q = 0.0;
                }
            }
            let held = b.holding(&angles);
            for (h, best) in hard.iter().zip(&mut nearly) {
                assert!(held[h.joint].abs() <= h.torque + 1e-9, "{h:?} {angles:?}");
                *best = best.max(held[h.joint].abs() / h.torque.max(1e-12));
            }
            let at = b.frame_at(tip, &b.poses(&angles)).at;
            assert!(norm(sub(at, [0.1, 0.2, 0.3])) <= reach.farthest + 1e-9);
            assert!((0..3).all(|i| at[i] >= reach.low[i] - 1e-9 && at[i] <= reach.high[i] + 1e-9));
        }
        println!("{}: 20000 poses come within {nearly:.3?} of the hardest", b.name);
        assert!(nearly.iter().zip(&hard).all(|(&n, h)| n > 0.8 || h.torque < 1e-12), "{nearly:?}");
        for h in hard {
            println!("  {} {:.3} N m", b.links[h.joint].joint.axis().unwrap().name, h.torque);
        }
    }
}

#[test]
fn every_place_it_has_been_can_be_found_again() {
    let b = read(SO101);
    let tip = b.frame("gripperframe").unwrap();
    let touch = Touch::new(&b);
    let mut r = Random(15);
    let (mut tried, mut lost) = (0, [0; 3]);
    while tried < 100 {
        let angles = anywhere(&b, &mut r);
        if !touch.clear(&b.poses(&angles)) {
            continue;
        }
        tried += 1;
        let pose = b.frame_at(tip, &b.poses(&angles));
        let x = [1.0, 0.0, 0.0];
        for (way, lost) in [Way::Any, Way::Along(x, pose.turn.apply(x)), Way::As(pose.turn)].into_iter().zip(&mut lost) {
            let found = b.bring(tip, &Goal { at: pose.at, turn: way }, &b.at_start());
            // What it says about itself is true.
            let is = b.frame_at(tip, &b.poses(&found.angles));
            assert!((norm(sub(is.at, pose.at)) - found.off).abs() < 1e-12);
            assert_eq!(touch.clear(&b.poses(&found.angles)), found.clear);
            for (l, q) in b.links.iter().zip(&found.angles) {
                assert!(l.joint.axis().and_then(|a| a.range).is_none_or(|(low, high)| (low..=high).contains(q)));
            }
            *lost += usize::from(!found.there());
        }
    }
    println!("of 100 places not found again: {lost:?} (place, direction, all of it)");
    assert_eq!(lost, [0; 3]);
}

/// A tool that goes along a line: the joints follow without jumping.
#[test]
fn small_steps_stay_small() {
    let b = read(SO101);
    let tip = b.frame("gripperframe").unwrap();
    let mut angles = b.at_start();
    let start = b.frame_at(tip, &b.poses(&angles)).at;
    for i in 0..100 {
        let at = add(start, scale([-0.0005, 0.0005, -0.0005], i as f64));
        let found = b.bring(tip, &Goal { at, turn: Way::Any }, &angles);
        assert!(found.there(), "{i} {found:?}");
        let most = found.angles.iter().zip(&angles).fold(0.0, |m: f64, (a, b)| m.max((a - b).abs()));
        assert!(most < 0.03, "{i}: {most} rad");
        angles = found.angles;
    }
}

#[test]
fn room_to_turn() {
    let ball = |x: f64| Solid {
        name: String::new(),
        pose: Pose::NONE.moved([x, 0.0, 0.0]),
        shape: Shape::Ball { radius: 0.05 },
        hard: true,
        colour: None,
    };
    let mut b = two_rods();
    b.links[1].solids.push(ball(0.3));
    let axis = b.links[1].joint.axis_mut().unwrap();
    axis.range = Some((-0.4, 3.0));
    b.around.push(Solid { pose: Pose::NONE.moved([0.3, 0.0, -0.3]), ..ball(0.0) });
    let touch = Touch::new(&b);
    // The tip goes round on a circle of 0.3 m; two balls of 0.05 m meet a chord of 0.1 m before.
    let [low, high] = touch.room(&[0.0, 0.0], 1).unwrap();
    assert_eq!(low, (-0.4, None));
    assert!((high.0 - (PI / 2.0 - 2.0 * (0.05f64 / 0.3).asin())).abs() < 1e-9, "{high:?}");
    assert_eq!(high.1, Some(Clash { links: [None, Some(1)], solids: [0, 0] }));
    assert_eq!(touch.room(&[0.0, PI / 2.0], 1), None);
}
