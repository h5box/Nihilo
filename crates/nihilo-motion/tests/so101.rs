//! The arm that `registry/world/so101` hangs on six servos is the one of `models/so101.xml`.

use nihilo_motion::{SO101, mjcf};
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
