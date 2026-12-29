//! Firmware for Cortex-M as a project gets it - start-up code, sections, the routines that clang
//! calls - on machines that QEMU plays.

mod cpu;

use cpu::{INTERPRETED, MIXED, clang, directory, limited, referee, run};
use nihilo_lang::{Project, Registry};
use nihilo_native::cc::{HOST_FLAGS, Key};
use nihilo_native::{Firmware, HEADERS, aot, build_firmware};
use std::path::{Path, PathBuf};
use std::process::Command;

const THUMB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/thumb");

fn project(name: &str, part: &str, files: &[(&str, &str)]) -> Project {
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
    p
}
fn built(p: &Project) -> Firmware {
    let c = nihilo_lang::compile(p);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let f = build_firmware(p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0)).pop().expect("there is firmware");
    assert!(f.warnings.0.is_empty(), "{:#?}", f.warnings.0);
    f
}
fn build(name: &str, part: &str, files: &[(&str, &str)]) -> Firmware {
    built(&project(name, part, files))
}

/// What the calculations of `numbers.h` give on this computer.
fn on_the_host(who: &str) -> String {
    let exe = directory(&format!("arm-host-{who}")).join("host");
    // The sums are written one by one, and nothing joins two of them.
    let flags = ["-O1", "-ffp-contract=off", &format!("{THUMB}/host.c"), "-o", exe.to_str().unwrap(), "-lm"];
    run(&clang(), &flags);
    String::from_utf8(run(exe.to_str().unwrap(), &[]).stdout).unwrap()
}

/// The registry's chips, with the machine of QEMU that has the same core and memories: where
/// its fast memory is, and its stack ends.
const CHIPS: [(&str, &str, u32, u32); 4] = [
    ("Middle", "mps2-an385", 0x2000c, 0x2000_c000),
    ("Large", "mps2-an386", 0x2000c, 0x2000_c000),
    ("Later", "mps2-an505", 0x3800c, 0x3800_c000),
    ("Little", "microbit", 0x20000, 0x2000_4000),
];

fn starts(who: &str, part: &str) -> Firmware {
    let files = [("starts.c", include_str!("thumb/starts.c")), ("numbers.h", include_str!("thumb/numbers.h"))];
    build(&format!("arm-{who}-{part}"), part, &files)
}
/// What that program has to say.
fn expected(who: &str, near: u32, stack: u32) -> String {
    let values = [
        ("data", 0x1122_3344),
        ("bss", 0),
        ("fast", 6),
        ("quick at", near),
        ("here", stack >> 24 << 12),
        ("near", near),
        ("copy", 3),
        ("stack", stack),
        ("locked", 0),
        ("first", 1),
        ("last", 1),
        ("calls", 0x101),
    ];
    let start: String = values.iter().map(|(name, v)| format!("{name} {v:016x} \n")).collect();
    format!("{start}ticks\n{}fault\nagain\n", on_the_host(who))
}
fn same(said: &[u8], want: &str, who: &str) {
    let said = String::from_utf8_lossy(said);
    if let Some(i) = said.lines().zip(want.lines()).position(|(a, b)| a != b) {
        let around = |t: &str| t.lines().skip(i.saturating_sub(6)).take(8).collect::<Vec<_>>().join("\n");
        panic!("{who}, line {i}:\n{}\ninstead of\n{}", around(&said), around(want));
    }
    assert_eq!(said.lines().count(), want.lines().count(), "{who}");
}

/// What a program says on a machine that QEMU plays.
fn on_qemu(qemu: &str, machine: &str, elf: &Path) -> Vec<u8> {
    let mut command = Command::new(qemu);
    command.args(["-M", machine, "-display", "none", "-monitor", "none", "-serial", "none"]);
    command.args(["-semihosting-config", "enable=on,target=native", "-kernel"]).arg(elf);
    limited(&mut command, 60).stdout
}

#[test]
fn starts_and_calculates() {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    for (part, machine, near, stack) in CHIPS {
        same(&on_qemu(&qemu, machine, &starts("qemu", part).elf), &expected("qemu", near, stack), machine);
    }
}

