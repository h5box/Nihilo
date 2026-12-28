//! What the tests of the processor part share.
#![allow(dead_code)]

pub mod count;
pub mod known;
pub mod noise;
pub mod random;
pub mod waits;

use nihilo_ir::{CoreCycles, McuInfo};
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

/// Runs a program and gives it so many seconds.
pub fn limited(command: &mut Command, seconds: u64) -> Output {
    use std::process::Stdio;
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let id = child.id();
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let guard = std::thread::spawn(move || {
        if wait.recv_timeout(std::time::Duration::from_secs(seconds)).is_err() {
            let _ = Command::new("kill").args(["-9", &id.to_string()]).status();
        }
    });
    let mut out = Output { status: Default::default(), stdout: Vec::new(), stderr: Vec::new() };
    use std::io::Read;
    let _ = child.stdout.take().unwrap().read_to_end(&mut out.stdout);
    let _ = child.stderr.take().unwrap().read_to_end(&mut out.stderr);
    out.status = child.wait().unwrap();
    let _ = done.send(());
    guard.join().unwrap();
    out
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
        ((u64::from(self.next()) * u64::from(n)) >> 32) as u32
    }
    pub fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len() as u32) as usize]
    }
}

/// What a real ESP32-C3 has taken (`examples/truth/records`).
pub const C3: CoreCycles = CoreCycles {
    load: 1,
    load_use: 1,
    store: 1,
    unit_load: 4,
    unit_store: 5,
    jump: 2,
    branch: 3,
    multiply_high: 5,
    divide: 3,
    divisor_zeros: 1,
    unaligned: 1,
    across: 1,
    jump_use: 1,
    fence: 4,
    csr: 4,
};
/// Each number another one.
pub const ODD: CoreCycles = CoreCycles {
    load: 3,
    load_use: 2,
    store: 4,
    unit_load: 9,
    unit_store: 11,
    jump: 5,
    branch: 7,
    multiply_high: 6,
    divide: 2,
    divisor_zeros: 1,
    unaligned: 5,
    across: 6,
    jump_use: 10,
    fence: 12,
    csr: 8,
};

/// The memories of the made-up chip, as in `chip.h`.
pub fn mcu(isa: &str) -> McuInfo {
    memories(isa, (0x1_0000, 0x1_0000), (0x2000_0000, 0x8000))
}
/// The same chip where the machine `virt` of QEMU has its memory.
pub fn virt(isa: &str) -> McuInfo {
    memories(isa, (0x8000_0000, 0x1_0000), (0x8001_0000, 0x1_0000))
}
fn memories(isa: &str, flash: (u32, u32), ram: (u32, u32)) -> McuInfo {
    McuInfo {
        isa: isa.into(),
        flash_base: flash.0,
        flash_bytes: flash.1,
        ram_base: ram.0,
        ram_bytes: ram.1,
        data_ram: None,
        windows: Vec::new(),
        rewritable: 0,
        mapped: 0,
        cache: None,
        data_cache: None,
        cycles: None,
        buses: Vec::new(),
        startup: Vec::new(),
        linker_script: String::new(),
        ram_script: None,
        rom_loader: None,
        native: false,
        uf2: None,
        include: String::new(),
        cflags: Vec::new(),
        program: None,
        programmer: None,
        ram_program: None,
    }
}

/// What clang made in earlier runs of the tests is used again.
pub fn cc() -> Cc {
    Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("cpu-cache")).unwrap()
}

pub fn is_arm(isa: &str) -> bool {
    isa.starts_with("cortex-")
}

/// Flags for code that runs on a chip with this instruction set.
pub fn target(isa: &str) -> Vec<String> {
    if is_arm(isa) {
        let (triple, float) = if isa == "cortex-m4" { ("thumbv7em-none-eabihf", "hard") } else { ("thumbv6m-none-eabi", "soft") };
        let flags = "-ffreestanding -fno-builtin -nostdlib -ffunction-sections -fdata-sections -ffp-contract=off";
        let own = [format!("--target={triple}"), format!("-mcpu={isa}"), format!("-mfloat-abi={float}")];
        return flags.split(' ').map(str::to_string).chain(own).collect();
    }
    let abi = if isa.starts_with("rv32e") { "ilp32e" } else { "ilp32" };
    let flags = "--target=riscv32-unknown-none-elf -ffreestanding -fno-builtin -nostdlib -ffunction-sections -fdata-sections";
    let mut flags: Vec<String> = flags.split(' ').map(str::to_string).collect();
    flags.extend([format!("-march={isa}_zicsr"), format!("-mabi={abi}")]);
    flags
}

