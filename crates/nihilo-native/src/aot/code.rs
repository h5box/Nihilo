//! Writes blocks as C, in the terms of `rt/interp.h`.

use super::blocks::{Block, Cost, target};
use crate::rv32::{Csr, Isa, Kind, Math, Op, Test};
use nihilo_ir::McuInfo;
use std::collections::BTreeSet;
use std::fmt::Write;

/// Blocks that become one C function.
pub struct Chunk<'a> {
    pub number: usize,
    pub blocks: &'a [Block],
    pub mcu: &'a McuInfo,
    pub isa: Isa,
    pub image: &'a [u8],
}

/// Accesses of a block relative to a register that points into the stack, up to
/// the next change of the register. One comparison serves them all; should it
/// fail, which no sane program makes happen, the interpreter takes over.
#[derive(Clone, Copy)]
struct Frame {
    /// The instruction that has to compare, by its place in the block.
    first: usize,
    /// Bytes from the register to the first one used, a multiple of 4, and from
    /// there to the end.
    low: i32,
    span: u32,
}

/// The value of a register where it is known ahead of time.
type Known = [Option<u32>; 32];

fn register(n: u8, known: &Known) -> String {
    known[usize::from(n)].map_or_else(|| format!("x{n}"), |v| format!("{v:#x}u"))
}

fn plus(a: &str, b: i32) -> String {
    match b {
        0 => a.to_string(),
        1.. => format!("{a} + {b}u"),
        _ => format!("{a} - {}u", b.unsigned_abs()),
    }
}

/// A value that is computed from two others.
fn math(m: Math, a: &str, b: &str) -> String {
    match m {
        Math::Add => format!("{a} + {b}"),
        Math::Sub => format!("{a} - {b}"),
        Math::Sll => format!("{a} << ({b} & 31)"),
        Math::Srl => format!("{a} >> ({b} & 31)"),
        Math::Sltu => format!("{a} < {b}"),
        Math::Xor => format!("{a} ^ {b}"),
        Math::Or => format!("{a} | {b}"),
        Math::And => format!("{a} & {b}"),
        Math::Mul => format!("{a} * {b}"),
        _ => format!("nh_{}({a}, {b})", format!("{m:?}").to_lowercase()),
    }
}

/// The same ahead of time, for what addresses and masks are made with.
fn constant(m: Math, a: u32, b: u32) -> Option<u32> {
    Some(match m {
        Math::Add => a.wrapping_add(b),
        Math::Sub => a.wrapping_sub(b),
        Math::Sll => a << (b & 31),
        Math::Srl => a >> (b & 31),
        Math::Or => a | b,
        Math::And => a & b,
        Math::Xor => a ^ b,
        Math::Sltu => u32::from(a < b),
        _ => return None,
    })
}

fn holds(t: Test, a: &str, b: &str) -> String {
    match t {
        Test::Eq => format!("{a} == {b}"),
        Test::Ne => format!("{a} != {b}"),
        Test::Lt => format!("(int32_t){a} < (int32_t){b}"),
        Test::Ge => format!("(int32_t){a} >= (int32_t){b}"),
        Test::Ltu => format!("{a} < {b}"),
        Test::Geu => format!("{a} >= {b}"),
    }
}

/// Whether a branch is taken, where that is certain. C compilers complain about
/// comparisons with only one possible answer.
fn decided(t: Test, op: &Op, known: &Known) -> Option<bool> {
    let (a, b) = (known[usize::from(op.rs1)], known[usize::from(op.rs2)]);
    if op.rs1 == op.rs2 {
        return Some(matches!(t, Test::Eq | Test::Ge | Test::Geu));
    }
    if b == Some(0) && matches!(t, Test::Ltu | Test::Geu) {
        return Some(t == Test::Geu);
    }
    let (a, b) = (a?, b?);
    Some(match t {
        Test::Eq => a == b,
        Test::Ne => a != b,
        Test::Lt => (a as i32) < b as i32,
        Test::Ge => a as i32 >= b as i32,
        Test::Ltu => a < b,
        Test::Geu => a >= b,
    })
}

/// Registers an instruction reads. x0 is not worth mentioning.
fn reads(op: &Op) -> [u8; 2] {
    [if matches!(op.kind, Kind::CsrImm(_)) { 0 } else { op.rs1 }, op.rs2]
}

