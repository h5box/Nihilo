//! Finds loops that only wait, and writes what their rounds to come will do; see
//! "loops that only wait" in `rt/interp.h`.

use super::About;
use super::blocks::{Cost, Insts};
use super::code::{choose_text, flags_text, math_text, name, plus};
use super::known::Known;
use crate::ops::{Condition, Inst, JumpKind, Math, N, Op, Reg, TEMP, Test, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Instructions of a round. What takes more does more than wait.
const LONGEST: usize = 40;
/// Instructions looked at in search of one round.
const PATIENCE: usize = 4000;

/// An instruction on the way round.
#[derive(Clone)]
struct Step {
    at: u32,
    inst: Inst,
    /// In RAM: where there, and its bits.
    copied: Option<(u32, u32)>,
    /// Whether its guard holds, if it has one.
    does: bool,
}

/// A way from the start of a loop to a jump back there, on which nothing is written but
/// registers: each of them anew every time, or by adding the same.
pub struct Round {
    steps: Vec<Step>,
    /// What registers that count rounds grow by.
    counts: BTreeMap<Reg, u32>,
    cost: Cost,
    /// Of each step, from the start of the round.
    starts: Vec<Cost>,
    /// The lines of the caches, in the order in which they are used, and whether as data.
    lines: Vec<(bool, u32)>,
    /// The loads of data that use these: which step, and which of its operations.
    held: BTreeSet<(usize, usize)>,
}

/// The loops of an image that only wait.
pub struct Loops {
    /// The shortest round of each, by the address where the loop starts: whoever comes there looks
    /// ahead before the first round.
    starts: BTreeMap<u32, Round>,
    /// The others, by the address of their jump back.
    jumps: BTreeMap<u32, Round>,
    /// The loads in all of them.
    polls: BTreeSet<u32>,
}

impl Loops {
    pub fn find(insts: &Insts, about: About) -> Loops {
        let mut loops = Loops { starts: BTreeMap::new(), jumps: BTreeMap::new(), polls: BTreeSet::new() };
        for (last, code) in insts {
            let Some((Value::Const(head), JumpKind::Goto)) = code.inst.jump() else { continue };
            if head > *last {
                continue;
            }
            let Some(round) = Search::shortest(insts, about, head, *last).and_then(|s| Round::new(s, about)) else { continue };
            let loads = round.steps.iter().filter(|s| s.done().iter().any(|op| matches!(op, Op::Load { .. })));
            loops.polls.extend(loads.map(|s| s.at));
            loops.add(head, round);
        }
        loops
    }

    fn add(&mut self, head: u32, round: Round) {
        let longer = match self.starts.remove(&head) {
            Some(first) if first.steps.len() <= round.steps.len() => {
                self.starts.insert(head, first);
                Some(round)
            }
            first => {
                self.starts.insert(head, round);
                first
            }
        };
        self.jumps.extend(longer.and_then(|r| Some((r.steps.last()?.at, r))));
    }

    /// The round of the loop that starts here.
    pub fn starting(&self, at: u32) -> Option<&Round> {
        self.starts.get(&at)
    }

    /// The round that this jump ends, unless that is the one of the start.
    pub fn ending(&self, at: u32) -> Option<&Round> {
        self.jumps.get(&at)
    }

    pub fn polls(&self, at: u32) -> bool {
        self.polls.contains(&at)
    }
}

/// Goes every way from the start of a loop.
struct Search<'a> {
    insts: &'a Insts,
    about: About<'a>,
    head: u32,
    last: u32,
    way: Vec<Step>,
    found: Option<Vec<Step>>,
    patience: usize,
}

