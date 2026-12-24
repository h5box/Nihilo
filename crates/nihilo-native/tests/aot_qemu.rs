//! Translated firmware against QEMU: the same image, the same output, and as many
//! cycles as the table in `nh_cpu.h` gives.

mod cpu;

use cpu::{
    C3, INTERPRETED, MIXED, ODD, count, directory, firmware, firmware_for, for_qemu, known, mcu, random, referee, simulator, simulator_for,
};
use nihilo_ir::{McuInfo, MemoryCache};
use nihilo_native::Firmware;
use std::path::Path;
use std::process::{Command, Output};

/// Femtoseconds of a cycle of the made-up chip.
const CYCLE: u128 = 20_833_333;

struct Referees {
    qemu: String,
    objdump: String,
}

fn referees() -> Option<Referees> {
    let qemu = referee(&["qemu-riscv32"])?;
    let objdump = referee(&["llvm-objdump", "llvm-objdump-18", "llvm-objdump-19", "llvm-objdump-20"])?;
    Some(Referees { qemu, objdump })
}

/// The line of numbers of the runner without what depends on the host.
fn numbers(out: &Output) -> String {
    let said = String::from_utf8_lossy(&out.stderr);
    said.split(" runs ").next().unwrap_or_default().to_string()
}

/// Runs an image under QEMU and in all ways we have, and compares what it says,
/// when it says it, and what it takes.
fn compare(who: &Referees, isa: &str, f: &Firmware, dir: &Path, name: &str) {
    compare_on(who, &mcu(isa), f, dir, name);
}
fn compare_on(who: &Referees, mcu: &McuInfo, f: &Firmware, dir: &Path, name: &str) {
    let theirs = Command::new(&who.qemu).arg(for_qemu(&mcu.isa, f)).output().unwrap();
    assert_eq!(theirs.status.code(), Some(42), "{name} under QEMU: {}", String::from_utf8_lossy(&theirs.stderr));
    let log = dir.join(format!("{name}.log"));
    // What goes through a cache depends on where the loads lead, and a division on its divisor.
    let what = if mcu.cache.is_some() || mcu.cycles.is_some() { "exec,nochain,cpu" } else { "exec,nochain" };
    let traced = Command::new(&who.qemu).args(["-one-insn-per-tb", "-d", what, "-D"]).arg(&log).arg(for_qemu(&mcu.isa, f)).output();
    assert_eq!(traced.unwrap().status.code(), Some(42));
    let trace = count::trace(&std::fs::read_to_string(&log).unwrap());
    let _ = std::fs::remove_file(&log);
    let listing = count::listing(&who.objdump, &f.elf);

    let mut before = String::new();
    for (how, define) in [("translated", "NH_AS_USUAL"), ("interpreted", INTERPRETED), ("mixed", MIXED)] {
        let exe = simulator_for(mcu, f, &[define]);
        // Of the flash, and for a line of the cache.
        for (wait, fill) in [(1, 20), (0, 16), (3, 0)] {
            let events = dir.join(format!("{name}.trace"));
            let ours = Command::new(&exe)
                .args(["--wait", &wait.to_string(), "--fill", &fill.to_string(), "--trace"])
                .arg(&events)
                .output()
                .unwrap();
            assert!(numbers(&ours).starts_with("code 42 "), "{name} {how}: {}", String::from_utf8_lossy(&ours.stderr));
            assert!(ours.stdout == theirs.stdout, "{name} {how}: output differs");
            let text = std::fs::read_to_string(&events).unwrap();
            let times: Vec<u128> =
                text.lines().filter(|l| l.contains(" call ")).map(|l| l.split(' ').next().unwrap().parse().unwrap()).collect();
            let caches = mcu.cache.map(|all| count::Caches { all, data: mcu.data_cache, fill });
            let counted = count::cycles(&listing, &trace, wait, caches.as_ref(), &mcu.cycles.unwrap_or_default());
            let counted: Vec<u128> = counted.iter().map(|c| u128::from(*c) * CYCLE / 1000).collect();
            assert!(times == counted, "{name} {how} with {wait} wait states: {times:?} instead of {counted:?}");
            // Calls count as exceptions, not as completed instructions.
            let retired = format!(" retired {} ", trace.len() - counted.len());
            assert!(numbers(&ours).contains(&retired), "{name} {how}: {} instead of{retired}", numbers(&ours));
            if wait == 1 {
                assert!(how == "translated" || numbers(&ours) == before, "{name} {how}: {} instead of {before}", numbers(&ours));
                before = numbers(&ours);
            }
        }
    }
    println!("{name}: {} bytes, {before}", f.image.len());
}

