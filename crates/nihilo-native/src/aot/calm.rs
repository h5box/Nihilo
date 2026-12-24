//! Finds out how long the core goes on after a store before anybody outside of it could notice;
//! see `NH_CALM` in `rt/interp.h`.

use super::About;
use super::blocks::{Cost, Insts};
use super::known::Known;
use crate::ops::{Address, Inst, Math, Op, Reg, Value};

/// Instructions looked at on one way, and on all ways from one store.
const LONGEST: usize = 40;
const PATIENCE: usize = 400;
/// What `NH_CALM` has room for.
const MOST: Cost = Cost { cycles: 255, waits: 255 };

/// An address that is certain at the store already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    At(u32),
    /// So many bytes behind the one that a register points to.
    Behind(Reg, i32),
}

/// The least that the core spends from the start of a store to the start of the next
/// instruction that reads or writes anything but registers, RAM and image.
#[derive(Clone, Copy, Debug)]
pub struct Calm {
    pub cost: Cost,
    /// What that one reads if it can be the word that counts, of which nobody needs to know
    /// either, and the least up to the next one in that case.
    pub counter: Option<(Place, Cost)>,
}

/// General registers that were not written since the store.
const ALL_KEPT: u32 = u32::MAX;

impl Calm {
    /// `known`: what is known of the registers at the store, which is operation `number` of the
    /// instruction at `at`.
    pub fn after(insts: &Insts, about: About, at: u32, inst: &Inst, number: usize, known: &Known) -> Calm {
        const NOTHING: Calm = Calm { cost: Cost { cycles: 0, waits: 0 }, counter: None };
        let next = at.wrapping_add(inst.length);
        let rest = &inst.ops[number + 1..];
        // Another access of the same instruction, or a jump, follows at once.
        if rest.iter().any(|op| !matches!(op, Op::Set { .. } | Op::Math { .. }))
            || grows(rest, about)
            || deepens(insts, next, inst.context, about)
        {
            return NOTHING;
        }
        let mut state = State { known: *known, kept: ALL_KEPT };
        rest.iter().for_each(|op| state.after(op));
        let search = |counter| {
            let mut s = Search { insts, about, counter, way: Vec::new(), least: MOST, next: None, patience: PATIENCE };
            s.follow(next, inst.context, state, Cost::of(inst, &about.costs, false, false));
            s
        };
        let first = search(None);
        let counter = first.next.map(|p| (p, search(Some(p)).least)).filter(|(_, cost)| *cost != first.least);
        Calm { cost: first.least, counter }
    }

    /// The register that has to be looked at to know which of the two it is.
    pub fn register(&self) -> Option<Reg> {
        match self.counter?.0 {
            Place::At(_) => None,
            Place::Behind(r, _) => Some(r),
        }
    }
}

/// Whether one of the operations may move the stack pointer down.
fn grows(ops: &[Op], about: About) -> bool {
    let stack = about.roles.stack;
    let shrinks = |op: &Op| match *op {
        Op::Math { math: Math::Add, a, b: Value::Const(by), .. } => a == Value::Reg(stack) && by as i32 >= 0,
        _ => false,
    };
    ops.iter().any(|op| op.result() == Some(stack) && !shrinks(op))
}

/// Whether the stack may grow before the core comes to the next place where a run may end for
/// certain. Such a place has to lie in between: the runtime dates a stack that is too deep by
/// what has happened until the core stops.
fn deepens(insts: &Insts, mut at: u32, mut context: u8, about: About) -> bool {
    while let Some(code) = insts.get(&at).filter(|c| c.copied.is_none()) {
        if code.context != context {
            return true; /* the interpreter does something else there */
        }
        if grows(&code.inst.ops, about) {
            return true;
        }
        if code.inst.jump().is_some() {
            return false;
        }
        at = at.wrapping_add(code.inst.length);
        context = code.inst.context;
    }
    false
}

/// What is known on the way from the store.
#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    known: Known,
    /// Registers that hold what they did there.
    kept: u32,
}

impl State {
    fn place(&self, at: &Address) -> Option<Place> {
        if let Some(base) = self.known.of(at.base) {
            return Some(Place::At(base.wrapping_add_signed(at.plus)));
        }
        let kept = |r: Reg| r < 32 && self.kept >> r & 1 == 1;
        if let Value::Reg(r) = at.base { kept(r).then_some(Place::Behind(r, at.plus)) } else { None }
    }
    fn changes(&mut self, op: &Op) {
        op.writes().filter(|r| *r < 32).for_each(|r| self.kept &= !(1 << r));
    }
    fn after(&mut self, op: &Op) {
        self.known.after(op);
        self.changes(op);
    }
    fn maybe(&mut self, op: &Op) {
        self.known.forget(op);
        self.changes(op);
    }
}

