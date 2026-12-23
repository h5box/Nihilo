//! What goes wrong in firmware, one thing at a time: which event reaches the
//! chip, with which address, at what time, and what it leaves untouched.

mod cpu;

use cpu::{INTERPRETED, MIXED, directory, firmware, simulator};
use nihilo_native::elf::Elf;
use nihilo_native::{Firmware, aot};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

struct Case {
    /// Extensions the chip needs, or must not have: `c`, `-m`.
    on: &'static str,
    /// Begins with 0x55 in a0, the address of `cell` in a1, that of the chip's
    /// registers in s1. A trap ends it.
    code: &'static str,
    /// What leaves the core, in the words of `trace()`; `{x+1}` stands for the
    /// address of the label x plus one. After a trap, the handler goes on behind
    /// the case.
    seen: &'static [&'static str],
    /// a0 at the end.
    result: u32,
}

const fn case(on: &'static str, code: &'static str, seen: &'static [&'static str], result: u32) -> Case {
    Case { on, code, seen, result }
}

/// Causes: 0 jump that misses an instruction, 1 nothing to fetch, 2 illegal, 3
/// ebreak, 4 load and 6 store at a wrong address, 11 (b) ecall.
const CASES: &[Case] = &[
    // Addresses that are no multiple of the size.
    case("", "at: lw a0, 1(a1)", &["trap 4 {at} {cell+1}"], 0x55),
    case("", "at: lw a0, 2(a1)", &["trap 4 {at} {cell+2}"], 0x55),
    case("", "at: lh a0, 3(a1)", &["trap 4 {at} {cell+3}"], 0x55),
    case("", "at: lhu a0, 1(a1)", &["trap 4 {at} {cell+1}"], 0x55),
    case("", "at: lw a0, 3(s1)", &["trap 4 {at} 40000003"], 0x55),
    case("", "at: sw a1, 2(a1)\n", &["trap 6 {at} {cell+2}"], 0x55),
    case("", "at: sh a1, 1(a1)\n", &["trap 6 {at} {cell+1}"], 0x55),
    case("", "at: sh a1, 11(s1)\n", &["trap 6 {at} 4000000b"], 0x55),
    case("", "la a2, main\nat: lw a0, 2(a2)", &["trap 4 {at} {main+2}"], 0x55),
    // The same through the stack pointer, which translated code checks for a
    // whole block at once.
    case("", "mv a3, sp\naddi sp, a1, 2\nlw a4, 0(a1)\nat: lw a0, 4(sp)\nmv sp, a3", &["trap 4 {at} {cell+6}"], 0x55),
    // And after the chip had its say in the same block.
    case("", "mv a3, sp\naddi sp, a1, 2\nsw a0, 8(s1)\nat: lw a0, 4(sp)\nmv sp, a3", &["w4 40000008 55 0", "trap 4 {at} {cell+6}"], 0x55),
    // Partly outside of the RAM, at both ends.
    case("", "mv a3, sp\nli sp, 0x20000008\nlw a4, 4(sp)\nlw a0, -12(sp)\nmv sp, a3", &["r4 1ffffffc deadbeef 0"], 0xdeadbeef),
    case("", "mv a3, sp\nli sp, 0x20000008\nsb a0, -9(sp)\nlh a4, 6(sp)\nmv sp, a3", &["w1 1fffffff 55 0"], 0x55),
    case("", "mv a3, sp\nli sp, 0x20007ff8\nlw a4, 4(sp)\nlw a0, 8(sp)\nmv sp, a3", &["r4 20008000 deadbeef 0"], 0xdeadbeef),
    case("", "mv a3, sp\nli sp, 0x20007ffc\nsb a0, 3(sp)\nlbu a0, 4(sp)\nmv sp, a3", &["r1 20008000 deadbeef 0"], 0xef),
    case("", "mv a3, sp\nli sp, 0x20007ff8\nsw a0, 8(sp)\nlbu a0, 7(sp)\nmv sp, a3", &["w4 20008000 55 0"], 0x55),
    // The cell has kept its value.
    case("", "lw a0, 0(a1)", &[], 0x12345678),
    // Instructions that are none.
    case("c", "at: .2byte 0", &["trap 2 {at} 0"], 0x55),
    case("-c", "at: .4byte 0", &["trap 2 {at} 0"], 0x55),
    case("", "at: .4byte 0xffffffff", &["trap 2 {at} ffffffff"], 0x55),
    case("-m", "at: .4byte 0x02b50533 # mul a0, a0, a1", &["trap 2 {at} 2b50533"], 0x55),
    case("m", "li a1, 3\n.4byte 0x02b50533 # mul a0, a0, a1", &[], 0xff),
    case("e", "at: .4byte 0x01050533 # add a0, a0, x16", &["trap 2 {at} 1050533"], 0x55),
    case("-e", "li x16, 5\n.4byte 0x01050533 # add a0, a0, x16", &[], 0x5a),
    // Calls of the environment.
    case("", "at: ecall", &["trap b {at} 0"], 0x55),
    case("", "at: ebreak", &["trap 3 {at} 0"], 0x55),
    case("", "la t0, there\ncsrw mepc, t0\nmret\nli a0, 1\nthere:", &["csrw 341 {there} 1", "mret {there} 0 0"], 0x55),
    // Jumps to where nothing is.
    case("", "li t0, 0x30000000\njr t0", &["trap 1 30000000 30000000"], 0x55),
    case("", "li a0, 0x30000000\nbehind: jalr a0, 4(a0)", &["trap 1 30000004 30000004"], u32::MAX),
    case("", "la t0, there + 1 # bit 0 does not count\njr t0\nli a0, 1\nthere:", &[], 0x55),
    case("-c", "la t0, there + 2\nat: jalr a0, 0(t0)\nthere:", &["trap 0 {at} {there+2}"], 0x55),
    case("-c", "at: .4byte 0x00000163 # beqz x0, at + 2", &["trap 0 {at} {at+2}"], 0x55),
    case("-c", ".4byte 0x00001163 # bnez x0, .+2: not taken", &[], 0x55),
    case("c", "la t0, there + 2\njr t0\nthere: .2byte 0, 1 # c.nop", &[], 0x55),
    // Into data that happens to be code: a constant, a variable.
    case("", "la t0, constant\njalr t0", &[], 77),
    case("", "la t0, variable\njalr t0", &[], 78),
    case("", "la t0, zeros\njr t0", &["trap 2 {zeros} 0"], 0x55),
    // Over the end of the memories.
    case("c", "li t0, 0x20007ffe\nli a2, 1 # c.nop\nsh a2, 0(t0)\njr t0", &["trap 1 20008000 20008000"], 0x55),
    case("c", "li t0, 0x20007ffe\nli a2, 0x13\nsh a2, 0(t0)\njr t0", &["trap 1 20007ffe 20007ffe"], 0x55),
    case("-c", "li t0, 0x20007ffc\nli a2, 0x13 # nop\nsw a2, 0(t0)\njr t0", &["trap 1 20008000 20008000"], 0x55),
    case("c", "li t0, 0x1fffe\njr t0", &["trap 1 1fffe 1fffe"], 0x55),
    case("", "li t0, 0x1fffc\njr t0", &["trap 2 1fffc ffffffff"], 0x55),
    // Addresses outside of both memories, and the flash: the chip decides.
    case("", "li t0, 0x50000000\nlw a0, 0(t0)", &["r4 50000000 deadbeef 0"], 0xdeadbeef),
    case("", "li t0, 0x50000000\nlb a0, 0(t0)", &["r1 50000000 deadbeef 0"], 0xffffffef),
    case("", "li t0, 0x50000000\nlhu a0, 0(t0)", &["r2 50000000 deadbeef 0"], 0xbeef),
    case("", "la t0, constant\nli a2, -1\nsw a2, 0(t0)", &["w4 {constant} ffffffff 0"], 0x55),
    case("", "la t0, constant\nli a2, -2\nsb a2, 1(t0)", &["w1 {constant+1} fe 0"], 0x55),
    case("", "la t0, constant\njalr t0", &[], 77),
    case("", "li t0, 0x20008000\nlw a0, 0(t0)", &["r4 20008000 deadbeef 0"], 0xdeadbeef),
    case("", "li t0, 0x20000000\nsw a0, -4(t0)", &["w4 1ffffffc 55 0"], 0x55),
    case("", "li t0, 0x1fffc\nlw a0, 0(t0)", &[], u32::MAX),
    // Control registers: which ones, and who only reads.
    case("", "csrr a0, 0x7c0", &["csrs 7c0 0 0"], 0),
    case("", "csrw mscratch, a0", &["csrw 340 55 1"], 0x55),
    case("", "li a2, -2\ncsrrw a0, mscratch, a2", &["csrw 340 fffffffe 1"], 0x55),
    case("", "csrrc a0, mscratch, x0", &["csrc 340 0 0"], u32::MAX - 1),
    case("", "csrrs a0, mscratch, a0", &["csrs 340 55 1"], u32::MAX - 1),
    case("", "csrwi mscratch, 0", &["csrw 340 0 1"], 0x55),
    case("", "csrrsi a0, mscratch, 21", &["csrs 340 15 1"], 0),
    case("", "csrrci a0, mscratch, 0", &["csrc 340 0 0"], 21),
    case("", "csrrci a0, mscratch, 5", &["csrc 340 5 1"], 21),
    case("", "csrr a0, mscratch", &["csrs 340 0 0"], 16),
];