impl Search<'_> {
    fn shortest(insts: &Insts, about: About, head: u32, last: u32) -> Option<Vec<Step>> {
        let mut search = Search { insts, about, head, last, way: Vec::new(), found: None, patience: PATIENCE };
        search.follow(head, 0, Known::default());
        search.found
    }

    fn follow(&mut self, mut at: u32, mut context: u8, mut known: Known) {
        let (start, insts) = (self.way.len(), self.insts);
        while let Some(code) = insts.get(&at).filter(|c| c.context == context && self.goes_on(at, &c.inst)) {
            self.patience -= 1;
            let inst = &code.inst;
            let copied = code.copied.and_then(|bits| Some((self.about.memory.ram(at, inst.length)?, bits)));
            let mut then = known;
            inst.ops.iter().for_each(|op| then.after(op));
            let to = inst.jump().map(|(to, _)| then.of(to));
            // Through a register it always jumps there in this loop, and the round is paid for as a whole.
            let crosses = |to: u32| to % 4 == 2 && insts.get(&to).is_some_and(|c| c.inst.length == 4);
            let across = if to.flatten().is_some_and(crosses) { self.about.across } else { 0 };
            let step = |does| Step { at, inst: Inst { across, ..inst.clone() }, copied, does };
            if at == self.last {
                self.way.push(step(true));
                self.found = (to == Some(Some(self.head))).then(|| self.way.clone()).or(self.found.take());
                break;
            }
            let after = at.wrapping_add(inst.length);
            // Where it goes on if it does what it can do.
            let next = to.unwrap_or(Some(after));
            if inst.guard().is_some() {
                self.way.push(step(true));
                let there = if to.is_some() { 0 } else { inst.context };
                next.into_iter().for_each(|next| self.follow(next, there, then));
                self.way.pop();
                self.way.push(step(false));
                (at, context) = (after, inst.context);
                continue;
            }
            self.way.push(step(true));
            known = then;
            context = if to.is_some() { 0 } else { inst.context };
            match next {
                Some(next) => at = next,
                None => break,
            }
        }
        self.way.truncate(start);
    }

    fn goes_on(&self, at: u32, inst: &Inst) -> bool {
        let longest = self.found.as_ref().map_or(LONGEST, |f| f.len() - 1);
        let calm = inst.ops.iter().enumerate().all(|(i, op)| match op {
            Op::Set { .. } | Op::Math { .. } | Op::Test { .. } | Op::Compare { .. } | Op::Choose { .. } => true,
            Op::Pure { .. } | Op::Load { .. } | Op::Jump { .. } => true,
            Op::When(_) => i == 0,
            // Rounds have to take the same time, or there is no saying when the next one looks.
            Op::Store { .. } | Op::Special { .. } | Op::Divisor(_) | Op::Limit(_) | Op::Zeros { .. } | Op::Event { .. } => false,
        });
        // The stack pointer is under observation.
        let still = inst.ops.iter().all(|op| op.result() != Some(self.about.roles.stack));
        // Nor may the floating-point unit be asked for without a look whether it is there.
        calm && still && !inst.floats() && self.patience > 0 && self.way.len() < longest && self.way.iter().all(|s| s.at != at)
    }
}

/// A register at the start of a round, and what has been added to it since.
type Sum = Option<(Reg, u32)>;

impl Round {
    /// None if a register depends on the round before in another way than by a sum.
    fn new(steps: Vec<Step>, about: About) -> Option<Round> {
        let (mut written, mut carried) = (BTreeSet::new(), BTreeSet::new());
        let mut sums: BTreeMap<Reg, Sum> = BTreeMap::new();
        for op in steps.iter().flat_map(Step::done) {
            carried.extend(op.reads().into_iter().filter(|r| !written.contains(r)));
            written.extend(op.writes());
            let sum = |v: Value| match v {
                Value::Reg(r) => sums.get(&r).copied().unwrap_or(Some((r, 0))),
                Value::Const(_) => None,
            };
            let more = |v: Value, by: u32| sum(v).map(|(r, k)| (r, k.wrapping_add(by)));
            let now = match *op {
                Op::Set { from, .. } => sum(from),
                Op::Math { math: Math::Add, a, b: Value::Const(by), .. } | Op::Math { math: Math::Add, a: Value::Const(by), b: a, .. } => {
                    more(a, by)
                }
                Op::Math { math: Math::Sub, a, b: Value::Const(by), .. } => more(a, 0u32.wrapping_sub(by)),
                _ => None,
            };
            op.writes().for_each(|r| {
                sums.insert(r, now);
            });
        }
        let mut counts = BTreeMap::new();
        for r in carried.intersection(&written) {
            match sums[r] {
                Some((from, by)) if from == *r => counts.insert(*r, by),
                _ => return None,
            };
        }
        let mut cost = Cost::default();
        let step = |s: &Step| {
            let before = cost;
            cost = cost.plus(Cost::of(&s.inst, &about.costs, s.does, s.copied.is_some()));
            before
        };
        let starts = steps.iter().map(step).collect();
        let (mut lines, mut held, mut known) = (Vec::new(), BTreeSet::new(), Known::default());
        for (i, s) in steps.iter().enumerate() {
            if s.copied.is_none() {
                lines.extend(about.memory.lines(s.at, s.inst.length).map(|n| (false, n)));
            }
            for (n, op) in s.done().iter().enumerate() {
                if let Op::Load { at, bytes, .. } = op
                    && let Some(address) = known.of(at.base).map(|a| a.wrapping_add_signed(at.plus))
                    && about.memory.flash(address, *bytes).is_some()
                {
                    held.insert((i, n));
                    lines.extend(about.memory.data_lines(address, *bytes).map(|n| (true, n)));
                }
                known.after(op);
            }
        }
        lines.dedup();
        // A round has a length that fits `nh_ahead`.
        (cost.cycles < 1 << 12 && cost.waits < 1 << 12).then_some(Round { steps, counts, cost, starts, lines, held })
    }