/// Goes every way from a store.
struct Search<'a> {
    insts: &'a Insts,
    about: About<'a>,
    /// Takes this for the word that counts.
    counter: Option<Place>,
    way: Vec<(u32, State)>,
    least: Cost,
    next: Option<Place>,
    patience: usize,
}

impl<'a> Search<'a> {
    fn follow(&mut self, mut at: u32, mut context: u8, mut state: State, mut cost: Cost) {
        let (start, insts, about) = (self.way.len(), self.insts, self.about);
        // A run may end at the target of a jump, and behind one that is not taken.
        let mut jumped = true;
        // Whoever comes back to a place, knowing the same, takes longer than those who leave the
        // round at once.
        while !self.way.contains(&(at, state)) {
            let Some(inst) = self.translated(at, context).filter(|_| !jumped || !deepens(insts, at, context, about)) else {
                self.ends(cost, None);
                break;
            };
            let jump = inst.jump();
            jumped = jump.is_some();
            self.way.push((at, state));
            let came = cost;
            cost = came.plus(Cost::of(inst, &about.costs, false, false));
            let after = at.wrapping_add(inst.length);
            // A jump leaves nothing to say.
            context = 0;
            // With a guard, what it does may happen or not.
            let mut certain = true;
            let mut then = state;
            let mut noticed = None;
            for op in &inst.ops {
                noticed = noticed.or(self.noticed(op, &then));
                certain &= !matches!(op, Op::When(_));
                if certain || jumped {
                    then.after(op);
                } else {
                    then.maybe(op);
                }
            }
            if let Some(next) = noticed {
                self.ends(came, next);
                break;
            }
            let Some((to, _)) = jump else {
                (state, at, context) = (then, after, inst.context);
                continue;
            };
            let to = then.known.of(to);
            let taken = came.plus(Cost::of(inst, &about.costs, true, false));
            let hits = to.filter(|to| to.is_multiple_of(self.about.alignment));
            if inst.falls() {
                match hits {
                    Some(to) => self.follow(to, 0, then, taken),
                    None => self.ends(came, None),
                }
                (at, context) = (after, inst.context);
                continue;
            }
            state = then;
            match hits {
                Some(to) => at = to,
                None => {
                    // Without C a jump raises an event itself if it does not hit an instruction.
                    self.ends(if self.about.alignment == 2 { cost } else { came }, None);
                    break;
                }
            }
        }
        self.way.truncate(start);
    }

    /// The instruction at an address, unless it is one for the interpreter or one that may change.
    fn translated(&mut self, at: u32, context: u8) -> Option<&'a Inst> {
        self.patience = self.patience.saturating_sub(1);
        let code = self.insts.get(&at).filter(|c| c.context == context)?;
        (self.patience > 0 && self.way.len() < LONGEST && code.copied.is_none()).then_some(&code.inst)
    }

    /// Whether anybody could notice an operation, and if so, what it reads if that may be the
    /// word that counts.
    fn noticed(&self, op: &Op, state: &State) -> Option<Option<Place>> {
        let (at, bytes, reads) = match op {
            Op::Load { at, bytes, .. } => (at, *bytes, true),
            Op::Store { at, bytes, .. } => (at, *bytes, false),
            Op::Special { .. } | Op::Event { .. } => return Some(None),
            _ => return None,
        };
        match state.place(at) {
            Some(Place::At(a)) if self.in_memory(a, bytes, reads) => None,
            // The word that counts does not lie on the stack.
            Some(Place::Behind(r, _)) if r == self.about.roles.stack => Some(None),
            Some(p) if reads && bytes == 4 => (self.counter != Some(p)).then_some(Some(p)),
            _ => Some(None),
        }
    }

    fn in_memory(&self, address: u32, bytes: u32, reads: bool) -> bool {
        let mcu = self.about.mcu;
        let ram = address.wrapping_sub(mcu.ram_base) < mcu.ram_bytes;
        let flash = address.wrapping_sub(mcu.flash_base) < mcu.flash_bytes;
        address.is_multiple_of(bytes) && (ram || flash && reads)
    }

    fn ends(&mut self, cost: Cost, next: Option<Place>) {
        if cost.cycles < self.least.cycles {
            self.next = next;
        }
        self.least = Cost { cycles: cost.cycles.min(self.least.cycles), waits: cost.waits.min(self.least.waits) };
    }
}
