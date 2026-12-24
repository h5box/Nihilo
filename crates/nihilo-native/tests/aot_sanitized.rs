//! Translated code, interpreter and the made-up chip under the checks of gcc for
//! memory and undefined behaviour; clang has no runtime for them on every
//! machine.

mod cpu;

use cpu::{INTERPRETED, MIXED, directory, firmware, mcu, random, referee, simulator_for};
use nihilo_ir::McuInfo;
use nihilo_native::{Firmware, HEADERS, aot};
use std::path::{Path, PathBuf};
use std::process::Command;

const FLAGS: &str = "-std=gnu11 -O0 -fno-strict-aliasing -fsanitize=address,undefined -fno-sanitize-recover=all";

/// Only one of the programs writes flash, and the others must not notice.
fn chip(isa: &str) -> McuInfo {
    McuInfo { rewritable: 4096, ..mcu(isa) }
}

fn sanitized(isa: &str, f: &Firmware, dir: &Path, define: Option<&str>) -> PathBuf {
    let translated = aot::translate(f, &chip(isa), "test_chip").unwrap();
    let own = [
        ("chip.h", include_str!("cpu/chip.h")),
        ("chip_registers.h", include_str!("cpu/chip_registers.h")),
        ("chip.c", include_str!("cpu/chip.c")),
        ("runner.c", include_str!("cpu/runner.c")),
    ];
    let translated = translated.iter().map(|(n, t)| (n.as_str(), t.as_str()));
    let files: Vec<(&str, &str)> = [HEADERS, aot::FILES, &own].into_iter().flatten().copied().chain(translated).collect();
    for (name, text) in &files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    // Translated code includes the interpreter itself.
    let units = files.iter().map(|(n, _)| *n).filter(|n| n.ends_with(".c") && *n != "interp.c");
    let exe = dir.join("checked");
    let mut gcc = Command::new("gcc");
    gcc.current_dir(dir).args(FLAGS.split(' ')).args(units).arg("-o").arg(&exe);
    gcc.args(["-DFLASH_BASE=0x10000u", "-DFLASH_SIZE=0x10000u", "-DRAM_BASE=0x20000000u", "-DRAM_SIZE=0x8000u", "-DPAGES=4"]);
    gcc.args(define.map(|d| format!("-D{d}")));
    let out = gcc.output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    exe
}

/// Output, and the line of numbers without the time it took.
fn run(exe: &Path, args: &[&str]) -> (Vec<u8>, String) {
    let out = Command::new(exe).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{args:?}: {said}");
    let last = said.lines().last().unwrap();
    (out.stdout, last.split(" ahead ").next().unwrap().into())
}

#[test]
fn nothing_undefined() {
    if referee(&["gcc"]).is_none() {
        return;
    }
    let dir = directory("sanitized");
    let traps = ("traps.c", include_str!("cpu/traps.c"));
    let (one, two) = (random::program(5, "rv32imc", 10, true), random::program(6, "rv32e", 10, true));
    let cases = [
        ("rv32imc", vec![("random.s", one.as_str()), traps], Some(MIXED)),
        ("rv32e", vec![("random.s", two.as_str()), traps], Some(INTERPRETED)),
        ("rv32ec", vec![("programs.c", include_str!("cpu/programs.c"))], None),
        ("rv32imc", vec![("flashes.c", include_str!("cpu/flashes.c"))], Some(MIXED)),
    ];
    for (isa, sources, define) in cases {
        let f = firmware(isa, "-Os", &sources);
        let usual = simulator_for(&chip(isa), &f, define.as_slice());
        let checked = sanitized(isa, &f, &dir, define);
        for args in [&[][..], &["--cut", "5"], &["--lines", "3"], &["--cut", "8", "--lines", "4", "--wait", "3"]] {
            let expected = run(&usual, args);
            assert!(expected.1.starts_with("code 42 "), "{isa} {}, {args:?}: {}", sources[0].0, expected.1);
            let found = run(&checked, args);
            assert!(found == expected, "{isa} {}, {args:?}: {} instead of {}", sources[0].0, found.1, expected.1);
        }
    }
}