/// Labels that a case may have.
const LABELS: [&str; 4] = ["at", "there", "behind", "after"];

/// The cases that make sense on a chip, one after the other. Before each one,
/// its number goes to a register of the chip, and a0 after it.
///
/// A symbol in the code would be the start of a block, and hide what happens in
/// the middle of one. So labels stay with the assembler, and a table says how far
/// behind `main` they are.
fn program(isa: &str) -> (String, Vec<&'static Case>) {
    let fits = |on: &str| match on.strip_prefix('-') {
        Some(without) => !isa.contains(without),
        None => isa.contains(on),
    };
    let cases: Vec<&Case> = CASES.iter().filter(|c| fits(c.on)).collect();
    let mut text = "
.data
.p2align 2
cell: .4byte 0x12345678, 0x9abcdef0
variable: li a0, 78
ret
.bss
.p2align 2
zeros: .zero 16
.section .rodata
.p2align 2
constant: li a0, 77
ret
.text
.p2align 2
handler:
    csrw mepc, s0
    mret
.globl main
.type main, @function
main:
    li s1, 0x40000000
    la t0, handler
    csrw mtvec, t0
"
    .to_string();
    let mut table = ".size main, . - main\n.section .rodata\n.p2align 2\nplaces:\n".to_string();
    for (n, c) in cases.iter().enumerate() {
        let mut code = c.code.to_string();
        for label in LABELS {
            let has = label == "after" || code.contains(&format!("{label}:"));
            table += &if has { format!(".4byte .L{label}_{n} - main\n") } else { ".4byte 0\n".into() };
            code = code.replace(&format!("{label}:"), &format!(".L{label}_{n}:"));
            code = code.replace(&format!(", {label}\n"), &format!(", .L{label}_{n}\n"));
            code = code.replace(&format!(", {label} +"), &format!(", .L{label}_{n} +"));
        }
        // A block starts with the case.
        text += &format!(
            "li t0, {n}\nsw t0, 8(s1)\nla s0, .Lafter_{n}\nli a0, 0x55\nla a1, cell\nli ra, 0\nj 1f\n\
             1: {code}\n.Lafter_{n}: sw a0, 8(s1)\n"
        );
    }
    text += "csrw mtvec, x0\nli a0, 42\nj leave\n";
    (text + &table, cases)
}

