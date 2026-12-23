//! Single instructions, carried out from RAM: all 2-byte encodings and many
//! 4-byte words, legal or not. The firmware `torture.c` tries them, on QEMU's
//! machine `virt` and on ours.

mod cpu;

use cpu::{firmware_for, limited, referee, simulator_for, virt};
use std::process::Command;

fn torture(isa: &str, trials: u32, seconds: u64) {
    let Some(qemu) = referee(&["qemu-system-riscv32"]) else { return };
    // `SHOW=0x4800` prints the trials with these words one by one.
    let mut flags = vec!["-O2".to_string(), format!("-DTRIALS={trials}")];
    flags.extend(std::env::var("SHOW").map(|from| format!("-DSHOW={from}")));
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let f = firmware_for(&virt(isa), &flags, &[("torture.c", include_str!("cpu/torture.c"))]);
    let off = "a f d h s u zba zbb zbc zbs zawrs zfa zicbom zicboz sstc svadu";
    let mut kind = "rv32".to_string();
    kind.extend(off.split(' ').map(|e| format!(",{e}=false")));
    let has = |e: char| isa.contains(e);
    kind += &format!(",c={},m={},e={},i={}", has('c'), has('m'), has('e'), has('i'));
    let machine = "-M virt -bios none -nographic -monitor none -serial stdio -kernel";
    let theirs = limited(Command::new(qemu).args(["-cpu", &kind]).args(machine.split(' ')).arg(&f.elf), seconds);
    assert!(theirs.status.success(), "{isa}: {} {}", theirs.status, String::from_utf8_lossy(&theirs.stderr));
    let ours = limited(Command::new(simulator_for(&virt(isa), &f, &[])).args(["--end", "1000000000"]), seconds);
    let said = String::from_utf8_lossy(&ours.stderr);
    assert!(said.starts_with("code 0 "), "{isa}: {said}");
    let lines = |out: &[u8]| String::from_utf8_lossy(out).lines().map(|l| l.trim_end().to_string()).collect::<Vec<_>>();
    let (theirs, ours) = (lines(&theirs.stdout), lines(&ours.stdout));
    let differ: Vec<String> = theirs.iter().zip(&ours).filter(|(a, b)| a != b).map(|(a, b)| format!("{a} by QEMU, {b} by us")).collect();
    assert!(differ.is_empty() && theirs.len() == ours.len(), "{isa}: {} of {} lines: {differ:#?}", differ.len(), theirs.len());
    println!("{isa}: {} groups agree, {}", ours.len(), said.trim());
}

#[test]
fn single_instructions() {
    for isa in ["rv32ec", "rv32imc", "rv32i"] {
        torture(isa, 5_000, 60);
    }
}

/// `ISAS="rv32i rv32im"` takes some of them.
#[test]
#[ignore = "takes a long time"]
fn campaign() {
    let all = "rv32ec rv32imc rv32emc rv32ic rv32i rv32im rv32e rv32em";
    for isa in std::env::var("ISAS").unwrap_or(all.into()).split(' ') {
        torture(isa, 1_000_000, 900);
    }
}