/// Exceptions that nest, wait, follow each other and fail, in random order.
fn storms(seeds: std::ops::Range<u32>) {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    let one = |seed: u32, (part, machine, ..): (&str, &str, u32, u32)| {
        let text = format!("#define SEED {seed}\n{}", include_str!("thumb/storm.c"));
        let what = format!("arm-storm-{part}-{seed}");
        let f = build(&what, part, &[("storm.c", &text)]);
        let theirs = String::from_utf8(on_qemu(&qemu, machine, &f.elf)).unwrap();
        assert!(theirs.lines().count() > 1500, "{what}: {theirs}");
        for (define, args) in [(None, vec![]), (Some(INTERPRETED), vec!["--cut", "1"])] {
            let ours = limited(Command::new(simulator(part, &f, define)).args(args), 60);
            same(&ours.stdout, &theirs, &what);
        }
    };
    let left = std::sync::Mutex::new(seeds.flat_map(|seed| CHIPS.map(|chip| (seed, chip))));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let next = left.lock().unwrap().next();
                    let Some((seed, chip)) = next else { break };
                    one(seed, chip);
                }
            });
        }
    });
}
#[test]
fn exceptions_at_random() {
    storms(1..5);
}
/// `SEEDS=a..b`, where 1..5 is what the test above does.
#[test]
#[ignore = "takes a long time"]
fn more_exceptions_at_random() {
    let seeds = std::env::var("SEEDS").unwrap_or("5..100".into());
    let (from, to) = seeds.split_once("..").expect("SEEDS=a..b");
    storms(from.parse().unwrap()..to.parse().unwrap());
}

/// The runner of `cpu/` with a chip that has a core by Arm.
fn simulator(part: &str, f: &Firmware, define: Option<&str>) -> PathBuf {
    let (kind, isa, flash, ram, bytes) = match part {
        "Middle" => ("NH_CORTEX_M3", "cortex-m3", 0, 0x2000_0000, 0x1_0000),
        "Large" => ("NH_CORTEX_M4F", "cortex-m4", 0, 0x2000_0000, 0x1_0000),
        "Later" => ("NH_CORTEX_M33", "cortex-m33", 0x1000_0000, 0x3800_0000, 0x1_0000),
        _ => ("NH_CORTEX_M0PLUS", "cortex-m0plus", 0, 0x2000_0000, 0x4000),
    };
    let mut mcu = cpu::mcu(isa);
    (mcu.flash_base, mcu.flash_bytes, mcu.ram_base, mcu.ram_bytes) = (flash, 0x4_0000, ram, bytes);
    let cc = cpu::cc();
    let headers = [HEADERS, aot::FILES, &[("chip.h", include_str!("thumb/chip.h"))]].concat();
    let mut flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
    flags.extend(["-Werror".into(), format!("-I{}", cc.directory(headers).unwrap().display())]);
    let mut of_chip = flags.clone();
    of_chip.extend([format!("-DFLASH_BASE={flash:#x}u"), "-DFLASH_SIZE=0x40000u".into(), format!("-DRAM_BASE={ram:#x}u")]);
    of_chip.extend([format!("-DRAM_SIZE={bytes:#x}u"), format!("-DKIND={kind}")]);
    let own = [
        ("chip.c", include_str!("thumb/chip.c")),
        ("runner.c", include_str!("cpu/runner.c")),
        ("nh_cortex.c", include_str!("../rt/nh_cortex.c")),
    ];
    let code = aot::translate(f, &mcu, "test_chip").unwrap_or_else(|e| panic!("{e:#?}"));
    let (own_dir, code_dir) = (cc.directory(own).unwrap(), cc.directory(code.iter().map(|(n, t)| (n, t))).unwrap());
    let mut units: Vec<(PathBuf, Vec<String>)> = own.iter().map(|(n, _)| (own_dir.join(n), of_chip.clone())).collect();
    flags.extend(define.map(|d| format!("-D{d}")));
    units.extend(code.iter().map(|(n, _)| (code_dir.join(n), flags.clone())));
    let objects = cc.objects(&units, Key::Text).unwrap_or_else(|e| panic!("{e:#?}"));
    let objects: Vec<PathBuf> = objects.into_iter().map(|b| b.path).collect();
    cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|e| panic!("{e:#?}"))
}

