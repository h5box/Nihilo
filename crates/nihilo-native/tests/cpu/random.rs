//! Random programs in assembly. LLVM encodes them, so the decoder does not get to
//! judge itself. A program ends by itself, touches nothing but its stack and a
//! window of RAM, and writes both and its registers to the console.
//!
//! With `devices` it uses the made-up chip as well: registers, among them the
//! time, control registers, sleep, and instructions that fail. Then it needs
//! the handler in `traps.c`, and QEMU cannot run it.

use super::Random;
use std::fmt::Write;

/// Instructions one run of the program may take, roughly.
const LIMIT: u32 = 30_000;
const LIMIT_OF_FUNCTION: u32 = 3_000;
/// Bytes of RAM for loads and stores through pointers.
const WINDOW: i32 = 1024;

struct Function {
    name: String,
    text: String,
    /// Instructions of one call, at most.
    cost: u32,
}

struct Writer {
    r: Random,
    registers: u32,
    multiply: bool,
    compressed: bool,
    labels: u32,
    done: Vec<Function>,
    tables: String,
    /// Of the function that is being written.
    text: String,
    cost: u32,
    limit: u32,
    /// How often the code at this place runs in one call, how deep it is nested.
    times: u32,
    loops: i32,
    depth: u32,
    /// Bytes on the stack, and how much further down x2 is right now.
    frame: i32,
    pushed: i32,
    /// x8 points to the end of the frame.
    framed: bool,
    devices: bool,
}

/// Assembly with a function `main` for the start-up code in `start.c`.
pub fn program(seed: u64, isa: &str, functions: usize, devices: bool) -> String {
    let mut w = Writer {
        r: Random(seed),
        registers: if isa.starts_with("rv32e") { 16 } else { 32 },
        multiply: isa.contains('m'),
        compressed: isa.contains('c'),
        labels: 0,
        done: Vec::new(),
        tables: String::new(),
        text: String::new(),
        cost: 0,
        limit: 0,
        times: 1,
        loops: 0,
        depth: 0,
        frame: 0,
        pushed: 0,
        framed: false,
        devices,
    };
    for _ in 0..functions {
        w.function();
    }
    w.main();
    let mut out = String::new();
    while !w.done.is_empty() {
        let f = w.done.swap_remove(w.r.below(w.done.len() as u32) as usize);
        let (section, flags) = if f.name != "main" && w.r.below(6) == 0 { ("ramcode", "awx") } else { ("text", "ax") };
        let _ = writeln!(out, ".section .{section}.{0},\"{flags}\",@progbits\n.globl {0}\n{0}:\n{1}", f.name, f.text);
        // Hand-written assembly often has no types.
        if f.name == "main" || w.r.below(4) > 0 {
            let _ = writeln!(out, ".type {0}, @function\n.size {0}, . - {0}", f.name);
        }
    }
    let _ = writeln!(out, ".section .rodata\n.p2align 2\nconstants:");
    for _ in 0..64 {
        let _ = writeln!(out, ".word {}", w.r.next());
    }
    let _ = writeln!(out, "{}.section .bss\n.p2align 2\nwindow: .zero {WINDOW}", w.tables);
    out
}

impl Writer {
    fn chance(&mut self, one_in: u32) -> bool {
        self.r.below(one_in) == 0
    }
    fn between(&mut self, low: i32, high: i32) -> i32 {
        low + self.r.below((high - low + 1) as u32) as i32
    }
    fn label(&mut self) -> String {
        self.labels += 1;
        format!(".L{}", self.labels)
    }
    fn put(&mut self, instruction: &str) {
        self.cost += self.times;
        let _ = writeln!(self.text, "    {instruction}");
    }
    fn mark(&mut self, label: &str) {
        let _ = writeln!(self.text, "{label}:");
    }

    /// A register to read. Those that short instructions have come more often.
    fn any(&mut self) -> String {
        let n = match self.r.below(16) {
            0 => 0,
            1..=7 => self.r.below(8) + 8,
            _ => self.r.below(self.registers),
        };
        format!("x{n}")
    }
    /// A register to write to: not the stack pointer, nor x8 while it is needed.
    fn free(&mut self) -> String {
        loop {
            let r = self.any();
            if r != "x2" && !(self.framed && r == "x8") {
                return r;
            }
        }
    }
    /// So many different registers to work with.
    fn scratch<const N: usize>(&mut self) -> [String; N] {
        let mut found = [const { String::new() }; N];
        for i in 0..N {
            found[i] = loop {
                let r = self.free();
                if r != "x0" && !found.contains(&r) {
                    break r;
                }
            };
        }
        found
    }
    fn value(&mut self) -> i32 {
        const CORNERS: [i32; 12] = [0, 1, -1, 2, i32::MAX, i32::MIN, i32::MIN + 1, 0xff, 0xffff, -0x10000, 31, 32];
        match self.r.below(3) {
            0 => *self.r.pick(&CORNERS),
            1 => self.between(-64, 64),
            _ => self.r.next() as i32,
        }
    }