    /// The registers that `write` mentions.
    pub fn registers(&self) -> impl Iterator<Item = Reg> {
        let ops = || self.steps.iter().flat_map(Step::done);
        ops().flat_map(Op::reads).chain(ops().flat_map(Op::writes)).chain(self.counts.keys().copied())
    }

    /// For each operation whether a guard or an address needs what it computes, and the
    /// registers they need from before the round.
    fn needed(&self) -> (Vec<Vec<bool>>, BTreeSet<Reg>) {
        let mut registers = BTreeSet::new();
        let mut needed = Vec::new();
        for s in self.steps.iter().rev() {
            let mut here = Vec::new();
            for op in s.done().iter().rev() {
                let needs = op.writes().filter(|r| registers.remove(r)).count() > 0;
                if needs || matches!(op, Op::When(_) | Op::Load { .. }) {
                    registers.extend(op.reads());
                }
                here.push(needs);
            }
            here.reverse();
            needed.push(here);
        }
        needed.reverse();
        (needed, registers)
    }

    /// Gives the registers what the last of the rounds left out would have left in them, those
    /// that count apart. None if there is one of which that is not known.
    fn leave(&self, needed: &[Vec<bool>]) -> Option<String> {
        let mut last: BTreeMap<Reg, (&Op, bool)> = BTreeMap::new();
        for (op, needed) in self.steps.iter().flat_map(Step::done).zip(needed.iter().flatten()) {
            op.writes().for_each(|r| {
                last.insert(r, (op, *needed));
            });
        }
        let changed = last.into_iter().filter(|(r, _)| *r < TEMP && !self.counts.contains_key(r));
        let value = |(r, (op, needed)): (Reg, (&Op, bool))| {
            let (r, line) = (name(r), format!("r_{}", name(r)));
            match op {
                _ if needed => Some(format!(" {r} = nh_last({line}, skipped);")),
                Op::Set { from: Value::Const(v), .. } => Some(format!(" {r} = {v:#x}u;")),
                _ => None,
            }
        };
        changed.map(value).collect()
    }

    /// What keeps the cycle before which it is not worth while to look ahead again.
    pub fn again(&self) -> String {
        format!("again_{:x}", self.steps.last().map_or(0, |s| s.at))
    }

    /// What stands where a round begins.
    pub fn write(&self, out: &mut String) {
        let (needed, before) = self.needed();
        let leave = self.leave(&needed);
        let mut lines: BTreeMap<Reg, String> = BTreeMap::new();
        for (op, _) in self.steps.iter().flat_map(Step::done).zip(needed.iter().flatten()).filter(|(_, needed)| **needed) {
            op.writes().for_each(|r| {
                lines.insert(r, format!("r_{}", name(r)));
            });
        }
        for (r, step) in self.counts.iter().filter(|(r, _)| before.contains(r)) {
            lines.insert(*r, format!("r_{0} = {{{0}, {step:#x}u}}", name(*r)));
        }
        let declared: Vec<&str> = lines.values().map(String::as_str).collect();
        let declared = if declared.is_empty() { String::new() } else { format!("nh_line {};\n", declared.join(", ")) };
        let line = |v: Value| match v {
            Value::Const(c) => format!("nh_fixed({c:#x}u)"),
            Value::Reg(r) if lines.contains_key(&r) => format!("r_{}", name(r)),
            Value::Reg(r) => format!("nh_fixed({})", name(r)),
        };
        let mut body = String::new();
        for (i, ((s, needed), cost)) in self.steps.iter().zip(&needed).zip(&self.starts).enumerate() {
            if let Some((at, word)) = s.copied {
                let _ = writeln!(body, "            nh_still(&w, NH_COPY{}({at}), {word:#x}u);", s.inst.length);
            }
            for (n, (op, needed)) in s.done().iter().zip(needed).enumerate() {
                if let Some(text) = foresee(op, &line, *needed, s.does, *cost, self.held.contains(&(i, n))) {
                    let _ = writeln!(body, "            {text}");
                }
            }
        }
        let (n, Cost { cycles, waits }) = (self.steps.len(), self.cost);
        // Rounds are all the same when what they fetch is in the cache.
        let all = |data: &bool| if *data { "data_lines" } else { "lines" };
        let mut holds: String = self.lines.iter().map(|(data, l)| format!("NH_HOLDS({}, {l}u) && ", all(data))).collect();
        if self.lines.iter().any(|(data, _)| *data) {
            holds.insert_str(0, "!c->bare && ");
        }
        let _ = write!(
            out,
            "        if ({holds}NH_WORTH({again})) {{\n            nh_wait w = nh_ahead(c, left, {cycles}, {waits}, {again});\n            \
             {declared}{body}            NH_SKIP({n}, {cycles}, {waits}, {}, {again})\n",
            u32::from(leave.is_none()),
            again = self.again()
        );
        for (r, step) in self.counts.iter().filter(|(r, _)| **r < TEMP) {
            let _ = writeln!(out, "            {} += skipped * {step:#x}u;", name(*r));
        }
        if !self.lines.is_empty() {
            let uses: String = self.lines.iter().map(|(data, l)| format!(" NH_USE{}({l}u)", if *data { "_DATA" } else { "" })).collect();
            let _ = writeln!(out, "            if (skipped) {{{uses} }}");
        }
        if let Some(values) = leave.filter(|v| !v.is_empty()) {
            let _ = writeln!(out, "            if (skipped) {{{values} }}");
        }
        out.push_str("        }\n");
    }
}

