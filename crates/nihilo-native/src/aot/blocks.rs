//! Finds the code in an image and cuts it into blocks.
//!
//! What is found decides about speed only. Whatever stands at an address, a
//! block that starts there does what the chip would do, and what no block covers
//! is interpreted. Code that the program copies to RAM is found where it runs. It
//! may change, so each of its blocks looks whether it is still there.

use super::known::Known;
use crate::ops::{Class, Costs, Event, Inst, InstructionSet, Math, Op, Reg, Roles, Table, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Instructions that are always carried out one after the other, up to the
/// budget. Never empty.
#[derive(Clone, Debug)]
pub struct Block {
    pub start: u32,
    pub insts: Vec<Inst>,
    /// The frame register points into the stack here.
    pub framed: bool,
    /// In RAM: the bits of its instructions.
    pub copied: Option<Vec<u32>>,
}

impl Block {
    pub fn end(&self) -> u32 {
        self.start.wrapping_add(self.insts.iter().map(|i| i.length).sum())
    }
    /// Whether the program can go on behind it.
    pub fn falls(&self) -> bool {
        self.insts.last().is_none_or(Inst::falls)
    }
    /// The instructions with their addresses.
    pub fn each(&self) -> impl Iterator<Item = (u32, &Inst)> {
        self.insts.iter().scan(self.start, |at, inst| {
            let here = *at;
            *at = at.wrapping_add(inst.length);
            Some((here, inst))
        })
    }
}

/// An instruction that is translated.
pub struct Code {
    pub inst: Inst,
    /// [`Inst::context`] of the one before, for which it was decoded.
    pub context: u8,
    /// Its bits if it stands in RAM.
    pub copied: Option<u32>,
}
/// All of them by address.
pub type Insts = BTreeMap<u32, Code>;

/// Cycles without wait states, and how often these come on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub cycles: u32,
    pub waits: u32,
}

impl Cost {
    /// `does`: whether its guard holds, if it has one. Nobody waits for the RAM.
    pub fn of(inst: &Inst, costs: &Costs, does: bool, ram: bool) -> Cost {
        let does = does || inst.guard().is_none();
        let jump = u32::from(does && (inst.jump().is_some() || inst.event() == Some(Event::Return)));
        let cycles = if does { costs.of(inst.class) + (costs.jump + inst.across) * jump } else { costs.skipped };
        Cost { cycles, waits: if ram { 0 } else { u32::from(inst.length == 4) + jump } }
    }
    pub fn plus(self, other: Cost) -> Cost {
        Cost { cycles: self.cycles + other.cycles, waits: self.waits + other.waits }
    }
    pub fn minus(self, other: Cost) -> Cost {
        Cost { cycles: self.cycles - other.cycles, waits: self.waits - other.waits }
    }
}

/// The core may run ahead by so many cycles, with so many wait states.
const AHEAD: u32 = 64;
const WAITS: u32 = 4;

/// Entries of a table of jumps that are looked at.
const ENTRIES: u32 = 1024;

/// Behind a barrier, too: what was written before it, such as a mask of interrupts, has to have its
/// effect there, and a run can end only between two blocks.
fn ends_block(inst: &Inst) -> bool {
    inst.jump().is_some() || inst.event().is_some() || inst.class == Class::Barrier
}

pub struct Finder<'a> {
    pub image: &'a [u8],
    pub base: u32,
    pub isa: &'a dyn InstructionSet,
    insts: BTreeMap<u32, Inst>,
    /// What the instruction before says of those of which it says anything.
    contexts: BTreeMap<u32, u8>,
    starts: BTreeSet<u32>,
    /// Tables of jumps within the code: from where to where.
    tables: BTreeMap<u32, u32>,
}

impl<'a> Finder<'a> {
    pub fn new(image: &'a [u8], base: u32, isa: &'a dyn InstructionSet) -> Self {
        Finder { image, base, isa, insts: BTreeMap::new(), contexts: BTreeMap::new(), starts: BTreeSet::new(), tables: BTreeMap::new() }
    }

    /// Whether an instruction can stand there.
    fn aligned(&self, at: u32) -> bool {
        at.is_multiple_of(self.isa.alignment())
    }

    fn decode(&self, at: u32, context: u8) -> Option<Inst> {
        let code = self.image.get(at.checked_sub(self.base)? as usize..)?;
        let mut inst = if self.aligned(at) { self.isa.decode(code, at, context)? } else { return None };
        if self.isa.across() > 0 && inst.target().is_some_and(|to| self.crosses(to)) {
            inst.across = self.isa.across();
        }
        Some(inst)
    }

