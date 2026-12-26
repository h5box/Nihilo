//! What `translate` promises beside right instructions: it refuses what it does
//! not understand, gives the same bytes for the same image, and changes few files
//! when little has changed.

mod cpu;

use cpu::{Random, directory, firmware, firmware_for, mcu, simulator_for};
use nihilo_ir::{CoreCycles, McuInfo, MemoryCache, MemoryRange, MemoryWindow, UnitBus};
use nihilo_native::{Firmware, aot};
use std::process::Command;

const PLAIN: &str = "#include \"firmware.h\"\nint main(void) { return 42; }\n";

#[test]
fn what_is_refused() {
    let f = firmware("rv32ec", "-Os", &[("main.c", PLAIN)]);
    let good = mcu("rv32ec");
    let seen =
        |base, bytes, of| McuInfo { windows: vec![MemoryWindow { base, bytes, of, no_lookup: false, no_allocate: false }], ..good.clone() };
    let cached = |bytes, line, ways| McuInfo { cache: Some(MemoryCache { bytes, line, ways, oldest: false }), ..good.clone() };
    let takes = |cycles| McuInfo { cycles: Some(cycles), ..good.clone() };
    let usual = CoreCycles::default();
    let cases: &[(&str, McuInfo)] = &[
        (
            "its `cycles` cannot be: each instruction takes 1 to 40 cycles, a division by 0 with the zeros of its divisor, too",
            takes(CoreCycles { divide: 9, divisor_zeros: 1, ..usual }),
        ),
        (
            "its `cycles` cannot be: each instruction takes 1 to 40 cycles, a division by 0 with the zeros of its divisor, too",
            takes(CoreCycles { load: 0, ..usual }),
        ),
        (
            "its `cycles` cannot be: each instruction takes 1 to 40 cycles, a division by 0 with the zeros of its divisor, too",
            takes(CoreCycles { divide: 41, ..usual }),
        ),
        (
            "its `cycles` cannot be: each instruction takes 1 to 40 cycles, a division by 0 with the zeros of its divisor, too",
            takes(CoreCycles { load_use: 255, ..usual }),
        ),
        (
            "its `cycles` cannot be: a store takes 1 at a unit of the chip and 2 in RAM, the wrong way round",
            takes(CoreCycles { unit_store: 1, ..usual }),
        ),
        ("its `cycles` cannot be: a taken branch takes 3 and a jump 4, the wrong way round", takes(CoreCycles { jump: 4, ..usual })),
        (
            "`cycles` is for cores of RISC-V; those of `cortex-m4` are known",
            McuInfo { isa: "cortex-m4".into(), cycles: Some(usual), ..good.clone() },
        ),
        ("the instruction set `rv32g` is not known", McuInfo { isa: "rv32g".into(), ..good.clone() }),
        ("the instruction set `` is not known", McuInfo { isa: String::new(), ..good.clone() }),
        ("the instruction set `rv64ic` is not known", McuInfo { isa: "rv64ic".into(), ..good.clone() }),
        ("the instruction set `rv32ecv` is not known", McuInfo { isa: "rv32ecv".into(), ..good.clone() }),
        ("flash has 65535 bytes at 0x10000, which are not whole words", McuInfo { flash_bytes: 65535, ..good.clone() }),
        ("flash has 65536 bytes at 0x10002, which are not whole words", McuInfo { flash_base: 0x10002, ..good.clone() }),
        (
            "the RAM for data has 6 bytes at 0x10000000, which are not whole words",
            McuInfo { data_ram: Some(MemoryRange { base: 0x1000_0000, bytes: 6 }), ..good.clone() },
        ),
        (
            "RAM and the RAM for data overlap at 0x20004000",
            McuInfo { data_ram: Some(MemoryRange { base: 0x2000_4000, bytes: 0x8000 }), ..good.clone() },
        ),
        (
            "the RAM and the RAM for data have 32768 and 2147483644 bytes, too many",
            McuInfo { data_ram: Some(MemoryRange { base: 0x3000_0000, bytes: 0x7fff_fffc }), ..good.clone() },
        ),
        ("RAM has 0 bytes at 0x20000000, which are not whole words", McuInfo { ram_bytes: 0, ..good.clone() }),
        ("RAM has 1022 bytes at 0x20000000, which are not whole words", McuInfo { ram_bytes: 1022, ..good.clone() }),
        ("RAM has 32768 bytes at 0x20000001, which are not whole words", McuInfo { ram_base: 0x2000_0001, ..good.clone() }),
        ("RAM has 32768 bytes at 0xffffc000, which is beyond 32 bits", McuInfo { ram_base: 0xffff_c000, ..good.clone() }),
        ("flash and RAM overlap", McuInfo { ram_base: 0x1_fffc, ..good.clone() }),
        ("flash and a window overlap at 0x1fffc", seen(0x1_fffc, 8, 0x2000_0000)),
        ("no cache has 1024 bytes in lines of 24 and 1 places for each", cached(1024, 24, 1)),
        ("no cache has 100 bytes in lines of 8 and 1 places for each", cached(100, 8, 1)),
        ("no cache has 96 bytes in lines of 8 and 5 places for each", cached(96, 8, 5)),
        ("no cache has 96 bytes in lines of 8 and 0 places for each", cached(96, 8, 0)),
        (
            "a bus has 16 bytes at 0xfffffff8, which is nothing or beyond 32 bits",
            McuInfo { buses: vec![UnitBus { base: 0xffff_fff8, bytes: 16, load: 1, store: 1 }], ..good.clone() },
        ),
        ("65537 bytes of 65536 in the flash are rewritable", McuInfo { rewritable: 65537, ..good.clone() }),
        ("there is a cache for data but none for instructions", McuInfo { data_cache: cached(1024, 32, 1).cache, ..good.clone() }),
        ("no cache has 96 bytes in lines of 24 and 1 places for each", McuInfo { data_cache: cached(96, 24, 1).cache, ..cached(96, 8, 1) }),
        ("a window has 6 bytes at 0x0, which are not whole words", seen(0, 6, 0x2000_0000)),
        ("a window has 8 bytes at 0xfffffffc, which is beyond 32 bits", seen(0xffff_fffc, 8, 0x2000_0000)),
        ("the window at 0x0 shows 8 bytes from 0x20007ffc on, which are neither all flash nor all RAM", seen(0, 8, 0x2000_7ffc)),
        ("flash and RAM overlap", McuInfo { ram_base: 0x8004, ..good.clone() }),
        ("flash and RAM overlap", McuInfo { ram_base: 0, ram_bytes: 0x10_0000, ..good.clone() }),
        ("bytes at 0x10000 are not in the flash of the chip", McuInfo { flash_base: 0, ..good.clone() }),
        ("bytes at 0x10000 are not in the flash of the chip", McuInfo { flash_bytes: 64, ..good.clone() }),
    ];
    for (why, mcu) in cases {
        let found = aot::translate(&f, mcu, "test_chip").unwrap_err();
        let [d] = &found.0[..] else { panic!("{why}: {found:#?}") };
        assert_eq!(d.code, "S013");
        assert!(d.message.starts_with("the firmware cannot be translated: ") && d.message.ends_with(why), "{why}: {}", d.message);
    }
    // Memories side by side are none that overlap.
    for ram_base in [0x2_0000, 0x8000] {
        assert!(aot::translate(&f, &McuInfo { ram_base, ..good.clone() }, "test_chip").is_ok());
    }
    let gone = Firmware { elf: f.elf.with_extension("gone"), ..f.clone() };
    let found = aot::translate(&gone, &good, "test_chip").unwrap_err();
    assert_eq!(found.0[0].code, "T001", "{found:#?}");
}

