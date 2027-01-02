//! Rods that close chains of links, and belts that run over a joint, against what can be worked out by hand.

mod common;

use common::*;
use nihilo_motion::*;
use std::f64::consts::PI;

const G: f64 = 9.81;
const ALONG_Y: [f64; 3] = [0.0, 1.0, 0.0];

fn link(name: &str, parent: Option<usize>, at: [f64; 3], joint: Joint, kg: f64, centre: [f64; 3]) -> Link {
    let mass = Mass { kg, centre, inertia: [1e-6 * kg.max(0.01), 1e-6, 1e-6, 0.0, 0.0, 0.0] };
    Link { name: name.into(), parent, pose: Pose::NONE.moved(at), joint, mass, solids: Vec::new() }
}

fn rod(ends: [(Option<usize>, [f64; 3]); 2], length: f64, stiffness: f64) -> Rod {
    Rod { name: "rod".into(), link: ends.map(|e| e.0), at: ends.map(|e| e.1), length, stiffness, damping: 0.0, radius: None }
}

const CRANK: f64 = 0.04;
const COUPLER: f64 = 0.11;
const ROCKER: f64 = 0.07;
const GROUND: f64 = 0.10;

/// A crank at the origin and a rocker beside it, both in the plane y = 0 and up at 0; the rod is the coupler. The crank has a motor.
fn four_bar(rocker_kg: f64) -> Bodies {
    let mut crank = Axis::new("crank", ALONG_Y);
    crank.motor = Some(Motor::default());
    let links = vec![
        link("crank", None, [0.0; 3], Joint::Hinge(crank), 0.02, [0.0, 0.0, CRANK]),
        link("rocker", None, [GROUND, 0.0, 0.0], Joint::Hinge(Axis::new("rocker", ALONG_Y)), rocker_kg, [0.0, 0.0, ROCKER]),
    ];
    let rods = vec![rod([(Some(0), [0.0, 0.0, CRANK]), (Some(1), [0.0, 0.0, ROCKER])], COUPLER, 1e7)];
    Bodies { name: "four bar".into(), gravity: [0.0, 0.0, -G], links, rods, ..Bodies::default() }
}

/// Freudenstein's equation, solved for the rocker; angles from the upright, clockwise.
fn freudenstein(crank: f64) -> f64 {
    // End of the crank, seen from the foot of the rocker.
    let (x, z) = (CRANK * crank.sin() - GROUND, CRANK * crank.cos());
    let far = x.hypot(z);
    let corner = ((far * far + ROCKER * ROCKER - COUPLER * COUPLER) / (2.0 * far * ROCKER)).acos();
    x.atan2(z) + corner
}

#[test]
fn a_four_bar_follows_its_formula() {
    let b = four_bar(0.05);
    let mut script = String::new();
    let mut theirs = Vec::new();
    for degree in (-170..=170).step_by(20) {
        let crank = f64::from(degree) * DEGREE;
        let wants = freudenstein(crank);
        // From the side of the formula: the chain closes in two ways.
        let mut angles = vec![crank, wants + 0.1];
        b.close(&mut angles, &[true, false]).unwrap();
        assert!(angles[0] == crank && (angles[1] - wants).abs() < 1e-7, "{degree}: {angles:?} {wants}");
        // And the other way round, where the rocker is no dead end for the crank.
        script += &format!("start\nplace 0 {} 0\nplace 1 {} 0\nservo 0 200 0.16 {} 1e4\n", angles[0], angles[1], crank + 0.3);
        script += "step 20000 5e-5\nangles\n";
        theirs.push(crank + 0.3);
    }
    let seen = Engine::new(&b).play(&script);
    let mut worst = 0f64;
    for (seen, goal) in seen.iter().zip(theirs) {
        // The servo gives a little under the weight.
        assert!((seen[0] - goal).abs() < 1e-3, "{seen:?} {goal}");
        worst = worst.max((seen[1] - freudenstein(seen[0])).abs());
    }
    println!("rocker of a four-bar: {worst:.1e} rad");
    // 1 N at 1e7 N/m and a lever of a centimetre.
    assert!(worst < 1e-5, "{worst:e}");
}