    /// Whether an instruction of 4 bytes begins there in the middle of a word. A program that writes one of
    /// another length there while it runs is not followed.
    fn crosses(&self, at: u32) -> bool {
        let first = at.checked_sub(self.base).and_then(|from| self.image.get(from as usize));
        at % 4 == 2 && first.is_some_and(|b| b & 3 == 3)
    }

    /// False for a jump that raises an event if it is taken.
    fn hits(&self, inst: &Inst) -> bool {
        inst.target().is_none_or(|to| self.aligned(to))
    }

    /// Everything that can be reached from `root` without a jump to an address
    /// from a register.
    pub fn follow(&mut self, root: u32) {
        let mut roots = vec![(root, 0)];
        while let Some((mut at, mut context)) = roots.pop() {
            self.starts.insert(at);
            while !self.insts.contains_key(&at) {
                let Some(inst) = self.decode(at, context) else { break };
                roots.extend(inst.target().map(|to| (to, 0)));
                roots.extend(inst.table.iter().flat_map(|t| self.entries(t)).map(|to| (to, 0)));
                let after = at.wrapping_add(inst.length);
                let (goes_on, ends) = (inst.goes_on(), ends_block(&inst));
                if context != 0 {
                    self.contexts.insert(at, context);
                }
                context = inst.context;
                self.insts.insert(at, inst);
                if !goes_on {
                    break;
                }
                if ends {
                    roots.push((after, context));
                    break;
                }
                at = after;
            }
        }
    }

    /// Where the entries of a table lead to. Nobody says how many there are, but what they lead to
    /// lies behind them.
    fn entries(&mut self, table: &Table) -> Vec<u32> {
        let (mut found, mut end) = (Vec::new(), u32::MAX);
        for i in 0..ENTRIES {
            let Some(at) = table.base.checked_add(i * table.bytes).filter(|at| *at < end) else { break };
            let from = at.wrapping_sub(self.base) as usize;
            let Some(entry) = self.image.get(from..from + table.bytes as usize) else { break };
            let entry = entry.iter().rev().fold(0, |v, b| v << 8 | u32::from(*b));
            let to = table.base.wrapping_add(2 * entry);
            end = end.min(to);
            found.push(to);
        }
        if let Some(end) = found.iter().min().filter(|end| **end > table.base) {
            self.tables.insert(table.base, *end);
        }
        found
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
            if let Some(behind) = self.tables.get(&address) {
                at = behind - self.base;
                continue;
            }
            if !self.insts.contains_key(&address) {
                self.follow(address);
            }
            if let Some(to) = self.far(address) {
                self.follow(to);
            }
            at += self.insts.get(&address).map_or(2, |i| i.length);
        }
    }

    /// Where an instruction and the one behind it lead together, if the first one makes an address or a half of one
    /// for the jump: RISC-V calls what is more than 1 MiB away so, or may be.
    fn far(&self, at: u32) -> Option<u32> {
        let first = self.insts.get(&at)?;
        let jump = self.insts.get(&at.wrapping_add(first.length))?;
        if first.ops.len() != 1 || jump.target().is_some() {
            return None;
        }
        let (goes, before) = (jump.jump()?.0, jump.ops.split_last()?.1);
        let mut known = Known::default();
        first.ops.iter().chain(before).for_each(|op| known.after(op));
        let to = known.of(goes).filter(|to| self.aligned(*to))?;
        to.checked_sub(self.base).is_some_and(|from| (from as usize) < self.image.len()).then_some(to)
    }

    /// Words of the image that hold the address of an instruction: tables of a
    /// `switch`, of handlers.
    fn mark_addresses_in_data(&mut self) {
        let words = self.image.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w) & !1);
        let found: Vec<u32> = words.filter(|w| self.insts.contains_key(w)).collect();
        self.starts.extend(found);
    }

    /// The code in blocks, by address. No instruction inside of a block is the
    /// start of another one. `copied`: it runs in RAM.
    pub fn blocks(&mut self, copied: bool) -> Vec<Block> {
        self.mark_addresses_in_data();
        // Whoever comes to an instruction by a jump does not come from the one before it, so no block
        // starts where that one has a say. The next one starts behind.
        for start in std::mem::take(&mut self.starts) {
            let mut at = start;
            while let Some(inst) = self.insts.get(&at).filter(|_| self.context(at) != 0) {
                at = at.wrapping_add(inst.length);
            }
            self.starts.insert(at);
        }
        let mut left = self.starts.clone();
        while let Some(start) = left.pop_first() {
            if let Some(cut) = self.block(start, copied).1 {
                self.starts.insert(cut);
                left.insert(cut);
            }
        }
        self.starts.iter().map(|s| self.block(*s, copied).0).filter(|b| !b.insts.is_empty()).collect()
    }

    /// Every instruction that was found, by address.
    pub fn instructions(&self) -> &BTreeMap<u32, Inst> {
        &self.insts
    }

    /// What the one before it says of the instruction at `at`, see [`Inst::context`].
    pub fn context(&self, at: u32) -> u8 {
        self.contexts.get(&at).copied().unwrap_or(0)
    }

    fn bits(&self, at: u32, inst: &Inst) -> u32 {
        let from = (at - self.base) as usize;
        self.image[from..from + inst.length as usize].iter().rev().fold(0, |v, b| v << 8 | u32::from(*b))
    }

    /// The block at `start`, and the address at which it has to be cut because it
    /// would take too long.
    fn block(&self, start: u32, copied: bool) -> (Block, Option<u32>) {
        let mut block = Block { start, insts: Vec::new(), framed: false, copied: copied.then(Vec::new) };
        let (mut cost, costs, stack) = (Cost::default(), self.isa.costs(), self.isa.roles().stack);
        let (mut at, mut context) = (start, 0);
        // Where it can be cut: not between an instruction and one of which that has said something.
        let mut whole = (start, 0);
        // An event is always for the interpreter.
        while let Some(inst) = self.insts.get(&at).filter(|i| i.event().is_none() && self.hits(i)) {
            // Data may look like an instruction that says something of the one behind it.
            if (at != start && self.starts.contains(&at)) || self.context(at) != context {
                break;
            }
            if context == 0 {
                whole = (at, block.insts.len());
            }
            // Where a register leads to is seen when it jumps.
            let beyond = if inst.jump().is_some() && inst.target().is_none() { self.isa.across() } else { 0 };
            cost = cost.plus(Cost::of(inst, &costs, true, copied)).plus(Cost { cycles: inst.may_add(&costs) + beyond, waits: 0 });
            if cost.cycles + cost.waits * WAITS > AHEAD && whole.1 > 0 {
                block.insts.truncate(whole.1);
                block.copied.iter_mut().for_each(|bits| bits.truncate(whole.1));
                return (block, Some(whole.0));
            }
            block.insts.push(inst.clone());
            let bits = self.bits(at, inst);
            block.copied.iter_mut().for_each(|all| all.push(bits));
            at = at.wrapping_add(inst.length);
            context = inst.context;
            // Behind a store that may have changed the code itself another block looks again.
            let elsewhere = |op: &Op| matches!(op, Op::Store { at, .. } if at.base != Value::Reg(stack));
            if copied && context == 0 && inst.ops.iter().any(elsewhere) && self.insts.contains_key(&at) {
                return (block, (!self.starts.contains(&at) && !ends_block(inst)).then_some(at));
            }
            if ends_block(inst) {
                break;
            }
        }
        (block, None)
    }
}