impl Step {
    /// The operations that are carried out.
    fn done(&self) -> &[Op] {
        if self.does { &self.inst.ops } else { &self.inst.ops[..1] }
    }
}

/// How a test is called, whether it is the one of that name or its opposite.
fn test_name(t: Test) -> (&'static str, bool) {
    match t {
        Test::Eq | Test::Ne => ("equal", t == Test::Eq),
        Test::Lt | Test::Ge => ("less", t == Test::Lt),
        Test::Ltu | Test::Geu => ("below", t == Test::Ltu),
    }
}

/// What an operation does to the lines. Its instruction begins `cost` after the round.
fn foresee(op: &Op, line: &dyn Fn(Value) -> String, needed: bool, does: bool, cost: Cost, held: bool) -> Option<String> {
    let only = |v: Value| format!("nh_only(&w, {})", line(v));
    let value = match *op {
        Op::When(Condition::Test(t, a, b)) => {
            let (test, as_is) = test_name(t);
            return Some(format!("nh_while_{test}(&w, {}, {}, {});", line(a), line(b), does == as_is));
        }
        Op::When(Condition::Flags(f)) => return Some(format!("nh_while(&w, {}, {does});", flags_text(f, &|r| only(Value::Reg(r))))),
        Op::Load { bytes, signed, at, .. } => {
            let here = if held { " | NH_HELD" } else { "" };
            let look =
                format!("nh_look(c, &w, {}, {bytes}{here}, {} + {} * c->wait)", plus(&only(at.base), at.plus), cost.cycles, cost.waits);
            match (needed, signed) {
                (false, _) => return Some(format!("{look};")),
                (true, true) => format!("nh_fixed((uint32_t)(int{}_t)nh_only(&w, {look}))", 8 * bytes),
                (true, false) => look,
            }
        }
        _ if !needed => return None,
        Op::Compare { a, b } => {
            let flag = |i| format!("r_{}", name(N + i));
            return Some(format!("nh_compared(&w, {}, {}, &{}, &{}, &{}, &{});", line(a), line(b), flag(0), flag(1), flag(2), flag(3)));
        }
        Op::Set { from, .. } => line(from),
        Op::Math { math: Math::Add, a, b, .. } => format!("nh_sum({}, {})", line(a), line(b)),
        Op::Math { math: Math::Sub, a, b, .. } => format!("nh_difference({}, {})", line(a), line(b)),
        Op::Math { math: Math::Sll, a, b: Value::Const(by), .. } => format!("nh_times({}, {:#x}u)", line(a), 1u32 << (by & 31)),
        Op::Math { math, a, b, .. } => format!("nh_fixed({})", math_text(math, &only(a), &only(b), None)),
        Op::Test { test, a, b, .. } => {
            let (test, as_is) = test_name(test);
            format!("nh_if_{test}(&w, {}, {}, {as_is})", line(a), line(b))
        }
        Op::Choose { ref when, yes, no, .. } => format!("nh_fixed({})", choose_text(when, &only, yes, no)),
        Op::Pure { name, of: [a, b, c], .. } => format!("nh_fixed({name}({}, {}, {}))", only(a), only(b), only(c)),
        Op::Jump { .. } | Op::Store { .. } | Op::Special { .. } | Op::Divisor(_) | Op::Limit(_) | Op::Zeros { .. } | Op::Event { .. } => {
            return None;
        }
    };
    op.result().map(|to| format!("r_{}", name(to))).filter(|to| *to != value).map(|to| format!("{to} = {value};"))
}
