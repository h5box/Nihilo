//! Pads on floors, slopes and in the hand, against formulas.

mod common;

use common::*;
use nihilo_motion::space::*;
use nihilo_motion::*;
use std::f64::consts::PI;

const RUBBER: Rubber = Rubber { friction: 0.6, stiffness: 1e5, damping: 300.0 };
const G: f64 = 9.81;

/// A brick of 1 kg, 0.2 x 0.12 x 0.08 m, free, with its underside `above` a floor.
fn brick(above: f64, rubber: Rubber) -> Bodies {
    let shape = Shape::Box { half: [0.1, 0.06, 0.04] };
    let solid = Solid { name: "brick".into(), pose: Pose::NONE, shape, hard: true, colour: None };
    let link = Link {
        name: "brick".into(),
        parent: None,
        pose: Pose::NONE.moved([0.0, 0.0, 0.04 + above]),
        joint: Joint::Free,
        mass: shape.weighing(1.0),
        solids: vec![solid],
    };
    let mut b = Bodies { name: "brick".into(), gravity: [0.0, 0.0, -G], links: vec![link], ..Bodies::default() };
    b.pad(Some(0), rubber);
    b.blocks.push(Block { link: None, pose: Pose::NONE, half: None, round: false });
    assert_eq!(b.pads.len(), 8);
    b
}

fn link(at: usize) -> String {
    format!("link {at}\n")
}

#[test]
fn a_brick_lies_and_weighs() {
    let b = brick(0.001, RUBBER);
    let touch: String = (0..8).map(|i| format!("touch {i}\n")).collect();
    let said = Engine::new(&b).play(&format!("start\nstep 2000 0.001\nposes\n{touch}unsolved\n"));
    // Four corners carry it: m g / 4 k.
    let sunk = 0.04 - said[0][2];
    assert!((sunk - G / 4.0 / RUBBER.stiffness).abs() < 1e-9, "{sunk:e}");
    let weight: f64 = said[1..9].iter().map(|f| f[2]).sum();
    assert!((weight - G).abs() < 1e-6, "{weight}");
    assert!(said[1..9].iter().all(|f| f[2].abs() < 1e-9 || (f[2] - G / 4.0).abs() < 1e-6));
    assert_eq!(said[9], [0.0]);
}

/// A pole of 0.4 m on a foot that is on the ground leans too far and falls. Only the foot has pads: the pole ends below the floor, unless it is
/// given something to lie on.
#[test]
fn what_falls_lies_on_the_floor() {
    let mut b = brick(0.0, RUBBER);
    b.links[0].pose.turn = Turn::about([0.0, 1.0, 0.0], 0.9);
    b.links[0].pose.at[2] = 0.12;
    let pole = Shape::Box { half: [0.03, 0.03, 0.2] };
    b.links.push(Link {
        name: "pole".into(),
        parent: Some(0),
        pose: Pose::NONE.moved([0.0, 0.0, 0.24]),
        joint: Joint::Fixed,
        mass: pole.weighing(2.0),
        solids: vec![Solid { name: "pole".into(), pose: Pose::NONE, shape: pole, hard: true, colour: None }],
    });
    let mut soft = b.clone();
    watch::lies_down(&mut soft);
    assert_eq!((b.pads.len(), soft.pads.len()), (8, 10));
    let lowest = |b: &Bodies| {
        let said = Engine::new(b).play("start\nstep 4000 0.0005\nposes\nunsolved\n");
        assert_eq!(said[1], [0.0]);
        let p = Pose {
            at: [said[0][7], said[0][7 + 1], said[0][7 + 2]],
            turn: Turn::new([said[0][7 + 3], said[0][7 + 4], said[0][7 + 5], said[0][7 + 6]]).unwrap(),
        };
        (0..8).map(|i| p.apply([0, 1, 2].map(|a| [0.03, 0.03, 0.2][a] * if i >> a & 1 == 0 { -1.0 } else { 1.0 }))[2]).fold(1.0, f64::min)
    };
    let (through, lies) = (lowest(&b), lowest(&soft));
    println!("lowest corner {through:.4} m, on its pads {lies:.4} m");
    // On a slant a corner of the pole reaches below the ball within its end, by its radius times sqrt(2) - 1 at the most.
    assert!(through < -0.1 && lies > -0.03 * (2f64.sqrt() - 1.0) - 1e-4 && lies < 1e-4, "{through} {lies}");
}

