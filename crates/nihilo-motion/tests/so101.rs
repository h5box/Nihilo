//! The arm that `registry/world/so101` hangs on six servos is the one of `models/so101.xml`.

use nihilo_motion::{SO101, machine, mjcf};
use std::path::Path;

/// Friction, damping and inertia of the rotor belong to the servo, which brings its own.
#[test]
fn the_table_in_the_package_is_that_of_the_model() {
    let (bodies, _) = mjcf::read("so101.xml", SO101);
    let mut bodies = bodies.unwrap();
    for axis in bodies.links.iter_mut().filter_map(|l| l.joint.axis_mut()) {
        (axis.damping, axis.friction) = (0.0, 0.0);
        let motor = axis.motor.as_mut().unwrap();
        (motor.ratio, motor.rotor, motor.servo) = (1.0, 0.0, None);
    }
    let names: Vec<&str> = bodies.axes().map(|(_, a)| a.name.as_str()).collect();
    assert_eq!(names, ["shoulder_pan", "shoulder_lift", "elbow_flex", "wrist_flex", "wrist_roll", "gripper"]);
    let head = "/* The arm SO-101 of The Robot Studio, made from crates/nihilo-motion/models/so101.xml, which\n * comes from robotstudio_so101/so101.xml of the MuJoCo Menagerie, https://github.com/google-deepmind/mujoco_menagerie,\n * commit 0b8773ab17a2472e819ac366cd9f73d4df352435. Apache License 2.0, see LICENSE beside this file. Changed for\n * Nihilo: masses, joints and limits written as a table; no shapes; friction and rotors belong to the servos.\n * Do not edit: NIHILO_WRITE=1 cargo test -p nihilo-motion --test so101 */\n/* clang-format off */\n";
    let joints: Vec<String> = bodies.axes().map(|(link, _)| link.to_string()).collect();
    let joints = format!("\n/* The links that turn. */\nstatic const int JOINT[] = {{{}}};\n", joints.join(", "));
    // Between the fingers, for what the arm holds.
    let grip = bodies.frames.iter().find(|f| f.name == "gripperframe").unwrap();
    let [x, y, z] = grip.pose.at;
    let hand = format!("\nenum {{ GRIP_LINK = {} }};\nstatic const double GRIP_AT[3] = {{{x:e}, {y:e}, {z:e}}};\n", grip.link.unwrap());
    let table = bodies.table("machine").replace("\nconst nh_machine", "\nstatic const nh_machine");
    let table = format!("{head}{table}{joints}{hand}");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/world/so101/arm.h");
    if std::env::var_os("NIHILO_WRITE").is_some() {
        std::fs::write(&path, &table).unwrap();
    }
    assert!(std::fs::read_to_string(&path).unwrap() == table, "{} is older than the model", path.display());
}

/// `examples/so101` has the links and joints of the model, as a source says them: with all of them anywhere in their ranges its links are where the model has them,
/// and each joint moves as much.
#[test]
fn the_machine_of_the_example_is_that_of_the_model() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/so101");
    let Ok(nihilo_lang::Found::Machine(project)) = nihilo_lang::Found::load(&dir) else { panic!("no machine in {}", dir.display()) };
    let c = nihilo_lang::compile_machine(&project);
    let m = c.machine.unwrap_or_else(|| {
        let wrong = |d: &nihilo_ir::Diags| d.0.iter().filter(|d| d.severity == nihilo_ir::Severity::Error).cloned().collect::<Vec<_>>();
        panic!("{:#?}\n{:#?}", wrong(&c.diags), c.devices.iter().map(|d| wrong(&d.compiled.diags)).collect::<Vec<_>>())
    });
    let (ours, _) = machine::Moving::new(&m, |_| Some(0.0));
    let (ours, theirs) = (ours.bodies, mjcf::read("so101.xml", SO101).0.unwrap());
    let axes = |b: &nihilo_motion::model::Bodies| -> Vec<(String, usize)> { b.axes().map(|(i, a)| (a.name.clone(), i)).collect() };
    let (a, b) = (axes(&ours), axes(&theirs));
    let order: Vec<usize> = a.iter().map(|(name, _)| b.iter().position(|(n, _)| n == name).unwrap()).collect();
    assert_eq!(a.len(), 6);
    for turn in 0..50 {
        // Anywhere in the ranges of the model, each joint on a way of its own.
        let (mut mine, mut angles) = (vec![0.0; ours.links.len()], vec![0.0; theirs.links.len()]);
        for (i, (_, link)) in a.iter().enumerate() {
            let there = b[order[i]].1;
            let (low, high) = theirs.links[there].joint.axis().unwrap().range.unwrap();
            mine[*link] = low + (high - low) * (0.5 + f64::from(turn) * 0.618_034 * (i + 1) as f64).fract();
            angles[there] = mine[*link];
        }
        let (p, q) = (ours.poses(&mine), theirs.poses(&angles));
        let (f, g) = (ours.felt(&mine), theirs.felt(&angles));
        for (i, (name, link)) in a.iter().enumerate() {
            let there = b[order[i]].1;
            let (p, q) = (&p[*link], &q[there]);
            let off = (0..3).map(|k| (p.at[k] - q.at[k]).powi(2)).sum::<f64>().sqrt();
            let turned: f64 = (0..4).map(|k| p.turn.0[k] * q.turn.0[k]).sum::<f64>().abs();
            assert!(off < 5e-6 && turned > 1.0 - 1e-9, "{name} at {angles:?}: {off} m beside its place, {turned}");
            // kg m2, the rotor of the servo left out.
            let rotor = theirs.links[there].joint.axis().unwrap().motor.as_ref().map_or(0.0, |m| m.rotor * m.ratio * m.ratio);
            let (f, g) = (f[*link], g[there] - rotor);
            assert!((f / g - 1.0).abs() < 1e-3, "{name} at {angles:?} moves {f} kg m2 instead of {g}");
        }
    }
}
