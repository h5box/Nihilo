//! The reader of ELF files: what is in a good one, and that no bad one hurts.

mod cpu;

use cpu::{Random, clang, directory, run};
use nihilo_native::elf::Elf;
use std::path::Path;

const SCRIPT: &str = "MEMORY { FLASH : ORIGIN = 0x1000, LENGTH = 4K  RAM : ORIGIN = 0x20000000, LENGTH = 1K }
ENTRY(first)
SECTIONS {
  .text : { *(.text*) } > FLASH
  .data : { *(.data*) } > RAM AT > FLASH
  .bss : { *(.bss*) } > RAM
}
";
const PROGRAM: &str = "int zeros[10];
int numbers[3] = {1, 2, 3};
int second(void) { return numbers[1] + zeros[0]; }
void first(void) { zeros[1] = second(); }
";

fn linked(dir: &Path) -> Vec<u8> {
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    std::fs::write(path("a.c"), PROGRAM).unwrap();
    std::fs::write(path("a.ld"), SCRIPT).unwrap();
    let flags = "--target=riscv32-unknown-none-elf -march=rv32ec -mabi=ilp32e -O1 -fno-common -nostdlib -fuse-ld=lld -T";
    let args: Vec<&str> = flags.split(' ').collect();
    run(&clang(), &[&args[..], &[&path("a.ld"), &path("a.c"), "-o", &path("a.elf")]].concat());
    std::fs::read(path("a.elf")).unwrap()
}

#[test]
fn reads_what_lld_writes() {
    let elf = Elf::parse(&linked(&directory("elf-good"))).unwrap();
    let symbol = |name: &str| elf.symbols.iter().find(|s| s.name == name).unwrap();
    let section = |name: &str| elf.sections.iter().find(|s| s.name == name).unwrap();
    assert_eq!(elf.entry, symbol("first").address);
    assert!(symbol("second").function && symbol("second").size > 0 && !symbol("numbers").function);
    let (text, data, bss) = (section(".text"), section(".data"), section(".bss"));
    assert!(text.executable && text.allocated && text.address == 0x1000, "{text:?}");
    assert!(!data.executable && data.allocated && (data.address, data.size) == (0x2000_0000, 12), "{data:?}");
    assert_eq!((bss.address, bss.size), (0x2000_000c, 40));
    assert!(!section(".symtab").allocated);
    // Start values are kept behind the code.
    let kept = elf.segments.iter().find(|s| s.address == 0x2000_0000).unwrap();
    assert!(kept.stored >= 0x1000 + text.size && kept.stored < 0x2000, "{kept:?}");
    assert_eq!(kept.bytes[..12], [1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]);
}

/// Cut off anywhere, or with bytes changed at random: never a panic.
#[test]
fn survives_broken_files() {
    let good = linked(&directory("elf-broken"));
    for length in 0..good.len() {
        assert!(Elf::parse(&good[..length]).is_err(), "cut at {length}");
    }
    let mut random = Random(7);
    let (mut fine, mut refused) = (0, 0);
    for round in 0..200_000 {
        let mut bad = good.clone();
        for _ in 0..1 + random.below(3) {
            // Most changes go where the numbers are: the header and the two tables.
            let tables = [0, u32::from_le_bytes(good[28..32].try_into().unwrap()), u32::from_le_bytes(good[32..36].try_into().unwrap())];
            let at = if round % 4 == 0 { random.below(bad.len() as u32) } else { *random.pick(&tables) + random.below(200) };
            let value = *random.pick(&[0, 1, 0x7f, 0x80, 0xff, random.0 as u8]);
            if let Some(b) = bad.get_mut(at as usize) {
                *b = value;
            }
        }
        match Elf::parse(&bad) {
            Ok(_) => fine += 1,
            Err(why) => {
                assert!(!why.is_empty());
                refused += 1;
            }
        }
    }
    assert!(fine > 1000 && refused > 1000, "{fine} {refused}");
}

#[test]
fn refuses_other_files() {
    let good = linked(&directory("elf-other"));
    let changed = |at: usize, value: u8| {
        let mut other = good.clone();
        other[at] = value;
        Elf::parse(&other).unwrap_err()
    };
    assert_eq!(Elf::parse(b"").unwrap_err(), "the header lies outside of the file");
    assert_eq!(changed(1, b'e'), "this is no ELF file");
    // 64 bits; most significant byte first; x86-64; an object
    for (at, value) in [(4, 2), (5, 2), (18, 62), (16, 1)] {
        assert_eq!(changed(at, value), "this is no program for RV32 or Arm");
    }
}
