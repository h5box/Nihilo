//! The hub of `examples/arm6`: three joints on CAN, with the firmware of a joint and the motor of
//! `joint/bench.c`, and three simulated servos STS3215 on their wire, driven by lines of text.

use nihilo_lang::Found;
use nihilo_motion::machine::Moving;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key, hash};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const FILES: &[(&str, &str)] = &[
    ("firmware/foc/foc.h", include_str!("../../../registry/firmware/foc/foc.h")),
    ("firmware/foc/foc.c", include_str!("../../../registry/firmware/foc/foc.c")),
    ("firmware/foc/joint.h", include_str!("../../../registry/firmware/foc/joint.h")),
    ("firmware/foc/joint.c", include_str!("../../../registry/firmware/foc/joint.c")),
    ("firmware/joint-can/joint_can.h", include_str!("../../../registry/firmware/joint-can/joint_can.h")),
    ("firmware/joint-can/joint_can.c", include_str!("../../../registry/firmware/joint-can/joint_can.c")),
    ("firmware/joint-can/joint_node.h", include_str!("../../../registry/firmware/joint-can/joint_node.h")),
    ("firmware/joint-can/joint_node.c", include_str!("../../../registry/firmware/joint-can/joint_node.c")),
    ("firmware/motion/motion.h", include_str!("../../../registry/firmware/motion/motion.h")),
    ("firmware/motion/motion.c", include_str!("../../../registry/firmware/motion/motion.c")),
    ("firmware/arm-weight/arm_weight.h", include_str!("../../../registry/firmware/arm-weight/arm_weight.h")),
    ("firmware/arm-weight/arm_weight.c", include_str!("../../../registry/firmware/arm-weight/arm_weight.c")),
    ("firmware/joint-group/joint_group.h", include_str!("../../../registry/firmware/joint-group/joint_group.h")),
    ("firmware/joint-group/joint_group.c", include_str!("../../../registry/firmware/joint-group/joint_group.c")),
    ("firmware/sts-servo/sts_servo.h", include_str!("../../../registry/firmware/sts-servo/sts_servo.h")),
    ("firmware/sts-servo/sts_servo.c", include_str!("../../../registry/firmware/sts-servo/sts_servo.c")),
    ("sts.h", include_str!("../../../registry/servo/sts3215/sts.h")),
    ("motor.h", include_str!("../../../registry/servo/sts3215/motor.h")),
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("bench.h", include_str!("joint/bench.h")),
    ("bench.c", include_str!("joint/bench.c")),
    ("hub/hub.h", include_str!("../../../examples/arm6/hub/fw/hub.h")),
    ("hub/hub.c", include_str!("../../../examples/arm6/hub/fw/hub.c")),
    ("hub/rail.h", include_str!("../../../examples/arm6/hub/fw/rail.h")),
    ("hub/rail.c", include_str!("../../../examples/arm6/hub/fw/rail.c")),
    ("arm.c", include_str!("group/hub.c")),
];
const PLACES: [&str; 8] = [
    "",
    "hub",
    "firmware/foc",
    "firmware/joint-can",
    "firmware/motion",
    "firmware/joint-group",
    "firmware/sts-servo",
    "firmware/arm-weight",
];

fn cc() -> Cc {
    Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("hub")).unwrap()
}

fn includes(dir: &Path) -> impl Iterator<Item = String> {
    PLACES.iter().map(|d| format!("-I{}", dir.join(d).display()))
}

fn sources(dir: &Path) -> impl Iterator<Item = PathBuf> {
    FILES.iter().filter(|(name, _)| name.ends_with(".c")).map(|(name, _)| dir.join(name))
}

fn program() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let cc = cc();
        let dir = cc.directory(FILES.iter().copied()).unwrap();
        let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).chain(includes(&dir)).collect();
        let units: Vec<_> = sources(&dir).map(|f| (f, flags.clone())).collect();
        let built = cc.objects(&units, Key::Path).unwrap();
        for b in &built {
            assert!(b.warnings.0.is_empty(), "{:?}", b.warnings);
        }
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        cc.link(&objects, &["-lm"], "exe").unwrap()
    })
}

