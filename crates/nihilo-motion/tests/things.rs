//! Things that fall, slide, tip and are held between two fingers, against formulas and against MuJoCo, which takes them for the true shapes and
//! knows nothing of pads.

mod common;

use common::*;
use nihilo_motion::space::*;
use nihilo_motion::*;
use serde_json::{Value, json};

const G: f64 = 9.81;
/// s
const STEP: f64 = 5e-4;
/// A cup of 70 x 95 mm and 120 g.
const CUP: Shape = Shape::Cylinder { radius: 0.035, half: 0.0475 };
const KG: f64 = 0.12;
const TABLE: Shape = Shape::Box { half: [0.5, 0.5, 0.01] };

/// How far the whole weight sinks into one pad, m.
const SINKS: f64 = 1e-4;

fn rubber(kg: f64, friction: f64) -> Rubber {
    let stiffness = kg * G / SINKS;
    Rubber { friction, stiffness, damping: (stiffness * kg).sqrt() }
}

fn solid(name: &str, shape: Shape, at: V3) -> Solid {
    Solid { name: name.into(), pose: Pose::NONE.moved(at), shape, hard: true, colour: None }
}

fn loose(name: &str, shape: Shape, kg: f64, pose: Pose) -> Link {
    Link { name: name.into(), parent: None, pose, joint: Joint::Free, mass: shape.weighing(kg), solids: vec![solid(name, shape, [0.0; 3])] }
}

/// Something on a table whose face is z = 0.
fn on_table(shape: Shape, kg: f64, pose: Pose, friction: f64) -> Bodies {
    let mut b = Bodies { name: "room".into(), gravity: [0.0, 0.0, -G], links: vec![loose("cup", shape, kg, pose)], ..Bodies::default() };
    b.around.push(solid("table", TABLE, [0.0, 0.0, -0.01]));
    b.pad(Some(0), rubber(kg, friction));
    b.block(Some(0));
    b.pad(None, rubber(kg, friction));
    b.block(None);
    b
}

/// The same for MuJoCo.
fn room(shape: &str, kg: f64, at: V3, turn: Turn, friction: f64) -> String {
    let [w, x, y, z] = turn.0;
    format!(
        "<mujoco><option gravity='0 0 -{G}'/><default><geom friction='{friction} 0 0'/></default><worldbody>\
         <geom type='box' size='0.5 0.5 0.01' pos='0 0 -0.01'/>\
         <body name='cup' pos='{} {} {}' quat='{w} {x} {y} {z}'><freejoint/><geom {shape} mass='{kg}'/></body></worldbody></mujoco>",
        at[0], at[1], at[2]
    )
}

const ROUND: &str = "type='cylinder' size='0.035 0.0475'";

fn pose(said: &[f64], link: usize) -> Pose {
    let p = &said[7 * link..7 * link + 7];
    Pose { at: [p[0], p[1], p[2]], turn: Turn::new([p[3], p[4], p[5], p[6]]).unwrap() }
}

fn theirs(v: &Value, body: usize) -> Pose {
    let (at, turn) = (floats(&v["at"][body]), floats(&v["turn"][body]));
    Pose { at: [at[0], at[1], at[2]], turn: Turn::new([turn[0], turn[1], turn[2], turn[3]]).unwrap() }
}

/// rad between its axis and upright.
fn tilt(p: Pose) -> f64 {
    let [x, y, z] = p.turn.apply([0.0, 0.0, 1.0]);
    x.hypot(y).atan2(z)
}

#[test]
fn a_cup_stands_on_its_rim() {
    let b = on_table(CUP, KG, Pose::NONE.moved([0.0, 0.0, 0.0475 + 0.02]), 0.4);
    let said = Engine::new(&b).play(&format!("start\nstep 2000 {STEP}\nposes\npress 0 -1\nunsolved\n"));
    let p = pose(&said[0], 0);
    assert!((0.0475 - p.at[2] - SINKS / 8.0).abs() < 1e-8 && tilt(p) < 1e-9, "{p:?}");
    assert!((said[1][0] - KG * G).abs() < 1e-6, "{:?}", said[1]);
    assert_eq!(said[2], [0.0]);
}

