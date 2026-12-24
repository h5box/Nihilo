//! Translated firmware for Arm cores against QEMU: the same image, the same output, and the same time
//! whether it is translated or interpreted.

mod cpu;

use cpu::{INTERPRETED, MIXED, firmware, for_qemu, referee, simulator};
use nihilo_native::Firmware;
use std::process::{Command, Output};

const CORES: [&str; 2] = ["cortex-m0plus", "cortex-m4"];

/// What QEMU calls the core. It has no Cortex-M0+, whose instructions are those of the M0.
fn known_as(core: &str) -> &str {
    if core == "cortex-m0plus" { "cortex-m0" } else { core }
}

fn numbers(out: &Output) -> String {
    let said = String::from_utf8_lossy(&out.stderr);
    said.split(" runs ").next().unwrap_or_default().to_string()
}

fn compare(core: &str, f: &Firmware, name: &str) {
    let Some(qemu) = referee(&["qemu-arm"]) else { return };
    let theirs = Command::new(qemu).args(["-cpu", known_as(core)]).arg(for_qemu(core, f)).output().unwrap();
    assert_eq!(theirs.status.code(), Some(42), "{name} under QEMU: {}", String::from_utf8_lossy(&theirs.stderr));
    let mut before: Vec<String> = Vec::new();
    for (how, define) in [("translated", "NH_AS_USUAL"), ("interpreted", INTERPRETED), ("mixed", MIXED)] {
        let exe = simulator(core, f, &[define]);
        let mut all = Vec::new();
        for wait in [1, 0, 3] {
            let ours = Command::new(&exe).args(["--wait", &wait.to_string()]).output().unwrap();
            assert!(numbers(&ours).starts_with("code 42 "), "{name} {how}: {}", String::from_utf8_lossy(&ours.stderr));
            assert!(ours.stdout == theirs.stdout, "{name} {how}: output differs");
            all.push(numbers(&ours));
        }
        assert!(before.is_empty() || all == before, "{name} {how}: {all:?} instead of {before:?}");
        before = all;
    }
    println!("{name}: {} bytes, {}", f.image.len(), before[0]);
}

#[test]
fn real_programs() {
    for core in CORES {
        for optimize in ["-Os", "-O2"] {
            let f = firmware(core, optimize, &[("programs.c", include_str!("cpu/programs.c"))]);
            compare(core, &f, &format!("{core}{optimize}"));
        }
    }
}

/// Floating point, code in RAM, and code that the program copies to where nobody expected it.
#[test]
fn a_motor_is_controlled() {
    for (core, optimize) in [("cortex-m0plus", "-Os"), ("cortex-m4", "-O2"), ("cortex-m4", "-Os"), ("cortex-m4", "-O0")] {
        let f = firmware(core, optimize, &[("control.c", include_str!("cpu/control.c"))]);
        compare(core, &f, &format!("control {core}{optimize}"));
    }
}
