//! Writes blocks as C, in the terms of `rt/interp.h`.

use super::About;
use super::blocks::{Block, Cost, Insts};
use super::calm::{Calm, Spot};
use super::known::Known;
use super::rounds::Loops;
use super::table::{unit, whole};
use crate::ops::{Access, Address, C, Condition, FLAG, FLOAT, Flags, Inst, Math, N, Op, Reg, TEMP, Test, V, Value, Z};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::ops::Range;

/// The image that is translated.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub about: About<'a>,
    pub image: &'a [u8],
    /// What of the image is not known, for the program may replace it.
    pub data: &'a [Range<u32>],
    pub insts: &'a Insts,
    pub loops: &'a Loops,
}

/// Blocks that become one C function.
pub struct Chunk<'a> {
    number: usize,
    blocks: Vec<Block>,
    from: Source<'a>,
    /// What its loops read while they wait.
    awaited: BTreeSet<(Option<Reg>, i32)>,
    /// What follows the stores in flash that may reach the SoC model, by their addresses and
    /// their numbers within the instruction.
    calms: BTreeMap<(u32, usize), Calm>,
}

/// Accesses of a block relative to a register that points into the stack, up to
/// the next change of the register. One comparison serves them all; should it
/// fail, which no sane program makes happen, the interpreter takes over.
#[derive(Clone, Copy)]
struct Frame {
    base: Reg,
    /// The instruction that has to compare, by its place in the block.
    first: usize,
    /// Bytes from the register to the first one used, a multiple of 4, and from
    /// there to the end.
    low: i32,
    span: u32,
}

/// What a register is called in C, as a variable.
pub fn name(r: Reg) -> String {
    match r {
        TEMP.. => format!("t{}", r - TEMP),
        FLAG.. => format!("flag{}", r - FLAG),
        FLOAT.. => format!("s{}", r - FLOAT),
        _ => format!("x{r}"),
    }
}
/// Where it is kept between two functions.
fn home(r: Reg) -> String {
    match r {
        FLAG.. => format!("c->flags[{}]", r - FLAG),
        FLOAT.. => format!("c->s[{}]", r - FLOAT),
        _ => format!("c->x[{r}]"),
    }
}

fn text(v: Value) -> String {
    match v {
        Value::Reg(r) => name(r),
        Value::Const(c) => format!("{c:#x}u"),
    }
}

pub fn plus(a: &str, b: i32) -> String {
    match b {
        0 => a.to_string(),
        1.. => format!("{a} + {b}u"),
        _ => format!("{a} - {}u", b.unsigned_abs()),
    }
}

/// A value that is computed from two others, the second of which may be known.
pub fn math_text(m: Math, a: &str, b: &str, second: Option<u32>) -> String {
    let amount = || second.map_or_else(|| format!("({b} & 31)"), |by| (by & 31).to_string());
    match m {
        Math::Add => second.map_or_else(|| format!("{a} + {b}"), |by| plus(a, by as i32)),
        Math::Sub => format!("{a} - {b}"),
        Math::Sll => format!("{a} << {}", amount()),
        Math::Srl => format!("{a} >> {}", amount()),
        Math::Xor => format!("{a} ^ {b}"),
        Math::Or => format!("{a} | {b}"),
        Math::And => format!("{a} & {b}"),
        Math::Mul => format!("{a} * {b}"),
        _ => format!("nh_{}({a}, {b})", format!("{m:?}").to_lowercase()),
    }
}

fn test_text(t: Test, a: &str, b: &str) -> String {
    match t {
        Test::Eq => format!("{a} == {b}"),
        Test::Ne => format!("{a} != {b}"),
        Test::Lt => format!("(int32_t){a} < (int32_t){b}"),
        Test::Ge => format!("(int32_t){a} >= (int32_t){b}"),
        Test::Ltu => format!("{a} < {b}"),
        Test::Geu => format!("{a} >= {b}"),
    }
}