/// It goes v^2 / 2 mu g far, at any angle to its corners.
#[test]
fn a_cup_slides_as_far_as_friction_lets_it() {
    let (v, mu) = (0.6, 0.3);
    let wanted = v * v / (2.0 * mu * G);
    let b = on_table(CUP, KG, Pose::NONE.moved([0.0, 0.0, 0.0475 - SINKS / 8.0]), mu);
    let engine = Engine::new(&b);
    for degrees in [0.0, 11.0, 22.5] {
        let (s, c) = (degrees * DEGREE).sin_cos();
        let start = format!("start\nfree 0 0 0 {} 1 0 0 0 {} {} 0 0 0 0\n", 0.0475 - SINKS / 8.0, v * c, v * s);
        let said = engine.play(&format!("{start}step 2000 {STEP}\nposes\nunsolved\n"));
        let p = pose(&said[0], 0);
        let (along, aside) = (p.at[0] * c + p.at[1] * s, p.at[1] * c - p.at[0] * s);
        println!("{degrees} degrees: {:.3} mm instead of {:.3}, {:.3} aside", along * 1e3, wanted * 1e3, aside * 1e3);
        assert!((along / wanted - 1.0).abs() < 0.01 && aside.abs() < 1e-3 && tilt(p) < 1e-3, "{p:?}");
        assert_eq!(said[1], [0.0]);
    }
}

/// Pushed at a height h above the table it tips once F h > m g r: a little sooner than a circle where the octagon has no corner.
#[test]
fn a_cup_tips_where_the_formula_says() {
    let b = on_table(CUP, KG, Pose::NONE.moved([0.0, 0.0, 0.0475 - SINKS / 8.0]), 0.9);
    let engine = Engine::new(&b);
    // At the upper rim, 95 mm above the table.
    let most = |degrees: f64| {
        let (s, c) = (degrees * DEGREE).sin_cos();
        let tips = |f: f64| {
            // In no hurry: what begins at once makes it rock.
            let push = |i: usize| {
                let now = f * (i as f64 / 200.0).min(1.0);
                format!("push 0 {} {} 0 0 0 0.0475 0 0 0\nstep 20 {STEP}\n", now * c, now * s)
            };
            let said = engine.play(&format!("start\n{}poses\n", (0..400).map(push).collect::<String>()));
            tilt(pose(&said[0], 0)) > 0.2
        };
        let (mut low, mut high) = (0.0, KG * G);
        for _ in 0..12 {
            let middle = 0.5 * (low + high);
            if tips(middle) { high = middle } else { low = middle }
        }
        low * 0.095 / (KG * G)
    };
    let (corner, edge) = (most(0.0), most(22.5));
    println!("tips as if its radius were {:.2} and {:.2} mm", corner * 1e3, edge * 1e3);
    let octagon = 0.035 * (22.5 * DEGREE).cos();
    // Once nearly all of it stands on one corner the two beside it are 0.1 mm higher, 10 mm behind: that moves the weight by half a millimetre.
    assert!((0.034..0.035).contains(&corner) && (octagon - 3e-4..octagon).contains(&edge));
}

/// A brick and a cup let go on a slant land, and lie as in MuJoCo.
#[test]
fn what_is_dropped_lies_as_in_mujoco() {
    let brick = Shape::Box { half: [0.04, 0.025, 0.06] };
    let cases = [
        ("a cup, 12 degrees", CUP, ROUND, Turn::about([0.0, 1.0, 0.0], 12.0 * DEGREE)),
        ("a cup, 50 degrees", CUP, ROUND, Turn::about([0.0, 1.0, 0.0], 50.0 * DEGREE)),
        ("a brick, 15 degrees", brick, "type='box' size='0.04 0.025 0.06'", Turn::about([0.6, 0.8, 0.0], 15.0 * DEGREE)),
        ("a brick, 60 degrees", brick, "type='box' size='0.04 0.025 0.06'", Turn::about([0.0, 1.0, 0.0], 60.0 * DEGREE)),
    ];
    let at = [0.0, 0.0, 0.08];
    let robots: Vec<_> = cases
        .iter()
        .map(|(_, _, shape, turn)| {
            (room(shape, KG, at, *turn, 0.5), json!([{"what": "touching path", "step": 2e-4, "acts": [{"steps": 10000}]}]))
        })
        .collect();
    let Some(all) = referees(&robots) else { return };
    for ((name, shape, _, turn), said) in cases.iter().zip(all) {
        let b = on_table(*shape, KG, Pose { at, turn: *turn }, 0.5);
        let ours = Engine::new(&b).play(&format!("start\nstep 4000 {STEP}\nposes\nenergy\nunsolved\n"));
        let (p, q) = (pose(&ours[0], 0), theirs(&said[0][0], 0));
        println!(
            "{name}: {:.1} mm high and {:.1} degrees over, in MuJoCo {:.1} and {:.1}; apart {:.1} mm",
            p.at[2] * 1e3,
            tilt(p) / DEGREE,
            q.at[2] * 1e3,
            tilt(q) / DEGREE,
            norm(sub(p.at, q.at)) * 1e3
        );
        // A cylinder that lies on its side lies on an octagon.
        assert!((p.at[2] - q.at[2]).abs() < 3.2e-3 && (tilt(p) - tilt(q)).abs() < 3.0 * DEGREE, "{p:?} {q:?}");
        assert!(ours[1][0] < 1e-6, "it still moves: {:?}", ours[1]);
        assert_eq!(ours[2], [0.0]);
    }
}