#[test]
fn real_programs() {
    let Some(who) = referees() else { return };
    let dir = directory("aot-real");
    for (isa, optimize) in [("rv32ec", "-Os"), ("rv32imc", "-O2")] {
        let f = firmware(isa, optimize, &[("programs.c", include_str!("cpu/programs.c"))]);
        compare(&who, isa, &f, &dir, &format!("{isa}{optimize}"));
    }
}

/// Long jumps, coroutines, variable arguments, code made at run time, and all that at every level.
#[test]
fn other_programs() {
    let Some(who) = referees() else { return };
    let dir = directory("aot-other");
    for (isa, optimize) in [("rv32ec", "-O0"), ("rv32ec", "-Oz"), ("rv32ec", "-O3"), ("rv32imc", "-O1")] {
        let sources = [("others.c", include_str!("cpu/others.c"))];
        compare(&who, isa, &firmware(isa, optimize, &sources), &dir, &format!("{isa}{optimize}"));
        let f = firmware_for(&mcu(isa), &[optimize, "-DMADE"], &sources);
        let theirs = Command::new(&who.qemu).arg(for_qemu(isa, &f)).output().unwrap();
        assert_eq!(theirs.status.code(), Some(42), "{isa}{optimize}");
        for define in ["NH_AS_USUAL", INTERPRETED, MIXED] {
            let ours = Command::new(simulator(isa, &f, &[define])).output().unwrap();
            assert!(numbers(&ours).starts_with("code 42 "), "{isa}{optimize} {define}: {}", String::from_utf8_lossy(&ours.stderr));
            assert!(ours.stdout == theirs.stdout, "{isa}{optimize} {define}: output differs");
        }
    }
}

#[test]
fn random_programs() {
    let Some(who) = referees() else { return };
    let dir = directory("aot-random");
    for (seed, isa) in [(1, "rv32ec"), (2, "rv32imc")] {
        let f = firmware(isa, "-Os", &[("random.s", &random::program(seed, isa, 8, false))]);
        compare(&who, isa, &f, &dir, &format!("{isa}-{seed}"));
    }
}

/// Cycles for the lines of a cache: those of the STM32G4, one for instructions and one for data, a small
/// one for both with sets, and one that hardly holds a loop, where every place is taken again and again.
#[test]
fn through_a_cache() {
    let Some(who) = referees() else { return };
    let dir = directory("aot-cache");
    let programs = firmware("rv32imc", "-O2", &[("programs.c", include_str!("cpu/programs.c"))]);
    let random = firmware("rv32ec", "-Os", &[("random.s", &random::program(3, "rv32ec", 8, false))]);
    let cache = |bytes, line, ways| Some(MemoryCache { bytes, line, ways, oldest: false });
    let all = [(cache(1024, 32, 32), cache(256, 32, 8)), (cache(512, 16, 2), None), (cache(96, 8, 3), cache(16, 8, 1))];
    let oldest = |c: Option<MemoryCache>| c.map(|c| MemoryCache { oldest: true, ..c });
    let all = all.into_iter().chain([
        (oldest(cache(512, 16, 4)), None),
        (oldest(cache(96, 8, 3)), cache(16, 8, 1)),
        (cache(96, 8, 3), oldest(cache(32, 8, 4))),
    ]);
    for (cache, data_cache) in all {
        for f in [("rv32imc", &programs), ("rv32ec", &random)] {
            let chip = McuInfo { cache, data_cache, ..mcu(f.0) };
            compare_on(&who, &chip, f.1, &dir, &format!("{} through {} bytes", f.0, cache.map_or(0, |c| c.bytes)));
        }
    }
}