    fn function(&mut self) {
        (self.text, self.cost, self.limit) = (String::new(), 0, LIMIT_OF_FUNCTION);
        self.frame = 16 * self.between(2, 8);
        let framed = self.chance(2);
        self.put(&format!("addi sp, sp, -{}", self.frame));
        self.put(&format!("sw ra, {}(sp)", self.frame - 4));
        self.put(&format!("sw s0, {}(sp)", self.frame - 8));
        if framed {
            self.put(&format!("addi s0, sp, {}", self.frame));
        }
        self.framed = framed;
        let n = self.between(4, 16);
        self.pieces(n);
        self.framed = false;
        self.put(&format!("lw ra, {}(sp)", self.frame - 4));
        self.put(&format!("lw s0, {}(sp)", self.frame - 8));
        self.put(&format!("addi sp, sp, {}", self.frame));
        self.put("ret");
        let name = format!("f{}", self.done.len());
        self.done.push(Function { name, text: std::mem::take(&mut self.text), cost: self.cost });
    }

    fn main(&mut self) {
        (self.cost, self.limit, self.frame) = (0, LIMIT, 128);
        let seed = self.r.next() | 1;
        self.text = format!(
            "    addi sp, sp, -128\n    la x5, window\n    li x6, {}\n    li x7, {seed}\n1:\n\
             \x20   slli x9, x7, 13\n    xor x7, x7, x9\n    srli x9, x7, 17\n    xor x7, x7, x9\n\
             \x20   slli x9, x7, 5\n    xor x7, x7, x9\n    sw x7, 0(x5)\n    addi x5, x5, 4\n\
             \x20   addi x6, x6, -1\n    bnez x6, 1b\n",
            WINDOW / 4
        );
        if self.devices {
            self.put("call traps_on");
        }
        for n in (1..self.registers).filter(|n| *n != 2) {
            let v = self.value();
            self.put(&format!("li x{n}, {v}"));
        }
        let n = 2 * self.done.len() as i32 + 8;
        self.pieces(n);
        for n in 1..self.registers {
            self.put(&format!("sw x{n}, {}(sp)", 4 * n));
        }
        if self.devices {
            self.put("call traps_off");
        }
        for line in ["mv a0, sp", "li a1, 128", "call put", "la a0, window"] {
            self.put(line);
        }
        self.put(&format!("li a1, {WINDOW}"));
        for line in ["call put", "li a0, 42", "call leave"] {
            self.put(line);
        }
        self.done.push(Function { name: "main".into(), text: std::mem::take(&mut self.text), cost: self.cost });
    }

    fn pieces(&mut self, n: i32) {
        for _ in 0..n {
            if self.cost > self.limit {
                break;
            }
            self.piece();
        }
        self.math();
    }

    fn piece(&mut self) {
        if self.devices && self.chance(4) {
            return match self.r.below(3) {
                0 => self.device(),
                1 => self.control(),
                _ => self.failure(),
            };
        }
        let nested = self.depth < 4;
        match self.r.below(36) {
            0..=9 => self.math(),
            10..=14 => self.window(),
            15..=19 => self.stack(),
            20 => self.image(),
            21 => self.push(),
            22..=25 if nested => self.branch(),
            26 | 27 if nested && self.loops < 2 => self.repeat(),
            28 | 29 if nested => self.table(),
            30 => self.jump(),
            31 | 32 => self.call(),
            33 => self.checkpoint(),
            34 => {
                // Fences, and instructions that do nothing by definition.
                let long = ["fence", "fence rw, w", ".word 0x0000100f", "nop", "lui x0, 5", "sltiu x0, x9, 7"];
                // c.nop 5, c.li x0, c.lui x0, c.mv x0, c.add x0, c.slli x0, c.srli by 0
                let short =
                    [".half 0x0015", ".half 0x400d", ".half 0x6005", ".half 0x8016", ".half 0x9016", ".half 0x0006", ".half 0x8001"];
                let which = if self.compressed && self.chance(2) { *self.r.pick(&short) } else { *self.r.pick(&long) };
                self.put(which);
            }
            _ => (0..self.between(20, 90)).for_each(|_| self.math()),
        }
    }

