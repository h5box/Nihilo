//! Writes blocks as C, in the terms of `rt/interp.h`.

use super::blocks::{Block, Cost, target};
use crate::rv32::{Csr, Kind, Math, Op, Test};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Blocks that become one C function.
pub struct Chunk<'a> {
    pub number: usize,
    pub blocks: &'a [Block],
}

fn register(n: u8) -> String {
    if n == 0 { "0u".into() } else { format!("x{n}") }
}

/// A value that is computed from two others.
fn math(m: Math, a: &str, b: &str) -> String {
    let call = |name: &str| format!("nh_{name}({a}, {b})");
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
        _ => call(&format!("{m:?}").to_lowercase()),
    }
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

impl Chunk<'_> {
    /// The number of the block that starts at `at`.
    fn local(&self, at: u32) -> Option<usize> {
        self.blocks.binary_search_by_key(&at, |b| b.start).ok()
    }

    /// Goes to the block at `at`, wherever it is.
    fn go(&self, at: u32) -> String {
        match self.local(at) {
            Some(_) => format!("goto at_{at:x};"),
            None => format!("NH_LEAVE({at:#x}u);"),
        }
    }

    pub fn write(&self, out: &mut String) {
        let ops = || self.blocks.iter().flat_map(|b| &b.ops);
        let mut used = [false; 32];
        for o in ops() {
            let first = if matches!(o.kind, Kind::CsrImm(_)) { 0 } else { o.rs1 };
            [o.rd, first, o.rs2].iter().for_each(|r| used[*r as usize] = true);
        }
        let used: Vec<usize> = (1..32).filter(|r| used[*r]).collect();
        let _ = writeln!(out, "\nbool nh_image_code_{}(nh_part *p, nh_cpu *c) {{\n    NH_ENTER", self.number);
        for r in &used {
            let _ = writeln!(out, "    uint32_t x{r} = c->x[{r}];");
        }
        let find = if ops().any(|o| o.kind == Kind::Jalr) { "find:\n" } else { "" };
        let _ = writeln!(
            out,
            "{find}    there = nh_at(pc);\n    if (there >> 16 != {})\n        goto leave;\n    switch (there & 0xffff) {{",
            self.number + 1
        );
        // Targets of jumps within the function get a label.
        let mut labels: BTreeMap<u32, bool> = self.blocks.iter().map(|b| (b.start, false)).collect();
        for (i, b) in self.blocks.iter().enumerate() {
            let last = b.each().last().expect("blocks have instructions");
            let falls = !matches!(last.1.kind, Kind::Jal | Kind::Jalr);
            let next = self.blocks.get(i + 1).map(|n| n.start);
            let onward = if falls && next != Some(b.end()) { Some(b.end()) } else { None };
            for t in target(last.0, &last.1).into_iter().chain(onward) {
                labels.entry(t).and_modify(|l| *l = true);
            }
        }
        for (i, b) in self.blocks.iter().enumerate() {
            let _ = writeln!(out, "    case {i}:");
            if labels[&b.start] {
                let _ = writeln!(out, "    at_{:x}:", b.start);
            }
            self.block(b, self.blocks.get(i + 1).map(|n| n.start), out);
        }
        out.push_str("    default:\n        goto leave;\n    }\n");
        if ops().any(|o| matches!(o.kind, Kind::Load { .. } | Kind::Store { .. } | Kind::Csr(_) | Kind::CsrImm(_))) {
            out.push_str("refused:\n    refused = true;\n    budget = c->budget;\n");
        }
        out.push_str("leave:\n    c->pc = pc;\n    c->budget = budget;\n    c->retired += ran;\n");
        for r in &used {
            let _ = writeln!(out, "    c->x[{r}] = x{r};");
        }
        out.push_str("    return refused;\n}\n");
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
        for (i, (at, op)) in b.each().enumerate() {
            let place = format!("{at:#x}u, {}, {}, {}", count - i, rest[i].cycles, rest[i].waits);
            let _ = writeln!(out, "        {}", self.op(at, &op, &place));
        }
        let falls = !matches!(b.ops[count - 1].kind, Kind::Jal | Kind::Jalr);
        if falls && next != Some(b.end()) {
            let _ = writeln!(out, "        {}", self.go(b.end()));
        } else if falls {
            out.push_str("        __attribute__((fallthrough));\n");
        }
    }

    fn op(&self, at: u32, op: &Op, place: &str) -> String {
        let (a, b) = (register(op.rs1), register(op.rs2));
        let imm = format!("{:#x}u", op.imm as u32);
        // Half an address does not count as a stack pointer.
        let set = |value: String| match op.rd {
            0 => String::new(),
            2 if !matches!(op.kind, Kind::Lui | Kind::Auipc) => format!("x2 = {value}; NH_STACK"),
            d => format!("x{d} = {value};"),
        };
        let (then, to) = match op.rd {
            0 => ("", "none".to_string()),
            2 => (" NH_STACK", "x2".to_string()),
            d => ("", format!("x{d}")),
        };
        let after = at.wrapping_add(op.length);
        match op.kind {
            Kind::Lui => set(imm),
            Kind::Auipc => set(format!("{:#x}u", at.wrapping_add(op.imm as u32))),
            Kind::Jal => format!("{} {}", set(format!("{after:#x}u")), self.go(at.wrapping_add_signed(op.imm))),
            Kind::Jalr => format!("pc = ({a} + {imm}) & ~1u; {} goto find;", set(format!("{after:#x}u"))),
            Kind::Branch(t) => {
                let there = at.wrapping_add_signed(op.imm);
                format!("if ({}) {{ NH_TAKEN {} }}", holds(t, &a, &b), self.go(there))
            }
            Kind::Load { bytes, signed } => {
                let kind = if signed { format!("int{}_t", 8 * bytes) } else { "uint32_t".into() };
                format!("NH_LOAD({to}, {kind}, {bytes}, {a} + {imm}, {place});{then}")
            }
            Kind::Store { bytes } => format!("NH_STORE({bytes}, {a} + {imm}, {b}, {place});"),
            Kind::MathImm(m) => set(math(m, &a, &imm)),
            Kind::Math(m) => set(math(m, &a, &b)),
            Kind::Csr(c) => self.csr(&to, c, op, &a, op.rs1 != 0, place) + then,
            Kind::CsrImm(c) => self.csr(&to, c, op, &format!("{}u", op.rs1), op.rs1 != 0, place) + then,
            Kind::Fence => String::new(),
            Kind::Ecall | Kind::Ebreak | Kind::Mret | Kind::Wfi => unreachable!("events belong to no block"),
        }
    }

    fn csr(&self, to: &str, c: Csr, op: &Op, value: &str, writes: bool, place: &str) -> String {
        let name = match c {
            Csr::Write => "NH_CSR_WRITE",
            Csr::Set => "NH_CSR_SET",
            Csr::Clear => "NH_CSR_CLEAR",
        };
        format!("NH_CSR({to}, {:#x}u, {name}, {value}, {}, {place});", op.imm, writes || c == Csr::Write)
    }
}
