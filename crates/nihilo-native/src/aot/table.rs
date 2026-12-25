//! What every instruction of the image does, as numbers: for whoever carries out one instruction at
//! a time, see "one instruction" in `rt/interp.c`. The layout is the one of `nh_entry` and `nh_step`
//! in `rt/interp.h`.

use super::About;
use super::blocks::{Cost, Finder};
use crate::ops::{
    Access, C, Condition, Costs, Event, FLAG, Flags, Inst, InstructionSet, JumpKind, N, Op, REGISTERS, Reg, Test, V, Value, Z,
};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// One more temporary than decoders have, for conditions.
const HOLDS: Reg = REGISTERS as Reg;
/// Neither a register nor anything else.
const NONE: u8 = 0xff;
/// So far apart that a value that is counted from pc shows, and nothing else changes.
const APART: u32 = 0x1000;

/// Kinds of steps, in the order of `nh_step_kind`.
#[derive(Clone, Copy)]
enum Kind {
    /// A constant for the stack pointer counts as half of an address here too.
    Set,
    Math,
    Test,
    Compare,
    Flags,
    Choose,
    Pure,
    Load,
    Store,
    Special,
    When,
    Whole,
    Unit,
    Divisor,
    Limit,
    Zeros,
    Jump,
    Event,
}

/// How a value is written, two bits each.
const REGISTER: u32 = 0;
const CONSTANT: u32 = 1;
/// Counts from the address of the instruction.
const RELATIVE: u32 = 2;

type Step = [u32; 4];

pub struct Table {
    costs: Costs,
    alignment: u32,
    /// Entries one after the other.
    words: Vec<u32>,
    places: HashMap<Vec<u32>, u32>,
    /// Functions behind [`Op::Pure`] by their numbers.
    pure: BTreeMap<&'static str, usize>,
    /// Entries for another context than the one at the same place, by address and context.
    others: BTreeMap<(u32, u8), u32>,
    /// Entries that code may have that is put together at run time, by the bits, the context, and
    /// whether they stand at a multiple of 4.
    movable: BTreeMap<(u32, u8, bool), u32>,
    /// Whether anybody looks for them.
    moves: bool,
}

fn step(kind: Kind, to: u8, sub: u32, values: [Value; 3]) -> Step {
    let part = |v: Value| match v {
        Value::Reg(r) => (REGISTER, u32::from(r)),
        Value::Const(c) => (CONSTANT, c),
    };
    let [a, b, c] = values.map(part);
    let how = a.0 | b.0 << 2 | c.0 << 4;
    [kind as u32 | u32::from(to) << 8 | sub << 16 | how << 26, a.1, b.1, c.1]
}

const NOTHING: Value = Value::Const(0);

fn number_of(t: Test) -> u32 {
    match t {
        Test::Eq => 0,
        Test::Ne => 1,
        Test::Lt => 2,
        Test::Ge => 3,
        Test::Ltu => 4,
        Test::Geu => 5,
    }
}

/// Leaves in [`HOLDS`] whether a condition holds.
fn condition(c: &Condition) -> Step {
    match *c {
        Condition::Test(t, a, b) => step(Kind::Test, HOLDS, number_of(t), [a, b, NOTHING]),
        Condition::Flags(f) => {
            let (what, negated) = match f {
                Flags::Eq => (0, 0),
                Flags::Ne => (0, 1),
                Flags::Hs => (1, 0),
                Flags::Lo => (1, 1),
                Flags::Mi => (2, 0),
                Flags::Pl => (2, 1),
                Flags::Vs => (3, 0),
                Flags::Vc => (3, 1),
                Flags::Hi => (4, 0),
                Flags::Ls => (4, 1),
                Flags::Ge => (5, 0),
                Flags::Lt => (5, 1),
                Flags::Gt => (6, 0),
                Flags::Le => (6, 1),
            };
            step(Kind::Flags, HOLDS, what << 1 | negated, [NOTHING; 3])
        }
    }
}