    /// An instruction that computes something from registers.
    fn math(&mut self) {
        let (a, b) = (self.any(), self.any());
        // The short forms have source and destination in one.
        let d = if a != "x2" && !(self.framed && a == "x8") && self.chance(2) { a.clone() } else { self.free() };
        let text = match self.r.below(12) {
            0..=3 => {
                let op = *self.r.pick(&["add", "sub", "sll", "srl", "sra", "slt", "sltu", "xor", "or", "and"]);
                format!("{op} {d}, {a}, {b}")
            }
            4 | 5 if self.multiply => {
                let op = *self.r.pick(&["mul", "mulh", "mulhsu", "mulhu", "div", "divu", "rem", "remu"]);
                format!("{op} {d}, {a}, {b}")
            }
            4..=7 => {
                let op = *self.r.pick(&["addi", "slti", "sltiu", "xori", "ori", "andi"]);
                let imm = if self.chance(2) { self.between(-32, 31) } else { self.between(-2048, 2047) };
                format!("{op} {d}, {a}, {imm}")
            }
            8 => {
                let op = *self.r.pick(&["slli", "srli", "srai"]);
                format!("{op} {d}, {a}, {}", self.r.below(32))
            }
            9 => format!("mv {d}, {a}"),
            10 => format!("li {d}, {}", self.value()),
            _ => {
                let op = *self.r.pick(&["lui", "auipc"]);
                let imm = if self.chance(2) { self.r.below(32) } else { self.r.below(1 << 20) };
                format!("{op} {d}, {imm}")
            }
        };
        self.put(&text);
    }

    /// A load or store of any size, `offset` with its lowest bits free for bytes.
    fn access(&mut self, base: &str, offset: i32, load_only: bool, spare: &str) {
        let bytes = 1 << self.r.below(3);
        let inside = offset + if self.chance(2) { self.r.below(4) as i32 & -bytes } else { 0 };
        let text = if load_only || self.chance(2) {
            let op = match bytes {
                1 => *self.r.pick(&["lb", "lbu"]),
                2 => *self.r.pick(&["lh", "lhu"]),
                _ => "lw",
            };
            let to = loop {
                let to = self.free();
                if to != spare {
                    break to;
                }
            };
            format!("{op} {to}, {inside}({base})")
        } else {
            let op = ["sb", "sh", "", "sw"][bytes as usize - 1];
            format!("{op} {}, {inside}({base})", self.any())
        };
        self.put(&text);
    }

    /// Accesses through a pointer into the window.
    fn window(&mut self) {
        let [p, q] = self.scratch();
        let far = WINDOW / 4;
        if self.chance(2) {
            let at = self.between(far / 4, 3 * far / 4) * 4;
            self.put(&format!("la {p}, window + {at}"));
        } else {
            let from = self.any();
            self.put(&format!("li {q}, {}", 4 * (far / 2 - 1)));
            self.put(&format!("and {q}, {q}, {from}"));
            self.put(&format!("la {p}, window + {far}"));
            self.put(&format!("add {p}, {p}, {q}"));
        }
        for _ in 0..self.between(1, 5) {
            let near = self.chance(2);
            let offset = 4 * if near { self.between(0, 31) } else { self.between(-far / 4, far / 4 - 1) };
            self.access(&p, offset, false, &p);
            if self.chance(4) {
                self.math();
                self.put(&format!("la {p}, window + {}", 2 * far));
            }
        }
    }

    /// Accesses to the frame. The first four words are for counters.
    fn stack(&mut self) {
        for _ in 0..self.between(1, 5) {
            let offset = 4 * self.between(4, self.frame / 4 - 3);
            if self.framed && self.chance(2) {
                self.access("s0", offset - self.frame, false, "");
            } else {
                self.access("sp", offset + self.pushed, false, "");
            }
        }
    }
    fn push(&mut self) {
        let by = 16 * self.between(1, 3);
        self.put(&format!("addi sp, sp, -{by}"));
        self.pushed += by;
        let r = self.any();
        self.put(&format!("sw {r}, {}(sp)", by - 4));
        let n = self.between(0, 3);
        self.depth += 1;
        self.pieces(n);
        self.depth -= 1;
        let r = self.free();
        self.put(&format!("lw {r}, {}(sp)", by - 4));
        self.pushed -= by;
        self.put(&format!("addi sp, sp, {by}"));
    }

