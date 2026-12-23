//! Bytes that are hardly a program: instructions with any fields, half words at
//! random, and symbols of functions wherever it happens. More often than chance
//! would have it, they do what the translator treats in a special way: accesses
//! relative to x2 and x8, and to addresses that are known ahead of time.

use super::Random;
use std::fmt::Write;

/// Assembly that defines `noise` and `noise_end`, with so many instructions
/// between them. Before and behind it is nothing, so that few ways out lead into
/// code that means something.
pub fn noise(seed: u64, isa: &str, count: usize) -> String {
    let mut r = Random(seed);
    let compressed = isa.contains('c');
    let mut text = ".section .text.noise, \"ax\", @progbits\n.balign 4\n.fill 1024, 4\n".to_string();
    text += ".globl noise, noise_end\nnoise:\n";
    // Whether the function looks as if x8 pointed into the stack.
    let mut framed = false;
    for i in 0..count {
        if r.below(20) == 0 {
            let kind = if r.below(4) == 0 { "notype" } else { "function" };
            let _ = writeln!(text, ".type n{i}, @{kind}\n.size n{i}, {}\nn{i}:", r.below(300));
            framed = r.below(3) == 0;
        }
        if compressed && !framed && r.below(5) < 2 {
            let _ = writeln!(text, ".half {:#x}", r.next() & 0xffff);
        } else {
            let word = word(&mut r, isa, framed);
            // Not aligned, so not with .word.
            let _ = writeln!(text, ".half {:#x}, {:#x}", word & 0xffff, word >> 16);
        }
    }
    text + ".balign 4\nnoise_end:\n.fill 1024, 4\n"
}

/// A 4-byte instruction, sometimes one that does not exist.
fn word(r: &mut Random, isa: &str, framed: bool) -> u32 {
    let few = isa.starts_with("rv32e") && r.below(30) != 0;
    let register = |r: &mut Random| r.below(if few { 16 } else { 32 });
    let (rd, rs1, rs2) = (register(r), register(r), register(r));
    let rd = if framed && rd == 8 { 9 } else { rd };
    let base = if r.below(2) == 0 { *r.pick(&[2, 8]) } else { rs1 };
    let three = |function: u32, opcode: u32| rs2 << 20 | rs1 << 15 | function << 12 | rd << 7 | opcode;
    // Mostly small and whole words, so that accesses hit something.
    let anywhere = r.next() & 0xffff_f000 | 0x37;
    let small = if r.below(6) == 0 { r.next() } else { (r.below(64) * 4).wrapping_sub(128) } & 0xfff;
    match r.below(18) {
        0..4 => small << 20 | base << 15 | *r.pick(&[0, 1, 2, 2, 2, 4, 5]) << 12 | rd << 7 | 0x03,
        4..6 => small >> 5 << 25 | rs2 << 20 | base << 15 | *r.pick(&[0, 1, 2, 2]) << 12 | (small & 31) << 7 | 0x23,
        // addi x8, x2, 16; lw x8, 16(x2); addi x2, x2, -16
        6 => small << 20 | 2 << 15 | *r.pick(&[8 << 7 | 0x13, 2 << 12 | 8 << 7 | 0x03, 2 << 7 | 0x13]),
        7..9 => match r.below(8) {
            shift @ (1 | 5) => (r.below(2) * (shift >> 2)) << 30 | three(shift, 0x13),
            function => small << 20 | rs1 << 15 | function << 12 | rd << 7 | 0x13,
        },
        9 | 10 => three(r.below(8), 0x33),
        11 => *r.pick(&[1 << 25, 1 << 25, 1 << 30]) | three(r.below(8), 0x33),
        // The middle of the RAM, the start of REG_PAGE, code nearby, anything
        12 => *r.pick(&[0x2000_1037, 0x4000_2037, 0x0000_0017, anywhere]) | rd << 7,
        // Up to 120 bytes ahead, or back.
        13 | 14 => {
            let (back, by) = (r.below(4) == 0, r.below(60) * 2);
            let sign = if back { 0xfe00_0000 | 1 << 7 } else { 0 };
            sign | by >> 5 << 25 | rs2 << 20 | rs1 << 15 | *r.pick(&[0, 1, 4, 5, 6, 7]) << 12 | (by >> 1 & 15) << 8 | 0x63
        }
        15 => r.below(200) << 21 | rd << 7 | 0x6f,
        16 => small << 20 | rs1 << 15 | rd << 7 | 0x67,
        _ => match r.below(4) {
            0 => *r.pick(&[0x0000_0073, 0x0010_0073, 0x1050_0073, 0x0000_000f, 0x0000_100f]),
            1 => r.next(),
            // mscratch, cycle
            _ => *r.pick(&[0x340, 0xc00]) << 20 | rs1 << 15 | *r.pick(&[1, 2, 3, 5, 6, 7]) << 12 | rd << 7 | 0x73,
        },
    }
}