/// Addresses of symbols, and of the labels of each case as `at_3`.
fn addresses(f: &Firmware, cases: usize) -> BTreeMap<String, u32> {
    let elf = Elf::parse(&std::fs::read(&f.elf).unwrap()).unwrap();
    let mut found: BTreeMap<String, u32> = elf.symbols.into_iter().map(|s| (s.name, s.address)).collect();
    let (main, places) = (found["main"], (found["places"] - f.base) as usize);
    let words = f.image[places..].chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
    for (i, offset) in words.take(LABELS.len() * cases).enumerate().filter(|(_, offset)| *offset != 0) {
        found.insert(format!("{}_{}", LABELS[i % LABELS.len()], i / LABELS.len()), main + offset);
    }
    found
}

/// `{there+2}` in the expected text.
fn filled(text: &str, places: &BTreeMap<String, u32>, n: usize) -> String {
    let Some((before, rest)) = text.split_once('{') else { return text.into() };
    let (name, after) = rest.split_once('}').unwrap();
    let (name, more) = name.split_once('+').map_or((name, 0), |(name, more)| (name, more.parse().unwrap()));
    let own = format!("{name}_{n}");
    let at = places.get(&own).or_else(|| places.get(name)).unwrap_or_else(|| panic!("no label {name}")) + more;
    format!("{before}{at:x}{}", filled(after, places, n))
}