/// Finds out whether a function has the frame register point into the stack: compilers then set it
/// from the stack pointer at the start and restore it from the stack at the end.
pub fn mark_frame(function: &mut [Block], roles: Roles) {
    let (mut set, mut other) = (false, false);
    for inst in function.iter().flat_map(|b| &b.insts) {
        // Temporaries that come from the stack.
        let mut restored: Vec<Reg> = Vec::new();
        for op in &inst.ops {
            let loaded = matches!(op, Op::Load { at, .. } if at.base == Value::Reg(roles.stack));
            if loaded {
                restored.extend(op.writes());
            }
            if !op.writes().contains(&roles.frame) {
                continue;
            }
            match *op {
                Op::Math { math: Math::Add, a: Value::Reg(a), b: Value::Const(_), .. } if a == roles.stack => set = true,
                Op::Set { from: Value::Reg(r), .. } if r == roles.stack => set = true,
                Op::Set { from: Value::Reg(r), .. } if restored.contains(&r) => {}
                Op::Load { .. } if loaded => {}
                _ => other = true,
            }
        }
    }
    function.iter_mut().for_each(|b| b.framed = set && !other);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_that_ends_where_addresses_do() {
        // c.li a0, 1; c.jr ra
        let image = [0x05, 0x45, 0x82, 0x80];
        let base = 0xffff_fffc;
        let isa = crate::rv32::Core::new(crate::rv32::Isa::parse("rv32ec").unwrap(), Default::default()).unwrap();
        let mut finder = Finder::new(&image, base, &isa);
        for size in [4, 5, u32::MAX] {
            finder.function(base, size);
        }
        let blocks = finder.blocks(false);
        assert!(blocks.len() == 1 && blocks[0].start == base && blocks[0].insts.len() == 2 && blocks[0].end() == 0, "{blocks:?}");
    }
}
