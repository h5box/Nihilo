//! Finds out how long the core goes on after a store before anybody outside of it could notice;
//! see `NH_CALM` in `rt/interp.h`.

use super::blocks::{Cost, Ops, target};
use super::code::{Known, computed};
use crate::rv32::{Isa, Kind, Math, Op};
use nihilo_ir::McuInfo;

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
    Behind(u8, i32),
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

impl Calm {
    /// `known`: what is known of the registers at the store.
    pub fn after(ops: &Ops, mcu: &McuInfo, isa: Isa, at: u32, store: &Op, known: &Known) -> Calm {
        let next = at.wrapping_add(store.length);
        if grows(ops, next) {
            return Calm { cost: Cost::default(), counter: None };
        }
        let search = |counter| {
            let mut s = Search { ops, mcu, isa, counter, way: Vec::new(), least: MOST, next: None, patience: PATIENCE };
            s.follow(next, State { known: *known, kept: u32::MAX }, Cost::of(store, false, false));
            s
        };
        let first = search(None);
        let counter = first.next.map(|p| (p, search(Some(p)).least)).filter(|(_, cost)| *cost != first.least);
        Calm { cost: first.least, counter }
    }

    /// The register that has to be looked at to know which of the two it is.
    pub fn register(&self) -> Option<u8> {
        match self.counter?.0 {
            Place::At(_) => None,
            Place::Behind(r, _) => Some(r),
        }
    }
}

/// Whether the stack may grow before the core comes to the next place where a run may end for
/// certain. Such a place has to lie in between: the runtime dates a stack that is too deep by
/// what has happened until the core stops.
fn grows(ops: &Ops, mut at: u32) -> bool {
    while let Some((op, None)) = ops.get(&at) {
        let shrinks = op.kind == Kind::MathImm(Math::Add) && op.rs1 == 2 && op.imm >= 0;
        match op.kind {
            _ if op.rd == 2 && !shrinks => return true,
            Kind::Branch(_) | Kind::Jal | Kind::Jalr => return false,
            _ => at = at.wrapping_add(op.length),
        }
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
    fn place(&self, op: &Op) -> Option<Place> {
        let kept = self.kept >> op.rs1 & 1 == 1;
        let known = self.known[usize::from(op.rs1)].map(|a| Place::At(a.wrapping_add_signed(op.imm)));
        known.or_else(|| kept.then_some(Place::Behind(op.rs1, op.imm)))
    }
}

/// Goes every way from a store.
struct Search<'a> {
    ops: &'a Ops,
    mcu: &'a McuInfo,
    isa: Isa,
    /// Takes this for the word that counts.
    counter: Option<Place>,
    way: Vec<(u32, State)>,
    least: Cost,
    next: Option<Place>,
    patience: usize,
}

impl Search<'_> {
    fn follow(&mut self, mut at: u32, mut state: State, mut cost: Cost) {
        let (start, ops) = (self.way.len(), self.ops);
        // A run may end at the target of a jump, and behind one that is not taken.
        let mut jumped = true;
        // Whoever comes back to a place, knowing the same, takes longer than those who leave the
        // round at once.
        while !self.way.contains(&(at, state)) {
            let Some(op) = self.translated(at).filter(|_| !jumped || !grows(ops, at)) else {
                self.ends(cost, None);
                break;
            };
            jumped = matches!(op.kind, Kind::Branch(_) | Kind::Jal | Kind::Jalr);
            self.way.push((at, state));
            if let Some(next) = self.noticed(&op, &state) {
                self.ends(cost, next);
                break;
            }
            let (before, came) = (state, cost);
            if op.rd != 0 {
                state.known[usize::from(op.rd)] = computed(at, &op, &before.known);
                state.kept &= !(1 << op.rd);
            }
            cost = came.plus(Cost::of(&op, false, false));
            let after = at.wrapping_add(op.length);
            at = match (op.kind, target(at, &op)) {
                (Kind::Branch(_), Some(to)) => {
                    self.follow(to, state, came.plus(Cost::of(&op, true, false)));
                    after
                }
                (Kind::Jal, Some(to)) => to,
                (Kind::Jalr, _) => match before.known[usize::from(op.rs1)].map(|a| a.wrapping_add_signed(op.imm) & !1) {
                    Some(to) if self.isa.compressed || to % 4 == 0 => to,
                    _ => {
                        // Without C it raises an event itself if it does not hit an instruction.
                        self.ends(if self.isa.compressed { cost } else { came }, None);
                        break;
                    }
                },
                _ => after,
            };
        }
        self.way.truncate(start);
    }

    /// The instruction at an address, unless it is one for the interpreter or one that may change.
    fn translated(&mut self, at: u32) -> Option<Op> {
        self.patience = self.patience.saturating_sub(1);
        let (op, copied) = self.ops.get(&at)?;
        (self.patience > 0 && self.way.len() < LONGEST && copied.is_none()).then_some(*op)
    }

    /// Whether anybody could notice an instruction, and if so, what it reads if that may be the
    /// word that counts.
    fn noticed(&self, op: &Op, state: &State) -> Option<Option<Place>> {
        let (bytes, reads) = match op.kind {
            Kind::Load { bytes, .. } => (bytes, true),
            Kind::Store { bytes } => (bytes, false),
            Kind::Csr(_) | Kind::CsrImm(_) => return Some(None),
            _ => return None,
        };
        match state.place(op) {
            Some(Place::At(a)) if self.in_memory(a, bytes, reads) => None,
            // The word that counts does not lie on the stack.
            Some(Place::Behind(2, _)) => Some(None),
            Some(p) if reads && bytes == 4 => (self.counter != Some(p)).then_some(Some(p)),
            _ => Some(None),
        }
    }

    fn in_memory(&self, address: u32, bytes: u32, reads: bool) -> bool {
        let ram = address.wrapping_sub(self.mcu.ram_base) < self.mcu.ram_bytes;
        let flash = address.wrapping_sub(self.mcu.flash_base) < self.mcu.flash_bytes;
        address.is_multiple_of(bytes) && (ram || flash && reads)
    }

    fn ends(&mut self, cost: Cost, next: Option<Place>) {
        if cost.cycles < self.least.cycles {
            self.next = next;
        }
        self.least = Cost { cycles: cost.cycles.min(self.least.cycles), waits: cost.waits.min(self.least.waits) };
    }
}
