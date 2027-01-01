//! The firmware of a brushless joint, `registry/firmware`, on this machine: it closes its loops
//! around the motor of `joint/bench.c`, which shares no code with it.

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
    ("bench.h", include_str!("joint/bench.h")),
    ("bench.c", include_str!("joint/bench.c")),
    ("wire.c", include_str!("joint/wire.c")),
    ("tests.c", include_str!("joint/tests.c")),
];

fn cc() -> Cc {
    Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("joint")).unwrap()
}

/// Where the files find each other's headers.
fn includes(dir: &Path) -> [String; 3] {
    ["", "firmware/foc", "firmware/joint-can"].map(|d| format!("-I{}", dir.join(d).display()))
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
    maths "maths"
    a_step_of_the_current_follows_the_formula "step"
    a_step_beyond_the_supply_does_not_overshoot "large-step"
    torque_at_stall_is_kt_times_current "stall"
    torque_at_speed_is_the_same "speed"
    a_step_at_speed_stays_on_its_axis "step-at-speed"
    calibration_finds_the_motor "calibration"
    calibration_bears_the_contacts_of_relays "calibration-contacts"
    calibration_refuses_what_is_broken "calibration-faults"
    stiffness_and_damping_are_what_they_say "impedance"
    limits_hold "limits"
    a_blocked_rotor_does_not_burn "blocked"
    without_encoder_it_stops "encoder"
    with_a_wrong_angle_it_does_not_run_away "angle"
    braking_does_not_drive_the_supply_up "braking"
    a_weak_supply_does_not_collapse "weak-supply"
    silence_has_the_reaction_that_was_chosen "silence"
    what_can_wait_changes_nothing "rest"
    a_fast_motor_brakes_without_too_much_current "fast-brake"
    a_short_of_the_motor_does_not_pump_the_supply_up "brake-pumps-nothing"
    a_stop_from_full_speed_stays_below_the_limit "full-stop"
    a_supply_that_gives_way_does_not_collapse "supply-gives-way"
    what_does_harm_is_watched_after_a_fault_too "faults-after-a-fault"
    shorts_switch_the_bridge_off "shorts"
    nothing_moves_after_an_emergency_stop "asleep"
    positions_need_a_reference "reference"
    anything_at_any_time "anything"
    the_frames_are_what_the_document_says "wire"
    a_new_board_is_set_up_over_the_bus "node"
    torn_flash_is_not_taken "flash"
    an_encoder_behind_the_gear_tells_where_the_joint_is "output"
    a_calibration_can_be_given_back "restore"
    any_frame_at_any_time "any-frame"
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
    gcc.args(flags).arg(sanitize).args(includes(&dir)).args(sources(&dir)).arg("-o").arg(&exe).arg("-lm");
    let out = gcc.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    for test in ["anything", "calibration-faults", "encoder", "limits", "reference", "flash", "output", "any-frame"] {
        succeed(&exe, test);
    }
}

/// `examples/joint24/fw/main.c` with a chip, a board and a hub played by `joint/host`: what stands
/// between the control and the pins.
fn board24() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        const HOST: &[(&str, &str)] = &[
            ("host/hal_mcu.h", include_str!("joint/host/hal_mcu.h")),
            ("host/board.h", include_str!("joint/host/board.h")),
            ("host/board24.c", include_str!("joint/host/board24.c")),
            ("host/hal.h", include_str!("../fw/hal.h")),
            ("host/hal_can.h", include_str!("../fw/hal_can.h")),
            ("host/hal_motor.h", include_str!("../fw/hal_motor.h")),
            ("host/hal_spi.h", include_str!("../fw/hal_spi.h")),
            ("host/hal_store.h", include_str!("../fw/hal_store.h")),
            ("mt6701_drv.h", include_str!("../../../registry/encoder/magnetic/mt6701_drv.h")),
            ("mt6701_drv.c", include_str!("../../../registry/encoder/magnetic/mt6701_drv.c")),
            ("main.c", include_str!("../../../examples/joint24/fw/main.c")),
        ];
        let cc = cc();
        let dir = cc.directory(FILES.iter().chain(HOST).copied()).unwrap();
        let host = format!("-I{}", dir.join("host").display());
        // The firmware's main() beside that of the test.
        let more = [host, "-D_GNU_SOURCE".into(), "-Dmain=joint24_main".into()];
        let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).chain(includes(&dir)).chain(more).collect();
        let own = |f: &str| f.ends_with(".c") && (f.starts_with("firmware/") || f == "bench.c");
        let mut units: Vec<_> =
            sources(&dir).filter(|f| own(f.strip_prefix(&dir).unwrap().to_str().unwrap())).map(|f| (f, flags.clone())).collect();
        units.push((dir.join("main.c"), flags.clone()));
        units.push((dir.join("mt6701_drv.c"), flags.clone()));
        units.push((dir.join("host/board24.c"), flags[..flags.len() - 1].to_vec()));
        let built = cc.objects(&units, Key::Path).unwrap();
        for b in &built {
            assert!(b.warnings.0.is_empty(), "{:?}", b.warnings);
        }
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        cc.link(&objects, &["-lm"], "exe").unwrap()
    })
}

