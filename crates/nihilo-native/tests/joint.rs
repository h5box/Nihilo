//! The firmware of a brushless joint, `registry/firmware`, on this machine: it closes its loops
//! around the motor of `joint/bench.c`, which shares no code with it.

use nihilo_native::cc::{Cc, HOST_FLAGS, Key, hash};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const FILES: &[(&str, &str)] = &[
    ("foc.h", include_str!("../../../registry/firmware/foc/foc.h")),
    ("foc.c", include_str!("../../../registry/firmware/foc/foc.c")),
    ("joint.h", include_str!("../../../registry/firmware/foc/joint.h")),
    ("joint.c", include_str!("../../../registry/firmware/foc/joint.c")),
    ("bench.h", include_str!("joint/bench.h")),
    ("bench.c", include_str!("joint/bench.c")),
    ("tests.c", include_str!("joint/tests.c")),
];

/// What runs on the chip.
const FIRMWARE: &[&str] = &["foc.c", "joint.c"];

fn cc() -> Cc {
    Cc::new(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("joint")).unwrap()
}

fn sources(dir: &Path) -> impl Iterator<Item = PathBuf> {
    FILES.iter().filter(|(name, _)| name.ends_with(".c")).map(|(name, _)| dir.join(name))
}

fn program() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let cc = cc();
        let dir = cc.directory(FILES.iter().copied()).unwrap();
        let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).chain([format!("-I{}", dir.display())]).collect();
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
    maths "maths"
    a_step_of_the_current_follows_the_formula "step"
    a_step_beyond_the_supply_does_not_overshoot "large-step"
    torque_at_stall_is_kt_times_current "stall"
    torque_at_speed_is_the_same "speed"
    a_step_at_speed_stays_on_its_axis "step-at-speed"
    calibration_finds_the_motor "calibration"
    calibration_refuses_what_is_broken "calibration-faults"
    stiffness_and_damping_are_what_they_say "impedance"
    limits_hold "limits"
    a_blocked_rotor_does_not_burn "blocked"
    without_encoder_it_stops "encoder"
    with_a_wrong_angle_it_does_not_run_away "angle"
    braking_does_not_drive_the_supply_up "braking"
    a_weak_supply_does_not_collapse "weak-supply"
    silence_has_the_reaction_that_was_chosen "silence"
    a_fast_motor_brakes_without_too_much_current "fast-brake"
    shorts_switch_the_bridge_off "shorts"
    positions_need_a_reference "reference"
    anything_at_any_time "anything"
}

#[test]
fn every_test_of_the_program_is_run() {
    let there = include_str!("joint/tests.c").lines().filter_map(|l| l.strip_prefix("        {\"")?.split('"').next());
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
    gcc.args(flags).arg(sanitize).arg("-I").arg(&dir).args(sources(&dir)).arg("-o").arg(&exe).arg("-lm");
    let out = gcc.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    for test in ["anything", "calibration-faults", "encoder", "limits", "reference"] {
        succeed(&exe, test);
    }
}

/// The firmware needs no library beside what every firmware gets, no heap and no variable of
/// its own, on a processor with a unit for `float` as on one without.
#[test]
fn it_builds_for_chips() {
    let cc = cc();
    let dir = cc.directory(FILES.iter().copied()).unwrap();
    let cortex_m4 = ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfloat-abi=hard", "-mfpu=fpv4-sp-d16"];
    let small = ["--target=riscv32-unknown-elf", "-march=rv32ec_zicsr", "-mabi=ilp32e"];
    for (chip, target) in [("cortex-m4", &cortex_m4[..]), ("rv32ec", &small[..])] {
        for file in FIRMWARE {
            // A double or a call of a function of the C library would be a mistake here.
            let more = ["-std=c11", "-Os", "-ffreestanding", "-Wall", "-Wextra", "-Wdouble-promotion", "-Wconversion", "-Werror"];
            let flags: Vec<&str> = target.iter().chain(&more).copied().collect();
            let listing = cc.listing(&dir.join(file), &flags, Key::Path).unwrap();
            let text = std::fs::read_to_string(&listing.path).unwrap();
            let own = |l: &&str| l.starts_with('@') && (l.contains(" global ") && !l.contains(" constant "));
            assert_eq!(text.lines().find(own), None, "{chip}: a variable of its own in {file}");
            let outside: Vec<&str> =
                text.lines().filter_map(|l| l.strip_prefix("declare ")).filter(|l| !l.contains("@llvm.") && !l.contains("@foc_")).collect();
            assert!(outside.is_empty(), "{chip}: {file} calls {outside:?}");
        }
    }
}