/// Symbols and sections with wrong numbers lead to other blocks or to an error,
/// never to a panic.
#[test]
fn damaged_files() {
    let good = firmware("rv32ec", "-Os", &[("main.c", PLAIN)]);
    let bytes = std::fs::read(&good.elf).unwrap();
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    // Where addresses and sizes stand: in the headers of sections, and in symbols.
    let headers: Vec<usize> = (0..word(48) >> 16).map(|n| (word(32) + 40 * n) as usize).collect();
    let mut numbers: Vec<usize> = headers.iter().flat_map(|h| [h + 12, h + 20]).collect();
    let symbols = headers.iter().find(|h| word(**h + 4) == 2).unwrap();
    let (table, size) = (word(symbols + 16), word(symbols + 20));
    numbers.extend((table..table + size).step_by(16).flat_map(|at| [at as usize + 4, at as usize + 8]));

    let elf = directory("translate-damaged").join("damaged.elf");
    let mut random = Random(11);
    let mut fine = 0;
    let flash_bytes = good.image.len() as u32;
    // The second time it ends where the address space does.
    for flash_base in [good.base, flash_bytes.wrapping_neg()] {
        let f = Firmware { elf: elf.clone(), base: flash_base, ..good.clone() };
        let mcu = McuInfo { flash_base, flash_bytes, ..mcu("rv32ec") };
        let end = flash_base.wrapping_add(flash_bytes);
        for _ in 0..300 {
            let mut bad = bytes.clone();
            for _ in 0..1 + random.below(20) {
                let at = *random.pick(&numbers);
                let any = random.next();
                let near = *random.pick(&[0, 1, 2, flash_base, flash_base + 2, end, end.wrapping_sub(2), i32::MAX as u32, any]);
                bad[at..at + 4].copy_from_slice(&near.wrapping_add(random.below(3)).wrapping_sub(1).to_le_bytes());
            }
            std::fs::write(&elf, &bad).unwrap();
            match aot::translate(&f, &mcu, "test_chip") {
                Ok(files) => fine += usize::from(files.len() > 2),
                Err(found) => assert_eq!(found.0[0].code, "T001", "{found:#?}"),
            }
        }
    }
    assert!((100..600).contains(&fine), "{fine} with code in it");
}

