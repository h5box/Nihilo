//! Translated firmware for Arm cores against QEMU: the same image, the same output, and the same time
//! whether it is translated or interpreted.

mod cpu;

use cpu::{INTERPRETED, MIXED, firmware, firmware_for, for_qemu, mcu, referee, simulator, simulator_for};
use nihilo_ir::{McuInfo, MemoryCache, MemoryRange, MemoryWindow};
use nihilo_native::elf::Elf;
use nihilo_native::{Firmware, aot};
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

/// Of a finished image nobody says what the program copies to RAM. That is found all the same, and does what it did. GCC keeps
/// the addresses for it among the constants of these cores. Clang puts them into two instructions of the M4 unless it is told not to.
#[test]
fn a_finished_image_has_its_code_in_ram_too() {
    for core in ["cortex-m0plus", "cortex-m4"] {
        let mcu = mcu(core);
        let more: &[&str] = if core == "cortex-m4" { &["-Os", "-mno-movt"] } else { &["-Os"] };
        let linked = firmware_for(&mcu, more, &[("control.c", include_str!("cpu/control.c"))]);
        let wrapped = Elf::wrap(&linked.image, mcu.flash_base, &*aot::instruction_set(&mcu).unwrap());
        let elf = cpu::cc().directory([("firmware.elf", wrapped)]).unwrap().join("firmware.elf");
        let finished = Firmware::read(&elf, &mcu).unwrap();
        assert_eq!(finished.image, linked.image);
        // Instructions that are looked for in RAM.
        let in_ram = |f: &Firmware| {
            let all = aot::translate(f, &mcu, "chip").unwrap();
            let count = |(_, text): &(String, String)| text.matches("NH_COPIED(").count();
            all.iter().map(count).sum::<usize>()
        };
        let (known, found) = (in_ram(&linked), in_ram(&finished));
        println!("{core}: {found} blocks in RAM for {known}");
        assert!(known > 0 && found >= known, "{core}: {found} for {known}");
        let run = |f: &Firmware| Command::new(simulator(core, f, &["NH_AS_USUAL"])).output().unwrap();
        let (one, other) = (run(&linked), run(&finished));
        assert!(numbers(&one).starts_with("code 42 "), "{}", String::from_utf8_lossy(&one.stderr));
        assert!(one.stdout == other.stdout && numbers(&one) == numbers(&other), "{core}: {} {}", numbers(&one), numbers(&other));
    }
}

/// Memory that is seen twice: code and data at the second address of the RAM, constants at that of the
/// flash. The model of the chip knows nothing of these addresses and would complain if it was asked.
#[test]
fn through_windows() {
    for core in ["cortex-m4", "rv32imc"] {
        let source = [("control.c", include_str!("cpu/control.c"))];
        let as_usual = firmware(core, "-O2", &source);
        let whole = mcu(core);
        let window = |base, bytes, of| MemoryWindow { base, bytes, of, no_lookup: false, no_allocate: false };
        let last = whole.ram_base + whole.ram_bytes - 0x2000;
        let mcu = if core == "cortex-m4" {
            let cache = Some(MemoryCache { bytes: 1024, line: 32, ways: 32, oldest: false });
            let data_cache = Some(MemoryCache { bytes: 256, line: 32, ways: 8, oldest: false });
            McuInfo { cache, data_cache, windows: vec![window(0x1000_0000, 0x2000, last), window(0, 0x1_0000, whole.flash_base)], ..whole }
        } else {
            // As in the ESP32-C3: 4 MiB for code at one address and for data at another.
            let (flash_base, flash_bytes) = (0x4200_0000, 4 << 20);
            let windows = vec![window(0x4038_0000, 0x2000, last), window(0x3c00_0000, flash_bytes, flash_base)];
            McuInfo { flash_base, flash_bytes, windows, ..whole }
        };
        let f = firmware_for(&mcu, &["-O2"], &source);
        let mut before = String::new();
        let expected = Command::new(simulator(core, &as_usual, &[])).output().unwrap();
        for (how, define) in [("translated", "NH_AS_USUAL"), ("interpreted", INTERPRETED), ("mixed", MIXED)] {
            let ours = Command::new(simulator_for(&mcu, &f, &[define])).output().unwrap();
            let said = numbers(&ours);
            assert!(said.starts_with("code 42 ") && said.contains(" faults 0 "), "{core} {how}: {}", String::from_utf8_lossy(&ours.stderr));
            assert!(ours.stdout == expected.stdout, "{core} {how}: output differs");
            assert!(before.is_empty() || said == before, "{core} {how}: {said} instead of {before}");
            before = said;
        }
        println!("{core} through windows: {before}");
    }
}