fn access(op: &Op) -> Option<u32> {
    match op.kind {
        Kind::Load { bytes, .. } | Kind::Store { bytes } => Some(bytes),
        _ => None,
    }
}

impl Chunk<'_> {
    fn is_here(&self, at: u32) -> bool {
        self.blocks.binary_search_by_key(&at, |b| b.start).is_ok()
    }

    /// Goes to the block at `at`, wherever it is.
    fn go(&self, at: u32) -> String {
        if self.is_here(at) { format!("goto at_{at:x};") } else { format!("NH_LEAVE({at:#x}u)") }
    }

    pub fn write(&self, out: &mut String) {
        let ops = || self.blocks.iter().flat_map(|b| &b.ops);
        let used: BTreeSet<u8> = ops().flat_map(|o| [o.rd, reads(o)[0], reads(o)[1]]).filter(|r| *r != 0).collect();
        // Targets of jumps within the function get a label.
        let mut labels = BTreeSet::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let (at, last) = b.each().last().expect("blocks have instructions");
            labels.extend(target(at, &last));
            labels.extend(Some(b.end()).filter(|e| self.blocks.get(i + 1).is_none_or(|n| n.start != *e)));
        }
        let mut body = String::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let _ = writeln!(body, "    case {i}:");
            if labels.contains(&b.start) {
                let _ = writeln!(body, "    at_{:x}:", b.start);
            }
            self.block(b, self.blocks.get(i + 1).map(|n| n.start), &mut body);
        }
        let uses = |word: &str| body.contains(word);
        let _ = writeln!(out, "\nnh_left nh_image_code_{}(nh_part *p, nh_cpu *c, int64_t left, uint32_t block) {{", self.number);
        out.push_str("    NH_ENTER\n");
        for r in &used {
            let _ = writeln!(out, "    uint32_t x{r} = c->x[{r}];");
        }
        if uses("goto find;") {
            out.push_str("find:\n");
        }
        let _ = writeln!(out, "    if (block >> 16 != {})\n        goto leave;\n    switch (block & 0xffff) {{", self.number + 1);
        out.push_str(&body);
        out.push_str("    default:\n        goto leave;\n    }\n");
        if uses("NH_FRAME(") || uses("NH_WHOLE(") {
            out.push_str("strange:\n    left = nh_image_undo(c, left, place);\n    interpret = true;\n    goto keep;\n");
        }
        if uses("NH_LOAD") || uses("NH_STORE") || uses("NH_CSR") || uses("NH_OUT") {
            out.push_str("refused:\n    interpret = true;\n    goto keep;\n");
        }
        out.push_str("leave:\n    c->pc = pc;\n");
        if uses("NH_FRAME(") || uses("NH_WHOLE(") || uses("NH_LOAD") || uses("NH_STORE") || uses("NH_CSR") || uses("NH_OUT") {
            out.push_str("keep:\n");
        }
        for r in &used {
            let _ = writeln!(out, "    c->x[{r}] = x{r};");
        }
        out.push_str("    return (nh_left){left, interpret};\n}\n");
    }

    /// Accesses of a block through registers that point into the stack: per
    /// instruction, the frame it belongs to.
    fn frames(&self, b: &Block) -> Vec<Option<Frame>> {
        let mut found: Vec<Option<Frame>> = vec![None; b.ops.len()];
        for base in [2, 8] {
            if base == 8 && !b.framed {
                continue;
            }
            let mut open: Vec<usize> = Vec::new();
            for i in 0..=b.ops.len() {
                let op = b.ops.get(i);
                if let Some(op) = op
                    && op.rs1 == base
                    && access(op).is_some_and(|bytes| op.imm % bytes as i32 == 0)
                {
                    open.push(i);
                }
                if op.is_none_or(|op| op.rd == base) && !open.is_empty() {
                    let low = open.iter().map(|i| b.ops[*i].imm).min().unwrap_or(0) & !3;
                    let end = open.iter().map(|i| b.ops[*i].imm + access(&b.ops[*i]).unwrap_or(0) as i32).max().unwrap_or(0);
                    let span = (end - low + 3) as u32 & !3;
                    for i in &open {
                        found[*i] = (span <= self.mcu.ram_bytes).then_some(Frame { first: open[0], low, span });
                    }
                    open.clear();
                }
            }
        }
        found
    }

    fn block(&self, b: &Block, next: Option<u32>, out: &mut String) {
        // What the block costs from each instruction on, and at the end.
        let mut rest = vec![Cost::default()];
        for op in b.ops.iter().rev() {
            rest.push(rest[rest.len() - 1].plus(Cost::of(op, false)));
        }
        rest.reverse();
        let count = b.ops.len();
        let _ = writeln!(out, "        NH_BLOCK({:#x}u, {count}, {}, {})", b.start, rest[0].cycles, rest[0].waits);
        let mut known: Known = [None; 32];
        known[0] = Some(0);
        let frames = self.frames(b);
        for (i, (at, op)) in b.each().enumerate() {
            let place = format!("NH_PLACE({at:#x}u, {}, {}, {})", count - i, rest[i].cycles, rest[i].waits);
            let text = match frames[i] {
                Some(f) => {
                    let base = plus(&register(op.rs1, &known), f.low);
                    let check =
                        if f.first == i { format!("NH_FRAME(f{}, {base}, {}, {place})\n        ", op.rs1, f.span) } else { String::new() };
                    check + &self.framed(&op, f, &known)
                }
                None => self.op(at, &op, &place, &known),
            };
            let value = self.result(at, &op, &known);
            if !text.is_empty() {
                let _ = writeln!(out, "        {text}");
            }
            if op.rd != 0 {
                known[usize::from(op.rd)] = value;
            }
        }
        let falls = !matches!(b.ops[count - 1].kind, Kind::Jal | Kind::Jalr);
        if falls && next != Some(b.end()) {
            let _ = writeln!(out, "        {}", self.go(b.end()));
        } else if falls {
            out.push_str("        __attribute__((fallthrough));\n");
        }
    }

    /// What `rd` holds afterwards, if that is certain.
    fn result(&self, at: u32, op: &Op, known: &Known) -> Option<u32> {
        let (a, b) = (known[usize::from(op.rs1)], known[usize::from(op.rs2)]);
        match op.kind {
            Kind::Lui => Some(op.imm as u32),
            Kind::Auipc => Some(at.wrapping_add(op.imm as u32)),
            Kind::Jal | Kind::Jalr => Some(at.wrapping_add(op.length)),
            Kind::Math(Math::Sub | Math::Xor | Math::Slt | Math::Sltu) if op.rs1 == op.rs2 => Some(0),
            Kind::MathImm(Math::Sltu) if op.imm == 0 => Some(0),
            Kind::MathImm(m) => constant(m, a?, op.imm as u32),
            Kind::Math(m) => constant(m, a?, b?),
            Kind::Load { bytes, signed } => self.in_image(a?.wrapping_add_signed(op.imm), bytes, signed),
            _ => None,
        }
    }

    /// The image never changes, so what is read from it is known.
    fn in_image(&self, address: u32, bytes: u32, signed: bool) -> Option<u32> {
        let at = address.wrapping_sub(self.mcu.flash_base) as usize;
        if !address.is_multiple_of(bytes) {
            return None;
        }
        let part = self.image.get(at..at + bytes as usize)?;
        let value = part.iter().rev().fold(0, |v, b| v << 8 | u32::from(*b));
        let above = 32 - 8 * bytes;
        Some(if signed { ((value << above) as i32 >> above) as u32 } else { value })
    }

    fn in_ram(&self, address: u32, bytes: u32) -> bool {
        address.is_multiple_of(bytes) && address.wrapping_sub(self.mcu.ram_base) < self.mcu.ram_bytes
    }

    fn framed(&self, op: &Op, f: Frame, known: &Known) -> String {
        let place = plus(&format!("f{}", op.rs1), op.imm - f.low);
        let place = place.trim_end_matches('u');
        self.plain(op, place, known)
    }

    /// An access to RAM at a place that is known to be good.
    fn plain(&self, op: &Op, place: &str, known: &Known) -> String {
        match op.kind {
            Kind::Load { bytes, signed } => {
                let sign = if signed { format!("(uint32_t)(int{}_t)", 8 * bytes) } else { String::new() };
                self.set(op, &format!("{sign}NH_RAM{bytes}({place})"))
            }
            Kind::Store { bytes: 4 } => format!("NH_RAM4({place}) = {};", register(op.rs2, known)),
            Kind::Store { bytes } => format!("NH_RAM{bytes}({place}) = (uint{}_t){};", 8 * bytes, register(op.rs2, known)),
            _ => unreachable!("only loads and stores"),
        }
    }

    /// Writes the destination. `mv` to itself is a way to do nothing.
    fn set(&self, op: &Op, value: &str) -> String {
        match op.rd {
            0 => String::new(),
            d if value == format!("x{d}") => self.stack(op).to_string(),
            d => format!("x{d} = {value};{}", self.stack(op)),
        }
    }
    /// Keeps the lowest stack pointer. Half an address does not count as one.
    fn stack(&self, op: &Op) -> &'static str {
        if op.rd == 2 && !matches!(op.kind, Kind::Lui | Kind::Auipc) { " NH_STACK" } else { "" }
    }

    fn op(&self, at: u32, op: &Op, place: &str, known: &Known) -> String {
        let (a, b) = (register(op.rs1, known), register(op.rs2, known));
        if let Some(value) = self.result(at, op, known).filter(|_| !matches!(op.kind, Kind::Jal | Kind::Jalr)) {
            return self.set(op, &format!("{value:#x}u"));
        }
        let to = if op.rd == 0 { "none".to_string() } else { format!("x{}", op.rd) };
        let address = known[usize::from(op.rs1)].map(|a| a.wrapping_add_signed(op.imm));
        match op.kind {
            Kind::Jal => {
                let link = self.set(op, &format!("{:#x}u", at.wrapping_add(op.length)));
                format!("{link} {}", self.go(at.wrapping_add_signed(op.imm)))
            }
            Kind::Jalr => {
                let link = self.set(op, &format!("{:#x}u", at.wrapping_add(op.length)));
                let to = plus(&a, op.imm);
                let check = if self.isa.compressed { String::new() } else { format!("NH_WHOLE({to}, {place}) ") };
                format!("{check}pc = ({to}) & ~1u; {link} NH_FIND goto find;")
            }
            Kind::Branch(t) => {
                let condition = decided(t, op, known).map_or_else(|| holds(t, &a, &b), |taken| taken.to_string());
                format!("if ({condition}) {{ NH_TAKEN {} }}", self.go(at.wrapping_add_signed(op.imm)))
            }
            Kind::Load { bytes, .. } | Kind::Store { bytes } if address.is_some_and(|a| self.in_ram(a, bytes)) => {
                self.plain(op, &format!("ram + {}", address.unwrap_or(0) - self.mcu.ram_base), known)
            }
            Kind::Load { bytes, signed } => {
                let kind = if signed { format!("int{}_t", 8 * bytes) } else { "uint32_t".into() };
                let how = if address.is_some() { "OUT_LOAD" } else { "LOAD" };
                format!("NH_{how}({to}, {kind}, {bytes}, {}, {place}){}", plus(&a, op.imm), self.stack(op))
            }
            Kind::Store { bytes } => {
                let how = if address.is_some() { "OUT_STORE" } else { "STORE" };
                format!("NH_{how}({bytes}, {}, {b}, {place})", plus(&a, op.imm))
            }
            Kind::MathImm(Math::Add) => self.set(op, &plus(&a, op.imm)),
            Kind::MathImm(m @ (Math::Sll | Math::Srl)) => {
                self.set(op, &format!("{a} {} {}", if m == Math::Sll { "<<" } else { ">>" }, op.imm))
            }
            Kind::MathImm(m) => self.set(op, &math(m, &a, &format!("{:#x}u", op.imm as u32))),
            Kind::Math(m) => self.set(op, &math(m, &a, &b)),
            Kind::Csr(c) => self.csr(&to, c, op, &a, place) + self.stack(op),
            Kind::CsrImm(c) => self.csr(&to, c, op, &format!("{}u", op.rs1), place) + self.stack(op),
            Kind::Lui | Kind::Auipc | Kind::Fence => String::new(),
            Kind::Ecall | Kind::Ebreak | Kind::Mret | Kind::Wfi => unreachable!("events belong to no block"),
        }
    }

    fn csr(&self, to: &str, c: Csr, op: &Op, value: &str, place: &str) -> String {
        let name = match c {
            Csr::Write => "NH_CSR_WRITE",
            Csr::Set => "NH_CSR_SET",
            Csr::Clear => "NH_CSR_CLEAR",
        };
        format!("NH_CSR({to}, {:#x}, {name}, {value}, {}, {place})", op.imm, op.rs1 != 0 || c == Csr::Write)
    }
}
