//! What the tests of the processor part share.
#![allow(dead_code)]

use nihilo_ir::McuInfo;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::{Firmware, HEADERS, aot};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// An empty directory for one test.
pub fn directory(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A program that tests need and the product does not. None, with a word about
/// it, if it is not installed.
pub fn referee(names: &[&str]) -> Option<String> {
    let found = names.iter().find(|n| Command::new(n).arg("--version").output().is_ok());
    if found.is_none() {
        eprintln!("skipped: {} is not installed", names[0]);
    }
    found.map(|n| n.to_string())
}

pub fn clang() -> String {
    std::env::var("NIHILO_CLANG").unwrap_or("clang".into())
}

/// Runs a program that has to succeed.
pub fn run(program: &str, args: &[&str]) -> Output {
    let out = Command::new(program).args(args).output().unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(out.status.success(), "{program} {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    out
}

/// The same numbers in every run.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u32 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ z >> 31) as u32
    }
    pub fn below(&mut self, n: u32) -> u32 {
        (u64::from(self.next()) * u64::from(n) >> 32) as u32
    }
    pub fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len() as u32) as usize]
    }
}

/// The memories of `chip.h`.
pub fn mcu(isa: &str) -> McuInfo {
    McuInfo {
        isa: isa.into(),
        flash_base: 0x1_0000,
        flash_bytes: 0x1_0000,
        ram_base: 0x2000_0000,
        ram_bytes: 0x8000,
        startup: Vec::new(),
        linker_script: String::new(),
        include: String::new(),
        cflags: Vec::new(),
    }
}

fn here(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(file)
}

/// What clang made in earlier runs of the tests is used again.
pub fn cc() -> Cc {
    Cc::new(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("cpu-cache")).unwrap()
}

/// Flags for code that runs on a chip with this instruction set.
pub fn target(isa: &str) -> Vec<String> {
    let abi = if isa.starts_with("rv32e") { "ilp32e" } else { "ilp32" };
    let flags = "--target=riscv32-unknown-none-elf -ffreestanding -fno-builtin -nostdlib -ffunction-sections -fdata-sections";
    let mut flags: Vec<String> = flags.split(' ').map(str::to_string).collect();
    flags.extend([format!("-march={isa}_zicsr"), format!("-mabi={abi}")]);
    flags
}

/// Links C and assembly, given by name and text, with the start-up code of the
/// made-up chip and the routines every firmware gets.
pub fn firmware(isa: &str, optimize: &str, sources: &[(&str, &str)]) -> Firmware {
    let cc = cc();
    let mut files: Vec<(String, Vec<u8>)> = sources.iter().map(|(n, t)| (n.to_string(), t.as_bytes().to_vec())).collect();
    let mut units: Vec<String> = files.iter().map(|(n, _)| n.clone()).filter(|n| !n.ends_with(".h")).collect();
    for (name, unit) in [
        ("tests/cpu/start.c", true),
        ("tests/cpu/firmware.h", false),
        ("fw/builtins.c", true),
        ("fw/softfloat.c", true),
        ("fw/softfloat.h", false),
    ] {
        let short = Path::new(name).file_name().unwrap().to_str().unwrap().to_string();
        files.push((short.clone(), std::fs::read(here(name)).unwrap()));
        units.extend(unit.then_some(short));
    }
    let dir = cc.directory(files).unwrap();
    let mut flags = target(isa);
    flags.push(optimize.into());
    let units: Vec<(PathBuf, Vec<String>)> = units.iter().map(|u| (dir.join(u), flags.clone())).collect();
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path).unwrap_or_else(|e| panic!("{e:#?}")).into_iter().map(|b| b.path).collect();
    flags.extend(["-fuse-ld=lld", "-Wl,--gc-sections", "-T"].map(String::from));
    flags.push(here("tests/cpu/chip.ld").to_str().unwrap().into());
    let elf = cc.link(&objects, &flags, "elf").unwrap_or_else(|e| panic!("{e:#?}"));
    Firmware::read(&elf, &mcu(isa)).unwrap_or_else(|e| panic!("{e:#?}"))
}

/// An executable that runs the firmware on the made-up chip. `defines` go to
/// the translated code only.
pub fn simulator(isa: &str, f: &Firmware, defines: &[&str]) -> PathBuf {
    let cc = cc();
    let mut headers: Vec<(&str, &str)> = [HEADERS, aot::FILES].concat();
    let chip = std::fs::read_to_string(here("tests/cpu/chip.h")).unwrap();
    headers.push(("chip.h", &chip));
    let include = format!("-I{}", cc.directory(headers).unwrap().display());
    let mut flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
    flags.extend(["-Werror".to_string(), include]);
    let own = cc.directory(["chip.c", "runner.c"].map(|n| (n, std::fs::read(here("tests/cpu").join(n)).unwrap()))).unwrap();
    let code = aot::translate(f, &mcu(isa), "test_chip").unwrap_or_else(|e| panic!("{e:#?}"));
    let translated = cc.directory(code.iter().map(|(n, t)| (n, t))).unwrap();
    let mut units: Vec<(PathBuf, Vec<String>)> = ["chip.c", "runner.c"].map(|n| (own.join(n), flags.clone())).into();
    flags.extend(defines.iter().map(|d| format!("-D{d}")));
    units.extend(code.iter().map(|(n, _)| (translated.join(n), flags.clone())));
    let objects = cc.objects(&units, Key::Text).unwrap_or_else(|e| panic!("{e:#?}"));
    let objects: Vec<PathBuf> = objects.into_iter().map(|b| b.path).collect();
    cc.link(&objects, &["-O2", "-fuse-ld=lld"], "exe").unwrap_or_else(|e| panic!("{e:#?}"))
}

/// The same bytes under qemu-riscv32: the image as one segment, and empty RAM.
pub fn under_qemu(qemu: &str, isa: &str, f: &Firmware, more: &[&str]) -> Output {
    let dir = cc().directory([("image.bin", &f.image)]).unwrap();
    let wrapped = dir.join("wrapped.elf");
    if !wrapped.is_file() {
        let source = dir.join("wrapped.s");
        let text = format!(
            ".section .image, \"ax\"\n.globl _start\n_start: .incbin \"{}\"\n.section .ram, \"aw\", @nobits\n.zero 0x8000\n",
            dir.join("image.bin").display()
        );
        std::fs::write(&source, text).unwrap();
        let mut flags = target(isa);
        let addresses = "-fuse-ld=lld -Wl,--section-start=.image=0x10000 -Wl,--section-start=.ram=0x20000000 -Wl,-z,separate-code";
        flags.extend(addresses.split(' ').map(String::from));
        flags.extend([source.to_str().unwrap().to_string(), "-o".into(), wrapped.to_str().unwrap().into()]);
        run(&clang(), &flags.iter().map(String::as_str).collect::<Vec<_>>());
    }
    Command::new(qemu).args(more).arg(&wrapped).output().unwrap()
}
