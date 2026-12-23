//! Finds the code in an image and cuts it into blocks.
//!
//! What is found decides about speed only. Whatever stands at an address, a
//! block that starts there does what the chip would do, and what no block covers
//! is interpreted. Code that the program copies to RAM is found where it runs. It
//! may change, so each instruction is a block that looks whether it is still there.

use crate::rv32::{Isa, Kind, Math, Op, decode};
use std::collections::{BTreeMap, BTreeSet};

/// Instructions that are always carried out one after the other, up to the
/// budget. Never empty.
#[derive(Clone, Debug)]
pub struct Block {
    pub start: u32,
    pub ops: Vec<Op>,
    /// x8 points into the stack here.
    pub framed: bool,
    /// In RAM: the bits of its only instruction.
    pub copied: Option<u32>,
}

impl Block {
    pub fn end(&self) -> u32 {
        self.start.wrapping_add(self.ops.iter().map(|o| o.length).sum())
    }
    /// Whether the program can go on behind it.
    pub fn falls(&self) -> bool {
        self.ops.last().is_none_or(|op| !matches!(op.kind, Kind::Jal | Kind::Jalr))
    }
    /// The instructions with their addresses.
    pub fn each(&self) -> impl Iterator<Item = (u32, Op)> {
        self.ops.iter().scan(self.start, |at, op| {
            let here = *at;
            *at = at.wrapping_add(op.length);
            Some((here, *op))
        })
    }
}

/// Every instruction that is translated, by address, and its bits if it stands in RAM.
pub type Ops = BTreeMap<u32, (Op, Option<u32>)>;

/// Cycles without wait states, and how often these come on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub cycles: u32,
    pub waits: u32,
}

impl Cost {
    /// By the table in `nh_cpu.h`. `taken` counts for branches only, and nobody waits
    /// for the RAM.
    pub fn of(op: &Op, taken: bool, ram: bool) -> Cost {
        let access = matches!(op.kind, Kind::Load { .. } | Kind::Store { .. });
        let jump = matches!(op.kind, Kind::Jal | Kind::Jalr) || taken;
        let waits = u32::from(op.length == 4) + u32::from(jump);
        Cost { cycles: 1 + u32::from(access) + if jump { 2 } else { 0 }, waits: if ram { 0 } else { waits } }
    }
    pub fn plus(self, other: Cost) -> Cost {
        Cost { cycles: self.cycles + other.cycles, waits: self.waits + other.waits }
    }
}

/// The core may run ahead by so many cycles, with so many wait states.
const AHEAD: u32 = 64;
const WAITS: u32 = 3;

/// Always raises an event, so the interpreter carries it out.
fn is_event(op: &Op) -> bool {
    matches!(op.kind, Kind::Ecall | Kind::Ebreak | Kind::Mret | Kind::Wfi)
}

fn ends_block(op: &Op) -> bool {
    matches!(op.kind, Kind::Jal | Kind::Jalr | Kind::Branch(_)) || is_event(op)
}

pub fn target(at: u32, op: &Op) -> Option<u32> {
    matches!(op.kind, Kind::Jal | Kind::Branch(_)).then(|| at.wrapping_add_signed(op.imm))
}

/// Where the program goes on after an instruction without jumping. A call
/// returns.
fn next(at: u32, op: &Op) -> Option<u32> {
    let leaves = op.kind == Kind::Mret || matches!(op.kind, Kind::Jal | Kind::Jalr) && op.rd == 0;
    (!leaves).then(|| at.wrapping_add(op.length))
}

pub struct Finder<'a> {
    pub image: &'a [u8],
    pub base: u32,
    pub isa: Isa,
    ops: BTreeMap<u32, Op>,
    starts: BTreeSet<u32>,
}

impl<'a> Finder<'a> {
    pub fn new(image: &'a [u8], base: u32, isa: Isa) -> Self {
        Finder { image, base, isa, ops: BTreeMap::new(), starts: BTreeSet::new() }
    }

    /// Whether an instruction can stand there.
    fn aligned(&self, at: u32) -> bool {
        at.is_multiple_of(if self.isa.compressed { 2 } else { 4 })
    }

    fn decode(&self, at: u32) -> Option<Op> {
        let code = self.image.get(at.checked_sub(self.base)? as usize..)?;
        if self.aligned(at) { decode(code, self.isa) } else { None }
    }

    /// False for a jump that raises an event if it is taken.
    fn hits(&self, at: u32, op: &Op) -> bool {
        target(at, op).is_none_or(|to| self.aligned(to))
    }

