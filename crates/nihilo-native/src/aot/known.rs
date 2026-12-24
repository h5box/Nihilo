//! What is certain of the registers ahead of time.

use crate::ops::{Condition, Math, Op, Reg, TEMP, Value};

/// General registers and temporaries that can be known; the others hold no addresses.
const GENERAL: usize = 32;
const TEMPS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    values: [Option<u32>; GENERAL + TEMPS],
}

impl Default for Known {
    fn default() -> Known {
        Known { values: [None; GENERAL + TEMPS] }
    }
}

fn slot(r: Reg) -> Option<usize> {
    let r = usize::from(r);
    let temp = r.checked_sub(usize::from(TEMP)).filter(|t| *t < TEMPS);
    if r < GENERAL { Some(r) } else { temp.map(|t| t + GENERAL) }
}

impl Known {
    pub fn of(&self, v: Value) -> Option<u32> {
        match v {
            Value::Const(c) => Some(c),
            Value::Reg(r) => self.values[slot(r)?],
        }
    }
    /// The same value, as a constant if it is one.
    pub fn resolve(&self, v: Value) -> Value {
        self.of(v).map_or(v, Value::Const)
    }
    pub fn set(&mut self, r: Reg, v: Option<u32>) {
        if let Some(s) = slot(r) {
            self.values[s] = v;
        }
    }
    /// What an operation leaves in its register, if that is certain without a look at the memory.
    pub fn computed(&self, op: &Op) -> Option<u32> {
        match *op {
            Op::Set { from, .. } => self.of(from),
            Op::Math { math: Math::Sub | Math::Xor, a, b, .. } if a == b => Some(0),
            Op::Math { math, a, b, .. } => Some(math.of(self.of(a)?, self.of(b)?)),
            Op::Test { test, a, b, .. } => test.always(self.resolve(a), self.resolve(b)).map(u32::from),
            Op::Choose { when, yes, no, .. } => self.of(if self.decided(&when)? { yes } else { no }),
            _ => None,
        }
    }
    pub fn decided(&self, c: &Condition) -> Option<bool> {
        match *c {
            Condition::Test(t, a, b) => t.always(self.resolve(a), self.resolve(b)),
            Condition::Flags(_) => None,
        }
    }
    /// After an operation that is carried out.
    pub fn after(&mut self, op: &Op) {
        let value = self.computed(op);
        self.forget(op);
        if let Some(r) = op.result() {
            self.set(r, value);
        }
    }
    /// After one of which that is not certain.
    pub fn forget(&mut self, op: &Op) {
        op.writes().for_each(|r| self.set(r, None));
    }
}