/// `flag`: what stands for a flag.
pub fn flags_text(f: Flags, flag: &dyn Fn(Reg) -> String) -> String {
    match f {
        Flags::Eq => flag(Z),
        Flags::Hs => flag(C),
        Flags::Mi => flag(N),
        Flags::Vs => flag(V),
        Flags::Hi => format!("{} > {}", flag(C), flag(Z)),
        Flags::Ge => format!("{} == {}", flag(N), flag(V)),
        Flags::Gt => format!("({} | ({} ^ {})) == 0", flag(Z), flag(N), flag(V)),
        other => format!("!({})", flags_text(other.opposite(), flag)),
    }
}

/// The value of a [`Op::Choose`]; `value` is what stands for one of its values.
pub fn choose_text(when: &Condition, value: &dyn Fn(Value) -> String, yes: Value, no: Value) -> String {
    let condition = match *when {
        Condition::Test(t, a, b) => test_text(t, &value(a), &value(b)),
        Condition::Flags(f) => flags_text(f, &|r| value(Value::Reg(r))),
    };
    format!("({condition}) ? {} : {}", value(yes), value(no))
}

/// What a store tells of the time after it.
fn calm(calm: &Calm) -> String {
    let text = |c: Cost| format!("NH_CALM({}, {})", c.cycles, c.waits);
    let Some((place, longer)) = calm.counter else { return text(calm.cost) };
    let place = match place {
        Spot::At(a) => format!("{a:#x}u"),
        Spot::Behind(r, by) => plus(&name(r), by),
    };
    format!("{place} == c->counter ? {} : {}", text(longer), text(calm.cost))
}

fn access(op: &Op) -> Option<(&Address, u32)> {
    match op {
        Op::Load { at, bytes, .. } | Op::Store { at, bytes, .. } => Some((at, *bytes)),
        _ => None,
    }
}

/// An access as the loops that wait name it.
fn asked(at: &Address) -> (Option<Reg>, i32) {
    (if let Value::Reg(r) = at.base { Some(r) } else { None }, at.plus)
}

/// An operation in the course of a block.
struct Here<'a> {
    at: u32,
    number: usize,
    place: &'a str,
    known: &'a Known,
    /// The flags are those of the last comparison in this block.
    compared: bool,
    /// Another access of the same instruction came before.
    follows: bool,
}

impl<'a> Chunk<'a> {
    pub fn new(number: usize, blocks: Vec<Block>, from: Source<'a>) -> Self {
        let polls = blocks.iter().flat_map(Block::each).filter(|(at, _)| from.loops.polls(*at));
        let loads = polls.flat_map(|(_, i)| &i.ops).filter(|op| matches!(op, Op::Load { .. }));
        let awaited = loads.filter_map(access).map(|(at, _)| asked(at)).collect();
        let mut chunk = Chunk { number, blocks, from, awaited, calms: BTreeMap::new() };
        chunk.calms = chunk.blocks.iter().filter(|b| b.copied.is_none()).flat_map(|b| chunk.calms_in(b)).collect();
        chunk
    }

    fn calms_in(&self, b: &Block) -> Vec<((u32, usize), Calm)> {
        let mut found = Vec::new();
        let frames = self.frames(b);
        let mut known = Known::default();
        for ((at, inst), frames) in b.each().zip(&frames) {
            let mut here = known;
            for (i, op) in inst.ops.iter().enumerate() {
                if let Op::Store { at: to, bytes, .. } = op
                    && frames[i].is_none()
                    && self.address(to, &here).is_none_or(|a| !self.in_ram(a, *bytes))
                {
                    found.push(((at, i), Calm::after(self.from.insts, self.from.about, at, inst, i, &here)));
                }
                self.follow(op, &mut here);
            }
            self.leave(inst, here, &mut known);
        }
        found
    }

    /// Addresses at which the C function can be entered, with their numbers in there.
    pub fn starts(&self) -> impl Iterator<Item = (u32, usize)> {
        self.blocks.iter().enumerate().map(|(i, b)| (b.start, i))
    }
    /// Addresses of all instructions.
    pub fn addresses(&self) -> impl Iterator<Item = u32> {
        self.blocks.iter().flat_map(|b| b.each().map(|(at, _)| at))
    }