/// Two fingers on slides take a cup from the table, lift it by 60 mm, and it slips once they press too little: where MuJoCo says so, too.
#[test]
fn two_fingers_lift_a_cup() {
    const MU: f64 = 0.5;
    let finger = Shape::Box { half: [0.004, 0.008, 0.015] };
    let hand = Shape::Box { half: [0.06, 0.01, 0.01] };
    let slide = |name: &str, parent: Option<usize>, at: V3, along: V3, shape: Shape, kg: f64, servo: bool| {
        let motor = Motor { rotor: 0.02, ..Motor::default() };
        let axis = Axis { damping: if servo { 100.0 } else { 5.0 }, motor: Some(motor), ..Axis::new(name, along) };
        let solids = vec![solid(name, shape, [0.0; 3])];
        Link { name: name.into(), parent, pose: Pose::NONE.moved(at), joint: Joint::Slide(axis), mass: shape.weighing(kg), solids }
    };
    let mut b = Bodies {
        name: "gripper".into(),
        gravity: [0.0, 0.0, -G],
        links: vec![
            slide("hand", None, [0.0, 0.0, 0.14], [0.0, 0.0, 1.0], hand, 0.4, true),
            slide("left", Some(0), [-0.045, 0.0, -0.08], [1.0, 0.0, 0.0], finger, 0.05, false),
            slide("right", Some(0), [0.045, 0.0, -0.08], [-1.0, 0.0, 0.0], finger, 0.05, false),
            loose("cup", CUP, KG, Pose::NONE.moved([0.0, 0.0, 0.0475])),
        ],
        ..Bodies::default()
    };
    // Four balls of 2 mm on each finger, with their outside on its face.
    for (link, side) in [(1, 1.0), (2, -1.0)] {
        for (y, z) in [(-0.006, -0.01), (0.006, -0.01), (-0.006, 0.01), (0.006, 0.01)] {
            b.pads.push(Pad { link: Some(link), at: [side * 0.002, y, z], radius: 0.002, rubber: rubber(0.5, MU) });
        }
    }
    b.around.push(solid("table", TABLE, [0.0, 0.0, -0.01]));
    b.pad(Some(3), rubber(KG, MU));
    b.block(Some(3));
    b.block(None);
    let engine = Engine::new(&b);

    let ball = |side: f64| -> String {
        let at = [(-0.006, -0.01), (0.006, -0.01), (-0.006, 0.01), (0.006, 0.01)];
        at.iter().map(|(y, z)| format!("<geom type='sphere' size='0.002' pos='{} {y} {z}' mass='0'/>", side * 0.002)).collect()
    };
    let xml = format!(
        "<mujoco><option gravity='0 0 -{G}'/><default><geom friction='{MU} 0 0' condim='3'/></default><worldbody>\
         <geom type='box' size='0.5 0.5 0.01' pos='0 0 -0.01'/>\
         <body name='hand' pos='0 0 0.14'><joint name='hand' type='slide' axis='0 0 1' damping='100' armature='0.02'/>\
         <geom type='box' size='0.06 0.01 0.01' mass='0.4' contype='0' conaffinity='0'/>\
         <body name='left' pos='-0.045 0 -0.08'><joint name='left' type='slide' axis='1 0 0' damping='5' armature='0.02'/>\
         <geom type='box' size='0.004 0.008 0.015' mass='0.05' contype='0' conaffinity='0'/>{}</body>\
         <body name='right' pos='0.045 0 -0.08'><joint name='right' type='slide' axis='-1 0 0' damping='5' armature='0.02'/>\
         <geom type='box' size='0.004 0.008 0.015' mass='0.05' contype='0' conaffinity='0'/>{}</body></body>\
         <body name='cup' pos='0 0 0.0475'><freejoint/><geom {ROUND} mass='{KG}'/></body></worldbody>\
         <actuator><motor joint='hand' gear='1'/><motor joint='left'/><motor joint='right'/></actuator></mujoco>",
        ball(1.0),
        ball(-1.0)
    );
    // The hand is held, closes for 0.5 s, and then rises by 0.1 m/s: its weight, that of the cup, and its damping.
    let held = 0.5 * G;
    let needs = KG * G / 2.0 / MU;
    for (share, stays) in [(1.3, true), (0.7, false)] {
        let force = share * needs;
        let up = held + 10.0 + if stays { KG * G } else { MU * 2.0 * force };
        let script = format!(
            "start\nmotor 0 {held}\nmotor 1 {force}\nmotor 2 {force}\nstep 1000 {STEP}\npress 1 3\npress 2 3\nposes\n\
             motor 0 {up}\nstep 1200 {STEP}\nposes\npress 1 3\nunsolved\n"
        );
        let ours = engine.play(&script);
        let acts = json!([{"ctrl": [held, force, force], "steps": 2500}, {"ctrl": [up, force, force], "steps": 3000}]);
        let Some(said) = referee(&xml, json!([{"what": "touching path", "step": 2e-4, "acts": acts}])) else { return };
        let (p, q) = (pose(&ours[3], 3), theirs(&said[0][1], 3));
        let hands = [pose(&ours[3], 0).at[2], theirs(&said[0][1], 0).at[2]];
        println!(
            "{force:.2} N: pressed {:.3} and {:.3} N, in MuJoCo {:.3}; the cup {:.2} mm up and the hand {:.2}, there {:.2} and {:.2}",
            ours[0][0],
            ours[1][0],
            said[0][0]["press"]["cup-left"],
            (p.at[2] - 0.0475) * 1e3,
            (hands[0] - 0.14) * 1e3,
            (q.at[2] - 0.0475) * 1e3,
            (hands[1] - 0.14) * 1e3,
        );
        // The balls of a finger meet the round cup 6 mm beside its middle, and between them friction may take its share, either way.
        let beside: f64 = 0.006 / (0.035 + 0.002);
        let level = (1.0 - beside * beside).sqrt();
        let between = |press: f64| (force / (level + MU * beside)..force / (level - MU * beside)).contains(&press);
        assert!(between(ours[0][0]) && between(ours[1][0]) && between(said[0][0]["press"]["cup-left"].as_f64().unwrap()));
        assert!((hands[0] - hands[1]).abs() < 1e-3 && norm(sub(p.at, q.at)) < 1.5e-3 && tilt(p) < 0.02, "{p:?} {q:?}");
        assert_eq!(p.at[2] > 0.0475 + 0.05, stays);
        assert_eq!(ours[5], [0.0]);
    }
}

