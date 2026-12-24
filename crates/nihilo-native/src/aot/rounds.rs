//! Finds loops that only wait, and writes what their rounds to come will do; see
//! "loops that only wait" in `rt/interp.h`.

use super::blocks::{Cost, Ops, target};
use super::code::{Known, computed, math, plus, reads};
use crate::rv32::{Kind, Math, Op, Test};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Instructions of a round. What takes more does more than wait.
const LONGEST: usize = 40;
/// Instructions looked at in search of one round.
const PATIENCE: usize = 4000;

/// An instruction on the way round.
#[derive(Clone, Copy)]
struct Step {
    at: u32,
    op: Op,
    copied: Option<u32>,
    jumps: bool,
}

/// A way from the start of a loop to a jump back there, on which nothing is written but
/// registers: each of them anew every time, or by adding the same.
pub struct Round {
    steps: Vec<Step>,
    /// What registers that count rounds grow by.
    counts: BTreeMap<u8, u32>,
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
    pub fn find(ops: &Ops) -> Loops {
        let mut loops = Loops { starts: BTreeMap::new(), jumps: BTreeMap::new(), polls: BTreeSet::new() };
        for (last, (op, _)) in ops {
            let Some(head) = target(*last, op).filter(|to| op.rd == 0 && to <= last) else { continue };
            let Some(round) = Search::shortest(ops, head, *last).and_then(Round::new) else { continue };
            loops.polls.extend(round.steps.iter().filter(|s| matches!(s.op.kind, Kind::Load { .. })).map(|s| s.at));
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
    ops: &'a Ops,
    head: u32,
    last: u32,
    way: Vec<Step>,
    found: Option<Vec<Step>>,
    patience: usize,
}

impl Search<'_> {
    fn shortest(ops: &Ops, head: u32, last: u32) -> Option<Vec<Step>> {
        let mut search = Search { ops, head, last, way: Vec::new(), found: None, patience: PATIENCE };
        let mut known: Known = [None; 32];
        known[0] = Some(0);
        search.follow(head, known);
        search.found
    }

    fn follow(&mut self, mut at: u32, mut known: Known) {
        let start = self.way.len();
        while let Some((op, copied)) = self.ops.get(&at).copied().filter(|(op, _)| self.goes_on(at, op)) {
            self.patience -= 1;
            let to = match op.kind {
                Kind::Jalr => known[usize::from(op.rs1)].map(|a| a.wrapping_add_signed(op.imm) & !1),
                _ => target(at, &op),
            };
            let step = |jumps| Step { at, op, copied, jumps };
            if at == self.last {
                self.way.push(step(true));
                self.found = (to == Some(self.head)).then(|| self.way.clone()).or(self.found.take());
                break;
            }
            let after = at.wrapping_add(op.length);
            if matches!(op.kind, Kind::Branch(_)) {
                self.way.push(step(true));
                to.into_iter().for_each(|to| self.follow(to, known));
                self.way.pop();
            }
            if op.rd != 0 {
                known[usize::from(op.rd)] = computed(at, &op, &known);
            }
            let jumps = matches!(op.kind, Kind::Jal | Kind::Jalr);
            self.way.push(step(jumps));
            match if jumps { to } else { Some(after) } {
                Some(next) => at = next,
                None => break,
            }
        }
        self.way.truncate(start);
    }

    fn goes_on(&self, at: u32, op: &Op) -> bool {
        let longest = self.found.as_ref().map_or(LONGEST, |f| f.len() - 1);
        let calm = match op.kind {
            Kind::Lui | Kind::Auipc | Kind::Jal | Kind::Jalr | Kind::Branch(_) | Kind::Load { .. } => true,
            Kind::MathImm(_) | Kind::Math(_) | Kind::Fence => true,
            Kind::Store { .. } | Kind::Csr(_) | Kind::CsrImm(_) => false,
            Kind::Ecall | Kind::Ebreak | Kind::Mret | Kind::Wfi => false,
        };
        // The stack pointer is under observation.
        calm && op.rd != 2 && self.patience > 0 && self.way.len() < longest && self.way.iter().all(|s| s.at != at)
    }
}

impl Round {
    /// None if a register depends on the round before in another way than by a sum.
    fn new(steps: Vec<Step>) -> Option<Round> {
        let (mut written, mut carried) = (BTreeSet::new(), BTreeSet::new());
        for s in &steps {
            carried.extend(reads(&s.op).into_iter().filter(|r| *r != 0 && !written.contains(r)));
            written.insert(s.op.rd);
        }
        let mut counts = BTreeMap::new();
        for r in carried.intersection(&written) {
            let writes = || steps.iter().map(|s| s.op).filter(|op| op.rd == *r);
            if !writes().all(|op| op.kind == Kind::MathImm(Math::Add) && op.rs1 == *r) {
                return None;
            }
            counts.insert(*r, writes().fold(0u32, |sum, op| sum.wrapping_add_signed(op.imm)));
        }
        Some(Round { steps, counts })
    }

    /// The registers that `write` mentions.
    pub fn registers(&self) -> impl Iterator<Item = u8> {
        self.steps.iter().flat_map(|s| reads(&s.op)).chain(self.counts.keys().copied())
    }

    /// For each step whether a branch or an address needs what it computes, and the
    /// registers they need from before the round.
    fn needed(&self) -> (Vec<bool>, BTreeSet<u8>) {
        let mut registers = BTreeSet::new();
        let mut needed = vec![false; self.steps.len()];
        for (s, needed) in self.steps.iter().zip(&mut needed).rev() {
            *needed = registers.remove(&s.op.rd);
            if *needed || matches!(s.op.kind, Kind::Branch(_) | Kind::Load { .. }) {
                registers.extend(reads(&s.op).into_iter().filter(|r| *r != 0));
            }
        }
        (needed, registers)
    }