/// A rod too short for where the joints are put: nobody tears it, and it says how much is missing.
#[test]
fn what_cannot_close_says_by_how_much() {
    let b = four_bar(0.05);
    let mut angles = vec![-PI / 2.0, PI / 2.0];
    let apart = b.close(&mut angles, &[true, true]).unwrap_err();
    assert!(apart.len() == 1 && (apart[0].by - (CRANK + GROUND + ROCKER - COUPLER)).abs() < 1e-12, "{apart:?}");
    // With the range of the rocker in the way.
    let mut b = four_bar(0.05);
    b.links[1].joint.axis_mut().unwrap().range = Some((-0.1, 0.1));
    let mut angles = vec![-2.0, 0.0];
    assert!(b.close(&mut angles, &[true, false]).is_err() && angles[1].abs() <= 0.1, "{angles:?}");
}

/// A weight on a rod stretches it by m g / k, and swings with the root of k / m.
#[test]
fn a_rod_is_a_spring() {
    let (kg, stiffness) = (2.0, 4e5);
    let slide = Joint::Slide(Axis::new("down", [0.0, 0.0, 1.0]));
    let mut b = Bodies {
        name: "scale".into(),
        gravity: [0.0, 0.0, -G],
        links: vec![link("weight", None, [0.0; 3], slide, kg, [0.0; 3])],
        ..Bodies::default()
    };
    b.rods = vec![Rod { damping: 2.0 * (stiffness * kg).sqrt(), ..rod([(None, [0.0, 0.0, 0.3]), (Some(0), [0.0; 3])], 0.3, stiffness) }];
    let seen = Engine::new(&b).play("step 20000 5e-5\nangles\nrod 0\n");
    assert!((seen[0][0] * stiffness / (-kg * G) - 1.0).abs() < 1e-6, "{seen:?}");
    assert!((seen[1][0] / (kg * G) - 1.0).abs() < 1e-6, "{seen:?}");

    b.rods[0].damping = 0.0;
    b.gravity = [0.0; 3];
    let period = 2.0 * PI / (stiffness / kg).sqrt();
    let h = period / 20000.0;
    let seen = Engine::new(&b).play(&format!("place 0 1e-4 0\nstep 10000 {h}\nangles\nstep 10000 {h}\nangles\n"));
    assert!((seen[0][0] / -1e-4 - 1.0).abs() < 1e-3 && (seen[1][0] / 1e-4 - 1.0).abs() < 2e-3, "{seen:?}");
}

/// Let go, a four-bar swings on for ten seconds, and nothing gets lost in its rod.
#[test]
fn a_closed_chain_keeps_its_energy() {
    let b = four_bar(0.05);
    let mut angles = vec![0.0, freudenstein(0.0)];
    b.close(&mut angles, &[true, false]).unwrap();
    let script = format!("place 0 {} 0\nplace 1 {} 0\nenergy\n{}", angles[0], angles[1], "step 20000 1e-5\nenergy\nangles\n".repeat(10));
    let seen = Engine::new(&b).play(&script);
    let total = |v: &[f64]| v[0] + v[1];
    let scale = G * (0.02 * CRANK + 0.05 * ROCKER);
    for both in seen[1..].chunks(2) {
        assert!((total(&both[0]) - total(&seen[0])).abs() < 5e-3 * scale, "{} {} of {scale}", total(&both[0]), total(&seen[0]));
    }
    assert!(seen[1..].chunks(2).any(|both| (both[1][0] - angles[0]).abs() > 1.0), "it did not move");
}

/// Where the joint without a motor has a weight, the motor holds it through the rod: as much as the slope of the height says, and in the
/// engine that torque keeps all of it still.
#[test]
fn a_motor_holds_through_a_rod() {
    let b = four_bar(0.5);
    let height = |angles: &[f64]| G * (0.02 * CRANK * angles[0].cos() + 0.5 * ROCKER * angles[1].cos());
    for degree in [-100, -40, 10, 60, 130] {
        let crank = f64::from(degree) * DEGREE;
        let at = |crank: f64| [crank, freudenstein(crank)];
        let (angles, d) = (at(crank), 1e-5);
        let slope = (height(&at(crank + d)) - height(&at(crank - d))) / (2.0 * d);
        let holds = b.holding(&angles);
        assert!((holds[0] - slope).abs() < 1e-6 && holds[1].abs() < 1e-9, "{degree}: {holds:?} {slope}");
        // The rod needs its stretch to pull.
        let pulls = b.borne(&b.poses(&angles), &Bodies { rods: Vec::new(), ..b.clone() }.holding(&angles));
        let mut stretched = b.clone();
        stretched.rods[0].length -= pulls[0] / stretched.rods[0].stiffness;
        let script = format!("place 0 {} 0\nplace 1 {} 0\nmotor 0 {}\nacceleration\n", angles[0], angles[1], holds[0]);
        let seen = Engine::new(&stretched).play(&script);
        // Without the motor it would fall with hundreds of rad/s2.
        assert!(seen[0].iter().all(|a| a.abs() < 0.05), "{degree}: {seen:?}");
    }
}