/// What the program says, and everything else that can be seen of a run: registers and memory at
/// the end, each access and event with its time.
fn watch(exe: &Path, dir: &Path, args: &[&str]) -> (Vec<u8>, String, Vec<u8>, String) {
    let (trace, ram) = (dir.join("trace"), dir.join("ram"));
    let mut command = Command::new(exe);
    command.args(args).args(["--registers", "--trace"]).arg(&trace).arg("--ram").arg(&ram);
    let out = limited(&mut command, 60);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{args:?}: {}: {said}", out.status);
    let (numbers, rest) = said.split_once(" ahead ").unwrap_or_else(|| panic!("{args:?}: {said}"));
    let ahead: u32 = rest.split(' ').next().unwrap().parse().unwrap();
    assert!(ahead <= 64, "{args:?}: {ahead} cycles ahead");
    (out.stdout, numbers.into(), std::fs::read(ram).unwrap(), std::fs::read_to_string(trace).unwrap())
}

/// Runs it cut into pieces in several ways, with interrupts from outside and without. Gives what is
/// seen without; with them, it depends on what is translated where one comes in.
fn runs(what: &str, exe: &Path, want: &str) -> (String, Vec<u8>, String) {
    let dir = directory(&format!("arm-traces-{what}"));
    let mut quiet = None;
    for lines in [None, Some("1"), Some("2")] {
        let mut first: Option<(String, Vec<u8>, String)> = None;
        for pieces in [None, Some("one"), Some("1")] {
            let args: Vec<&str> = [("--cut", pieces), ("--lines", lines)].iter().filter_map(|(n, v)| Some([*n, (*v)?])).flatten().collect();
            let what = format!("{what} {args:?}");
            let (said, numbers, ram, trace) = watch(exe, &dir, &args);
            same(&said, want, &what);
            // The program ends its first part with an instruction that is none.
            let as_meant = numbers.lines().count() == 2 && numbers.contains("instruction 0xde00") && numbers.contains("\ncode 0 ");
            assert!(as_meant, "{what}: {numbers}");
            let seen = (numbers, ram, trace);
            first.iter().for_each(|first| alike(first, &seen, &what));
            first.get_or_insert(seen);
        }
        quiet = quiet.or(first);
    }
    quiet.unwrap()
}
fn alike(first: &(String, Vec<u8>, String), seen: &(String, Vec<u8>, String), what: &str) {
    if let Some(n) = first.2.lines().zip(seen.2.lines()).position(|(a, b)| a != b) {
        let around = |t: &str| t.lines().skip(n.saturating_sub(3)).take(6).collect::<Vec<_>>().join("\n");
        panic!("{what}: event {n} differs\n{}\ninstead of\n{}", around(&seen.2), around(&first.2));
    }
    assert_eq!(seen.0, first.0, "{what}");
    assert!(seen.1 == first.1, "{what}: memory differs");
}

/// A run of the core can end in front of an access of a peripheral, also of a conditional one, and an
/// interrupt comes there. QEMU tells the sum, but not whether they came there: it lets them in where a
/// piece of its own translation ends.
#[test]
fn interrupts_between_conditional_instructions() {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    let f = build("arm-between", "Large", &[("between.c", include_str!("thumb/between.c"))]);
    let theirs = String::from_utf8(on_qemu(&qemu, "mps2-an386", &f.elf)).unwrap();
    let (sum, _) = theirs.split_once(' ').unwrap_or_else(|| panic!("QEMU says {theirs:?}"));
    for (define, args) in [(None, vec![]), (Some(INTERPRETED), vec![]), (None, vec!["--cut", "1"])] {
        // Only against hanging: cut after every instruction it takes six seconds of a core, and others want the cores too.
        let ours = limited(Command::new(simulator("Large", &f, define)).args(args), 600);
        assert!(ours.status.success(), "{}", ours.status);
        same(&ours.stdout, &format!("{sum} 1\n"), "between");
    }
}