/// The number of an event in `nh_cpu_event`.
fn event_number(e: Event) -> u32 {
    match e {
        Event::Wait => 0,
        Event::Return => 1,
        Event::Call => 2,
        Event::Break => 3,
        Event::Illegal => 4,
        Event::WaitEvent => 8,
        Event::Core => 9,
    }
}

impl Table {
    pub fn new(about: &About, moves: bool) -> Table {
        // The first entry stands for none.
        let words = vec![0];
        Table {
            costs: about.costs,
            alignment: about.alignment,
            words,
            places: HashMap::new(),
            pure: BTreeMap::new(),
            moves,
            others: BTreeMap::new(),
            movable: BTreeMap::new(),
        }
    }

    fn steps(&mut self, inst: &Inst) -> Vec<Step> {
        let mut steps = Vec::new();
        let checks = whole(inst, self.alignment);
        let unit = unit(inst);
        for (i, op) in inst.ops.iter().enumerate() {
            if unit == Some(i) {
                steps.push(step(Kind::Unit, NONE, 0, [NOTHING; 3]));
            }
            if checks == Some(i)
                && let Some((to, _)) = inst.jump()
            {
                steps.push(step(Kind::Whole, NONE, 0, [to, NOTHING, NOTHING]));
            }
            let next = match *op {
                Op::Set { to, from } => step(Kind::Set, to, 0, [from, NOTHING, NOTHING]),
                Op::Math { to, math, a, b } => step(Kind::Math, to, math as u32, [a, b, NOTHING]),
                Op::Test { to, test, a, b } => step(Kind::Test, to, number_of(test), [a, b, NOTHING]),
                Op::Compare { a, b } => step(Kind::Compare, N, 0, [a, b, NOTHING]),
                Op::Choose { to, ref when, yes, no } => {
                    steps.push(condition(when));
                    step(Kind::Choose, to, 0, [Value::Reg(HOLDS), yes, no])
                }
                Op::Pure { to, name, of } => {
                    let next = self.pure.len();
                    let number = *self.pure.entry(name).or_insert(next);
                    step(Kind::Pure, to, number as u32, of)
                }
                Op::Load { to, bytes, signed, at, aligned } => {
                    let sub = bytes | u32::from(signed) << 3 | u32::from(!aligned) << 4;
                    step(Kind::Load, to, sub, [at.base, Value::Const(at.plus as u32), NOTHING])
                }
                Op::Store { from, bytes, at, aligned } => {
                    step(Kind::Store, NONE, bytes | u32::from(!aligned) << 4, [at.base, Value::Const(at.plus as u32), from])
                }
                Op::Special { to, number, access, value, write } => {
                    let does = match access {
                        Access::Write => 0,
                        Access::Set => 1,
                        Access::Clear => 2,
                    };
                    step(Kind::Special, to.unwrap_or(NONE), does | u32::from(write) << 2, [value, Value::Const(number), NOTHING])
                }
                Op::Divisor(by) => step(Kind::Divisor, NONE, 0, [by, NOTHING, NOTHING]),
                Op::Limit(at) => step(Kind::Limit, NONE, 0, [at.base, Value::Const(at.plus as u32), NOTHING]),
                Op::Zeros { of, signed, each } => step(Kind::Zeros, NONE, u32::from(signed), [of, Value::Const(each.into()), NOTHING]),
                Op::When(ref c) => {
                    steps.push(condition(c));
                    step(Kind::When, NONE, 0, [Value::Reg(HOLDS), NOTHING, NOTHING])
                }
                Op::Jump { to, kind } => {
                    let kind = match kind {
                        JumpKind::Goto => 0,
                        JumpKind::Call => 1,
                        JumpKind::Return => 2,
                    };
                    step(Kind::Jump, NONE, kind, [to, NOTHING, NOTHING])
                }
                Op::Event { event, arg } => step(Kind::Event, NONE, event_number(event), [arg, NOTHING, NOTHING]),
            };
            steps.push(next);
        }
        steps
    }