    /// Reads constants, or code.
    fn image(&mut self) {
        let [p] = self.scratch();
        let from = if self.done.is_empty() || self.chance(2) {
            "constants".to_string()
        } else {
            self.done[self.r.below(self.done.len() as u32) as usize].name.clone()
        };
        // A function may start between two words.
        self.put(&format!("la {p}, {from}"));
        self.put(&format!("andi {p}, {p}, -4"));
        for _ in 0..self.between(1, 3) {
            let offset = 4 * self.between(0, 15);
            self.access(&p, offset, true, &p);
        }
    }

    fn condition(&mut self) -> String {
        let (a, b) = (self.any(), if self.chance(2) { "x0".into() } else { self.any() });
        let op = *self.r.pick(&["beq", "bne", "blt", "bge", "bltu", "bgeu"]);
        format!("{op} {a}, {b}")
    }
    fn branch(&mut self) {
        let end = self.label();
        let condition = self.condition();
        self.put(&format!("{condition}, {end}"));
        let n = self.between(0, 4);
        self.depth += 1;
        self.pieces(n);
        self.depth -= 1;
        self.mark(&end);
    }
    fn repeat(&mut self) {
        let (n, start) = (self.r.below(6) + 1, self.label());
        let slot = 4 * self.loops;
        let [t] = self.scratch();
        self.put(&format!("li {t}, {n}"));
        self.put(&format!("sw {t}, {}(sp)", slot + self.pushed));
        self.mark(&start);
        self.times *= n;
        self.loops += 1;
        self.depth += 1;
        let pieces = self.between(1, 4);
        self.pieces(pieces);
        self.depth -= 1;
        self.loops -= 1;
        let [t] = self.scratch();
        self.put(&format!("lw {t}, {}(sp)", slot + self.pushed));
        self.put(&format!("addi {t}, {t}, -1"));
        self.put(&format!("sw {t}, {}(sp)", slot + self.pushed));
        let back = *self.r.pick(&["bnez {t}, {start}", "bgtz {t}, {start}", "blt x0, {t}, {start}"]);
        self.put(&back.replace("{t}", &t).replace("{start}", &start));
        self.times /= n;
    }

    /// `switch`, through a table of addresses or of distances.
    fn table(&mut self) {
        let [t, u, v] = self.scratch();
        let (table, base, end) = (self.label(), self.label(), self.label());
        let bits = self.between(1, 3);
        let from = self.any();
        let near = self.chance(3);
        self.put(&format!("andi {t}, {from}, {}", (1 << bits) - 1));
        self.put(&format!("slli {t}, {t}, 2"));
        self.put(&format!("la {u}, {table}"));
        self.put(&format!("add {u}, {u}, {t}"));
        self.put(&format!("lw {u}, 0({u})"));
        if near {
            self.put(&format!("la {v}, {base}"));
            self.put(&format!("add {u}, {u}, {v}"));
        }
        self.mark(&base);
        self.put(&format!("jr {u}"));
        let mut words = String::new();
        self.depth += 1;
        for _ in 0..1 << bits {
            let case = self.label();
            let _ = writeln!(words, ".word {case}{}", if near { format!(" - {base}") } else { String::new() });
            self.mark(&case);
            let n = self.between(0, 2);
            self.pieces(n);
            self.put(&format!("j {end}"));
        }
        self.depth -= 1;
        self.mark(&end);
        let _ = write!(self.tables, ".p2align 2\n{table}:\n{words}");
    }

    /// Jumps over something, in ways compilers do not think of.
    fn jump(&mut self) {
        let [t] = self.scratch();
        let (to, link) = (self.label(), self.free());
        match self.r.below(5) {
            0 => self.put(&format!("j {to}")),
            1 => self.put(&format!("jal {link}, {to}")),
            2 => {
                let by = 2 * self.between(-100, 100);
                self.put(&format!("la {t}, {to} - {by}"));
                self.put(&format!("jalr {link}, {by}({t})"));
            }
            3 => {
                self.put(&format!("la {t}, {to}"));
                self.put(&format!("ori {t}, {t}, 1"));
                self.put(&format!("jalr {t}, 0({t})"));
            }
            _ => {
                self.put(&format!("la {t}, {to}"));
                self.put(&format!("jr {t}"));
            }
        }
        (0..self.between(1, 3)).for_each(|_| self.math());
        self.mark(&to);
    }

