//! Translated firmware against QEMU: the same image, the same output.

mod cpu;

use cpu::{firmware, referee, simulator, under_qemu};
use std::process::Command;

#[test]
fn real_programs() {
    let Some(qemu) = referee(&["qemu-riscv32"]) else { return };
    let text = include_str!("cpu/programs.c");
    for isa in ["rv32ec", "rv32imc", "rv32emc", "rv32i"] {
        for optimize in ["-O0", "-O1", "-Os", "-O2"] {
            let f = firmware(isa, optimize, &[("programs.c", text)]);
            let theirs = under_qemu(&qemu, isa, &f, &[]);
            assert_eq!(theirs.status.code(), Some(42), "{isa} {optimize} under QEMU");
            assert!(theirs.stdout.len() > 1500);
            let mut numbers = Vec::new();
            for define in ["NH_AS_USUAL", "NH_START(f,b)=NH_UNKNOWN"] {
                let ours = Command::new(simulator(isa, &f, &[define])).output().unwrap();
                let said = String::from_utf8_lossy(&ours.stderr);
                assert!(said.starts_with("code 42 "), "{isa} {optimize} {define}: {said}");
                assert!(ours.stdout == theirs.stdout, "{isa} {optimize} {define}: output differs");
                println!("{isa} {optimize} {define}: {} bytes, {}", f.image.len(), said.trim());
                numbers.push(said.split(" runs ").next().unwrap_or_default().to_string());
            }
            assert_eq!(numbers[0], numbers[1], "{isa} {optimize}: translated and interpreted");
        }
    }
}