fn trace(exe: &Path, dir: &Path, args: &[&str]) -> Vec<String> {
    let file = dir.join("trace");
    let out = Command::new(exe).args(args).arg("--trace").arg(&file).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success() && said.contains("code 42 "), "{said}");
    std::fs::read_to_string(file).unwrap().lines().map(String::from).collect()
}

const WAYS: [(&str, &[&str]); 3] = [("translated", &[]), ("interpreted", &[INTERPRETED]), ("mixed", &[MIXED])];

#[test]
fn one_at_a_time() {
    let dir = directory("faults");
    for isa in ["rv32ec", "rv32imc", "rv32i"] {
        let (text, cases) = program(isa);
        let f = firmware(isa, "-Os", &[("faults.s", &text)]);
        let places = addresses(&f, cases.len());
        let mut expected = Vec::new();
        for (n, c) in cases.iter().enumerate() {
            expected.push(format!("w4 40000008 {n:x} 0"));
            for line in c.seen {
                expected.push(filled(line, &places, n));
                if line.starts_with("trap ") {
                    let back = places[&format!("after_{n}")];
                    expected.extend([format!("csrw 341 {back:x} 1"), format!("mret {back:x} 0 0")]);
                }
            }
            let result = places.get(&format!("behind_{n}")).map_or(c.result, |at| at + 4);
            expected.push(format!("w4 40000008 {result:x} 0"));
        }
        let mut first: Option<Vec<String>> = None;
        for (way, defines) in WAYS {
            let exe = simulator(isa, &f, defines);
            for args in [&[][..], &["--cut", "one"], &["--cut", "7"]] {
                let seen = trace(&exe, &dir, args);
                if let Some(first) = &first {
                    assert!(seen == *first, "{isa} {way} {args:?}: other times");
                    continue;
                }
                let plain: Vec<&str> = seen.iter().map(|l| l.split_once(' ').unwrap().1).collect();
                // Without the start, mtvec, and the end.
                let plain = &plain[2..plain.len() - 2];
                for (i, (a, b)) in plain.iter().zip(&expected).enumerate() {
                    let case = plain[..i].iter().filter(|l| l.starts_with("w4 40000008")).count() / 2;
                    assert_eq!(a, b, "{isa} {way}, in\n{}\n", cases[case.min(cases.len() - 1)].code);
                }
                assert_eq!(plain.len(), expected.len());
                first = Some(seen);
            }
        }
        println!("{isa}: {} cases", cases.len());
    }
}

/// What an instruction would have done has not happened, so `retired` does not
/// count it.
#[test]
fn what_fails_is_not_counted() {
    // With the instructions that come before.
    let cases = [("ecall", 0), ("ebreak", 0), (".4byte -1", 0), ("lw a0, 1(a1)", 0), ("sh a0, 1(a1)", 0), ("lui t0, 0x30000\njr t0", 2)];
    const HANDLER: u64 = 2;
    let image = |failing: bool| {
        let mut text = ".option norvc\n.text\n.p2align 2\nhandler: csrw mepc, s0\nmret\n.globl main\n.type main, @function\nmain:\n\
                        la a1, handler\ncsrw mtvec, a1\n"
            .to_string();
        for (n, (code, _)) in cases.iter().enumerate() {
            text += &format!("la s0, after_{n}\n{}\nafter_{n}:\n", if failing { code } else { "" });
        }
        firmware("rv32ec", "-Os", &[("count.s", &(text + "csrw mtvec, x0\nli a0, 42\nj leave\n.size main, . - main\n"))])
    };
    let (with, without) = (image(true), image(false));
    for (way, defines) in WAYS {
        let retired = |f: &Firmware| -> u64 {
            let out = Command::new(simulator("rv32ec", f, defines)).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            said.split_once(" retired ").and_then(|(_, n)| n.split(' ').next()?.parse().ok()).unwrap_or_else(|| panic!("{said}"))
        };
        let expected: u64 = cases.iter().map(|(_, before)| before + HANDLER).sum();
        assert_eq!(retired(&with) - retired(&without), expected, "{way}");
    }
}

