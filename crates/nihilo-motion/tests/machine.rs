//! Machines from their source on the engine, beside MuJoCo with the same thing written by hand.

mod common;

use common::*;
use nihilo_ir::machine::{Drive, Machine};
use nihilo_ir::{Diags, Fidelity};
use nihilo_lang::{Found, compile_machine};
use nihilo_motion::machine::*;
use serde_json::json;
use std::path::Path;

fn compiled(dir: &Path) -> Machine {
    let Ok(Found::Machine(p)) = Found::load(dir) else { panic!("no machine in {}", dir.display()) };
    let c = compile_machine(&p);
    c.machine.unwrap_or_else(|| panic!("{:#?}", c.diags))
}

/// A machine without devices.
fn written(name: &str, source: &str) -> Machine {
    let dir = std::env::temp_dir().join(format!("nihilo-moving-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("hw")).unwrap();
    std::fs::write(dir.join("nihilo.toml"), "[machine]\nname = \"m\"\n").unwrap();
    std::fs::write(dir.join("hw/main.nhl"), source).unwrap();
    let m = compiled(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    m
}

fn moving(m: &Machine) -> (Moving, Diags) {
    let (moving, said) = Moving::new(m, |_| None);
    assert!(moving.bodies.check().0.is_empty(), "{:?}", moving.bodies.check());
    (moving, said)
}

fn placed(angles: &[f64]) -> String {
    angles.iter().enumerate().map(|(i, a)| format!("place {i} {a} 0\n")).collect()
}

/// examples/lever by hand. MuJoCo finds the mass of the bar from its edges.
const LEVER: &str = r#"<mujoco><option gravity="0 0 -9.81"/><worldbody>
  <body name="stand"><geom type="box" size=".04 .04 .03" pos="0 0 .03" density="1270"/>
    <body name="arm" pos="0 0 .06"><joint name="pivot" axis="0 1 0" range="-60 60" limited="true" frictionloss=".02"/>
      <geom type="box" size=".01 .006 .1" pos="0 0 .1" density="2700"/>
      <body name="tip" pos="0 .008 .18"><inertial pos="0 0 0" mass=".012" diaginertia="1e-12 1e-12 1e-12"/></body>
    </body></body></worldbody></mujoco>"#;

/// `scenario falls`: without any motor the lever tips over onto its stop.
#[test]
fn the_lever_falls_as_in_mujoco() {
    let lever = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
    let Ok(Found::Machine(project)) = Found::load(&lever) else { panic!("no machine") };
    let m = compiled(&lever);
    let (moving, said) = moving(&m);
    assert!(said.0.is_empty(), "{said:?}");
    assert!((moving.bodies.links[moving.links[1]].mass.kg - 0.1416).abs() < 1e-12, "{:?}", moving.bodies.links);
    let falls = m.scenarios.iter().find(|s| s.name == "falls").unwrap();
    let start = moving.start(falls).unwrap();
    let pivot = moving.joints[0];
    assert_eq!((start[pivot], moving.acts(&m, falls)), (10f64.to_radians(), Vec::new()));
    let ask = json!([{"what": "path", "qpos": [start[pivot]], "step": 2e-5, "every": 2500, "points": 60, "stops": [5e-5, 6.0]}]);
    let Some(theirs) = referee(LEVER, ask) else { return };
    // A tenth of the usual step: the error is proportional to it.
    for (step, count, most) in [(1e-3, 50, 0.2), (1e-4, 500, 0.02)] {
        let ours = Engine::new(&moving.bodies).play(&(placed(&start) + &format!("step {count} {step}\nangles\n").repeat(60)));
        let off = ours.iter().zip(theirs[0].as_array().unwrap()).map(|(o, t)| (o[pivot] - floats(t)[0]).to_degrees().abs());
        let worst = off.fold(0.0, f64::max);
        println!("steps of {step} s: {worst:.4} degrees apart, at the end {:.3}", ours[59][pivot].to_degrees());
        assert!(worst < most, "{worst}");
        assert!((ours[59][pivot].to_degrees() - 60.0).abs() < 0.02);
    }

    // The whole machine, with the firmware and the circuit of both boards and their cable.
    let c = compile_machine(&project);
    let devices: Vec<_> = c.devices.iter().map(|u| &u.project).collect();
    let stand = nihilo_native::Stand::build(&m, &project.root, &devices).unwrap_or_else(|e| panic!("{e:#?}"));
    for (fidelity, most) in [(Fidelity::Fast, 0.1), (Fidelity::Exact, 0.1)] {
        let played = stand.play(&mut stand.start(fidelity).unwrap(), falls, &Default::default()).unwrap();
        let angle = &played.motion.links[pivot].angle;
        let seen = (1..=60).map(|i| played.motion.read_at(angle, i as f64 * 0.05));
        let off = seen.zip(theirs[0].as_array().unwrap()).map(|(o, t)| (o - floats(t)[0]).to_degrees().abs());
        let worst = off.fold(0.0, f64::max);
        println!("the whole machine, {fidelity:?}: {worst:.4} degrees apart");
        assert!(worst < most, "{worst}");
    }
}

const TWO: &str = "machine Two {
    link rail { box 100mm x 100mm x 20mm; material steel }
    // Written before the link that carries it.
    link hand { cylinder 20mm x 150mm turn x 90deg; mass 300g }
    link sled { box 60mm x 60mm x 40mm; mass 1kg }
    link arm { box 30mm x 20mm x 250mm at 0mm 0mm -10mm turn z 30deg; material aluminium }
    joint wrist from arm to hand { hinge 0 3 4; at 0mm 10mm 240mm turn x 20deg; endless; damping 0.002Nms/rad }
    joint slip from rail to sled { slide x; at 0mm 0mm 20mm turn y 15deg; range -2m..2m; friction 0.3N }
    joint shoulder from sled to arm { hinge y; at 5mm 0mm 40mm turn z 20deg; endless; friction 0.01Nm }
}
scenario pushed for 1s {
    pose shoulder 40deg
    pose wrist -20deg
    at 100ms load shoulder 0.4Nm for 300ms
    at 200ms push hand 1N -2N 3N at 0mm 20mm 50mm for 500ms
    at 300ms load slip -3N
    at 600ms load slip 0N
    at 600ms load wrist 0.05Nm
}
";

const TWO_BY_HAND: &str = r#"<mujoco><compiler angle="degree"/><option gravity="0 0 -9.81"/><worldbody>
  <body name="sled" pos="0 0 .02" euler="0 15 0"><joint name="slip" type="slide" axis="1 0 0" frictionloss=".3"/>
    <geom type="box" size=".03 .03 .02" pos="0 0 .02" mass="1"/>
    <body name="arm" pos=".005 0 .04" euler="0 0 20"><joint name="shoulder" axis="0 1 0" frictionloss=".01"/>
      <geom type="box" size=".015 .01 .125" pos="0 0 .115" euler="0 0 30" density="2700"/>
      <body name="hand" pos="0 .01 .24" euler="20 0 0"><joint name="wrist" axis="0 3 4" damping=".002"/>
        <geom type="cylinder" size=".01 .075" pos="0 -.075 0" euler="90 0 0" mass=".3"/>
      </body></body></body></worldbody></mujoco>"#;

#[test]
fn a_scenario_pushes_as_mujoco_does() {
    let m = written("two", TWO);
    let (moving, _) = moving(&m);
    // rail, sled, arm, hand: whoever carries comes first.
    assert_eq!((&moving.links[..], &moving.joints[..]), (&[0, 3, 1, 2][..], &[3, 1, 2][..]));
    let s = &m.scenarios[0];
    let acts = moving.acts(&m, s);
    assert_eq!(acts.len(), 5);
    let none = [0.0; 3];
    let act = |from: f64, until: f64, body: &str, torque: [f64; 3], force: [f64; 3], point: [f64; 3]| json!({"from": from, "until": until, "body": body, "torque": torque, "force": force, "point": point});
    let slope = 15f64.to_radians();
    let theirs = json!([
        act(0.1, 0.4, "arm", [0.0, 0.4, 0.0], none, none),
        act(0.2, 0.7, "hand", none, [1.0, -2.0, 3.0], [0.0, 0.02, 0.05]),
        act(0.3, 0.6, "sled", none, [-3.0 * slope.cos(), 0.0, 3.0 * slope.sin()], none),
        act(0.6, 9.0, "hand", [0.0, 0.03, 0.04], none, none),
    ]);
    let start = moving.start(s).unwrap();
    let qpos = [0.0, 40f64.to_radians(), -20f64.to_radians()];
    let ask = json!([{"what": "path", "qpos": qpos, "step": 1e-4, "every": 500, "points": 20, "stops": [2e-4, 1.0], "acts": theirs}]);
    let Some(theirs) = referee(TWO_BY_HAND, ask) else { return };
    let script: String = (0..20).map(|i| format!("play {} 500 100\nangles\n", i as f64 * 0.05)).collect();
    let ours = Engine::with(&moving.bodies, &acts).play(&(placed(&start) + &script));
    for (i, (o, t)) in ours.iter().zip(theirs[0].as_array().unwrap()).enumerate() {
        let t = floats(t);
        println!("{:.2} s: {:.4?} and {t:.4?}", (i + 1) as f64 * 0.05, &o[1..]);
        assert!((0..3).all(|k| (o[k + 1] - t[k]).abs() < 5e-4), "{o:?} {t:?}");
    }
}

/// A joint that is held stands, though everything pulls at it, and moves on when it is let go.
#[test]
fn a_held_joint_stands() {
    let held = TWO.replace("at 600ms load slip 0N", "at 400ms block shoulder\nat 450ms block slip for 100ms\nat 800ms release shoulder");
    let m = written("held", &held);
    let (moving, _) = moving(&m);
    let acts = moving.acts(&m, &m.scenarios[0]);
    let script: String = (0..100).map(|i| format!("play {} 10 1000\nangles\n", i as f64 * 0.01)).collect();
    let seen = Engine::with(&moving.bodies, &acts).play(&(placed(&moving.start(&m.scenarios[0]).unwrap()) + &script));
    let moves = |link: usize, from: usize, to: usize| (seen[to][link] - seen[from][link]).abs();
    let (slip, shoulder) = (moving.joints[1], moving.joints[2]);
    // seen[i] is the moment (i + 1) / 100 s.
    assert!(moves(shoulder, 39, 79) < 1e-9 && moves(shoulder, 37, 39) > 1e-3 && moves(shoulder, 79, 85) > 1e-3);
    assert!(moves(slip, 44, 54) < 1e-9 && moves(slip, 54, 60) > 1e-4, "{} {}", moves(slip, 44, 54), moves(slip, 54, 60));
}

/// A sash of 2 kg falls 50 mm onto something: by its energy a spring takes m g + sqrt((m g)^2 + 2 k m g d) at most, and once it is at rest m g.
/// A flap leans on something at 0.3 m with its weight at 0.2 m.
#[test]
fn how_hard_it_presses_on_what_lies_in_its_way() {
    let source = "machine Window {
        link frame { box 100mm x 100mm x 20mm; material steel }
        link sash { box 60mm x 60mm x 40mm; mass 2kg }
        link flap { mass 1kg; centre 200mm 0mm 0mm; inertia 1e-3kgm2 1e-3kgm2 1e-3kgm2 }
        joint falls from frame to sash { slide z; range 0mm..200mm }
        joint leans from frame to flap { hinge y; range -90deg..30deg; damping 2Nms/rad }
    }
    scenario caught for 3s {
        pose falls 54mm
        pose leans -10deg
        pinch falls 4mm before 0mm stiffness 1000N/mm for 1s
        pinch leans 30mm before 30deg at 300mm 20mm 0mm stiffness 100N/mm
        expect pinch falls ..1500N to 1s
    }";
    let m = written("window", source);
    let (moving, _) = moving(&m);
    let s = &m.scenarios[0];
    let acts = moving.acts(&m, s);
    let (falls, leans) = (moving.joints[0], moving.joints[1]);
    let script: String = (0..5000).map(|i| format!("play {} 1 100\npinched {falls}\n", i as f64 * 1e-4)).collect();
    let engine = Engine::with(&moving.bodies, &acts);
    let seen =
        engine.play(&(placed(&moving.start(s).unwrap()) + &script + "play 0.5 25000 100\nangles\npinched " + &leans.to_string() + "\n"));
    let most = seen[..5000].iter().map(|x| x[0]).fold(0.0, f64::max);
    let weight = 2.0 * 9.81;
    let theirs = weight + (weight * weight + 2.0 * 1e6 * weight * 0.05f64).sqrt();
    println!("{most} N, by hand {theirs}");
    assert!((most / theirs - 1.0).abs() < 0.01, "{most} {theirs}");
    // Between 30 mm before 30 degrees and there it stands, and what it presses with is its weight by the levers.
    let angle = seen[5000][leans];
    let touches = 30f64.to_radians() - 2.0 * (0.015f64 / (0.3f64.powi(2) + 0.0f64).sqrt()).asin();
    assert!((angle - touches).abs() < 1e-3, "{angle} {touches}");
    let theirs = 9.81 * 0.2 * angle.cos() / 0.3;
    assert!((seen[5001][0] / theirs - 1.0).abs() < 1e-3, "{:?} {theirs}", seen[5001]);
}

/// What reaches the joint is what the motor gives less the losses of the gear; friction of the joint comes after it.
#[test]
fn a_drive_turns_its_joint() {
    let mut m = compiled(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever"));
    let backlash = 0.2f64.to_radians();
    let j = &mut m.joints[0];
    (j.range, j.damping) = (nihilo_ir::Range::new(f64::NEG_INFINITY, f64::INFINITY), 1.0);
    j.drive = Some(Drive {
        unit: 0,
        part: 0,
        pin: 0,
        ratio: -15.0,
        zero: 0.0,
        efficiency: 0.85,
        stiffness: Some(500.0),
        backlash,
        over: Vec::new(),
    });
    let slow = |moving: &Moving| {
        let mut b = moving.bodies.clone();
        b.gravity = [0.0; 3];
        let link = moving.joints[0];
        let seen = Engine::new(&b).play(&format!("motor {link} -0.1\nstep 3000 1e-3\nlink {link}\n"));
        // angle, speed, rotor's angle and speed, stop, friction, torque of the gear on the joint
        assert!((seen[0][6] - 1.5 * 0.85).abs() < 1e-3, "{seen:?}");
        assert!((seen[0][1] - (1.5 * 0.85 - 0.02)).abs() < 1e-3, "{seen:?}");
        seen[0][2] - seen[0][0]
    };

    // Nobody knows the rotor: a small one stands in for it until the model of the motor speaks, and a word about it.
    let (unknown, said) = moving(&m);
    assert!(
        said.0.len() == 1 && said.0[0].code == "B009" && said.0[0].message.contains("a hundredth of what hangs on the joint"),
        "{said:?}"
    );
    let joint = |moving: &Moving| moving.bodies.links[moving.joints[0]].joint.axis().unwrap().clone();
    assert!(joint(&unknown).range.is_none() && unknown.bodies.check().0.is_empty());
    assert!((slow(&unknown) - backlash / 2.0 - 1.275 / 500.0).abs() < 1e-5);
    let light = joint(&unknown).motor.unwrap().rotor * 225.0;
    let felt = unknown.bodies.felt(&unknown.bodies.at_start())[unknown.joints[0]];
    assert!((light / (felt - light) - 0.01).abs() < 1e-9, "{light} of {felt}");

    // The part says it.
    assert_eq!(rotor(&m, m.joints[0].drive.as_ref().unwrap()), None);
    let inertia = nihilo_ir::Quantity { value: 2e-5, unit: nihilo_ir::Unit::One };
    m.designs[0].parts[0].params.insert("inertia".into(), inertia);
    assert_eq!(rotor(&m, m.joints[0].drive.as_ref().unwrap()), Some(2e-5));
    let (soft, said) = Moving::new(&m, |d| rotor(&m, d));
    assert!(said.0.is_empty() && soft.bodies.check().0.is_empty(), "{said:?}");
    let gear = joint(&soft).motor.unwrap().gear.unwrap();
    assert_eq!((gear.stiffness, gear.backlash), (500.0, backlash));
    // Ahead by half the play and by what the teeth give way.
    assert!((slow(&soft) - backlash / 2.0 - 1.275 / 500.0).abs() < 1e-5);

    // With play, and nobody says that it gives way: as good as stiff.
    m.joints[0].drive.as_mut().unwrap().stiffness = None;
    let (play, _) = Moving::new(&m, |_| Some(2e-5));
    let more = slow(&play) - backlash / 2.0;
    assert!(more > 0.0 && more < 1e-3, "{more}");
}

/// What a file for others says of a motor: 0.02 Nm and 1e-4 Nm s/rad at the shaft are 0.08 and 0.0016 behind 4:1, and 0.75 Nm at the
/// joint are 0.1875 at the shaft. A motor that turns its joint without a gear is written like any other.
#[test]
fn a_file_has_the_motors() {
    for (ratio, dry, viscous, most) in [(1.0, "0.02", "0.0001", "0.75"), (-4.0, "0.08", "0.0016", "0.1875")] {
        let mut m = compiled(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever"));
        let j = &mut m.joints[0];
        (j.friction, j.damping, j.max_torque) = (0.0, 0.0, Some(0.75));
        j.drive =
            Some(Drive { unit: 0, part: 0, pin: 0, ratio, zero: 0.0, efficiency: 1.0, stiffness: None, backlash: 0.0, over: Vec::new() });
        let (moving, _) = Moving::new(&m, |_| Some(1e-5));
        let (_, said) = moving.alone(&m);
        assert!(said.0.len() == 1 && said.0[0].code == "B004" && said.0[0].message.contains("no package says what brakes"), "{said:?}");
        let number = |value| nihilo_ir::Quantity { value, unit: nihilo_ir::Unit::One };
        m.designs[0].parts[0].params.insert("drag".into(), number(0.02));
        m.designs[0].parts[0].params.insert("drag-speed".into(), number(1e-4));
        let (bodies, said) = moving.alone(&m);
        assert!(said.0.is_empty(), "{said:?}");
        let xml = nihilo_motion::mjcf::write(&bodies).0;
        let gear = if ratio == 1.0 { String::new() } else { format!(" gear=\"{ratio}\"") };
        for word in [
            format!("damping=\"{viscous}\" frictionloss=\"{dry}\""),
            format!("<motor name=\"pivot\" joint=\"pivot\"{gear} ctrlrange=\"-{most} {most}\"/>"),
        ] {
            assert!(xml.contains(&word), "{word}\n{xml}");
        }
        let words = format!("<dynamics damping=\"{viscous}\" friction=\"{dry}\"/>");
        assert!(nihilo_motion::urdf::write(&bodies).0.contains(&words), "{words}");
    }
}

/// The gear motor with brushes says what its rotor weighs before the gear: at the shaft that is the square of the ratio more.
#[test]
fn a_rotor_before_its_gear() {
    let mut m = compiled(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever"));
    let drive =
        Drive { unit: 0, part: 0, pin: 0, ratio: 1.0, zero: 0.0, efficiency: 1.0, stiffness: None, backlash: 0.0, over: Vec::new() };
    let number = |value| nihilo_ir::Quantity { value, unit: nihilo_ir::Unit::One };
    assert_eq!(rotor(&m, &drive), None);
    m.designs[0].parts[0].params.insert("rotor".into(), number(5e-6));
    assert_eq!(rotor(&m, &drive), Some(5e-6));
    m.designs[0].parts[0].params.insert("gear".into(), number(50.0));
    assert!((rotor(&m, &drive).unwrap() - 0.0125).abs() < 1e-12);
    m.designs[0].parts[0].params.insert("inertia".into(), number(0.02));
    assert_eq!(rotor(&m, &drive), Some(0.02));
}

/// Joints of a machine in the order of its source, links of the film in that of the bodies.
#[test]
fn a_film_of_a_machine() {
    let mut m = written("film", TWO);
    m.joints[2].drive =
        Some(Drive { unit: 0, part: 0, pin: 0, ratio: 5.0, zero: 0.0, efficiency: 1.0, stiffness: None, backlash: 0.0, over: Vec::new() });
    m.joints[2].max_torque = Some(3.0);
    // Without units nobody can be asked for the name of the motor.
    let (moving, _) = Moving::new(&m, |_| Some(1e-5));
    let at = |i: usize| i as f64 * 0.01;
    let run = |f: &dyn Fn(f64) -> f64| (0..=100).map(|i| f(at(i))).collect::<Vec<f64>>();
    let angles = [run(&|t| t), run(&|t| 0.1 * t), run(&|t| (3.0 * t).sin())];
    let film = moving.film(&m, 0.01, &angles, &[run(&|t| t), run(&|t| t), run(&|t| 2.0 * t)], &[], &[]);
    // Only the shoulder has a drive.
    assert_eq!(film.curves.len(), 1);
    assert!((film.curves[0].at(50.0) - 1.0).abs() < 0.01);
    let mut there = vec![0.0; 4];
    (0..3).for_each(|j| there[moving.joints[j]] = angles[j][70]);
    let (shown, real) = (film.poses(0.7), moving.bodies.poses(&there));
    let off = shown.iter().zip(&real).flat_map(|(s, r)| (0..3).map(|i| (s.at[i] - r.at[i]).abs())).fold(0.0, f64::max);
    assert!(off < 1e-3, "{off}");
}
