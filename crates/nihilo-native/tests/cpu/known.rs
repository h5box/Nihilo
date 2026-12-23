//! A program whose values the translator can work out itself, one instruction
//! after the other, in assembly. It writes all results to the console.

use super::Random;
use std::fmt::Write;

const CORNERS: [u32; 10] = [0, 1, 31, 32, 0x7f, 0x7fff_ffff, 0x8000_0000, 0x8000_0001, 0xffff_8000, 0xffff_ffff];

struct Writer {
    r: Random,
    text: String,
    results: u32,
}

/// Assembly with a function `main` for the start-up code in `start.c`.
pub fn known(seed: u64, isa: &str) -> String {
    let mut w = Writer { r: Random(seed), text: String::new(), results: 0 };
    let multiply = ["mul", "mulh", "mulhsu", "mulhu", "div", "divu", "rem", "remu"];
    let math = ["add", "sub", "sll", "srl", "sra", "slt", "sltu", "xor", "or", "and"];
    for op in math.iter().chain(multiply.iter().filter(|_| isa.contains('m'))) {
        for _ in 0..8 {
            let (a, b) = (w.value(), w.value());
            w.result(&format!("li a0, {a}\nli a1, {b}\n{op} a2, a0, a1"));
        }
        let a = w.value();
        w.result(&format!("li a0, {a}\n{op} a2, a0, a0"));
        w.result(&format!("lw a0, seven\n{op} a2, a0, a0"));
        w.result(&format!("li a0, {a}\n{op} a2, a0, x0"));
        w.result(&format!("li a0, {a}\n{op} a2, x0, a0"));
    }
    for op in ["addi", "slti", "sltiu", "xori", "ori", "andi"] {
        for imm in [-2048, -1, 0, 1, 2047] {
            let a = w.value();
            w.result(&format!("li a0, {a}\n{op} a2, a0, {imm}"));
        }
        w.result(&format!("lw a0, seven\n{op} a2, a0, 0"));
    }
    for op in ["slli", "srli", "srai"] {
        for by in [0, 1, 17, 31] {
            let a = w.value();
            w.result(&format!("li a0, {a}\n{op} a2, a0, {by}"));
        }
    }
    for op in ["beq", "bne", "blt", "bge", "bltu", "bgeu"] {
        let taken = |start: &str, a: &str, b: &str| format!("{start}\nli a2, 1\n{op} {a}, {b}, 1f\nli a2, 2\n1:");
        for _ in 0..6 {
            let (a, b) = (w.value(), w.value());
            w.result(&taken(&format!("li a0, {a}\nli a1, {b}"), "a0", "a1"));
        }
        let a = w.value();
        w.result(&taken(&format!("li a0, {a}\nli a1, {a}"), "a0", "a1"));
        for (a, b) in [("a0", "a0"), ("a0", "x0"), ("x0", "a0"), ("x0", "x0")] {
            w.result(&taken("lw a0, seven", a, b));
        }
    }
    for (op, bytes) in [("lb", 1), ("lbu", 1), ("lh", 2), ("lhu", 2), ("lw", 4)] {
        for i in 0..16 {
            let at = i * bytes;
            w.result(&format!("la a0, constants + 64\n{op} a2, {}(a0)", at - 64));
            // The same in RAM: written, then read.
            let (a, store) = (w.value(), ["sb", "sh", "", "sw"][bytes as usize - 1]);
            w.result(&format!("li a0, {a}\nla a1, window + 32\n{store} a0, {}(a1)\n{op} a2, {0}(a1)", at - 32));
        }
    }
    w.result("auipc a2, 0x12345");
    w.result("la a0, 1f + 6\njalr a2, -5(a0)\nebreak\n1:");
    w.result("jal a2, 1f\nebreak\n1:");

    let mut out = format!(
        ".text\n.globl main\n.type main, @function\nmain:\n{}la a0, results\nli a1, {}\ncall put\nli a0, 42\ncall leave\n.size main, . - main\n",
        w.text,
        4 * w.results
    );
    out += ".section .rodata\n.p2align 2\nconstants:\n";
    for v in CORNERS.into_iter().chain([0x80, 0xff7f, 0x7f80_ff80, 0x8000_7fff, 0x1234_5678, 0xfedc_ba98]) {
        let _ = writeln!(out, ".word {v}");
    }
    let _ = writeln!(out, ".data\nseven: .word 7\n.bss\n.p2align 2\nwindow: .zero 64\nresults: .zero {}", 4 * w.results);
    out
}

impl Writer {
    fn value(&mut self) -> u32 {
        if self.r.below(4) == 0 { self.r.next() } else { *self.r.pick(&CORNERS) }
    }
    /// Keeps what the code leaves in a2.
    fn result(&mut self, code: &str) {
        let _ = writeln!(self.text, "{code}\nla a0, results + {}\nsw a2, 0(a0)", 4 * self.results);
        self.results += 1;
    }
}