/// The slope goes down across the corners of the brick, so that friction has to act along no edge.
#[test]
fn a_brick_on_a_slope() {
    let slide = |degrees: f64| {
        let mut b = brick(-1e-5, RUBBER);
        let (s, c) = (degrees * DEGREE).sin_cos();
        b.gravity = [G * s * 0.8, G * s * 0.6, -G * c];
        let said = Engine::new(&b).play("start\nstep 1000 0.0005\nposes\nstep 1000 0.0005\nposes\nunsolved\n");
        assert_eq!(said[2], [0.0]);
        let way = |p: &[f64]| (p[0].hypot(p[1]), (p[1] / p[0]).atan() - 0.75f64.atan());
        (way(&said[0]), way(&said[1]), s - RUBBER.friction * c)
    };
    // atan 0.6 = 30.96 degrees
    let (first, second, _) = slide(30.5);
    println!("holds: {:.1e} m in the second half", second.0 - first.0);
    assert!(second.0 < 1e-4 && second.0 - first.0 < 1e-5, "{first:?} {second:?}");
    let (first, second, share) = slide(40.0);
    let wanted = G * share / 2.0;
    println!("slides: {:.4} m instead of {wanted:.4}", second.0);
    assert!((second.0 / wanted - 1.0).abs() < 0.01 && (first.0 / wanted * 4.0 - 1.0).abs() < 0.02, "{first:?} {second:?}");
    assert!(second.1.abs() < 1e-3, "it turned aside: {second:?}");
}

/// Two jaws on slides press a box from both sides. Friction holds 2 mu N.
#[test]
fn a_hand_holds_a_box() {
    let jaw = |name: &str, x: f64, side: f64| {
        let shape = Shape::Box { half: [0.005, 0.01, 0.01] };
        let motor = Motor { rotor: 0.05, ..Motor::default() };
        let axis = Axis { damping: 1.0, motor: Some(motor), ..Axis::new(name, [side, 0.0, 0.0]) };
        let solids = vec![Solid { name: name.into(), pose: Pose::NONE, shape, hard: true, colour: None }];
        Link {
            name: name.into(),
            parent: None,
            pose: Pose::NONE.moved([x, 0.0, 0.5]),
            joint: Joint::Slide(axis),
            mass: shape.weighing(0.05),
            solids,
        }
    };
    let shape = Shape::Box { half: [0.02, 0.02, 0.02] };
    let load = Link {
        name: "load".into(),
        parent: None,
        pose: Pose::NONE.moved([0.0, 0.0, 0.5]),
        joint: Joint::Free,
        mass: shape.weighing(0.5),
        solids: Vec::new(),
    };
    let links = vec![jaw("left", -0.0252, 1.0), jaw("right", 0.0252, -1.0), load];
    let mut b = Bodies { name: "hand".into(), gravity: [0.0, 0.0, -G], links, ..Bodies::default() };
    b.pad(Some(0), RUBBER);
    b.pad(Some(1), RUBBER);
    b.blocks.push(Block { link: Some(2), pose: Pose::NONE, half: Some([0.02; 3]), round: false });
    let engine = Engine::new(&b);
    let needs = 0.5 * G / 2.0 / RUBBER.friction;
    let held = |force: f64| {
        // First without weight, then the hand opens in no hurry: a push takes the weight away.
        let up = format!("push 2 0 0 {} 0 0 0 0 0 0\n", 0.5 * G);
        let script = format!(
            "start\n{up}motor 0 {force}\nmotor 1 {force}\nstep 200 0.001\nposes\npush 2 0 0 0 0 0 0 0 0 0\nstep 500 0.001\nposes\nunsolved\n"
        );
        let said = engine.play(&script);
        assert_eq!(said[2], [0.0]);
        said[0][2 * 7 + 2] - said[1][2 * 7 + 2]
    };
    let (tight, loose) = (held(1.05 * needs), held(0.8 * needs));
    println!("the box sinks {tight:.1e} m, with too little force {loose:.3} m");
    assert!(tight.abs() < 2e-4 && loose > 0.02);
}

