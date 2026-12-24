//! From the source of a machine to its bodies, held against what one can work out by hand.

mod common;

use nihilo_ir::machine as ir;
use nihilo_ir::solid::{Form, Pose};
use nihilo_motion::machine::bodies;
use nihilo_motion::*;
use serde_json::json;
use std::f64::consts::FRAC_PI_2;

const G: f64 = 9.80665;

fn link(name: &str, kg: f64, centre_mm: [f64; 3]) -> ir::Link {
    let shapes = vec![ir::Shape {
        form: Form::Box { low: [-10.0, -10.0, 0.0], high: [10.0, 10.0, 2.0 * centre_mm[2]] },
        at: Pose::default(),
        material: ir::Material { name: "PLA".into(), density: 1.24 },
    }];
    ir::Link { name: name.into(), shapes, mass_kg: kg, centre_mm, inertia: [1e-3, 1e-3, 1e-4, 0.0, 0.0, 0.0], origin: None }
}

fn joint(name: &str, parent: usize, child: usize, at: Pose, kind: ir::JointKind, axis: [f64; 3], range: (f64, f64)) -> ir::Joint {
    ir::Joint {
        name: name.into(),
        parent,
        child,
        at,
        axis,
        kind,
        range: nihilo_ir::Range::new(range.0, range.1),
        max_speed: None,
        max_torque: Some(20.0),
        friction: 0.0,
        damping: 0.0,
        drive: Some(ir::Drive {
            unit: 0,
            part: 0,
            pin: 0,
            ratio: 15.0,
            efficiency: 0.8,
            stiffness: None,
            backlash: 0.0,
            rotor: Some(3.5e-6),
        }),
        safe: ir::Safe::Damp,
        origin: None,
    }
}

/// Upper arm of 1 kg and 300 mm, forearm of 0.5 kg with its middle at 100 mm, and a wrist that slides
/// along it. The links stand in the source in another order than in the tree.
fn arm() -> ir::Machine {
    ir::Machine {
        name: "arm".into(),
        links: vec![
            link("fore", 0.5, [0.0, 0.0, 100.0]),
            link("base", 2.0, [0.0, 0.0, 30.0]),
            link("wrist", 0.2, [0.0, 0.0, 10.0]),
            link("upper", 1.0, [0.0, 0.0, 150.0]),
        ],
        joints: vec![
            joint("slide", 0, 2, Pose::at(0.0, 0.0, 200.0), ir::JointKind::Slide, [0.0, 0.0, 1.0], (0.0, 0.05)),
            joint("elbow", 3, 0, Pose::at(0.0, 0.0, 300.0), ir::JointKind::Hinge, [0.0, 1.0, 0.0], (-2.0, 2.0)),
            joint("shoulder", 1, 3, Pose::at(0.0, 0.0, 60.0), ir::JointKind::Hinge, [0.0, 1.0, 0.0], (-2.0, 2.0)),
        ],
        version: "1".into(),
        brief: String::new(),
        designs: vec![],
        places: vec![],
        units: vec![],
        cables: vec![],
        stops: vec![],
        scenarios: vec![],
        limits: ir::MachineLimits::default(),
    }
}

#[test]
fn links_stand_behind_those_that_carry_them() {
    let (b, said) = bodies(&arm());
    assert!(said.0.is_empty() && b.check().0.is_empty(), "{said:?} {:?}", b.check());
    let tree: Vec<_> = b.links.iter().map(|l| (l.name.as_str(), l.parent)).collect();
    assert_eq!(tree, [("base", None), ("upper", Some(0)), ("fore", Some(1)), ("wrist", Some(2))]);
    let ends = b.poses(&[0.0, 0.0, 0.0, 0.05]);
    assert!((ends[3].at[2] - (0.06 + 0.3 + 0.2 + 0.05)).abs() < 1e-12, "{:?}", ends[3]);
    // The source has boxes on their place, the bodies have them around it.
    assert_eq!(b.links[1].solids[0].pose.at, [0.0, 0.0, 0.15]);
}

#[test]
fn stretched_out_level_is_the_hardest() {
    let (b, _) = bodies(&arm());
    let hard: Vec<f64> = b.hardest().iter().map(|h| h.torque).collect();
    let fore = 0.5 * 0.1 + 0.2 * (0.2 + 0.05 + 0.01);
    let whole = 1.0 * 0.15 + 0.7 * 0.3 + fore;
    // The slide holds its weight where it hangs straight up or down.
    for (torque, by_hand) in hard.iter().zip([whole * G, fore * G, 0.2 * G]) {
        assert!((torque - by_hand).abs() < 1e-9, "{torque} {by_hand}");
    }
}

#[test]
fn a_rotor_without_weight_is_told() {
    let mut m = arm();
    let d = m.joints[1].drive.as_mut().unwrap();
    (d.stiffness, d.backlash, d.rotor) = (Some(500.0), 0.003, None);
    let (b, said) = bodies(&m);
    assert_eq!(said.0.iter().map(|d| (d.code.as_str(), d.subject.concat())).collect::<Vec<_>>(), [("B007", "elbow".to_string())]);
    assert!(b.check().0.is_empty(), "{:?}", b.check());
    m.joints[1].drive.as_mut().unwrap().rotor = Some(3.5e-6);
    let (b, said) = bodies(&m);
    let gear = b.links[2].joint.axis().unwrap().motor.as_ref().unwrap().gear.unwrap();
    assert_eq!((said.0.len(), gear.stiffness, gear.backlash), (0, 500.0, 0.003));
    assert!(b.check().0.is_empty(), "{:?}", b.check());
}

/// MuJoCo reads what we write and finds the same bodies in the same places.
#[test]
fn mujoco_reads_the_machine() {
    let (b, _) = bodies(&arm());
    let (xml, said) = mjcf::write(&b);
    assert!(said.0.iter().all(|d| d.code == "B004"), "{said:?}");
    let states = [[0.3, -0.7, 0.01], [-1.4, 1.9, 0.05], [FRAC_PI_2, 0.0, 0.05]];
    let ask: Vec<_> = states.iter().map(|q| json!({ "what": "held", "qpos": q })).collect();
    let Some(theirs) = common::referee(&xml, json!(ask)) else { return };
    for (q, theirs) in states.iter().zip(&theirs) {
        let ours = b.holding(&[0.0, q[0], q[1], q[2]]);
        for (ours, theirs) in ours[1..].iter().zip(common::floats(theirs)) {
            assert!((ours - theirs).abs() < 1e-9, "{q:?}: {ours} {theirs}");
        }
    }
}