/// Both memories where a sum of address and size is one more than fits.
#[test]
fn at_the_end_of_the_address_space() {
    let mcu = McuInfo { flash_base: 0x1_0000, flash_bytes: 0x1_0000, ram_base: 0xffff_8000, ram_bytes: 0x8000, ..mcu("rv32ec") };
    // All of the RAM is static data; the start-up code keeps its return address in
    // a part of it that nobody else needs.
    let source = "#include \"firmware.h\"\nuint8_t all[0x8000 - 256];\n\
                  int main(void) { all[0] = 1; return all[0] + all[sizeof all - 1] == 1 ? 42 : 1; }\n";
    let f = firmware_for(&mcu, &["-Os"], &[("main.c", source)]);
    let full = Firmware { ram_bytes: mcu.ram_bytes, ..f.clone() };
    let files = aot::translate(&full, &mcu, "test_chip").unwrap();
    assert!(files.last().unwrap().1.contains(" NH_RAM_SIZE, 0xffffffffu, "), "the stack is always too low then");
    let out = Command::new(simulator_for(&mcu, &f, &[])).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("code 42 "), "{said}");
}

/// Two ways through the same bytes that meet again: with a0 set, the half word
/// makes a 4-byte instruction without effect out of itself and `c.addi a0, 1`.
#[test]
fn code_that_overlaps() {
    let source = "#include \"firmware.h\"\nint over(int);\n\
                  __asm__(\".text\\n.type over, @function\\nover: beqz a0, 1f\\n.half 0x0013\\n\"\n\
                  \"1: c.addi a0, 1\\n c.addi a0, 2\\n ret\\n.size over, . - over\\n\");\n\
                  int main(void) { return over(0) == 3 && over(5) == 7 ? 42 : 1; }\n";
    let f = firmware("rv32ec", "-Os", &[("main.c", source)]);
    let out = Command::new(simulator_for(&mcu("rv32ec"), &f, &[])).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("code 42 "), "{said}");
}

/// What follows a store may stand in another C function, and read through a register for which the one
/// with the store has no use.
#[test]
fn a_store_and_what_follows() {
    let between = "addi a5, a5, 1\n".repeat(400);
    let source = format!(
        ".text\n.globl main\n.type main, @function\nmain: lui a2, 0x40000\naddi t1, a2, 0x20\nlw a0, (t1)\nj 2f\n\
         1: lw a1, (t1)\nsub a0, a1, a0\naddi a0, a0, 42\nret\n{between}2: sw a1, 8(a2)\nj 1b\n.size main, . - main\n"
    );
    let f = firmware("rv32ec", "-Os", &[("main.s", &source)]);
    let out = Command::new(simulator_for(&mcu("rv32ec"), &f, &[])).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("code 42 "), "{said}");
}

const FUNCTIONS: usize = 60;

/// Many functions of about 40 instructions, one of which computes with `constant`.
fn long(changed: usize, constant: u32) -> String {
    let mut text = "#include \"firmware.h\"\nvolatile uint32_t v[8];\n".to_string();
    for n in 0..FUNCTIONS {
        let c = if n == changed { constant } else { 0x700 };
        text += &format!("__attribute__((noinline)) void f{n}(void) {{ for (int i = 0; i < 9; i++) {{");
        for i in 0..8 {
            text += &format!(" v[{i}] = (v[{}] ^ {c}) + {};", (i + n) % 8, n * 8 + i);
        }
        text += " } }\n";
    }
    text += "int main(void) {";
    (0..FUNCTIONS).for_each(|n| text += &format!(" f{n}();"));
    text + " return 42; }\n"
}

#[test]
fn little_changes_little() {
    let isa = "rv32ec";
    let before = aot::translate(&firmware(isa, "-Os", &[("long.c", &long(0, 0x700))]), &mcu(isa), "test_chip").unwrap();
    assert!(before.len() > 4, "{} files", before.len());
    let names: Vec<&str> = before.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!((names[0], names[1], names[names.len() - 1]), ("interpreter.c", "code-1.c", "image.c"));
    // The same C source elsewhere and once more: the same bytes.
    let again = firmware(isa, "-Os", &[("long.c", &long(0, 0x700)), ("unused.c", "int unused;\n")]);
    assert!(aot::translate(&again, &mcu(isa), "test_chip").unwrap() == before);
    // Another constant in the middle.
    let after = firmware(isa, "-Os", &[("long.c", &long(FUNCTIONS / 2, 0x701))]);
    let after = aot::translate(&after, &mcu(isa), "test_chip").unwrap();
    assert_eq!(after.len(), before.len());
    let changed: Vec<&str> = before.iter().zip(&after).filter(|(a, b)| a != b).map(|(a, _)| a.0.as_str()).collect();
    assert!(changed.len() == 2 && changed[0].starts_with("code-") && changed[1] == "image.c", "{changed:?}");
}