    /// Everything that can be reached from `root` without a jump to an address
    /// from a register.
    pub fn follow(&mut self, root: u32) {
        let mut roots = vec![root];
        while let Some(mut at) = roots.pop() {
            self.starts.insert(at);
            while !self.ops.contains_key(&at) {
                let Some(op) = self.decode(at) else { break };
                self.ops.insert(at, op);
                roots.extend(target(at, &op));
                let Some(after) = next(at, &op) else { break };
                if ends_block(&op) {
                    roots.push(after);
                    break;
                }
                at = after;
            }
        }
    }

    /// A function: every instruction in it, those behind a jump table too.
    pub fn function(&mut self, start: u32, size: u32) {
        let length = self.image.len() as u32;
        let Some(offset) = start.checked_sub(self.base).filter(|o| *o < length) else { return };
        self.follow(start);
        let end = offset + size.min(length - offset);
        let mut at = offset;
        while at < end {
            let address = self.base + at;
            if !self.ops.contains_key(&address) {
                self.follow(address);
            }
            at += self.ops.get(&address).map_or(2, |op| op.length);
        }
    }

    /// Words of the image that hold the address of an instruction: tables of a
    /// `switch`, of handlers.
    fn mark_addresses_in_data(&mut self) {
        let words = self.image.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) & !1);
        let found: Vec<u32> = words.filter(|w| self.ops.contains_key(w)).collect();
        self.starts.extend(found);
    }

    /// The code in blocks, by address. No instruction inside of a block is the
    /// start of another one.
    pub fn blocks(mut self) -> Vec<Block> {
        self.mark_addresses_in_data();
        let mut left = self.starts.clone();
        while let Some(start) = left.pop_first() {
            if let Some(cut) = self.block(start).1 {
                self.starts.insert(cut);
                left.insert(cut);
            }
        }
        self.starts.iter().map(|s| self.block(*s).0).filter(|b| !b.ops.is_empty()).collect()
    }

    /// The code where the program copies it to, by address.
    pub fn copied(self) -> Vec<Block> {
        let bits = |at: u32, op: &Op| {
            let from = (at - self.base) as usize;
            self.image[from..from + op.length as usize].iter().rev().fold(0, |v, b| v << 8 | u32::from(*b))
        };
        let ops = self.ops.iter().filter(|(at, op)| !is_event(op) && self.hits(**at, op));
        ops.map(|(at, op)| Block { start: *at, ops: vec![*op], framed: false, copied: Some(bits(*at, op)) }).collect()
    }

    /// The block at `start`, and the address at which it has to be cut because it
    /// would take too long.
    fn block(&self, start: u32) -> (Block, Option<u32>) {
        let mut block = Block { start, ops: Vec::new(), framed: false, copied: None };
        let mut cost = Cost::default();
        let mut at = start;
        while let Some(op) = self.ops.get(&at).filter(|op| !is_event(op) && self.hits(at, op)) {
            if at != start && self.starts.contains(&at) {
                break;
            }
            cost = cost.plus(Cost::of(op, matches!(op.kind, Kind::Branch(_)), false));
            if cost.cycles + cost.waits * WAITS > AHEAD {
                return (block, Some(at));
            }
            block.ops.push(*op);
            at = at.wrapping_add(op.length);
            if ends_block(op) {
                break;
            }
        }
        (block, None)
    }
}

/// Finds out whether a function has x8 point into the stack: compilers then set it
/// from x2 at the start and restore it from the stack at the end.
pub fn mark_frame(function: &mut [Block]) {
    let writes: Vec<&Op> = function.iter().flat_map(|b| &b.ops).filter(|o| o.rd == 8).collect();
    let sets = |o: &&Op| o.kind == Kind::MathImm(Math::Add) && o.rs1 == 2;
    let restores = |o: &&Op| matches!(o.kind, Kind::Load { .. }) && o.rs1 == 2;
    let framed = writes.iter().any(sets) && writes.iter().all(|o| sets(o) || restores(o));
    function.iter_mut().for_each(|b| b.framed = framed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_that_ends_where_addresses_do() {
        // c.li a0, 1; c.jr ra
        let image = [0x05, 0x45, 0x82, 0x80];
        let base = 0xffff_fffc;
        let mut finder = Finder::new(&image, base, Isa::parse("rv32ec").unwrap());
        for size in [4, 5, u32::MAX] {
            finder.function(base, size);
        }
        let blocks = finder.blocks();
        assert!(blocks.len() == 1 && blocks[0].start == base && blocks[0].ops.len() == 2 && blocks[0].end() == 0, "{blocks:?}");
    }
}