/// Links C and assembly, given by name and text, with the start-up code of the
/// made-up chip and the routines every firmware gets.
pub fn firmware(isa: &str, optimize: &str, sources: &[(&str, &str)]) -> Firmware {
    firmware_for(&mcu(isa), &[optimize], sources)
}
pub fn firmware_for(mcu: &McuInfo, more: &[&str], sources: &[(&str, &str)]) -> Firmware {
    let cc = cc();
    let mut files: Vec<(&str, String)> = sources.iter().map(|(n, t)| (*n, t.to_string())).collect();
    files.extend([
        ("start.c", include_str!("start.c").into()),
        ("firmware.h", include_str!("firmware.h").into()),
        ("chip_registers.h", include_str!("chip_registers.h").into()),
        ("builtins.c", include_str!("../../fw/builtins.c").into()),
        ("softfloat.c", include_str!("../../fw/softfloat.c").into()),
        ("softfloat.h", include_str!("../../fw/softfloat.h").into()),
    ]);
    if is_arm(&mcu.isa) {
        files.push(("arm.c", include_str!("../../fw/arm.c").into()));
    }
    let units: Vec<&str> = files.iter().map(|(n, _)| *n).filter(|n| !n.ends_with(".h")).collect();
    let memory = format!(
        "MEMORY {{\nFLASH (rx) : ORIGIN = {:#x}, LENGTH = {}\nRAM (rwx) : ORIGIN = {:#x}, LENGTH = {}\n}}\n",
        mcu.flash_base, mcu.flash_bytes, mcu.ram_base, mcu.ram_bytes
    );
    let windows = ["FAST (rwx)", "SEEN (r)"].iter().zip(&mcu.windows);
    let windows: String = windows.map(|(n, w)| format!("{n} : ORIGIN = {:#x}, LENGTH = {}\n", w.base, w.bytes)).collect();
    let script = if mcu.windows.is_empty() { include_str!("chip.ld") } else { include_str!("windows.ld") };
    files.push(("chip.ld", memory.replace("}\n", &windows) + "}\n" + script));
    let dir = cc.directory(files).unwrap();
    let mut flags = target(&mcu.isa);
    flags.extend(more.iter().map(|f| f.to_string()));
    let units: Vec<(PathBuf, Vec<String>)> = units.iter().map(|u| (dir.join(u), flags.clone())).collect();
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path).unwrap_or_else(|e| panic!("{e:#?}")).into_iter().map(|b| b.path).collect();
    flags.extend(["-fuse-ld=lld", "-Wl,--gc-sections", "-T"].map(String::from));
    flags.push(dir.join("chip.ld").to_str().unwrap().into());
    let elf = cc.link(&objects, &flags, "elf").unwrap_or_else(|e| panic!("{e:#?}"));
    Firmware::read(&elf, mcu).unwrap_or_else(|e| panic!("{e:#?}"))
}

