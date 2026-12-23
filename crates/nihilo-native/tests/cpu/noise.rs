//! Bytes that are hardly a program: instructions with any fields, half words at
//! random, and symbols of functions wherever it happens. In between are pieces
//! that do what the translator treats in a special way, as no compiler would:
//! accesses relative to x2 and x8, and to addresses that are known ahead of time.

use super::Random;
use std::fmt::Write;

/// Assembly that defines `noise` and `noise_end`, with so many instructions or
/// pieces between them. Before and behind it is nothing, so that few ways out lead
/// into code that means something.
pub fn noise(seed: u64, isa: &str, count: usize) -> String {
    let compressed = isa.contains('c');
    let mut n = Noise { r: Random(seed), few: isa.starts_with("rv32e"), framed: false };
    let mut text = ".section .text.noise, \"ax\", @progbits\n.balign 4\n.fill 1024, 4\n".to_string();
    text += ".globl noise, noise_end\nnoise:\n";
    for i in 0..count {
        if n.r.below(20) == 0 {
            let kind = if n.r.below(4) == 0 { "notype" } else { "function" };
            let _ = writeln!(text, ".type n{i}, @{kind}\n.size n{i}, {}\nn{i}:", n.r.below(300));
            n.framed = n.r.below(3) == 0;
        }
        let words = match n.r.below(10) {
            0..4 if compressed && !n.framed => {
                let _ = writeln!(text, ".half {:#x}", n.r.next() & 0xffff);
                continue;
            }
            4..7 => n.piece(),
            _ => vec![n.word()],
        };
        for word in words {
            // Not aligned, so not with .word.
            let _ = writeln!(text, ".half {:#x}, {:#x}", word & 0xffff, word >> 16);
        }
    }
    text + ".balign 4\nnoise_end:\n.fill 1024, 4\n"
}

struct Noise {
    r: Random,
    /// Mostly the first sixteen registers.
    few: bool,
    /// The present function looks as if x8 pointed into the stack: nothing else
    /// ever gets there.
    framed: bool,
}

const LOAD: u32 = 0x03;
const MATH_IMM: u32 = 0x13;
const AUIPC: u32 = 0x17;
const STORE: u32 = 0x23;
const LUI: u32 = 0x37;

fn immediate(imm: u32, rs1: u32, function: u32, rd: u32, opcode: u32) -> u32 {
    (imm & 0xfff) << 20 | rs1 << 15 | function << 12 | rd << 7 | opcode
}

impl Noise {
    fn register(&mut self) -> u32 {
        let all = if self.few && self.r.below(30) != 0 { 16 } else { 32 };
        self.r.below(all)
    }
    fn target(&mut self) -> u32 {
        let rd = self.register();
        if self.framed && rd == 8 { 9 } else { rd }
    }
    /// Mostly small and whole words, so that accesses hit something.
    fn small(&mut self) -> u32 {
        match self.r.below(12) {
            0 => self.r.next(),
            1 | 2 => self.r.below(256).wrapping_sub(128),
            _ => (self.r.below(64) * 4).wrapping_sub(128),
        }
    }

    fn access(&mut self, base: u32) -> u32 {
        let (small, value, rd) = (self.small(), self.register(), self.target());
        if self.r.below(3) == 0 {
            let function = *self.r.pick(&[0, 1, 2, 2]);
            return (small >> 5 & 0x7f) << 25 | value << 20 | base << 15 | function << 12 | (small & 31) << 7 | STORE;
        }
        immediate(small, base, *self.r.pick(&[0, 1, 2, 2, 2, 4, 5]), rd, LOAD)
    }

    /// Accesses relative to a register that changes in between.
    fn piece(&mut self) -> Vec<u32> {
        let any = self.target();
        let base = *self.r.pick(&[2, 2, 8, any]);
        let from_stack = self.framed && base == 8;
        let mut words = Vec::new();
        if !from_stack && self.r.below(2) == 0 {
            // The middle of the RAM, the start of REG_PAGE, this place
            words.push(*self.r.pick(&[0x2000_1000 | LUI, 0x4000_2000 | LUI, AUIPC, AUIPC]) | base << 7);
        }
        for _ in 0..2 + self.r.below(4) {
            words.push(self.access(base));
            let small = self.small();
            match self.r.below(9) {
                0 if from_stack => words.push(immediate(small, 2, 2, 8, LOAD)),
                0 | 1 if from_stack => words.push(immediate(small, 2, 0, 8, MATH_IMM)),
                0 | 1 => words.push(immediate(small, base, 0, base, MATH_IMM)),
                2 if !from_stack => words.push(immediate(small, 2, 0, base, MATH_IMM)),
                _ => {}
            }
        }
        words
    }

    /// A 4-byte instruction, sometimes one that does not exist.
    fn word(&mut self) -> u32 {
        let (rd, rs1, rs2, small) = (self.target(), self.register(), self.register(), self.small());
        let anything = self.r.next();
        let r = &mut self.r;
        let three = |function: u32, opcode: u32| rs2 << 20 | rs1 << 15 | function << 12 | rd << 7 | opcode;
        match r.below(16) {
            0..3 => self.access(rs1),
            3..6 => match r.below(8) {
                shift @ (1 | 5) => (r.below(2) * (shift >> 2)) << 30 | three(shift, MATH_IMM),
                function => immediate(small, rs1, function, rd, MATH_IMM),
            },
            6 | 7 => three(r.below(8), 0x33),
            8 | 9 => *r.pick(&[1 << 25, 1 << 25, 1 << 30]) | three(r.below(8), 0x33),
            10 => anything & 0xffff_f000 | *r.pick(&[LUI, AUIPC]) | rd << 7,
            // Up to 120 bytes ahead, or back.
            11 | 12 => {
                let (back, by) = (r.below(4) == 0, r.below(60) * 2);
                let sign = if back { 0xfe00_0000 | 1 << 7 } else { 0 };
                let function = *r.pick(&[0, 1, 4, 5, 6, 7]);
                sign | by >> 5 << 25 | rs2 << 20 | rs1 << 15 | function << 12 | (by >> 1 & 15) << 8 | 0x63
            }
            13 => r.below(200) << 21 | rd << 7 | 0x6f,
            14 => immediate(small, rs1, 0, rd, 0x67),
            _ => match r.below(4) {
                0 => *r.pick(&[0x0000_0073, 0x0010_0073, 0x1050_0073, 0x0000_000f, 0x0000_100f]),
                1 => anything,
                // mscratch, cycle
                _ => immediate(*r.pick(&[0x340, 0xc00]), rs1, *r.pick(&[1, 2, 3, 5, 6, 7]), rd, 0x73),
            },
        }
    }
}
