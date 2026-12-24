//! Random loops in assembly of the kind that firmware waits in: they read registers,
//! compute, compare, count rounds, and seldom do more. The handler in `waits.c` changes
//! under their hands what they look at, and some of their instructions if they are in RAM.

use super::Random;
use std::fmt::Write;

/// Registers for the computations. x8 points to those of the chip and x9 to `words`; x7
/// ends each loop, by itself or when it meets x15.
const FREE: [&str; 6] = ["x5", "x6", "x10", "x11", "x12", "x13"];
const TESTS: [&str; 6] = ["beq", "bne", "blt", "bge", "bltu", "bgeu"];

struct Writer {
    r: Random,
    multiply: bool,
    text: String,
    labels: u32,
    /// Instructions of 4 bytes that the handler may change.
    changing: Option<u32>,
}

/// Assembly with a function `loops`, for `waits.c`. No loop takes more rounds.
pub fn program(seed: u64, isa: &str, loops: u32, rounds: u32, in_ram: bool) -> String {
    let mut w = Writer { r: Random(seed), multiply: isa.contains('m'), text: String::new(), labels: 0, changing: in_ram.then_some(0) };
    w.text += if in_ram { ".section .ramcode, \"ax\"\n" } else { ".text\n" };
    w.text += ".globl loops\n.type loops, @function\nloops:\naddi sp, sp, -16\nsw ra, 12(sp)\nsw x8, 8(sp)\nsw x9, 4(sp)\n\
               lui x8, 0x40000\nla x9, words\n";
    for _ in 0..loops {
        w.one(rounds);
    }
    w.text += "lw ra, 12(sp)\nlw x8, 8(sp)\nlw x9, 4(sp)\naddi sp, sp, 16\nret\n.size loops, . - loops\n\
               look: lw x10, 0x28(x8)\nret\nsince: lw x11, 0x20(x8)\nsub x11, x11, x5\nret\n\
               .section .rodata\n.globl changing\n.p2align 2\nchanging:\n";
    for n in 0..w.changing.unwrap_or(0) {
        w.line(format!(".word changing_{n}"));
    }
    w.text += ".word 0\n";
    w.text
}

impl Writer {
    fn line(&mut self, text: String) {
        let _ = writeln!(self.text, "{text}");
    }

