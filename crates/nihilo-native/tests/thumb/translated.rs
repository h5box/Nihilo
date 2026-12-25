//! The same random instructions in whole programs, translated and interpreted, against QEMU. From time
//! to time a program says what all registers hold.

use super::*;
use cpu::{INTERPRETED, MIXED, cc, simulator_for};
use nihilo_ir::McuInfo;
use nihilo_native::Firmware;
use nihilo_native::elf::Elf;

const RAM_BYTES: u32 = 8192;
/// Where registers are kept to be said, and a stack.
const KEPT: u32 = DATA + 4096;
const STACK: u32 = DATA + RAM_BYTES - 1024;

impl Writer<'_> {
    fn shorts(&mut self, all: &[u32]) {
        all.iter().for_each(|i| self.put(short(*i)));
    }

    /// Says what all registers hold and what lies in the RAM. Some of them hold something else after that.
    fn tell(&mut self) {
        let large = self.chip.core != Core::M0Plus;
        self.set(7, KEPT);
        // stmia r7!, {r0-r6}
        self.put(short(0xc77f));
        // mov r0, r8 and so on up to r14, stmia r7!, {r0-r6}
        (0..7).for_each(|i| self.put(short(0x4640 | i << 3 | i)));
        self.put(short(0xc77f));
        // mrs r0, apsr; stmia r7!, {r0}
        self.put(long(0xf3ef_8000));
        self.put(short(0xc701));
        if large {
            // vstmia r7!, {s0-s31}; vmrs r0, fpscr; stmia r7!, {r0}
            self.put(long(0xeca7_0a20));
            self.put(long(0xeef1_0a10));
            self.put(short(0xc701));
        }
        // write(1, .., ..)
        self.set(2, KEPT - DATA + 4 * if large { 48 } else { 15 });
        self.set(1, DATA);
        self.shorts(&[0x2001, 0x2704, 0xdf00]);
    }
}