/// A block on a link takes the way through the full matrix; the result is the same.
#[test]
fn a_floor_on_a_link_is_a_floor() {
    let mut b = brick(0.05, RUBBER);
    b.links[0].pose.turn = Turn::about([0.6, 0.8, 0.0], 0.4);
    let script = "start\nstep 400 0.0005\nposes\nstep 400 0.0005\nposes\n";
    let ours = Engine::new(&b).play(script);
    let floor =
        Link { name: "floor".into(), parent: None, pose: Pose::NONE, joint: Joint::Fixed, mass: Mass::default(), solids: Vec::new() };
    b.links.push(floor);
    b.blocks[0].link = Some(1);
    let theirs = Engine::new(&b).play(script);
    for (a, b) in ours.iter().zip(&theirs) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9), "{a:?}\n{b:?}");
    }
}

/// Whatever falls comes to rest, with less energy than before.
#[test]
fn nothing_gains_energy() {
    let mut r = Random(17);
    for _ in 0..4 {
        let mut b = brick(0.3, RUBBER);
        b.links[0].pose.turn = r.turn();
        let mut script = String::from("start\n");
        for _ in 0..60 {
            script += "step 50 0.001\nenergy\n";
        }
        let said = Engine::new(&b).play(&(script + "unsolved\n"));
        let all: Vec<f64> = said[..60].iter().map(|e| e[0] + e[1]).collect();
        // First it falls freely, by half a step too far.
        assert!(all.windows(2).all(|w| w[1] <= w[0] + 2e-3), "{all:?}");
        assert!(said[59][0] < 1e-9, "still moves: {:?}", said[59]);
        assert_eq!(said[60], [0.0]);
    }
}

/// Thrown at a floor without weight: how a damped spring that cannot pull throws a ball back (Schwager and Poeschel,
/// Granular Matter 9, 2007), and how friction makes it roll, with 5/7 of its speed.
#[test]
fn a_ball_bounces_and_rolls() {
    let (k, c, radius, kg) = (2e4, 20.0, 0.05, 0.4);
    let ball = Shape::Ball { radius };
    let link = Link {
        name: "ball".into(),
        parent: None,
        pose: Pose::NONE.moved([0.0, 0.0, 0.15]),
        joint: Joint::Free,
        mass: ball.weighing(kg),
        solids: vec![Solid { name: "ball".into(), pose: Pose::NONE, shape: ball, hard: true, colour: None }],
    };
    let mut b = Bodies { name: "ball".into(), links: vec![link], ..Bodies::default() };
    b.pad(Some(0), Rubber { friction: 0.5, stiffness: k, damping: c });
    b.blocks.push(Block { link: None, pose: Pose::NONE, half: None, round: false });
    let engine = Engine::new(&b);
    let beta: f64 = c / 2.0 / kg;
    let omega = (k / kg - beta * beta).sqrt();
    let back = (-beta / omega * (PI - (2.0 * beta * omega / (omega * omega - beta * beta)).atan())).exp();
    let thrown = |step: f64| {
        let count = (0.2 / step).round() as usize;
        let start = "start\nfree 0 0 0 0.15 1 0 0 0 0.7 0.3 -1.4 0 0 0\n";
        let said = engine.play(&format!("{start}step {count} {step}\nposes\nstep {count} {step}\nposes\nunsolved\n"));
        assert_eq!(said[2], [0.0]);
        let v: Vec<f64> = (0..3).map(|i| (said[1][i] - said[0][i]) / 0.2).collect();
        (v[0] / 0.7, v[1] / 0.3, v[2] / 1.4)
    };
    let (x, y, z) = thrown(2e-6);
    println!("rolls with {x:.5} and {y:.5} instead of {:.5}, comes back with {z:.4} instead of {back:.4}", 5.0 / 7.0);
    assert!((x - 5.0 / 7.0).abs() < 1e-3 && (y - 5.0 / 7.0).abs() < 1e-3 && (z / back - 1.0).abs() < 2e-3);
    // Steps too long for the blow only take energy away.
    let (x, _, z) = thrown(1e-3);
    println!("with steps of 1 ms {x:.4} and {z:.4}");
    assert!((x - 5.0 / 7.0).abs() < 1e-2 && z >= 0.0 && z <= back);
}

#[test]
fn says_what_cannot_touch() {
    let mut b = brick(0.0, RUBBER);
    assert!(b.check().0.is_empty());
    b.pads[3].rubber.stiffness = 0.0;
    b.pads[4].link = Some(7);
    b.blocks[0].half = Some([1.0, 0.0, 1.0]);
    let said = b.check();
    assert!(said.0.len() == 3 && said.0.iter().all(|d| d.code == "B005"), "{said:?}");
}