/// Divisions by zero and addresses that are not aligned: results, traps, and where they stand.
#[test]
fn traps_for_divisions_and_addresses() {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    let f = build("arm-traps", "Large", &[("traps.c", include_str!("thumb/traps.c"))]);
    let theirs = String::from_utf8(on_qemu(&qemu, "mps2-an386", &f.elf)).unwrap();
    assert!(theirs.matches("!02000000").count() > 4 && theirs.matches("!01000000").count() > 20, "{theirs}");
    for define in [None, Some(INTERPRETED), Some(MIXED)] {
        let ours = limited(&mut Command::new(simulator("Large", &f, define)), 60);
        same(&ours.stdout, &theirs, &format!("traps {define:?}"));
    }
}

/// The stack pointer around its limits, by instructions and by exceptions.
#[test]
fn limits_of_the_stacks() {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    let f = build("arm-limits", "Later", &[("limits.c", include_str!("thumb/limits.c"))]);
    let theirs = String::from_utf8(on_qemu(&qemu, "mps2-an505", &f.elf)).unwrap();
    assert!(theirs.matches(" 00100000 ").count() > 40, "{theirs}");
    for define in [None, Some(INTERPRETED), Some(MIXED)] {
        let ours = limited(&mut Command::new(simulator("Later", &f, define)), 60);
        same(&ours.stdout, &theirs, &format!("limits {define:?}"));
    }
}

/// The registers of the memory protection unit, and what TT says of the regions in them.
#[test]
fn regions_of_the_memory_protection_unit() {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    for (part, machine, ..) in &CHIPS[..2] {
        let f = build(&format!("arm-guards-{part}"), part, &[("guards.c", include_str!("thumb/guards.c"))]);
        let theirs = String::from_utf8(on_qemu(&qemu, machine, &f.elf)).unwrap();
        assert!(theirs.lines().count() > 60, "{theirs}");
        for define in [None, Some(INTERPRETED)] {
            let ours = limited(&mut Command::new(simulator(part, &f, define)), 60);
            same(&ours.stdout, &theirs, &format!("guards {part} {define:?}"));
        }
    }
}

/// An exception that finds no memory for its frame: which handler comes first, and what it is told.
#[test]
fn stacks_that_are_nowhere() {
    let Some(qemu) = referee(&["qemu-system-arm"]) else { return };
    for (part, machine, ..) in &CHIPS[..2] {
        let f = build(&format!("arm-nowhere-{part}"), part, &[("nowhere.c", include_str!("thumb/nowhere.c"))]);
        let theirs = String::from_utf8(on_qemu(&qemu, machine, &f.elf)).unwrap();
        assert_eq!(theirs.lines().count(), 6, "{theirs}");
        for define in [None, Some(INTERPRETED)] {
            let ours = limited(&mut Command::new(simulator(part, &f, define)), 60);
            same(&ours.stdout, &theirs, &format!("nowhere {part} {define:?}"));
        }
    }
}

/// The bytes alone, as somebody else hands them over: nobody says where code begins, which of it
/// runs in RAM, and what is a table.
#[test]
fn a_finished_image() {
    for (part, _, near, stack) in CHIPS {
        let dir = format!("arm-finished-{part}");
        let of_sources = starts(&dir, part);
        let (mut p, image) = (project(&dir, part, &[]), "firmware.bin");
        std::fs::write(p.root.join(image), &of_sources.image).unwrap();
        p.manifest.device.firmware = vec![image.into()];
        let f = built(&p);
        assert!(f.image == of_sources.image && f.base == of_sources.base);
        for define in [None, Some(INTERPRETED)] {
            let ours = limited(&mut Command::new(simulator(part, &f, define)), 60);
            same(&ours.stdout, &expected(&dir, near, stack), &dir);
        }
    }
}