/// An executable that runs the firmware on the made-up chip. `defines` go to
/// the translated code only.
pub fn simulator(isa: &str, f: &Firmware, defines: &[&str]) -> PathBuf {
    simulator_for(&mcu(isa), f, defines)
}
pub fn simulator_for(mcu: &McuInfo, f: &Firmware, defines: &[&str]) -> PathBuf {
    let cc = cc();
    let own = [("chip.h", include_str!("chip.h")), ("chip_registers.h", include_str!("chip_registers.h"))];
    let headers = [HEADERS, aot::FILES, &own].concat();
    let include = format!("-I{}", cc.directory(headers).unwrap().display());
    let mut flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).collect();
    flags.extend(["-Werror".to_string(), include]);
    let mut of_chip = flags.clone();
    of_chip.extend([
        format!("-DFLASH_BASE={:#x}u", mcu.flash_base),
        format!("-DFLASH_SIZE={}u", mcu.flash_bytes),
        format!("-DRAM_BASE={:#x}u", mcu.ram_base),
        format!("-DRAM_SIZE={}u", mcu.ram_bytes + mcu.data_ram.map_or(0, |m| m.bytes)),
    ]);
    of_chip.extend(mcu.cache.map(|c| format!("-DCACHE_LINES={}", c.bytes / c.line)));
    of_chip.extend(mcu.data_cache.map(|c| format!("-DDATA_LINES={}", c.bytes / c.line)));
    of_chip.extend((mcu.rewritable > 0).then(|| format!("-DPAGES={}", mcu.rewritable.div_ceil(1024))));
    of_chip.extend(is_arm(&mcu.isa).then(|| "-DARM=1".to_string()));
    let own = cc.directory([("chip.c", include_str!("chip.c")), ("runner.c", include_str!("runner.c"))]).unwrap();
    let code = aot::translate(f, mcu, "test_chip").unwrap_or_else(|e| panic!("{e:#?}"));
    let translated = cc.directory(code.iter().map(|(n, t)| (n, t))).unwrap();
    let mut units: Vec<(PathBuf, Vec<String>)> = ["chip.c", "runner.c"].map(|n| (own.join(n), of_chip.clone())).into();
    // Only `image.c` says where translated code can be entered, and if nowhere, that code does not matter.
    let matters =
        |n: &str, d: &str| n == "image.c" || !(d.starts_with("NH_START(") || n.starts_with("code-") && defines.contains(&INTERPRETED));
    let told = |n: &str| defines.iter().filter(|d| matters(n, d)).map(|d| format!("-D{d}")).collect();
    units.extend(code.iter().map(|(n, _)| (translated.join(n), [flags.clone(), told(n)].concat())));
    let objects = cc.objects(&units, Key::Text).unwrap_or_else(|e| panic!("{e:#?}"));
    let objects: Vec<PathBuf> = objects.into_iter().map(|b| b.path).collect();
    cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|e| panic!("{e:#?}"))
}

/// The same bytes for QEMU: the image as one segment, and empty RAM.
pub fn for_qemu(isa: &str, f: &Firmware) -> PathBuf {
    let dir = cc().directory([("image.bin", &f.image)]).unwrap();
    // Not in there: whoever asks for that directory next throws out what does not belong to it.
    let beside = Path::new(env!("CARGO_TARGET_TMPDIR")).join("for-qemu");
    std::fs::create_dir_all(&beside).unwrap();
    let wrapped = beside.join(dir.file_name().unwrap()).with_extension("elf");
    if !wrapped.is_file() {
        // Another test may want the same one now: it must not find half of it.
        static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let own = format!("{}-{}", std::process::id(), NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let (source, made) = (beside.join(format!("{own}.s")), beside.join(format!("{own}.elf")));
        let text = format!(
            ".text\n.globl _start\n.equ _start, {entry}\n.incbin \"{}\"\n.section .ram, \"awx\"\n.zero 0x8000\n",
            dir.join("image.bin").display(),
            entry = if is_arm(isa) { format!("{:#x}", u32::from_le_bytes(f.image[4..8].try_into().unwrap())) } else { ".".into() },
        );
        std::fs::write(&source, text).unwrap();
        let mut flags = target(isa);
        let addresses = "-fuse-ld=lld -Wl,--section-start=.text=0x10000 -Wl,--section-start=.ram=0x20000000 -Wl,-z,separate-code";
        flags.extend(addresses.split(' ').map(String::from));
        flags.extend([source.to_str().unwrap().to_string(), "-o".into(), made.to_str().unwrap().into()]);
        run(&clang(), &flags.iter().map(String::as_str).collect::<Vec<_>>());
        std::fs::rename(made, &wrapped).unwrap();
    }
    wrapped
}

/// What the translated code is told to have every block interpreted, and every
/// third one.
pub const INTERPRETED: &str = "NH_START(f,b)=NH_UNKNOWN";
pub const MIXED: &str = "NH_START(f,b)=(((f)*5+(b))%3?((f)+1u)<<16|(b):NH_UNKNOWN)";
/// The chip is asked each time and every round of a loop is carried out, also where the
/// chip has said what will come.
pub const ASKED: &str = "NH_ASK=1";