    /// Gives the registers what the last of the rounds left out would have left in them, those
    /// that count apart. None if there is one of which that is not known.
    fn leave(&self, needed: &[bool]) -> Option<String> {
        let last: BTreeMap<u8, (&Step, bool)> = self.steps.iter().zip(needed).map(|(s, needed)| (s.op.rd, (s, *needed))).collect();
        let changed = last.into_iter().filter(|(r, _)| *r != 0 && !self.counts.contains_key(r));
        let value = |(r, (step, needed)): (u8, (&Step, bool))| {
            let line = needed.then(|| format!(" x{r} = nh_last(r{r}, skipped);"));
            line.or_else(|| Some(format!(" x{r} = {:#x}u;", step.constant()?)))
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
        let mut lines: BTreeMap<u8, String> = BTreeMap::new();
        for (s, _) in self.steps.iter().zip(&needed).filter(|(_, needed)| **needed) {
            lines.insert(s.op.rd, format!("r{}", s.op.rd));
        }
        for (r, step) in self.counts.iter().filter(|(r, _)| before.contains(r)) {
            lines.insert(*r, format!("r{r} = {{x{r}, {step:#x}u}}"));
        }
        let declared: Vec<&str> = lines.values().map(String::as_str).collect();
        let declared = if declared.is_empty() { String::new() } else { format!("nh_line {};\n", declared.join(", ")) };
        let line = |r: u8| match r {
            0 => "nh_fixed(0)".to_string(),
            _ if lines.contains_key(&r) => format!("r{r}"),
            _ => format!("nh_fixed(x{r})"),
        };
        let mut body = String::new();
        let mut cost = Cost::default();
        for (s, needed) in self.steps.iter().zip(needed) {
            if let Some(word) = s.copied {
                let _ = writeln!(body, "            nh_still(&w, NH_COPY{}({:#x}u), {word:#x}u);", s.op.length, s.at);
            }
            if let Some(text) = s.write(&line, needed, cost) {
                let _ = writeln!(body, "            {text}");
            }
            cost = cost.plus(Cost::of(&s.op, s.jumps, s.copied.is_some()));
        }
        let (n, Cost { cycles, waits }) = (self.steps.len(), cost);
        let _ = write!(
            out,
            "        if (NH_WORTH({again})) {{\n            nh_wait w = nh_ahead(c, left, {cycles}, {waits});\n            \
             {declared}{body}            NH_SKIP({n}, {cycles}, {waits}, {}, {again})\n",
            u32::from(leave.is_none()),
            again = self.again()
        );
        for (r, step) in &self.counts {
            let _ = writeln!(out, "            x{r} += skipped * {step:#x}u;");
        }
        if let Some(values) = leave.filter(|v| !v.is_empty()) {
            let _ = writeln!(out, "            if (skipped) {{{values} }}");
        }
        out.push_str("        }\n");
    }
}

impl Step {
    /// What it leaves in `rd`, if that is the same every time.
    fn constant(&self) -> Option<u32> {
        match self.op.kind {
            Kind::Lui => Some(self.op.imm as u32),
            Kind::Auipc => Some(self.at.wrapping_add(self.op.imm as u32)),
            Kind::Jal | Kind::Jalr => Some(self.at.wrapping_add(self.op.length)),
            _ => None,
        }
    }

    /// What it does to the lines, so many cycles after the start of the round.
    fn write(&self, line: &dyn Fn(u8) -> String, needed: bool, cost: Cost) -> Option<String> {
        let op = &self.op;
        let (a, b) = (line(op.rs1), line(op.rs2));
        let only = |line: &str| format!("nh_only(&w, {line})");
        let value = match op.kind {
            Kind::Branch(t) => {
                let (test, as_is) = match t {
                    Test::Eq | Test::Ne => ("equal", t == Test::Eq),
                    Test::Lt | Test::Ge => ("less", t == Test::Lt),
                    Test::Ltu | Test::Geu => ("below", t == Test::Ltu),
                };
                return Some(format!("nh_while_{test}(&w, {a}, {b}, {});", self.jumps == as_is));
            }
            Kind::Load { bytes, signed } => {
                let look = format!("nh_look(c, &w, {}, {bytes}, {} + {} * c->wait)", plus(&only(&a), op.imm), cost.cycles, cost.waits);
                match (needed, signed) {
                    (false, _) => return Some(format!("{look};")),
                    (true, true) => format!("nh_fixed((uint32_t)(int{}_t){})", 8 * bytes, only(&look)),
                    (true, false) => look,
                }
            }
            _ if !needed => return None,
            Kind::Lui | Kind::Auipc | Kind::Jal | Kind::Jalr => format!("nh_fixed({:#x}u)", self.constant()?),
            Kind::MathImm(Math::Add) => format!("nh_sum({a}, nh_fixed({:#x}u))", op.imm as u32),
            Kind::MathImm(Math::Sll) => format!("nh_times({a}, {:#x}u)", 1u32 << (op.imm & 31)),
            Kind::MathImm(m) => format!("nh_fixed({})", math(m, &only(&a), &format!("{:#x}u", op.imm as u32))),
            Kind::Math(Math::Add) => format!("nh_sum({a}, {b})"),
            Kind::Math(Math::Sub) => format!("nh_difference({a}, {b})"),
            Kind::Math(m) => format!("nh_fixed({})", math(m, &only(&a), &only(&b))),
            _ => unreachable!("no part of a round"),
        };
        Some(format!("r{} = {value};", op.rd))
    }
}