/// An image that another compiler made, with a C library that is not ours.
#[test]
fn an_image_by_others() {
    let (Some(gcc), Some(qemu)) = (referee(&["arm-none-eabi-gcc"]), referee(&["qemu-system-arm"])) else { return };
    let one = &|(part, machine, ..): (&str, &str, u32, u32), optimize: &str| {
        let cpu: &[&str] = match part {
            "Middle" => &["-mcpu=cortex-m3"],
            "Large" => &["-mcpu=cortex-m4", "-mfpu=fpv4-sp-d16", "-mfloat-abi=hard"],
            "Later" => &[
                "-mcpu=cortex-m33",
                "-mfpu=fpv5-sp-d16",
                "-mfloat-abi=hard",
                "-Wl,--defsym=FLASH_AT=0x10000000,--defsym=RAM_AT=0x38000000",
            ],
            _ => &["-mcpu=cortex-m0plus"],
        };
        let what = format!("arm-others-{part}{optimize}");
        let mut p = project(&what, part, &[]);
        let (elf, image) = (p.root.join("others.elf"), p.root.join("others.bin"));
        let files = [format!("{THUMB}/foreign.c"), format!("-T{THUMB}/foreign.ld"), "-o".into(), elf.to_str().unwrap().into()];
        let mut flags = [&["-mthumb", optimize, "-nostartfiles", "-ffunction-sections", "--specs=nosys.specs"], cpu].concat();
        flags.extend(files.iter().map(String::as_str));
        flags.push("-lm");
        run(&gcc, &flags);
        run("arm-none-eabi-objcopy", &["-O", "binary", elf.to_str().unwrap(), image.to_str().unwrap()]);
        p.manifest.device.firmware = vec!["others.bin".into()];
        let theirs = String::from_utf8(on_qemu(&qemu, machine, &elf)).unwrap();
        assert!(theirs.contains("cbf43926 cbf43926\n") && theirs.ends_with("ticks\n"), "{what}: {theirs}");
        let out = limited(&mut Command::new(simulator(part, &built(&p), None)), 60);
        same(&out.stdout, &theirs, &what);
    };
    std::thread::scope(|scope| {
        for chip in CHIPS {
            for optimize in ["-O2", "-Os"] {
                scope.spawn(move || one(chip, optimize));
            }
        }
    });
}

/// The same program in the simulator, whichever part of it is translated and however the run is cut.
fn translated_like(part: &str) {
    let (_, _, near, stack) = CHIPS.into_iter().find(|c| c.0 == part).unwrap();
    let who = format!("runs-{part}");
    let (f, want) = (starts(&who, part), expected(&who, near, stack));
    let ways = [("translated", None), ("interpreted", Some(INTERPRETED)), ("mixed", Some(MIXED))];
    let seen: Vec<_> = std::thread::scope(|scope| {
        let one = |(how, define)| {
            let (f, want) = (&f, &want);
            scope.spawn(move || runs(&format!("{part}-{how}"), &simulator(part, f, define), want))
        };
        let all: Vec<_> = ways.into_iter().map(one).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    alike(&seen[0], &seen[1], "interpreted");
    alike(&seen[0], &seen[2], "mixed");
}
#[test]
fn translated_for_a_large_core() {
    translated_like("Large");
}
#[test]
fn translated_for_a_large_core_without_float() {
    translated_like("Middle");
}
#[test]
fn translated_for_a_later_core() {
    translated_like("Later");
}
#[test]
fn translated_for_a_small_core() {
    translated_like("Little");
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
    // A chip that brings its own start-up code
    assert!(!build("arm-alone", "Alone", &[("main.c", main)]).image.is_empty());
    // The same program without such a unit
    let f = build("arm-calls", "Little", &[("main.c", main)]);
    let text = String::from_utf8(run(&objdump, &["-d", "--mcpu=cortex-m0plus", f.elf.to_str().unwrap()]).stdout).unwrap();
    for name in ["__aeabi_fdiv>:", "<sqrtf>:", "<fmaf>:"] {
        assert!(text.contains(name), "no {name} in\n{text}");
    }
}