/// A tray that is larger than what it stands on: there the corners of the post hold it, for its own are in the air.
#[test]
fn a_tray_on_a_post() {
    let tray = Shape::Box { half: [0.15, 0.1, 0.005] };
    let mut b = Bodies { name: "room".into(), gravity: [0.0, 0.0, -G], ..Bodies::default() };
    b.links.push(loose("tray", tray, 0.5, Pose::NONE.moved([0.01, 0.0, 0.106])));
    b.around.push(solid("post", Shape::Cylinder { radius: 0.04, half: 0.05 }, [0.0, 0.0, 0.05]));
    b.pad(Some(0), rubber(0.5, 0.5));
    b.block(Some(0));
    b.pad(None, rubber(0.5, 0.5));
    b.block(None);
    let said = Engine::new(&b).play(&format!("start\nstep 2000 {STEP}\nposes\npress -1 0\nunsolved\n"));
    let p = pose(&said[0], 0);
    assert!((p.at[2] - 0.105).abs() < 5e-4 && tilt(p) < 1e-2 && (p.at[0] - 0.01).abs() < 1e-3, "{p:?}");
    assert!((said[1][0] - 0.5 * G).abs() < 1e-5 && said[2] == [0.0], "{said:?}");
}

/// The friction of a pair counts for that pair alone.
#[test]
fn a_pair_has_its_own_friction() {
    let mut b = on_table(CUP, KG, Pose::NONE.moved([0.0, 0.0, 0.0475 - SINKS / 8.0]), 0.9);
    let table = b.blocks.iter().position(|q| q.link.is_none()).unwrap();
    for pad in 0..b.pads.len() {
        if b.pads[pad].link == Some(0) {
            b.grips.push(Grip { pad, block: table, friction: 0.2 });
        }
    }
    let start = format!("start\nfree 0 0 0 {} 1 0 0 0 0.5 0 0 0 0 0\n", 0.0475 - SINKS / 8.0);
    let p = pose(&Engine::new(&b).play(&format!("{start}step 2000 {STEP}\nposes\n"))[0], 0);
    let wanted = 0.25 / (2.0 * 0.2 * G);
    assert!((p.at[0] / wanted - 1.0).abs() < 0.01, "{p:?} {wanted}");
    b.grips[0].block = 9;
    assert!(b.check().0.iter().any(|d| d.code == "B005"));
}