/// Cycles from one read of the clock to the next, with something in between, by
/// the table in `nh_cpu.h` and what `interp.h` adds to it for events. All
/// instructions have 4 bytes unless said otherwise.
#[test]
fn what_events_cost() {
    // Without wait states, and how often these come on top. The first read is
    // among them, and for a trap the two instructions of the handler.
    const READ: (u64, u64) = (2, 1);
    const HANDLER: (u64, u64) = (1 + 3, 1 + 2);
    let cases: &[(&str, &str, u64, u64)] = &[
        ("", "nop", 1, 1),
        ("c", ".option rvc\nc.nop\n.option norvc", 1, 0),
        ("", "lw a0, 0(a1)", 2, 1),
        ("", "sw a0, 0(a1)", 2, 1),
        ("", "lw a0, 8(s1)", 2, 1),
        ("", "j 1f\nnop\n1:", 3, 2),
        ("", "beq x0, x0, 1f\nnop\n1:", 3, 2),
        ("", "bne x0, x0, 1f\n1:", 1, 1),
        ("", "la t0, 1f\njr t0\nnop\n1:", 1 + 1 + 3, 1 + 1 + 2),
        // To RAM and back: fetching there needs no wait states, jumping there does.
        ("", "la t0, in_ram\njalr t0", 1 + 1 + 3 + 1 + 3, 1 + 1 + 2),
        ("", "csrr a0, mscratch", 1, 1),
        ("", "la t0, 1f\ncsrw mepc, t0\nmret\n1:", 1 + 1 + 1 + 3, 1 + 1 + 1 + 2),
        ("", "ecall", HANDLER.0 + 1, HANDLER.1 + 1),
        ("", "ebreak", HANDLER.0 + 1, HANDLER.1 + 1),
        ("c", ".option rvc\nc.ebreak\n.option norvc", HANDLER.0 + 1, HANDLER.1),
        ("", ".4byte -1", HANDLER.0 + 1, HANDLER.1 + 1),
        ("", "lw a0, 1(a1)", HANDLER.0 + 1, HANDLER.1 + 1),
        ("", "sh a0, 1(a1)", HANDLER.0 + 1, HANDLER.1 + 1),
        ("", "li t0, 0x30000000\njr t0", HANDLER.0 + 1 + 3 + 1, HANDLER.1 + 1 + 2),
        ("-c", "li t0, 2\njr t0", HANDLER.0 + 1 + 1, HANDLER.1 + 1 + 1),
        ("", "la t0, zeros\njr t0", HANDLER.0 + 1 + 1 + 3 + 1, HANDLER.1 + 1 + 1 + 2),
    ];
    let dir = directory("faults-cost");
    for isa in ["rv32ec", "rv32i"] {
        let cases: Vec<_> = cases.iter().filter(|c| c.0.is_empty() || (c.0 == "c") == isa.contains('c')).collect();
        let mut text = ".option norvc\n.data\n.p2align 2\ncell: .4byte 7, 8\nin_ram: nop\nret\n.bss\n.p2align 2\nzeros: .zero 16\n\
                        .text\n.p2align 2\nhandler: csrw mepc, s0\nmret\n.globl main\n.type main, @function\nmain:\n\
                        li s1, 0x40000000\nla a1, cell\nla t0, handler\ncsrw mtvec, t0\n"
            .to_string();
        for (n, (_, code, ..)) in cases.iter().enumerate() {
            text += &format!("la s0, after_{n}\nlw a2, 4(s1)\n{code}\nafter_{n}: lw a2, 4(s1)\n");
        }
        text += "csrw mtvec, x0\nli a0, 42\nj leave\n.size main, . - main\n";
        let f = firmware(isa, "-Os", &[("cost.s", &text)]);
        for (way, defines) in WAYS {
            let exe = simulator(isa, &f, defines);
            for wait in [0, 1, 3] {
                let seen = trace(&exe, &dir, &["--wait", &wait.to_string()]);
                let times = seen.iter().filter(|l| l.contains(" r4 40000004 "));
                let times: Vec<u64> = times.map(|l| l.split(' ').next().unwrap().parse().unwrap()).collect();
                assert_eq!(times.len(), 2 * cases.len());
                for ((_, code, cycles, waits), t) in cases.iter().zip(times.chunks(2)) {
                    let expected = READ.0 + cycles + (READ.1 + waits) * wait;
                    // 48 MHz, rounded down to picoseconds.
                    let found = ((t[1] - t[0]) as f64 / 20833.333).round() as u64;
                    assert_eq!(found, expected, "{isa} {way}, {wait} wait states: {code}");
                }
            }
        }
    }
}