    fn call(&mut self) {
        let left = self.limit.saturating_sub(self.cost);
        let affordable: Vec<usize> = (0..self.done.len()).filter(|i| self.done[*i].cost * self.times <= left).collect();
        if affordable.is_empty() {
            return self.math();
        }
        let f = *self.r.pick(&affordable);
        self.cost += self.done[f].cost * self.times;
        let name = self.done[f].name.clone();
        let [t] = self.scratch();
        match self.r.below(4) {
            0 | 1 => self.put(&format!("call {name}")),
            2 => {
                self.put(&format!("la {t}, {name}"));
                self.put(&format!("jalr {t}"));
            }
            _ => {
                let by = 4 * self.between(-50, 50);
                self.put(&format!("la {t}, {name} - {by}"));
                self.put(&format!("jalr ra, {by}({t})"));
            }
        }
    }

    /// Something for the console, which is a place to compare the time.
    fn checkpoint(&mut self) {
        let at = 4 * self.between(0, WINDOW / 4 - 4);
        self.put(&format!("la a0, window + {at}"));
        self.put("li a1, 16");
        self.put("call put");
        self.cost += 10 * self.times;
    }

    /// Registers of the chip: the time, whether something is ready, one that
    /// keeps what is written to it, and the speed.
    fn device(&mut self) {
        let [p] = self.scratch();
        self.put(&format!("li {p}, 0x40000000"));
        if self.chance(4) {
            let [r] = self.scratch();
            if r != p {
                let speed = self.r.below(4) << 8 | (self.r.below(3) + 1);
                self.put(&format!("li {r}, {speed}"));
                self.put(&format!("sw {r}, 24({p})"));
            }
        }
        for _ in 0..self.between(1, 3) {
            let r = self.free();
            match self.r.below(6) {
                0 | 1 if r != p => self.put(&format!("lw {r}, 4({p})")),
                2 if r != p => self.put(&format!("lw {r}, 12({p})")),
                _ => self.access(&p, 8, false, &p),
            }
        }
    }

    /// A control register that keeps what is written to it.
    fn control(&mut self) {
        let (d, a, n) = (self.free(), self.any(), self.r.below(32));
        let text = match self.r.below(6) {
            0 => format!("csrrw {d}, mscratch, {a}"),
            1 => format!("csrrs {d}, mscratch, {a}"),
            2 => format!("csrrc {d}, mscratch, {a}"),
            3 => format!("csrrwi {d}, mscratch, {n}"),
            4 => format!("csrrsi {d}, mscratch, {n}"),
            _ => format!("csrrci {d}, mscratch, {n}"),
        };
        self.put(&text);
    }

    /// Something that leads to an exception, or sleep.
    fn failure(&mut self) {
        let [t, u] = self.scratch();
        self.cost += 40 * self.times;
        match self.r.below(9) {
            0 => self.put("wfi"),
            1 => self.put("ebreak"),
            2 => self.put("ecall"),
            3 => self.put(if self.compressed { ".half 0" } else { ".word 0" }),
            4 => self.put(&format!("csrrw x0, 0x7c0, {t}")),
            5 | 6 => {
                let (r, at) = (self.any(), self.between(0, 200) * 4);
                self.put(&format!("la {t}, window + {at}"));
                let op = *self.r.pick(&["lw {u}, 1({t})", "lh {u}, 3({t})", "sw {r}, 2({t})", "sh {r}, 1({t})"]);
                self.put(&op.replace("{u}", &u).replace("{t}", &t).replace("{r}", &r));
            }
            7 => {
                // Over the end of the RAM through the stack pointer, after the chip had
                // its say: a jump, so that a block begins here and has no other access
                // to the stack before.
                let start = self.label();
                self.put(&format!("li {t}, 0x40000008"));
                self.put(&format!("j {start}"));
                self.mark(&start);
                self.put(&format!("sw {u}, 0({t})"));
                let base = if self.framed && self.chance(2) { "s0" } else { "sp" };
                let op = *self.r.pick(&["lw", "lhu", "lb"]);
                let far = 2044 - 4 * self.between(0, 100);
                self.put(&format!("{op} {u}, {far}({base})"));
            }
            _ => {
                let back = self.label();
                self.put(&format!("la {t}, {back}"));
                self.put(&format!("la {u}, way_back"));
                self.put(&format!("sw {t}, 0({u})"));
                let nowhere = *self.r.pick(&["0x30000000", "0x20008000", "0", "0x0001fffe", "0x4000000c"]);
                self.put(&format!("li {t}, {nowhere}"));
                self.put(&format!("jr {t}"));
                self.mark(&back);
            }
        }
    }
}