#[test]
fn sanitized() {
    let mut b = brick(0.05, RUBBER);
    b.links[0].pose.turn = Turn::about([0.6, 0.8, 0.0], 0.4);
    let Some(engine) = Engine::sanitized(&b) else {
        println!("gcc has no sanitizers here");
        return;
    };
    let said = engine.play(&format!("start\nstep 500 0.001\n{}touch 0\nenergy\nposes\n", link(0)));
    assert!(said.iter().flatten().all(|x| x.is_finite()));
}

/// Everything together: the SO-101 finds the angles, its servos go there, the jaws close on a cube on the
/// table, lift it, carry it aside and put it down.
#[test]
fn the_so101_moves_a_cube() {
    const HALF: f64 = 0.0125;
    let mut b = read(SO101);
    let (hand, jaw) = (b.link("gripper").unwrap(), b.link("moving_jaw_so101_v1").unwrap());
    let skin = Rubber { friction: 0.6, stiffness: 2e4, damping: 20.0 };
    b.pad(Some(hand), skin);
    b.pad(Some(jaw), skin);
    let cube = b.links.len();
    let shape = Shape::Box { half: [HALF; 3] };
    // Without a hard solid: the arm shall not go around it.
    let solid = Solid { name: "cube".into(), pose: Pose::NONE, shape, hard: true, colour: None };
    let pose = Pose::NONE.moved([0.22, 0.0, HALF]);
    b.links.push(Link { name: "cube".into(), parent: None, pose, joint: Joint::Free, mass: shape.weighing(0.05), solids: vec![solid] });
    b.pad(Some(cube), skin);
    b.links[cube].solids.clear();
    b.blocks.push(Block { link: None, pose: Pose::NONE, half: None, round: false });
    b.blocks.push(Block { link: Some(cube), pose: Pose::NONE, half: Some([HALF; 3]), round: false });

    let tip = b.frame("gripperframe").unwrap().clone();
    // The hand looks down and closes along y. The fixed jaw is 19 mm beside the frame.
    let turn = Turn::from_columns([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let beside = 0.0065;
    let mut angles = b.at_start();
    let mut script = String::from("start\n");
    let servo = |i: usize, to: f64, most: f64| format!("servo {i} 998.22 2.731 {to} {most}\n");
    let mut at = [0.22, beside, 0.06];
    let mut go = |script: &mut String, to: V3, grip: f64| {
        const PARTS: usize = 50;
        let from = at;
        for i in 1..=PARTS {
            at = add(from, scale(sub(to, from), i as f64 / PARTS as f64));
            let found = b.bring(&tip, &Goal { at, turn: Way::As(turn) }, &angles);
            assert!(found.there(), "{at:?}: {found:?}");
            angles = found.angles;
            for (k, _) in b.axes().filter(|(k, _)| *k != jaw) {
                *script += &servo(k, angles[k], 2.94);
            }
            // The jaw is told to close further than it can, with a part of its torque.
            *script += &servo(jaw, grip, 0.6);
            *script += "step 20 0.001\n";
        }
    };
    let (open, shut) = (0.6, -0.17);
    go(&mut script, [0.22, beside, 0.06], open);
    go(&mut script, [0.22, beside, 0.015], open);
    script += "poses\n";
    go(&mut script, [0.22, beside, 0.015], shut);
    go(&mut script, [0.22, beside, 0.06], shut);
    script += "poses\n";
    go(&mut script, [0.2, 0.08 + beside, 0.06], shut);
    go(&mut script, [0.2, 0.08 + beside, 0.0155], shut);
    go(&mut script, [0.2, 0.08 + beside, 0.0155], open);
    go(&mut script, [0.2, 0.08 + beside, 0.06], open);
    script += "poses\nunsolved\n";
    let said = Engine::new(&b).play(&script);
    let place = |i: usize| -> V3 { std::array::from_fn(|k| said[i][7 * cube + k]) };
    println!("before {:.4?}, lifted {:.4?}, put down {:.4?}", place(0), place(1), place(2));
    assert!(norm(sub(place(0), [0.22, 0.0, HALF])) < 1e-3, "touched too early");
    assert!((place(1)[2] - HALF - 0.045).abs() < 3e-3, "not lifted");
    assert!((place(2)[2] - HALF).abs() < 1e-4 && norm(sub(place(2), [0.2, 0.08, HALF])) < 5e-4, "not put down there");
    assert_eq!(said[3], [0.0]);
}
