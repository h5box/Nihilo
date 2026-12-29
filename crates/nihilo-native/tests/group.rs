//! Several joints as one arm, `registry/firmware/joint-group`: six of the motors of `joint/bench.c`, each
//! with the firmware of its joint, on a bus.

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
    ("firmware/joint-group/joint_group.h", include_str!("../../../registry/firmware/joint-group/joint_group.h")),
    ("firmware/joint-group/joint_group.c", include_str!("../../../registry/firmware/joint-group/joint_group.c")),
    ("firmware/joint-buses/joint_beat.h", include_str!("../../../registry/firmware/joint-buses/joint_beat.h")),
    ("firmware/joint-buses/joint_beat.c", include_str!("../../../registry/firmware/joint-buses/joint_beat.c")),
    ("firmware/joint-buses/joint_buses.h", include_str!("../../../registry/firmware/joint-buses/joint_buses.h")),
    ("firmware/joint-buses/joint_buses.c", include_str!("../../../registry/firmware/joint-buses/joint_buses.c")),
    ("bench.h", include_str!("joint/bench.h")),
    ("bench.c", include_str!("joint/bench.c")),
    ("group.c", include_str!("group/group.c")),
];

fn cc() -> Cc {
    Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("group")).unwrap()
}

/// Where the files find each other's headers.
fn includes(dir: &Path) -> [String; 6] {
    ["", "firmware/foc", "firmware/joint-can", "firmware/motion", "firmware/joint-group", "firmware/joint-buses"]
        .map(|d| format!("-I{}", dir.join(d).display()))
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

fn succeed(program: &Path, test: &str) {
    let out = Command::new(program).arg(test).output().unwrap();
    println!("{}", String::from_utf8_lossy(&out.stdout));
    assert!(out.status.success(), "{test}: {}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
}

macro_rules! tests {
    ($($name:ident $test:literal)*) => {
        $(#[test] fn $name() { succeed(program(), $test); })*
        const NAMES: &[&str] = &[$($test),*];
    };
}

tests! {
    they_arrive_together_within_their_limits "in-step"
    when_one_is_lost_the_others_rest "lost"
    nobody_sets_out_before_all_hold "wakes-late"
    a_short_loss_is_no_matter "hiccup"
    when_one_fails_the_others_rest "failed"
    what_is_held_does_not_press_on "collision"
    without_a_computer_they_rest "computer-gone"
    a_stop_reaches_all_at_once "drop"
    a_joint_that_comes_back_does_not_jump "comes-back"
    servos_on_another_bus_are_part_of_it "with-servos"
    what_makes_no_sense_is_refused "configurations"
    joints_of_several_buses_go_in_step "several-buses"
    a_beat_that_is_lost_is_made_up_for "lost-beats"
    a_held_command_waits_for_its_beat "held"
    two_chips_have_one_time "one-time"
}

#[test]
fn every_test_of_the_program_is_run() {
    let there = include_str!("group/group.c").lines().filter_map(|l| l.strip_prefix("        {\"")?.split('"').next());
    assert_eq!(there.collect::<Vec<_>>(), NAMES);
}

/// With the sanitizers of gcc.
#[test]
fn nothing_is_undefined() {
    if Command::new("gcc").arg("--version").output().is_err() {
        println!("no gcc here: nothing was checked for undefined behaviour");
        return;
    }
    let cc = cc();
    let dir = cc.directory(FILES.iter().copied()).unwrap();
    let flags = ["-std=c11", "-O1", "-g", "-Wall", "-Wextra", "-Werror", "-fno-sanitize-recover=all"];
    let sanitize = "-fsanitize=address,undefined,float-cast-overflow,float-divide-by-zero";
    let exe = dir.with_file_name(format!("{}.checked", hash([dir.as_os_str().as_encoded_bytes()])));
    let mut gcc = Command::new("gcc");
    gcc.args(flags).arg(sanitize).args(includes(&dir)).args(sources(&dir)).arg("-o").arg(&exe).arg("-lm");
    let out = gcc.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    for test in ["in-step", "comes-back", "with-servos", "configurations", "several-buses", "lost-beats", "held", "one-time"] {
        succeed(&exe, test);
    }
}

/// `motion` and `joint-group` need no library beside what every firmware gets, no heap and no variable of
/// their own.
#[test]
fn it_builds_for_chips() {
    let cc = cc();
    let dir = cc.directory(FILES.iter().copied()).unwrap();
    let cortex_m4 = ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfloat-abi=hard", "-mfpu=fpv4-sp-d16"];
    let small = ["--target=riscv32-unknown-elf", "-march=rv32ec_zicsr", "-mabi=ilp32e"];
    for (chip, target) in [("cortex-m4", &cortex_m4[..]), ("rv32ec", &small[..])] {
        for file in [
            "firmware/motion/motion.c",
            "firmware/joint-group/joint_group.c",
            "firmware/joint-buses/joint_beat.c",
            "firmware/joint-buses/joint_buses.c",
        ] {
            // A double or a call of a function of the C library would be a mistake here.
            let more = ["-std=c11", "-Os", "-ffreestanding", "-Wall", "-Wextra", "-Wdouble-promotion", "-Wconversion", "-Werror"];
            let flags: Vec<&str> = target.iter().chain(&more).copied().collect();
            let listing = cc.listing(&dir.join(file), &flags, Key::Path).unwrap();
            let text = std::fs::read_to_string(&listing.path).unwrap();
            let own = |l: &&str| l.starts_with('@') && (l.contains(" global ") && !l.contains(" constant "));
            assert_eq!(text.lines().find(own), None, "{chip}: a variable of its own in {file}");
            let outside: Vec<&str> = text
                .lines()
                .filter_map(|l| l.strip_prefix("declare "))
                .filter(|l| !["@llvm.", "@foc_", "@joint_", "@motion_"].iter().any(|own| l.contains(own)))
                .collect();
            assert!(outside.is_empty(), "{chip}: {file} calls {outside:?}");
        }
    }
}