fn succeed(program: &Path, test: Option<&str>) -> String {
    let out = Command::new(program).args(test).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    println!("{said}");
    assert!(out.status.success(), "{test:?}: {}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
    said
}

macro_rules! tests {
    ($($name:ident $test:literal)*) => {
        $(#[test] fn $name() { succeed(program(), Some($test)); })*
        const NAMES: &[&str] = &[$($test),*];
    };
}

tests! {
    all_six_arrive_together "moves-all"
    a_servo_that_is_cut_off_stops_all "servo-cut"
    a_joint_that_is_cut_off_stops_all "joint-cut"
    what_is_held_stops_all "blocked"
    the_emergency_stop_is_remembered "stop"
    without_a_computer_it_rests "nobody-writes"
    lines_that_make_no_sense_are_refused "lines"
    a_short_behind_the_switch_is_not_tried_again_by_itself "short"
    a_short_at_the_servos_takes_their_converter_alone "servos-short"
    a_switch_that_does_not_open_is_told_and_never_closed "stuck"
    without_a_monitor_it_does_not_close "unmeasured"
    what_lets_go_of_a_joint_lets_no_spring_go "let-go"
    the_elbow_presses_little "elbow"
    one_joint_starts_alone_and_the_button_is_named_in_any_state "one-alone"
    a_weight_is_not_a_hand "weight"
    a_joint_is_calibrated_through_the_hub "calibrates"
    what_held_a_joint_early_is_forgotten "early"
    who_stands_across_two_joints_is_not_pressed "two-in-the-way"
    a_load_that_is_taken_away_sends_no_joint_anywhere "load-changes"
    what_is_pushed_away_after_a_stop_stays_there "let-go-of"
    whoever_shoves_the_arm_off_does_not_get_it_back "shoved"
    a_steady_load_is_not_in_the_way "carries"
    who_is_in_the_way_at_the_start_does_not_bear_what_moved_it "at-the-start"
    what_bears_the_arm_does_not_sink_after_a_stop "does-not-sink"
    the_shoulder_stands_where_it_was_sent "stands-right"
    what_has_stopped_does_not_creep_down "stopped-under-weight"
    a_finger_at_the_wrist_is_noticed "finger"
    three_servos_from_the_factory_get_their_numbers "number-servos"
    the_first_way_is_a_slow_one "slowly"
    clear_lets_no_arm_fall "clear-holds"
}

/// The links stand twice, in the source of the machine and in the firmware.
#[test]
fn the_hub_knows_what_the_arm_weighs() {
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm6");
    let Ok(Found::Machine(project)) = Found::load(&at) else { panic!("examples/arm6 is a machine") };
    let m = nihilo_lang::compile_machine(&project).machine.unwrap();
    let (moving, _) = Moving::new(&m, |_| None);
    let poses = [[0.0; 6], [0.0, 1.57, 0.0, 0.0, 0.0, 0.0], [2.0, 0.7, -1.1, 0.8, -0.9, 2.2], [-1.0, -1.6, 1.3, -1.5, 1.2, -0.4]];
    for pose in poses {
        let mut angles = vec![0.0; moving.bodies.links.len()];
        moving.joints.iter().zip(pose).for_each(|(&link, a)| angles[link] = a);
        let holds = moving.bodies.holding(&angles);
        let words: Vec<String> = pose.iter().map(f64::to_string).collect();
        let out = Command::new(program()).arg("weigh").args(&words).output().unwrap();
        let said: Vec<f64> = String::from_utf8(out.stdout).unwrap().lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!(said.len(), 6);
        for (joint, (&link, said)) in moving.joints.iter().zip(said).enumerate() {
            assert!((holds[link] - said).abs() < 0.005, "joint {}, {pose:?}: {} and {said} Nm", joint + 1, holds[link]);
        }
    }
}

/// Once more in one go, with the sanitizers of gcc.
#[test]
fn every_test_is_run_and_nothing_is_undefined() {
    if Command::new("gcc").arg("--version").output().is_err() {
        println!("no gcc here: nothing was checked for undefined behaviour");
        return;
    }
    let dir = cc().directory(FILES.iter().copied()).unwrap();
    let flags = ["-std=gnu11", "-O1", "-g", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function", "-fno-sanitize-recover=all"];
    let exe = dir.with_file_name(format!("{}.checked", hash([dir.as_os_str().as_encoded_bytes()])));
    let mut gcc = Command::new("gcc");
    gcc.args(flags).arg("-fsanitize=address,undefined,float-cast-overflow,float-divide-by-zero");
    let out = gcc.args(includes(&dir)).args(sources(&dir)).arg("-o").arg(&exe).arg("-lm").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let said = succeed(&exe, None);
    assert_eq!(said.lines().filter_map(|l| l.strip_prefix("-- ")).collect::<Vec<_>>(), NAMES);
}

/// Without a heap, and without anything but `memcpy` and the like of the C library.
#[test]
fn it_builds_for_the_chip() {
    let cc = cc();
    let dir = cc.directory(FILES.iter().copied()).unwrap();
    let mut flags: Vec<String> = "--target=thumbv7em-none-eabihf -mcpu=cortex-m4 -mfloat-abi=hard -mfpu=fpv4-sp-d16 \
                                  -std=c11 -Os -ffreestanding -Wall -Wextra -Wdouble-promotion -Werror"
        .split_whitespace()
        .map(str::to_string)
        .collect();
    flags.extend(includes(&dir));
    let listing = cc.listing(&dir.join("hub/hub.c"), &flags, Key::Path).unwrap();
    let text = std::fs::read_to_string(&listing.path).unwrap();
    let known = ["@llvm.", "@joint_", "@board_", "@servo_", "@rail_", "@arm_"];
    let outside: Vec<&str> = text.lines().filter(|l| l.starts_with("declare ") && !known.iter().any(|k| l.contains(k))).collect();
    assert!(outside.is_empty(), "{outside:?}");
}