/// The runtime compares `sp_min` with `stack_limit`; here is what it gets.
#[test]
fn a_stack_that_grows_into_static_data() {
    let source = |depth: u32| {
        format!(
            "#include \"firmware.h\"\nuint8_t table[30000];\n\
             __attribute__((noinline)) uint32_t deep(uint32_t n) {{\n    volatile uint32_t frame[12];\n    frame[n % 12] = n;\n\
             return n ? deep(n - 1) + frame[n % 12] : 0;\n}}\n\
             int main(void) {{ table[3] = 1; return deep({depth}) == {depth} * {} / 2 ? 42 : 1; }}\n",
            depth + 1
        )
    };
    for isa in ["rv32ec", "rv32imc"] {
        let mut lowest = Vec::new();
        for (depth, fits) in [(5, true), (30, true), (100, false)] {
            let f = firmware(isa, "-Os", &[("deep.c", &source(depth))]);
            assert!((30000..31000).contains(&f.ram_bytes), "{}", f.ram_bytes);
            let limit = 0x2000_0000 + f.ram_bytes;
            let files = aot::translate(&f, &cpu::mcu(isa), "test_chip").unwrap();
            let image = &files.last().unwrap().1;
            assert!(image.contains(&format!(" NH_RAM_SIZE, {limit:#x}u, ")), "the limit is part of nh_image");
            for (way, defines) in WAYS {
                let out = Command::new(simulator(isa, &f, defines)).output().unwrap();
                let said = String::from_utf8_lossy(&out.stderr).into_owned();
                let sp = said.split(" sp ").nth(1).and_then(|s| u32::from_str_radix(s.split(' ').next()?, 16).ok()).unwrap();
                assert_eq!(sp >= limit, fits, "{isa} {way}, {depth} calls deep: {sp:#x}, limit {limit:#x}");
                assert!((0x2000_0000..0x2000_8000).contains(&sp));
                // What it overwrites is not in use, so it still ends well.
                assert!(said.contains("code 42 "), "{said}");
                lowest.push(sp);
            }
        }
        assert!(lowest.chunks(3).all(|w| w[0] == w[1] && w[1] == w[2]), "{lowest:x?}");
    }
}

/// `la sp, _stack` consists of two instructions, and what the first one writes
/// is no stack pointer.
#[test]
fn half_an_address_is_no_stack_pointer() {
    // The stack ends 0x2000 + 0x7f0 above a multiple of 4096 that is static data.
    let start = ".option norvc\n.text\n.globl main\n.type main, @function\nmain:\nmv a5, sp\nlui sp, 0x20005\naddi sp, sp, 0x7f0\n\
                 addi sp, sp, -16\nsw a5, 0(sp)\nlw a5, 0(sp)\n\
                 auipc sp, 0x1fff4\naddi sp, sp, 0x700\nmv sp, a5\nli a0, 42\nret\n.size main, . - main\n.bss\n.zero 21000\n";
    let f = firmware("rv32ec", "-Os", &[("half.s", start)]);
    for (way, defines) in WAYS {
        let out = Command::new(simulator("rv32ec", &f, defines)).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(said.contains("code 42 "), "{said}");
        let sp = u32::from_str_radix(said.split(" sp ").nth(1).unwrap().split(' ').next().unwrap(), 16).unwrap();
        // The lowest one is the address that auipc and addi form together.
        assert!((0x2000_4700..0x2000_57f0).contains(&sp), "{way}: {sp:#x}");
        assert_ne!(sp & 0xfff, 0, "{way}: {sp:#x}");
    }
}