    /// The number of the entry for an instruction that consists of `code`. `elsewhere` is the same
    /// instruction, decoded [`APART`] bytes further on.
    fn add(&mut self, at: u32, code: &[u8], context: u8, inst: &Inst, elsewhere: Option<&Inst>) -> u32 {
        let mut steps = self.steps(inst);
        let mut movable = self.moves;
        let raw = code.iter().rev().fold(0, |v, b| v << 8 | u32::from(*b));
        match elsewhere.map(|i| self.steps(i)).filter(|other| other.len() == steps.len()) {
            Some(other) => {
                for (mine, other) in steps.iter_mut().zip(other) {
                    for i in 1..4 {
                        let how = 26 + 2 * (i as u32 - 1);
                        let counts = mine[0] >> how & 3 == CONSTANT && other[i] == mine[i].wrapping_add(APART);
                        if counts {
                            mine[i] = mine[i].wrapping_sub(at);
                            mine[0] ^= (CONSTANT ^ RELATIVE) << how;
                        } else {
                            movable &= mine[i] == other[i];
                        }
                    }
                }
            }
            None => movable = false,
        }
        let cost = |does| Cost::of(inst, &self.costs, does, false);
        let costs = [cost(false), cost(true)].map(|c| c.cycles | c.waits << 8);
        let says = u32::from(context) << 16 | u32::from(inst.context) << 24;
        let mut entry = vec![inst.length | (steps.len() as u32) << 8 | says, costs[0] | costs[1] << 16, raw];
        entry.extend(steps.into_iter().flatten());
        let next = self.words.len() as u32;
        let words = &mut self.words;
        let place = *self.places.entry(entry).or_insert_with_key(|entry| {
            words.extend(entry);
            next
        });
        if movable {
            self.movable.insert((raw, context, at.is_multiple_of(4)), place);
        }
        place
    }

    /// All instructions of a piece of memory, whether anybody was found to come there or not: per
    /// place where one can stand its entry, or 0. The others that may stand there are kept. `all`: also
    /// where nobody was found to come.
    pub fn read(&mut self, found: &Finder, all: bool) -> Vec<u32> {
        let (image, base, isa) = (found.image, found.base, found.isa);
        let first = |offset: usize| {
            let at = base + offset as u32;
            let known = found.instructions().contains_key(&at);
            if !known && !all {
                return 0;
            }
            let context = if known { found.context(at) } else { 0 };
            self.one(image, base, at, context, isa).map_or(0, |(place, _)| place)
        };
        let entries: Vec<u32> = (0..image.len()).step_by(2).map(first).collect();
        for offset in (0..image.len()).step_by(2) {
            let start = base + offset as u32;
            if !all && !found.instructions().contains_key(&start) {
                continue;
            }
            if found.context(start) != 0
                && let Some((place, _)) = self.one(image, base, start, 0, isa)
            {
                self.others.insert((start, 0), place);
            }
            // What follows one that says something, up to the end of what it says.
            let Some(inst) = decode(image, base, start, 0, isa) else { continue };
            let (mut at, mut context) = (start.wrapping_add(inst.length), inst.context);
            while context != 0 {
                let Some((place, inst)) = self.one(image, base, at, context, isa) else { break };
                if found.context(at) != context {
                    self.others.insert((at, context), place);
                }
                (at, context) = (at.wrapping_add(inst.length), inst.context);
            }
        }
        entries
    }

    /// What a program may put together at run time besides what it has: see [`InstructionSet::composed`].
    pub fn expect(&mut self, isa: &dyn InstructionSet) {
        for code in isa.composed() {
            for at in [0x1000, 0x1002] {
                self.one(&code.to_le_bytes(), at, at, 0, isa);
            }
        }
    }