    fn free(&mut self) -> &'static str {
        self.r.pick(&FREE)
    }

    /// A number near a border, a small one, or any.
    fn number(&mut self) -> u32 {
        let some = self.r.next();
        match self.r.below(8) {
            0 => 0u32.wrapping_sub(some % 300),
            1 => 0x8000_0000u32.wrapping_sub(some % 300),
            2 => some,
            _ => some % 400,
        }
    }

    fn one(&mut self, most: u32) {
        self.labels += 1;
        let n = self.labels;
        let (rounds, step) = (1 + self.r.below(most), 1 + self.r.below(5));
        for r in FREE {
            let v = self.number();
            self.line(format!("li {r}, {v:#x}"));
        }
        // What is waited for: the counter from some place on, and the flag some time later.
        if self.r.below(3) == 0 {
            let v = self.number();
            self.line(format!("li x5, {v:#x}\nsw x5, 0x20(x8)"));
        }
        if self.r.below(2) == 0 {
            let v = self.r.below(4000);
            self.line(format!("li x6, {v}\nsw x6, 0x28(x8)"));
        }
        self.line("lw x5, 0x20(x8)".into());
        let wild = self.r.below(6) == 0;
        let body = 1 + self.r.below(8);
        // The limit stands at the start of the loop, so that any jump back passes it, or at the end.
        let first = self.r.below(3) == 0;
        let (limit, beyond) = (rounds * step, self.r.below(3));
        self.line(format!("li x7, {limit}\nli x15, {}\n{n}0:", limit + beyond));
        if first {
            self.line(format!("addi x7, x7, -{step}\nblez x7, {n}9f"));
        }
        // Places to jump to on the way.
        let stop = |i: u32| i % 3 == 2 || i + 1 == body;
        for i in 0..body {
            let ahead = (i..body).find(|i| stop(*i)).unwrap_or(i) + 1;
            self.step(n, ahead, first, wild);
            if stop(i) {
                self.line(format!("{n}{}:", i + 1));
            }
        }
        match self.r.below(4) {
            _ if first => self.line(format!("j {n}0b")),
            0 => self.line(format!("addi x7, x7, -{step}\nbgtz x7, {n}0b")),
            1 => self.line(format!("addi x7, x7, -{step}\nbnez x7, {n}0b")),
            2 => self.line(format!("addi x15, x15, -{step}\nbgez x15, {n}0b")),
            _ => self.line(format!("neg x14, x15\naddi x15, x15, -{step}\nblt x14, x0, {n}0b")),
        }
        self.line(format!("{n}9:"));
        // Everything that is left behind goes into the sum.
        self.line("lw x14, (x9)\nxor x14, x14, ra".into());
        for r in FREE.iter().chain(&["x7", "x15"]) {
            self.line(format!("slli x1, x14, 5\nsrli x14, x14, 27\nor x14, x14, x1\nxor x14, x14, {r}"));
        }
        self.line("sw x14, (x9)".into());
    }

    /// An instruction in the body of loop `n`, in which label `ahead` comes next.
    fn step(&mut self, n: u32, ahead: u32, first: bool, wild: bool) {
        let (d, a, b) = (self.free(), self.free(), self.free());
        let small = self.r.below(64) as i32 - 16;
        let changes = self.changing.is_some() && self.r.below(6) == 0;
        let text = match if changes { 23 } else { self.r.below(35) } {
            0..=5 => format!("lw {d}, 0x20(x8)"),
            6..=8 => {
                let register = self.r.pick(&["0x28", "0x30"]);
                format!("{} {d}, {register}(x8)", self.r.pick(&["lw", "lh", "lhu", "lb", "lbu"]))
            }
            9 | 10 => {
                let word = self.r.below(8) * 4 + 4;
                format!("{} {d}, {word}(x9)", self.r.pick(&["lw", "lh", "lhu", "lb", "lbu"]))
            }
            11..=13 => format!("sub {d}, {a}, {b}"),
            14 => format!("add {d}, {a}, {b}"),
            15 => format!("addi {d}, {a}, {small}"),
            16 => format!("mv {d}, {a}"),
            17 => format!("{} {d}, {a}, {}", self.r.pick(&["slli", "srli", "srai"]), self.r.below(32)),
            18 => format!("{} {d}, {a}, {small}", self.r.pick(&["andi", "ori", "xori", "slti", "sltiu"])),
            19 => {
                let all = if self.multiply { 8 } else { 6 };
                format!("{} {d}, {a}, {b}", self.r.pick(&["and", "or", "xor", "slt", "sltu", "sll", "mul", "mulhu"][..all]))
            }
            20 | 32 => format!("jal ra, {}", self.r.pick(&["look", "since"])),
            21 => format!("lui {d}, {}", self.r.below(1 << 20)),
            22 => "fence".into(),
            23 | 33 | 34 => match &mut self.changing {
                Some(n) => {
                    *n += 1;
                    format!("changing_{}: .option push\n.option norvc\naddi {d}, {d}, {small}\n.option pop", *n - 1)
                }
                None => format!("addi {d}, {d}, {small}"),
            },
            24 => format!("{} {a}, {b}, {n}{ahead}f", self.r.pick(&TESTS)),
            25 if first => format!("{} {a}, {b}, {n}0b", self.r.pick(&TESTS)),
            // More than waiting.
            26 | 27 if wild => {
                let done = [
                    "sw x5, 0x38(x8)",
                    "sw x5, 8(x8)",
                    "lw x6, 8(x8)",
                    "lw x6, 4(x8)",
                    "lw x6, 0x2c(x8)",
                    "csrr x6, mscratch",
                    "sw x5, 4(x9)",
                ];
                let turned = ["sw x7, 0x20(x8)", "sw x7, 0x28(x8)", "sw x7, 0x30(x8)", "sw x7, 0x34(x8)", "csrw mscratch, x5"];
                self.r.pick(&[&done[..], &turned[..]].concat()).to_string()
            }
            _ => format!("{} {a}, {b}, {n}9f", self.r.pick(&TESTS)),
        };
        self.line(text);
    }
}