/// A parallelogram that stays clear of its dead points: the motor holds most with the lever level, m g l, wherever the search begins.
#[test]
fn the_hardest_pose_of_a_parallelogram() {
    let mut b = four_bar(0.5);
    b.links[1].mass.centre = [0.0, 0.0, 0.2];
    b.rods[0].at[1] = [0.0, 0.0, CRANK];
    // One pivot above the other: level is halfway between the dead points.
    b.links[1].pose = Pose::NONE.moved([0.0, 0.0, GROUND]);
    b.rods[0].length = GROUND;
    b.links.iter_mut().for_each(|l| l.joint.axis_mut().unwrap().range = Some((20.0 * DEGREE, 160.0 * DEGREE)));
    let hold = b.hardest().into_iter().find(|h| h.joint == 0).unwrap();
    let wants = G * (0.02 * CRANK + 0.5 * 0.2);
    assert!((hold.torque / wants - 1.0).abs() < 1e-6, "{hold:?} {wants}");
}

/// An arm of two links, its elbow moved from the base by a belt over the shoulder.
fn belted() -> Bodies {
    let mut elbow = Axis::new("elbow", ALONG_Y);
    let gear = Gear { stiffness: 1e4, damping: 20.0, backlash: 0.0 };
    elbow.motor = Some(Motor { ratio: 5.0, rotor: 1e-4, gear: Some(gear), over: vec![(0, 1.0)], ..Motor::default() });
    let mut shoulder = Axis::new("shoulder", ALONG_Y);
    shoulder.motor = Some(Motor::default());
    let links = vec![
        link("upper", None, [0.0; 3], Joint::Hinge(shoulder), 1.0, [0.0, 0.0, 0.1]),
        link("fore", Some(0), [0.0, 0.0, 0.2], Joint::Hinge(elbow), 0.5, [0.0, 0.0, 0.15]),
    ];
    Bodies { name: "belted".into(), gravity: [0.0, 0.0, -G], links, ..Bodies::default() }
}

/// With its motor held, the fore arm keeps its slope in the world while the shoulder moves; and the shoulder does not feel the weight behind the elbow but as if it hung
/// in the elbow itself.
#[test]
fn a_belt_over_a_joint() {
    let b = belted();
    let still = "servo 1 2e4 15 0.5 1e6\n";
    let script = format!("place 1 0.5 0\n{still}servo 0 2000 50 0.8 1e4\nstep 60000 5e-5\nangles\nshaft 1\n");
    let seen = Engine::new(&b).play(&script);
    let [shoulder, elbow] = seen[0][..] else { panic!("{seen:?}") };
    assert!((shoulder - 0.8).abs() < 2e-3 && (shoulder + elbow - 0.5).abs() < 1e-3, "{seen:?}");
    // 5 x (elbow + shoulder), and what the belt gives.
    assert!((seen[1][0] - 5.0 * (shoulder + elbow)).abs() < 5e-3, "{seen:?}");

    for angles in [[0.3, 0.7], [-1.0, 2.0]] {
        let holds = b.holding(&angles);
        let fore = -G * 0.5 * 0.15 * f64::sin(angles[0] + angles[1]);
        let upper = -G * (1.0 * 0.1 + 0.5 * 0.2) * f64::sin(angles[0]);
        assert!((holds[1] - fore).abs() < 1e-12 && (holds[0] - upper).abs() < 1e-12, "{holds:?} {fore} {upper}");
    }
    let most = b.hardest();
    assert!((most[0].torque - G * 0.2).abs() < 1e-9 && (most[1].torque - G * 0.075).abs() < 1e-9, "{most:?}");
}