fn program(chip: &Chip, seed: u64, size: usize, ways: &dyn Fn(u32) -> Vec<u8>) -> Vec<u8> {
    let mut random = Random(seed);
    let kinds = kinds(chip.core, &mut random);
    let mut w = Writer { chip, random, code: Vec::new() };
    let noise = |w: &mut Writer, bytes: usize| (0..bytes / 4).flat_map(|_| w.float_number().to_le_bytes()).collect::<Vec<u8>>();
    w.code = noise(&mut w, AROUND);
    let entry = w.at();
    let vectors: Vec<u8> = [STACK, entry | 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    w.code[..8].copy_from_slice(&vectors);
    // Both begin with the same: noise in the RAM, copied from in front of the program, and in the registers.
    w.set(0, CODE);
    w.set(1, DATA);
    (0..DATA_SIZE / 16).for_each(|_| w.shorts(&[0xc83c, 0xc13c]));
    if chip.core != Core::M0Plus {
        for s in 0..32 {
            let v = w.float_number();
            w.set_single(s, v);
        }
    }
    for r in (0..15).rev() {
        let v = if r == 13 { STACK } else { w.number() };
        w.set(r, v);
    }
    // adds r0, #0
    w.put(short(0x3000));
    if !w.at().is_multiple_of(4) {
        w.put(short(0xbf00));
    }
    let more = ways(w.at());
    w.code.extend(more);
    let end = w.code.len() + 4 * size;
    let mut told = w.code.len();
    while w.code.len() < end {
        match w.random.below(20) {
            0 => w.branch(),
            1 if chip.core != Core::M0Plus => w.block(&kinds),
            _ => w.one(&kinds),
        }
        if w.code.len() - told > 200 {
            // Not behind what still says something of the next: each of the above is whole.
            w.tell();
            told = w.code.len();
        }
    }
    w.tell();
    w.shorts(&[0x202a, 0x2701, 0xdf00]);
    if !w.code.len().is_multiple_of(4) {
        w.put(short(0xbf00));
    }
    let after = noise(&mut w, AROUND);
    w.code.extend(after);
    w.code
}

/// The part written by hand, for this address.
fn by_hand(chip: &Chip, dir: &std::path::Path, at: u32) -> Vec<u8> {
    let objcopy = referee(&["llvm-objcopy", "llvm-objcopy-18", "llvm-objcopy-19", "llvm-objcopy-20"]).expect("it comes with clang");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/thumb/ways.s");
    let small = chip.symbol();
    let (cpu, target, start) = (format!("-mcpu={}", chip.cpu), format!("--target={}", chip.target), format!("-Wl,-Ttext={at:#x}"));
    run(&clang(), &[&target, &cpu, small, "-nostdlib", "-fuse-ld=lld", &start, "-Wl,-e,0", source, "-o", &path("ways.elf")]);
    run(&objcopy, &["-O", "binary", "--only-section=.text", &path("ways.elf"), &path("ways.bin")]);
    std::fs::read(path("ways.bin")).unwrap()
}

fn compare(chip: &Chip, name: &str, seed: u64, size: usize) {
    let Some(qemu) = referee(&["qemu-arm"]) else { return };
    let dir = directory(name);
    let code = program(chip, seed, size, &|at| by_hand(chip, &dir, at));
    let entry = u32::from_le_bytes(code[4..8].try_into().unwrap());
    let wrapped = cc().directory([("program.elf", elf(&code, &vec![0; RAM_BYTES as usize], entry))]).unwrap().join("program.elf");
    std::fs::set_permissions(&wrapped, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let theirs = limited(Command::new(qemu).args(["-cpu", chip.cpu]).arg(&wrapped), 60);
    assert_eq!(theirs.status.code(), Some(42), "{name}: {} {}", theirs.status, String::from_utf8_lossy(&theirs.stderr));

    let isa = chip.isa();
    let mcu = McuInfo { flash_base: CODE, flash_bytes: 1 << 18, ram_base: DATA, ram_bytes: RAM_BYTES, isa: isa.into(), ..cpu::mcu(isa) };
    // As a finished image, of which nobody knows what is code.
    let wrapped = Elf::wrap(&code, CODE, &chip.core);
    let elf = cc().directory([("firmware.elf", wrapped)]).unwrap().join("firmware.elf");
    let f = Firmware::read(&elf, &mcu).unwrap_or_else(|e| panic!("{e:#?}"));
    let part = (KEPT - DATA) as usize + 4 * if chip.core != Core::M0Plus { 48 } else { 15 };
    // Without the exceptions that have happened, which we do not collect: bits 0 to 4 and 7 of FPSCR,
    // the last word.
    let heard = |mut out: Vec<u8>| {
        if chip.core != Core::M0Plus {
            out.chunks_exact_mut(part).for_each(|report| report[part - 4] &= 0x60);
        }
        out
    };
    let theirs = heard(theirs.stdout);
    let mut before = String::new();
    for (how, define) in [("translated", "NH_AS_USUAL"), ("interpreted", INTERPRETED), ("mixed", MIXED)] {
        let ours = limited(&mut Command::new(simulator_for(&mcu, &f, &[define])), 60);
        let said = String::from_utf8_lossy(&ours.stderr).to_string();
        let ours = heard(ours.stdout);
        let differs = (0..theirs.len()).find(|i| ours.get(*i) != Some(&theirs[*i])).map(|i| i / 4 * 4);
        let word = |of: &[u8], i: usize| of.get(i..i + 4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
        let where_ = differs.map(|i| {
            let (theirs, ours) = (word(&theirs, i), word(&ours, i));
            format!("report {}, word {:#x}: {ours:x?} and not {theirs:x?}", i / part, i % part)
        });
        assert!(where_.is_none(), "{name}, seed {seed}, {how}: {} {said}", where_.unwrap());
        assert!(said.starts_with("code 42 "), "{name}, seed {seed}, {how}: {said}");
        let numbers = said.split(" runs ").next().unwrap_or_default().to_string();
        assert!(before.is_empty() || numbers == before, "{name}, seed {seed}, {how}: {numbers} instead of {before}");
        before = numbers;
    }
    println!("{name}, seed {seed}: {} reports, {before}", theirs.len() / part);
}

#[test]
fn small_core_translated() {
    compare(&M0, "whole-m0", 1, 5_000);
}

#[test]
fn large_core_translated() {
    compare(&M4, "whole-m4", 1, 10_000);
}

#[test]
fn later_core_translated() {
    compare(&M33, "whole-m33", 1, 10_000);
}

/// `SEEDS=5..50` takes others.
#[test]
#[ignore = "takes minutes"]
fn campaign_translated() {
    let seeds = std::env::var("SEEDS").unwrap_or("2..12".into());
    let (from, to) = seeds.split_once("..").expect("a range");
    for seed in from.parse::<u64>().unwrap()..to.parse().unwrap() {
        compare(&M4, "whole-campaign-m4", seed, 10_000);
        compare(&M33, "whole-campaign-m33", seed, 10_000);
        compare(&M0, "whole-campaign-m0", seed, 5_000);
    }
}