    /// The entry of the instruction at `at`.
    fn one(&mut self, image: &[u8], base: u32, at: u32, context: u8, isa: &dyn InstructionSet) -> Option<(u32, Inst)> {
        let inst = decode(image, base, at, context, isa)?;
        // What looks different at another address there gets an entry of its own.
        let from = (at - base) as usize;
        let elsewhere = at.checked_add(APART).and_then(|there| isa.decode(&image[from..], there, context));
        let place = self.add(at, &image[from..from + inst.length as usize], context, &inst, elsewhere.as_ref());
        Some((place, inst))
    }

    /// Functions that the entries call, `Err` with their number if there are too many.
    pub fn check(&self) -> Result<(), usize> {
        // `sub` has ten bits.
        if self.pure.len() > 1 << 10 { Err(self.pure.len()) } else { Ok(()) }
    }

    /// `flash` and `copied`: what [`Table::read`] gave.
    pub fn write(&self, out: &mut String, flash: &[u32], copied: &[u32]) {
        let mut list = |head: &str, all: &mut dyn Iterator<Item = u32>| {
            let _ = write!(out, "{head} = {{");
            let mut empty = true;
            for (i, v) in all.enumerate() {
                empty = false;
                out.push_str(if i % 24 == 0 { "\n" } else { "" });
                let _ = if v < 10 { write!(out, "{v},") } else { write!(out, "{v:#x},") };
            }
            out.push_str(if empty { "0};\n\n" } else { "\n};\n\n" });
        };
        list("const uint32_t nh_image_words[]", &mut self.words.iter().copied());
        list("const uint32_t nh_image_entries[]", &mut flash.iter().copied());
        list("const uint32_t nh_image_copied_entries[]", &mut copied.iter().copied());
        // Sorted, since they are looked for.
        let others = self.others.iter();
        list("const uint32_t nh_image_others[]", &mut others.flat_map(|((at, context), place)| [*at, u32::from(*context), *place]));
        let movable = self.movable.iter();
        let second = |context: u8, whole: bool| u32::from(context) << 1 | u32::from(whole);
        list(
            "const uint32_t nh_image_movable[]",
            &mut movable.flat_map(|((raw, context, whole), place)| [*raw, second(*context, *whole), *place]),
        );
        let _ = writeln!(out, "const uint32_t nh_image_others_count = {};", self.others.len());
        let _ = writeln!(out, "const uint32_t nh_image_movable_count = {}, nh_image_size = {};\n", self.movable.len(), 2 * flash.len());
        let mut names: Vec<(&usize, &&str)> = self.pure.iter().map(|(name, i)| (i, name)).collect();
        names.sort_unstable();
        for (i, name) in &names {
            let _ = writeln!(out, "static uint32_t pure_{i}(uint32_t a, uint32_t b, uint32_t c) {{\n    return {name}(a, b, c);\n}}");
        }
        out.push_str("nh_pure *const nh_image_pure[] = {");
        names.iter().for_each(|(i, _)| {
            let _ = write!(out, "pure_{i}, ");
        });
        out.push_str("NULL};\n\n");
    }
}

fn decode(image: &[u8], base: u32, at: u32, context: u8, isa: &dyn InstructionSet) -> Option<Inst> {
    let code = image.get(at.checked_sub(base)? as usize..)?;
    if at.is_multiple_of(isa.alignment()) { isa.decode(code, at, context) } else { None }
}

/// The operation before which the floating-point unit has to be ready. An instruction whose guard
/// does not hold needs none.
pub fn unit(inst: &Inst) -> Option<usize> {
    inst.ops.iter().position(|op| !matches!(op, Op::When(_))).filter(|_| inst.floats())
}

/// The operation before which the target of a jump has to be looked at, on a chip where not
/// every even address is good: nothing is written yet.
pub fn whole(inst: &Inst, alignment: u32) -> Option<usize> {
    inst.jump().filter(|_| alignment == 4)?;
    inst.ops.iter().position(|op| matches!(op, Op::Jump { .. }) || op.writes().any(|r| r < crate::ops::TEMP))
}

const _: () = assert!(N == FLAG && Z == N + 1 && C == N + 2 && V == N + 3, "interp.c counts them so");