macro_rules! boards {
    ($($name:ident $test:literal)*) => { $(#[test] fn $name() { succeed(board24(), $test); })* };
}

boards! {
    the_board_is_set_up_over_the_bus "new-board"
    the_board_gives_the_torque_it_says "stall"
    the_stop_line_needs_no_firmware_and_no_second_try "stop-line"
    the_board_does_not_go_on_with_one_way_to_stop "stop-line-stuck"
    a_joint_that_is_off_brakes "brakes-at-rest"
    a_brake_that_is_broken_is_told_before_the_start "broken-brake"
    a_joint_that_falls_instead_of_sinking_does_not_start_again "weak-brake"
    the_board_notices_a_broken_encoder "encoder-wire"
    the_board_reads_the_encoder_behind_the_gear "output-wire"
    a_fault_of_the_gate_driver_ends_with_a_sleep "gate-driver"
    the_board_stops_when_the_hub_is_gone "hub-is-gone"
    the_board_reads_its_thermometers "thermometers"
    the_lamp_of_the_board_tells_its_states_apart "lamp"
    the_lamp_flickers_without_the_bus_of_the_encoder "no-encoder-bus"
    the_lamp_flickers_without_the_bus_of_the_hub "no-hub-bus"
    the_lamp_flickers_without_the_timer_of_the_motor "no-timer"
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
        for (file, _) in FILES.iter().filter(|(f, _)| f.starts_with("firmware/") && f.ends_with(".c")) {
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
                .filter(|l| !["@llvm.", "@foc_", "@joint_"].iter().any(|own| l.contains(own)))
                .collect();
            assert!(outside.is_empty(), "{chip}: {file} calls {outside:?}");
        }
    }
}

/// The same bits on a Cortex-M4F as here, over some hundred thousand periods with a calibration, a
/// move and a cut encoder: so what the other tests show of this machine holds for the chip. The
/// judge is QEMU, which also counts the instructions.
#[test]
fn a_cortex_m4_calculates_the_same() {
    if Command::new("qemu-system-arm").arg("--version").output().is_err() {
        println!("no qemu-system-arm here: nothing was compared with a Cortex-M4");
        return;
    }
    let cc = cc();
    let own = [
        ("chip.c", include_str!("joint/chip.c")),
        ("chip.ld", include_str!("joint/chip.ld")),
        ("builtins.c", include_str!("../fw/builtins.c")),
    ];
    let library = FILES.iter().filter(|(name, _)| name.starts_with("firmware/")).copied();
    let files: Vec<(&str, &str)> = own.into_iter().chain(library).collect();
    let dir = cc.directory(files.iter().copied()).unwrap();
    let units = |also: bool| files.iter().filter(move |(f, _)| f.ends_with(".c") && (also || *f != "builtins.c")).map(|(f, _)| dir.join(f));
    let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
    let build = |exe: &Path, flags: &[&str], also: bool| {
        let mut run = Command::new(&clang);
        run.args(["-std=c11", "-ffp-contract=off", "-Wall", "-Wextra"])
            .args(flags)
            .args(includes(&dir))
            .args(units(also))
            .arg("-o")
            .arg(exe);
        let out = run.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    let here = dir.with_extension("here");
    build(&here, &["-O2"], false);
    let chip = dir.with_extension("elf");
    let script = format!("-Wl,-T,{}", dir.join("chip.ld").display());
    let target = ["--target=thumbv7em-none-eabihf", "-mcpu=cortex-m4", "-mfloat-abi=hard", "-mfpu=fpv4-sp-d16"];
    let bare = ["-Os", "-ffreestanding", "-nostdlib", "-fuse-ld=lld", "-ffunction-sections", "-Wl,--gc-sections", &script];
    build(&chip, &[&target[..], &bare[..]].concat(), true);

    let said = |run: &mut Command| {
        let out = run.stdin(std::process::Stdio::null()).output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let want = said(&mut Command::new(&here));
    let machine = ["-M", "mps2-an386", "-nographic", "-semihosting", "-icount", "shift=0", "-kernel"];
    let got = said(Command::new("timeout").args(["100", "qemu-system-arm"]).args(machine).arg(&chip));
    println!("{got}");
    assert!(want.contains("poles 7\n") && want.contains("fault 5\n"), "{want}");
    let counted = got.strip_prefix(&want).unwrap_or_else(|| panic!("here:\n{want}\nthere:\n{got}"));
    let most = counted.lines().find_map(|l| l.strip_prefix("at most ")).unwrap();
    // hal_motor.h leaves half a period, 4250 cycles at 170 MHz, for this and for reading the encoder.
    let most = u32::from_str_radix(most, 16).unwrap();
    assert!((500..2200).contains(&most), "{most} instructions in the longest period");
}
