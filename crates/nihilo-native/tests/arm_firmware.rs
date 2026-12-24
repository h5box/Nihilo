//! Firmware for Cortex-M as a project gets it - start-up code, sections, the routines that clang
//! calls - on machines that QEMU plays.

mod cpu;

use cpu::{clang, directory, limited, referee, run};
use nihilo_lang::{Project, Registry};
use nihilo_native::{Firmware, build_firmware};
use std::path::Path;
use std::process::Command;

const THUMB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/thumb");

fn build(name: &str, part: &str, files: &[(&str, &str)]) -> Firmware {
    let mut p = Project::detached();
    p.registry = Registry::default();
    for registry in ["tests/cpu/registry", "tests/thumb/registry"] {
        p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join(registry));
    }
    p.root = directory(name);
    p.manifest.device.name = "tester".into();
    p.manifest.device.firmware = files.iter().map(|(n, _)| n.to_string()).filter(|n| n.ends_with(".c")).collect();
    for (path, text) in files {
        std::fs::write(p.root.join(path), text).unwrap();
    }
    let source = format!("use chip/arm\ndevice Tester {{\nnet V3 3.3V\nnet GND ground\nmcu: {part}\nV3 -- mcu.VDD\nGND -- mcu.VSS\n}}\n");
    p.overlay.insert("hw/main.nhl".into(), source);
    let c = nihilo_lang::compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let f = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0)).expect("there is firmware");
    assert!(f.warnings.0.is_empty(), "{:#?}", f.warnings.0);
    f
}

/// What the calculations of `numbers.h` give on this computer.
fn on_the_host() -> String {
    let exe = directory("arm-host").join("host");
    // The sums are written one by one, and nothing joins two of them.
    let flags = ["-O1", "-ffp-contract=off", &format!("{THUMB}/host.c"), "-o", exe.to_str().unwrap(), "-lm"];
    run(&clang(), &flags);
    String::from_utf8(run(exe.to_str().unwrap(), &[]).stdout).unwrap()
}

#[test]
fn starts_and_calculates() {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    let files = [("starts.c", include_str!("thumb/starts.c")), ("numbers.h", include_str!("thumb/numbers.h"))];
    let numbers = on_the_host();
    for (part, machine, near, stack) in [("Large", "mps2-an386", 0x2000c, 0x2000_c000u32), ("Little", "microbit", 0x20000, 0x2000_4000)] {
        let f = build(&format!("arm-{machine}"), part, &files);
        let mut command = Command::new(&qemu);
        command.args(["-M", machine, "-display", "none", "-monitor", "none", "-serial", "none"]);
        command.args(["-semihosting-config", "enable=on,target=native", "-kernel"]).arg(&f.elf);
        let out = limited(&mut command, 60);
        let said = String::from_utf8_lossy(&out.stdout).replace(" \n", "\n");
        let values = [
            ("data", 0x1122_3344),
            ("bss", 0),
            ("fast", 6),
            ("quick at", near),
            ("here", 0x20000),
            ("near", near),
            ("copy", 3),
            ("stack", stack),
            ("locked", 0),
            ("first", 1),
            ("last", 1),
            ("calls", 0x101),
        ];
        let start: String = values.iter().map(|(name, v)| format!("{name} {v:016x}\n")).collect();
        let want = format!("{start}ticks\n{numbers}fault\nagain\n").replace(" \n", "\n");
        let differ = said.lines().zip(want.lines()).position(|(a, b)| a != b);
        if let Some(i) = differ {
            panic!("{machine}, line {i}:\n{}\ninstead of\n{}", said.lines().nth(i).unwrap(), want.lines().nth(i).unwrap());
        }
        assert_eq!(said.lines().count(), want.lines().count(), "{machine}: {} {said}", out.status);
    }
}

/// One instruction where the core has one, and no function of the same work beside it.
#[test]
fn floating_point_is_instructions() {
    let Some(objdump) = referee(&["llvm-objdump", "llvm-objdump-18", "llvm-objdump-19", "llvm-objdump-20"]) else { return };
    let main = "extern float sqrtf(float);\nvolatile float a, b;\n\
                int main(void) { a = __builtin_sqrtf(a) + sqrtf(b) / __builtin_fmaf(a, b, 1.0f); return (int)a; }\n";
    let f = build("arm-instructions", "Large", &[("main.c", main)]);
    let text = String::from_utf8(run(&objdump, &["-d", "--mcpu=cortex-m4", f.elf.to_str().unwrap()]).stdout).unwrap();
    for name in ["vsqrt.f32", "vfma.f32", "vdiv.f32", "<sqrtf>:"] {
        assert!(text.contains(name), "no {name} in\n{text}");
    }
    for name in ["__aeabi_f", "sf3>:", "<fmaf>:"] {
        assert!(!text.contains(name), "{name} in\n{text}");
    }
    // The same program without such a unit
    let f = build("arm-calls", "Little", &[("main.c", main)]);
    let text = String::from_utf8(run(&objdump, &["-d", "--mcpu=cortex-m0plus", f.elf.to_str().unwrap()]).stdout).unwrap();
    for name in ["__aeabi_fdiv>:", "<sqrtf>:", "<fmaf>:"] {
        assert!(text.contains(name), "no {name} in\n{text}");
    }
}