/// A core whose package says what it takes: the ESP32-C3, and one where every number is another.
#[test]
fn cycles_of_the_package() {
    let Some(who) = referees() else { return };
    let dir = directory("aot-cycles");
    let programs = firmware("rv32imc", "-O2", &[("programs.c", include_str!("cpu/programs.c"))]);
    let random = firmware("rv32imc", "-Os", &[("random.s", &random::program(5, "rv32imc", 8, false))]);
    let small = firmware("rv32ec", "-Os", &[("random.s", &random::program(6, "rv32ec", 8, false))]);
    let unaligned = firmware("rv32imc", "-O1", &[("unaligned.c", include_str!("cpu/unaligned.c"))]);
    for (what, cycles) in [("c3", C3), ("odd", ODD)] {
        let cache = Some(MemoryCache { bytes: 96, line: 8, ways: 3, oldest: true });
        let through = McuInfo { cycles: Some(cycles), cache, ..mcu("rv32imc") };
        compare_on(&who, &through, &unaligned, &dir, &format!("unaligned-{what}-through a cache"));
        compare_on(&who, &McuInfo { cache: None, ..through }, &unaligned, &dir, &format!("unaligned-{what}"));
        for (name, isa, f) in [("programs", "rv32imc", &programs), ("random", "rv32imc", &random), ("small", "rv32ec", &small)] {
            compare_on(&who, &McuInfo { cycles: Some(cycles), ..mcu(isa) }, f, &dir, &format!("{name}-{what}"));
        }
    }
}

/// Values, branches and addresses that are worked out by the translator.
#[test]
fn what_is_known_ahead_of_time() {
    let Some(who) = referees() else { return };
    for (seed, isa) in [(1, "rv32ec"), (2, "rv32imc")] {
        let f = firmware(isa, "-Os", &[("known.s", &known::known(seed, isa))]);
        let theirs = Command::new(&who.qemu).arg(for_qemu(isa, &f)).output().unwrap();
        assert_eq!(theirs.status.code(), Some(42), "{isa}");
        let ours = Command::new(simulator(isa, &f, &[])).output().unwrap();
        let results = |out: &Output| out.stdout.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect::<Vec<_>>();
        let (theirs, ours) = (results(&theirs), results(&ours));
        let differ: Vec<_> = (0..theirs.len()).filter(|i| ours.get(*i) != Some(&theirs[*i])).collect();
        assert!(
            theirs.len() > 300 && differ.is_empty(),
            "{isa}: {} of {} results differ, first {:?}",
            differ.len(),
            theirs.len(),
            differ.first()
        );
    }
}

/// `SEEDS=100..200 cargo test --test aot_qemu campaign -- --ignored --nocapture`
#[test]
#[ignore = "takes a long time"]
fn campaign() {
    let Some(who) = referees() else { return };
    let dir = directory("aot-campaign");
    let seeds = std::env::var("SEEDS").unwrap_or("0..20".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        let isa = ["rv32ec", "rv32imc", "rv32emc", "rv32i", "rv32im", "rv32e"][seed as usize % 6];
        let f = firmware(isa, "-Os", &[("random.s", &random::program(seed, isa, 8, false))]);
        compare(&who, isa, &f, &dir, &format!("{isa}-{seed}"));
    }
}

#[test]
#[ignore = "takes a long time"]
fn real_programs_in_all_ways() {
    let Some(who) = referees() else { return };
    let dir = directory("aot-real-all");
    for isa in ["rv32ec", "rv32imc", "rv32emc", "rv32i"] {
        for optimize in ["-O0", "-O1", "-Os", "-O2"] {
            let f = firmware(isa, optimize, &[("programs.c", include_str!("cpu/programs.c"))]);
            compare(&who, isa, &f, &dir, &format!("{isa}{optimize}"));
        }
    }
}