    fn is_here(&self, at: u32) -> bool {
        self.blocks.binary_search_by_key(&at, |b| b.start).is_ok()
    }

    /// Goes to the block at `at`, wherever it is.
    fn go(&self, at: u32) -> String {
        if self.is_here(at) { format!("goto at_{at:x};") } else { format!("NH_LEAVE({at:#x}u)") }
    }

    pub fn write(&self, out: &mut String) {
        let ops = || self.blocks.iter().flat_map(|b| &b.insts).flat_map(|i| &i.ops);
        let last = |b: &'_ Block| b.each().last().map(|(at, i)| (at, i.target())).expect("blocks have instructions");
        let loops = self.from.loops;
        let rounds = || self.blocks.iter().flat_map(|b| [loops.starting(b.start), loops.ending(last(b).0)]).flatten();
        let elsewhere = rounds().flat_map(|r| r.registers()).chain(self.calms.values().filter_map(Calm::register));
        let used: BTreeSet<Reg> = ops().flat_map(Op::reads).chain(ops().flat_map(Op::writes)).chain(elsewhere).collect();
        let used = || used.iter().copied().filter(|r| *r < TEMP);
        let temporary: BTreeSet<Reg> = ops().flat_map(Op::writes).filter(|r| *r >= TEMP).collect();
        // Targets of jumps within the function get a label.
        let mut labels = BTreeSet::new();
        for (i, b) in self.blocks.iter().enumerate() {
            labels.extend(last(b).1);
            labels.extend(Some(b.end()).filter(|e| b.falls() && self.blocks.get(i + 1).is_none_or(|n| n.start != *e)));
        }
        let mut body = String::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let _ = writeln!(body, "    case {i}:");
            if labels.contains(&b.start) {
                let _ = writeln!(body, "    at_{:x}:", b.start);
            }
            self.block(i, &mut body);
        }
        let uses = |words: &[&str]| words.iter().any(|w| body.contains(w));
        let number = self.number + 1;
        let _ = writeln!(out, "\nnh_left nh_image_code_{}(nh_part *p, nh_cpu *c, int64_t left, uint32_t where) {{", self.number);
        out.push_str("    NH_ENTER\n");
        for r in used() {
            let _ = writeln!(out, "    uint32_t {} = {};", name(r), home(r));
        }
        for r in &temporary {
            // What is known ahead of time is not read.
            let _ = writeln!(out, "    uint32_t {0};\n    (void){0};", name(*r));
        }
        if body.contains("one = ") {
            out.push_str("    uint32_t one, other;\n");
        }
        for round in rounds() {
            let _ = writeln!(out, "    nh_again {} = NH_AT_ONCE;", round.again());
        }
        let _ = writeln!(out, "    goto enter;\ngo:\n    NH_FIND({number})\nenter:\n    switch (where & 0xffff) {{");
        out.push_str(&body);
        out.push_str("    default:\n        goto leave;\n    }\n");
        let undoes = uses(&["NH_FRAME(", "NH_WHOLE(", "NH_UNIT(", "NH_DIVISOR(", "NH_LIMIT(", "NH_ALONE(", "NH_APART("]);
        let misses = uses(&["NH_LINE("]);
        let calls = uses(&["NH_LOAD(", "NH_POLL(", "NH_STORE(", "NH_CSR(", "NH_OUT_"]);
        if undoes {
            out.push_str("strange:\n    left = nh_image_undo(c, left, place);\n    interpret = true;\n    goto keep;\n");
        }
        if misses {
            out.push_str("missed:\n    left = nh_image_undo(c, left, place);\n    interpret = NH_LASTS(left);\n    goto keep;\n");
        }
        if calls {
            // With nothing left the instruction comes next time. Otherwise it raises an event.
            out.push_str("refused:\n    interpret = NH_LASTS(left);\n    goto keep;\n");
        }
        out.push_str("leave:\n    c->pc = pc;\n");
        if undoes || calls || misses {
            out.push_str("keep:\n");
        }
        for r in used() {
            let _ = writeln!(out, "    {} = {};", home(r), name(r));
        }
        out.push_str("    return (nh_left){left, interpret};\n}\n");
    }

    /// Accesses of a block through registers that point into the stack: per
    /// operation of each instruction, the frame it belongs to.
    fn frames(&self, b: &Block) -> Vec<Vec<Option<Frame>>> {
        let mut found: Vec<Vec<Option<Frame>>> = b.insts.iter().map(|i| vec![None; i.ops.len()]).collect();
        let roles = self.from.about.roles;
        for base in [Some(roles.stack), b.framed.then_some(roles.frame)].into_iter().flatten() {
            let mut open: Vec<(usize, usize)> = Vec::new();
            let mut close = |open: &mut Vec<(usize, usize)>| {
                let of = |(i, n): &(usize, usize)| {
                    let (at, bytes) = access(&b.insts[*i].ops[*n]).expect("only loads and stores are kept");
                    (at.plus, at.plus.saturating_add(bytes as i32))
                };
                let low = open.iter().map(|o| of(o).0).min().unwrap_or(0) & !3;
                let end = open.iter().map(|o| of(o).1).max().unwrap_or(0);
                let span = (end.wrapping_sub(low) as u32).saturating_add(3) & !3;
                for (i, n) in open.iter().filter(|_| span <= self.from.about.mcu.ram_bytes) {
                    found[*i][*n] = Some(Frame { base, first: open[0].0, low, span });
                }
                open.clear();
            };
            for (i, inst) in b.insts.iter().enumerate() {
                // The comparison stands before the instruction, so the register must not change in
                // it before the access.
                let mut changed = false;
                for (n, op) in inst.ops.iter().enumerate() {
                    if let Some((at, bytes)) = access(op)
                        && at.base == Value::Reg(base)
                        && at.plus % bytes as i32 == 0
                        && inst.guard().is_none()
                        && !(changed && open.is_empty())
                    {
                        open.push((i, n));
                    }
                    if op.writes().contains(&base) {
                        close(&mut open);
                        changed = true;
                    }
                }
            }
            close(&mut open);
        }
        found
    }

    /// What is known after an operation, with a look at the image.
    fn follow(&self, op: &Op, known: &mut Known) {
        let value = self.result(op, known);
        known.after(op);
        if let (Some(r), Some(_)) = (op.result(), value) {
            known.set(r, value);
        }
    }
    /// What is known behind an instruction, `then` being so if its guard holds.
    fn leave(&self, inst: &Inst, then: Known, known: &mut Known) {
        match inst.ops.iter().any(|op| matches!(op, Op::When(_))) {
            // Behind a branch that is not taken nothing has happened.
            true if inst.jump().is_some() => {}
            true => inst.ops.iter().for_each(|op| known.forget(op)),
            false => *known = then,
        }
    }

    fn block(&self, number: usize, out: &mut String) {
        let b = &self.blocks[number];
        let next = self.blocks.get(number + 1).map(|n| n.start);
        let cost = |i: &Inst, does| Cost::of(i, &self.from.about.costs, does, b.copied.is_some());
        // What the block costs from each instruction on, and at the end.
        let mut rest = vec![Cost::default()];
        for inst in b.insts.iter().rev() {
            rest.push(rest[rest.len() - 1].plus(cost(inst, false)));
        }
        rest.reverse();
        let count = b.insts.len();
        if let Some(round) = self.from.loops.starting(b.start) {
            round.write(out);
        }
        if let Some(bits) = &b.copied {
            let _ = writeln!(out, "        NH_COPIED({:#x}u, {})", b.start, self.still(b, bits));
        }
        let _ = writeln!(out, "        NH_BLOCK({:#x}u, {count}, {}, {})", b.start, rest[0].cycles, rest[0].waits);
        let frames = self.frames(b);
        let mut known = Known::default();
        let mut compared = false;
        // The line of the cache from which the instruction before was fetched.
        let mut fetched = None;
        // The unit for floating point is there, and nobody had a turn since that was looked at.
        let mut ready = false;
        for (i, (at, inst)) in b.each().enumerate() {
            let guarded = inst.guard().is_some();
            // What comes on top if the guard holds is paid for as soon as that is certain.
            let more = cost(inst, true).minus(cost(inst, false));
            let all = if guarded { rest[i].plus(more) } else { rest[i] };
            let place = |c: Cost| format!("NH_PLACE({at:#x}u, {}, {}, {})", count - i, c.cycles, c.waits);
            // Nobody has looked at its guard yet when it is fetched, and when its frames are compared.
            let (fetching, place) = (place(rest[i]), place(all));
            let mut lines: Vec<String> = Vec::new();
            let mut told = BTreeSet::new();
            for f in frames[i].iter().flatten().filter(|f| f.first == i && told.insert(f.base)) {
                let base = plus(&text(known.resolve(Value::Reg(f.base))), f.low);
                lines.push(format!("NH_FRAME(f{}, {base}, {}, {fetching})", u8::from(f.base != self.from.about.roles.stack), f.span));
                if b.copied.is_some() {
                    // Frames lie in the RAM itself, the block may be seen elsewhere.
                    let start = self.from.about.mcu.ram_base + self.from.about.memory.ram(b.start, 2).unwrap_or(0);
                    let end = start.wrapping_add(b.end().wrapping_sub(b.start));
                    lines.push(format!("NH_APART({base}, {}, {start:#x}u, {end:#x}u, {fetching})", f.span));
                }
            }
            if b.copied.is_none() {
                for line in self.from.about.memory.lines(at, inst.length) {
                    if fetched != Some(line) {
                        lines.push(format!("NH_LINE({line}u, {fetching})"));
                    }
                    fetched = Some(line);
                }
            }
            let last = i + 1 == count;
            if inst.ops.iter().any(Op::may_reach_out) {
                // The model may have emptied the cache.
                fetched = None;
            }
            let alone = |(op, f): (&Op, &Option<Frame>)| matches!(op, Op::Store { .. }) && f.is_none();
            if b.copied.is_some() && !last && inst.ops.iter().zip(&frames[i]).any(alone) {
                // It may change what comes next, which the interpreter reads anew each time.
                lines.push(format!("NH_ALONE({fetching})"));
            }
            let mut here = known;
            let (mut follows, mut open) = (false, 0);
            // Blocks have no jumps to a constant that is not good.
            let checks = whole(inst, self.from.about.alignment).filter(|_| inst.target().is_none());
            let unit = unit(inst).filter(|_| !ready);
            for (n, op) in inst.ops.iter().enumerate() {
                if unit == Some(n) {
                    lines.push(format!("NH_UNIT({})", if open == 0 { &fetching } else { &place }));
                }
                if checks == Some(n)
                    && let Some((to, _)) = inst.jump()
                {
                    lines.push(format!("NH_WHOLE({}, {place})", text(here.resolve(to))));
                }
                let now = Here { at, number: n, place: &place, known: &here, compared, follows };
                match op {
                    Op::When(c) => {
                        open += 1;
                        let pays = if n == 0 && more != Cost::default() {
                            format!(" NH_TAKEN({}, {})", more.cycles, more.waits)
                        } else {
                            String::new()
                        };
                        lines.push(format!("if ({}) {{{pays}", self.condition(c, &now)));
                    }
                    _ => match frames[i][n] {
                        Some(f) => {
                            let (to, _) = access(op).expect("only loads and stores have frames");
                            let from = if f.base == self.from.about.roles.stack { "f0" } else { "f1" };
                            let place = plus(from, to.plus - f.low);
                            lines.push(self.plain(op, place.trim_end_matches('u'), &here));
                        }
                        None => lines.push(self.op(op, &now)),
                    },
                }
                follows |= op.may_reach_out();
                if op.writes().any(|r| (N..=V).contains(&r)) {
                    compared = matches!(op, Op::Compare { .. }) && open == 0;
                }
                self.follow(op, &mut here);
            }
            ready = (ready || (unit.is_some() && !guarded)) && !self.tells(inst, &frames[i], &known);
            self.leave(inst, here, &mut known);
            lines.retain(|l| !l.is_empty());
            if !lines.is_empty() {
                let _ = writeln!(out, "        {}{}", lines.join("\n        "), " }".repeat(open));
            }
        }
        let context = b.insts.last().map_or(0, |i| i.context);
        if b.falls() && context != 0 {
            let _ = writeln!(out, "        NH_LEAVE_WITHIN({:#x}u, {context:#x})", b.end());
        } else if b.falls() && next != Some(b.end()) {
            let _ = writeln!(out, "        {}", self.go(b.end()));
        } else if b.falls() {
            out.push_str("        __attribute__((fallthrough));\n");
        }
    }

    /// Whether a block in RAM is what it was, as C.
    fn still(&self, b: &Block, bits: &[u32]) -> String {
        let bytes: Vec<u8> = b.insts.iter().zip(bits).flat_map(|(i, v)| v.to_le_bytes().into_iter().take(i.length as usize)).collect();
        let mut at = self.from.about.memory.ram(b.start, 2).unwrap_or(0);
        let mut tests = Vec::new();
        let mut left = &bytes[..];
        while !left.is_empty() {
            let size = [8, 4, 2].into_iter().find(|s| *s <= left.len()).expect("instructions have whole halves");
            let (now, rest) = left.split_at(size);
            let value = now.iter().rev().fold(0u64, |v, b| v << 8 | u64::from(*b));
            tests.push(format!("NH_COPY{size}({at}) == {value:#x}u"));
            at += size as u32;
            left = rest;
        }
        tests.join(" && ")
    }

    /// What an operation leaves in its register, if that is certain.
    fn result(&self, op: &Op, known: &Known) -> Option<u32> {
        match op {
            Op::Load { bytes, signed, at, .. } => self.in_image(self.address(at, known)?, *bytes, *signed),
            _ => known.computed(op),
        }
    }

    /// What it costs to read these bytes of the image, as C.
    fn reads(&self, at: &Address, bytes: u32, known: &Known) -> String {
        let memory = &self.from.about.memory;
        let Some((address, from)) = self.address(at, known).and_then(|a| Some((a, memory.flash(a, bytes)?))) else { return String::new() };
        // Whole words do not reach into a second line.
        memory.data_lines(address, bytes).map(|n| format!("NH_READ({n}u, {from}u, {bytes}) ")).collect()
    }

    fn address(&self, at: &Address, known: &Known) -> Option<u32> {
        known.of(at.base).map(|a| a.wrapping_add_signed(at.plus))
    }

    /// The program in the image never changes, so what is read from there is known.
    fn in_image(&self, address: u32, bytes: u32, signed: bool) -> Option<u32> {
        // Code in RAM may read it while the flash is busy, and has to wait then.
        if self.from.about.mcu.rewritable > 0 && self.blocks.iter().any(|b| b.copied.is_some()) {
            return None;
        }
        let at = self.from.about.memory.flash(address, bytes).filter(|_| address.is_multiple_of(bytes))? as usize;
        if self.from.data.iter().any(|d| (at as u32) < d.end && d.start < at as u32 + bytes) {
            return None;
        }
        let part = self.from.image.get(at..at + bytes as usize)?;
        let value = part.iter().rev().fold(0, |v, b| v << 8 | u32::from(*b));
        let above = 32 - 8 * bytes;
        Some(if signed { ((value << above) as i32 >> above) as u32 } else { value })
    }

    fn in_ram(&self, address: u32, bytes: u32) -> bool {
        address.is_multiple_of(bytes) && self.from.about.memory.ram(address, bytes).is_some()
    }

    /// Whether the model of the chip may hear something new, `known` being so before.
    fn tells(&self, inst: &Inst, frames: &[Option<Frame>], known: &Known) -> bool {
        let mut here = *known;
        inst.ops.iter().zip(frames).any(|(op, frame)| {
            let tells = match op {
                Op::Store { at, bytes, .. } => frame.is_none() && self.address(at, &here).is_none_or(|a| !self.in_ram(a, *bytes)),
                Op::Special { .. } => true,
                _ => false,
            };
            self.follow(op, &mut here);
            tells
        })
    }

    /// An access to RAM at a place that is known to be good.
    fn plain(&self, op: &Op, place: &str, known: &Known) -> String {
        match *op {
            Op::Load { bytes, signed, to, .. } => {
                let sign = if signed { format!("(uint32_t)(int{}_t)", 8 * bytes) } else { String::new() };
                self.set(to, &format!("{sign}NH_RAM{bytes}({place})"), true)
            }
            Op::Store { bytes, from, .. } => {
                let low = if bytes == 4 { String::new() } else { format!("(uint{}_t)", 8 * bytes) };
                format!("NH_RAM{bytes}({place}) = {low}{};", text(known.resolve(from)))
            }
            _ => unreachable!("only loads and stores"),
        }
    }

    /// Writes a register. `depth`: whether it may be one of the stack.
    fn set(&self, to: Reg, value: &str, depth: bool) -> String {
        let (to_text, stack) = (name(to), if depth { self.stack(to) } else { String::new() });
        if value == to_text { stack } else { format!("{to_text} = {value};{stack}") }
    }
    /// Keeps the lowest stack pointer.
    fn stack(&self, to: Reg) -> String {
        if to == self.from.about.roles.stack { format!(" NH_STACK({})", name(to)) } else { String::new() }
    }

    /// Whether something holds, in the course of a block.
    fn condition(&self, c: &Condition, here: &Here) -> String {
        if let Some(v) = here.known.decided(c) {
            return v.to_string();
        }
        let value = |v| text(here.known.resolve(v));
        match *c {
            Condition::Test(t, a, b) => test_text(t, &value(a), &value(b)),
            Condition::Flags(f) => match f.compares().filter(|_| here.compared) {
                Some((t, false)) => test_text(t, "one", "other"),
                Some((t, true)) => test_text(t, "other", "one"),
                None => flags_text(f, &name),
            },
        }
    }

    fn op(&self, op: &Op, here: &Here) -> String {
        let (known, place) = (here.known, here.place);
        let value = |v| text(known.resolve(v));
        // Half an address does not count as a stack pointer.
        let depth = !matches!(op, Op::Set { from: Value::Const(_), .. });
        if let (Some(v), Some(to)) = (self.result(op, known), op.result()) {
            let set = self.set(to, &format!("{v:#x}u"), depth);
            return if let Op::Load { at, bytes, .. } = op { self.reads(at, *bytes, known) + &set } else { set };
        }
        match *op {
            Op::Set { to, from } => self.set(to, &value(from), depth),
            Op::Math { to, math, a, b } => {
                let (a, b) = if known.of(a).is_some() && math == Math::Add { (b, a) } else { (a, b) };
                self.set(to, &math_text(math, &value(a), &value(b), known.of(b)), true)
            }
            Op::Test { to, test, a, b } => self.set(to, &test_text(test, &value(a), &value(b)), true),
            Op::Compare { a, b } => {
                let n = |i| name(N + i);
                format!(
                    "one = {}; other = {}; {} = (one - other) >> 31; {} = one == other; {} = one >= other; \
                     {} = ((one ^ other) & (one ^ (one - other))) >> 31;",
                    value(a),
                    value(b),
                    n(0),
                    n(1),
                    n(2),
                    n(3)
                )
            }
            Op::Choose { to, ref when, yes, no } => {
                self.set(to, &format!("({}) ? {} : {}", self.condition(when, here), value(yes), value(no)), true)
            }
            Op::Pure { to, name, of: [a, b, c] } => self.set(to, &format!("{name}({}, {}, {})", value(a), value(b), value(c)), true),
            Op::Jump { to: Value::Const(to), .. } => format!("{}{}", self.ahead(here.at), self.go(to)),
            Op::Jump { to, .. } if self.from.about.across > 0 => {
                format!("pc = {}; left -= nh_across(c, pc) * NH_CYCLE; goto go;", value(to))
            }
            Op::Jump { to, .. } => format!("pc = {}; goto go;", value(to)),
            Op::Load { ref at, bytes, .. } | Op::Store { ref at, bytes, .. }
                if self.address(at, known).is_some_and(|a| self.in_ram(a, bytes)) =>
            {
                let offset = self.address(at, known).and_then(|a| self.from.about.memory.ram(a, bytes)).unwrap_or(0);
                self.plain(op, &format!("ram + {offset}"), known)
            }
            Op::Load { to, bytes, signed, ref at, aligned } => {
                let kind = if signed { format!("int{}_t", 8 * bytes) } else { "uint32_t".into() };
                let awaited = self.awaited.contains(&asked(at));
                let how = if awaited || self.address(at, known).is_some() { "POLL" } else { "LOAD" };
                let how_much = Self::manner(bytes, aligned, here).to_string() + if awaited { " | NH_AWAITED" } else { "" };
                let address = plus(&value(at.base), at.plus);
                format!("NH_{how}({}, {kind}, {bytes}, {address}, {place}{how_much}){}", name(to), self.stack(to))
            }
            Op::Store { from, bytes, ref at, aligned } => {
                let how = if self.address(at, known).is_some() { "OUT_STORE" } else { "STORE" };
                let calm = self.calms.get(&(here.at, here.number)).map_or("NH_CALM(2, 0)".into(), calm);
                let how_much = Self::manner(bytes, aligned, here);
                format!("NH_{how}({bytes}, {}, {}, {place}, {calm}{how_much})", plus(&value(at.base), at.plus), value(from))
            }
            Op::Special { to, number, access, value: from, write } => {
                let name_of = match access {
                    Access::Write => "NH_CSR_WRITE",
                    Access::Set => "NH_CSR_SET",
                    Access::Clear => "NH_CSR_CLEAR",
                };
                let into = to.map_or("none".to_string(), name);
                let stack = to.map_or_else(String::new, |to| self.stack(to));
                format!("NH_CSR({into}, {number:#x}, {name_of}, {}, {write}, {place}){stack}", value(from))
            }
            Op::Divisor(by) => match known.of(by) {
                Some(1..) => String::new(),
                _ => format!("NH_DIVISOR({}, {place})", value(by)),
            },
            Op::Limit(at) => format!("NH_LIMIT({}, {place})", plus(&value(at.base), at.plus)),
            Op::Zeros { of, signed, each } => format!("left -= (int64_t)nh_zeros({}, {signed}) * {each} * NH_CYCLE;", value(of)),
            Op::When(_) | Op::Event { .. } => unreachable!("guards stand elsewhere, and events belong to no block"),
        }
    }

    /// What is special about an access, as the last argument of its macro.
    fn manner(bytes: u32, aligned: bool, here: &Here) -> &'static str {
        match (!aligned && bytes > 1, here.follows) {
            (false, false) => ", 0",
            (true, false) => ", NH_ANYWHERE",
            (false, true) => ", NH_FOLLOWS",
            (true, true) => ", NH_ANYWHERE | NH_FOLLOWS",
        }
    }

    /// Looks ahead in front of the jump at `at`, if nobody does so at its target.
    fn ahead(&self, at: u32) -> String {
        let mut out = String::new();
        if let Some(round) = self.from.loops.ending(at) {
            out.push('\n');
            round.write(&mut out);
            out.push_str("       ");
        }
        out
    }
}