/// Windows of the flash that go around its cache, wholly or in part, from code that knows the address ahead of time and
/// from code that does not.
#[test]
fn windows_beside_the_cache() {
    for core in ["cortex-m0plus", "rv32imc"] {
        let whole = mcu(core);
        let window = |n: u32, no_lookup, no_allocate| {
            let base = 0x6000_0000 + (n << 24);
            MemoryWindow { base, bytes: whole.flash_bytes, of: whole.flash_base, no_lookup, no_allocate }
        };
        let windows = vec![window(0, false, true), window(1, true, false), window(2, true, true)];
        let cache = Some(MemoryCache { bytes: 0x4000, line: 4, ways: 2, oldest: false });
        let mcu = McuInfo { cache, windows, ..whole.clone() };
        // Where the table lies is known once it has been linked.
        let program = |far: u32| {
            let flags = [format!("-DFLASH={:#x}u", whole.flash_base), format!("-DFAR={far:#x}u")];
            firmware_for(&whole, &["-Os", &flags[0], &flags[1]], &[("sights.c", include_str!("cpu/sights.c"))])
        };
        let first = program(0x1_2340);
        let symbol =
            |f: &Firmware| Elf::parse(&std::fs::read(&f.elf).unwrap()).unwrap().symbols.iter().find(|s| s.name == "far").unwrap().address;
        let f = program(symbol(&first));
        assert_eq!(symbol(&f), symbol(&first));
        let mut before = String::new();
        for (how, define) in [("translated", "NH_AS_USUAL"), ("interpreted", INTERPRETED), ("mixed", MIXED)] {
            let ours = Command::new(simulator_for(&mcu, &f, &[define])).args(["--fill", "1000"]).output().unwrap();
            let said = numbers(&ours);
            assert!(said.starts_with("code 42 ") && said.contains(" faults 0 "), "{core} {how}: {said} {:?}", ours.stdout);
            assert!(before.is_empty() || said == before, "{core} {how}: {said} instead of {before}");
            before = said;
        }
    }
}

/// A second RAM. What a program does there comes out as in the first; the model of the chip would complain if it was asked.
/// Code does not run there.
#[test]
fn a_ram_for_data() {
    for core in ["cortex-m0plus", "cortex-m4", "rv32imc"] {
        let program = |at: u32, more: &[&str]| {
            let whole = mcu(core);
            let mcu = McuInfo { data_ram: Some(MemoryRange { base: 0x1000_0000, bytes: 0x2000 }), ..whole };
            let at = format!("-DAT={at:#x}u");
            let f = firmware_for(&mcu, &[&["-O2", at.as_str()], more].concat(), &[("second.c", include_str!("cpu/second.c"))]);
            (mcu, f)
        };
        let run = |(mcu, f): &(McuInfo, _), define| Command::new(simulator_for(mcu, f, &[define])).output().unwrap();
        let mut before = String::new();
        for define in ["NH_AS_USUAL", INTERPRETED, MIXED] {
            let (first, second) = (run(&program(0x2000_4000, &[]), define), run(&program(0x1000_0000, &[]), define));
            for (which, ours) in [("first", &first), ("second", &second)] {
                let said = numbers(ours);
                assert!(
                    said.starts_with("code 0 ") && said.contains(" faults 0 "),
                    "{core} {define} {which}: {said} {}",
                    String::from_utf8_lossy(&ours.stderr)
                );
            }
            assert!(first.stdout == second.stdout && first.stdout.len() > 64, "{core} {define}: output differs");
            let said = numbers(&second);
            assert!(before.is_empty() || said == before, "{core} {define}: {said} instead of {before}");
            before = said;
            let runs = run(&program(0x1000_0000, &["-DRUN"]), define);
            let said = String::from_utf8_lossy(&runs.stderr);
            assert!(said.contains("exception 1 at 10000000"), "{core} {define}: {said}");
        }
    }
}

/// Seconds of the host for one second of a control loop with 20,000 rounds at 170 MHz, which waits
/// for a counter in between.
#[test]
#[ignore = "a measurement"]
fn a_second_of_control() {
    let cache = Some(MemoryCache { bytes: 1024, line: 32, ways: 32, oldest: false });
    let data_cache = Some(MemoryCache { bytes: 256, line: 32, ways: 8, oldest: false });
    let cached = McuInfo { cache, data_cache, ..mcu("cortex-m4") };
    for (core, whole) in [("cortex-m4", mcu("cortex-m4")), ("cortex-m4 with its caches", cached)] {
        let flags = ["-O2", "-DPERIOD=8500", "-DROUNDS=20000"];
        let f = firmware_for(&whole, &flags, &[("control.c", include_str!("cpu/control.c"))]);
        for (how, define) in [("translated", "NH_AS_USUAL"), ("interpreted", INTERPRETED)] {
            let exe = simulator_for(&whole, &f, &[define]);
            println!("EXE {}", exe.display());
            let ours = Command::new(exe).args(["--quiet", "--end", "9000000"]).output().unwrap();
            println!("{core} {how}: {}", String::from_utf8_lossy(&ours.stderr).trim());
        }
    }
}
