//! The form between decoders and the writer of C (contract C9): what a machine instruction does, as a
//! short list of operations that no longer say which processor they come from.
//!
//! Who adds an instruction set writes an [`InstructionSet`]: a decoder that gives an [`Inst`] for the
//! bytes at an address, the roles of its registers, and what classes of instructions cost. Finding
//! code, blocks, waiting loops, the C, and the table of the interpreter follow from that.
//!
//! What has to hold for the operations of one instruction:
//!
//! - They are carried out in order. The registers from [`TEMP`] on belong to the instruction: they hold
//!   nothing at its start and nobody reads them after it.
//! - The first load, store or [`Op::Special`] may be put off, because something else is due before it,
//!   and the whole instruction then begins anew. So nothing but temporaries is written before it. The
//!   others of the same instruction follow without a pause: an instruction is never cut in two.
//! - A jump or an event is the last operation, and there is one at most. Where a jump gets its target
//!   from a register, that is computed before anything but temporaries is written.
//! - What cannot be computed ahead of time is no reason to leave something out: an instruction that
//!   nobody has written down here is none (`decode` gives `None`), and the chip hears of it as illegal.

use std::collections::BTreeSet;

/// Number of a register, of all kinds:
///
/// | from | what |
/// |---|---|
/// | 0 | `x` of `nh_cpu`: x0 to x31 of RISC-V (x0 is never named, it is `Value::Const(0)`), r0 to r12, sp, lr of Arm. Reading pc is a constant |
/// | [`FLOAT`] | `s` of `nh_cpu`: 32 registers of a floating-point unit, by their bits |
/// | [`FLAG`] | `flags` of `nh_cpu`: [`N`], [`Z`], [`C`], [`V`], [`Q`] are 0 or 1; [`GE`] has four bits, [`FPSCR`] and [`MONITOR`] are words |
/// | [`TEMP`] | temporaries of one instruction |
pub type Reg = u8;

/// Where cores of Arm have no register: a limit for the stack pointer, set by the model of the chip.
pub const LIMIT: Reg = 16;
pub const FLOAT: Reg = 32;
pub const FLAG: Reg = 64;
pub const N: Reg = FLAG;
pub const Z: Reg = FLAG + 1;
/// Carry; of a subtraction whether it did *not* borrow, as Arm has it.
pub const C: Reg = FLAG + 2;
pub const V: Reg = FLAG + 3;
/// Something was saturated.
pub const Q: Reg = FLAG + 4;
pub const GE: Reg = FLAG + 5;
/// Control and status of the floating-point unit, its own flags included.
pub const FPSCR: Reg = FLAG + 6;
/// Not 0 between an exclusive load and its store. Whoever enters or leaves an exception clears it.
pub const MONITOR: Reg = FLAG + 7;
pub const TEMP: Reg = FLAG + 8;
/// Temporaries of an instruction, enough for a load of 16 registers.
pub const TEMPS: Reg = 24;
pub const REGISTERS: usize = (TEMP + TEMPS) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Reg(Reg),
    Const(u32),
}

/// `to = a op b` of 32 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Math {
    Add,
    Sub,
    And,
    Or,
    Xor,
    /// Shifts take the lowest five bits of the amount. Where an instruction shifts by a register that
    /// may hold 32 and more, it needs a [`Op::Choose`] or a [`Op::Pure`].
    Sll,
    Srl,
    Sra,
    Mul,
    /// Upper half of a product: both signed, the first one signed, none signed.
    Mulh,
    Mulhsu,
    Mulhu,
    /// As RISC-V divides: by zero gives all ones and leaves the dividend. Arm gives 0.
    Div,
    Divu,
    Rem,
    Remu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Test {
    Eq,
    Ne,
    Lt,
    Ge,
    Ltu,
    Geu,
}

/// What a combination of flags says after `a - b`, by the names of Arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Flags {
    Eq,
    Ne,
    Hs,
    Lo,
    Mi,
    Pl,
    Vs,
    Vc,
    Hi,
    Ls,
    Ge,
    Lt,
    Gt,
    Le,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    Test(Test, Value, Value),
    Flags(Flags),
}

/// `base + plus`, as numbers of 32 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Address {
    pub base: Value,
    pub plus: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Access {
    Write,
    Set,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JumpKind {
    Goto,
    /// Comes back behind the instruction. The register with the way back is written by an operation of
    /// its own before.
    Call,
    /// Goes back to a caller.
    Return,
}

/// What only the model of the chip can carry out. All registers are up to date for it, and it may change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// Sleeps until an interrupt (`wfi`).
    Wait,
    /// Sleeps until an event (`wfe`).
    WaitEvent,
    /// Back from a trap by an instruction of its own (`mret`). An Arm core returns by a jump to an
    /// address at which nothing can be, which reaches the model as `NH_CPU_BAD_FETCH`.
    Return,
    /// `ecall`, `svc`; the number is the argument.
    Call,
    Break,
    /// Known to do nothing but fail (`udf`).
    Illegal,
    /// Whatever an instruction set agrees on with the model of its core; the argument says what. For
    /// instructions that change registers behind the back of the others: the stack pointer of the
    /// other mode, `CONTROL`. pc points behind the instruction already.
    Core,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    /// A constant that is put into the stack pointer counts as half of an address and not as a depth of the stack.
    Set {
        to: Reg,
        from: Value,
    },
    Math {
        to: Reg,
        math: Math,
        a: Value,
        b: Value,
    },
    /// 1 if it holds, 0 if not.
    Test {
        to: Reg,
        test: Test,
        a: Value,
        b: Value,
    },
    /// Writes [`N`], [`Z`], [`C`] and [`V`] as `a - b` leaves them. For every subtraction that sets
    /// all four: the writer of C turns the condition that follows into a comparison of the two.
    Compare {
        a: Value,
        b: Value,
    },
    Choose {
        to: Reg,
        when: Condition,
        yes: Value,
        no: Value,
    },
    /// `to = name(a, b, c)`, a function in the header of the instruction set, with nothing but its
    /// arguments to go by: `static inline uint32_t nh_ssat(uint32_t a, uint32_t b, uint32_t c)`. Two
    /// results are two functions.
    Pure {
        to: Reg,
        name: &'static str,
        of: [Value; 3],
    },
    /// `aligned`: an address that is no multiple of `bytes` raises an event instead. Otherwise it does
    /// so only while the model asks for it (`traps` of `nh_cpu`).
    Load {
        to: Reg,
        bytes: u32,
        signed: bool,
        at: Address,
        aligned: bool,
    },
    Store {
        from: Value,
        bytes: u32,
        at: Address,
        aligned: bool,
    },
    /// A register that the model of the chip holds and that no address leads to: the CSRs of RISC-V,
    /// PRIMASK, BASEPRI and their like. `to` gets the old value; `write` is false where the instruction
    /// only reads.
    Special {
        to: Option<Reg>,
        number: u32,
        access: Access,
        value: Value,
        write: bool,
    },
    /// The divisor of a division that follows. If it is 0 and the model has asked for it (`traps` of
    /// `nh_cpu`), an event comes instead of the instruction.
    Divisor(Value),
    /// What the stack pointer is about to become. If the model watches it (`traps` of `nh_cpu`) and that is
    /// below the limit, which stands in register [`LIMIT`], an event comes instead of the instruction.
    Limit(Address),
    /// The instruction takes `each` more cycles for every zero in front of the highest one of a value,
    /// of its amount if it is `signed`.
    Zeros {
        of: Value,
        signed: bool,
        each: u8,
    },
    /// Everything after it in this instruction happens only if the condition holds. As the first
    /// operation it is the guard of the instruction: a branch is a guarded jump, and a guard that does
    /// not hold saves cycles.
    When(Condition),
    /// To an address that is even; an odd one raises `NH_CPU_BAD_FETCH`, after the jump. (A decoder for
    /// Thumb turns bit 0 of the address round, then the state that does not exist is such a one.)
    Jump {
        to: Value,
        kind: JumpKind,
    },
    Event {
        event: Event,
        arg: Value,
    },
}

/// What an instruction counts as when its cycles are looked up. A jump comes on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Simple,
    Multiply,
    /// A product of 64 bits.
    MultiplyLong,
    Divide,
    /// So many words, or fewer bytes in one piece.
    Load(u8),
    Store(u8),
    Special,
    Barrier,
    Event,
    Float,
    FloatMultiply,
    /// Multiplies and adds.
    FloatChain,
    /// And roots.
    FloatDivide,
    /// So many, where the decoder knows better than a table: they depend on the instruction behind
    /// this one.
    Cycles(u8),
}

/// Targets behind a jump that reads a table: `base + 2 * entry`, one after the other from `base` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Table {
    pub base: u32,
    /// Of an entry, 1 or 2. Entries are not signed.
    pub bytes: u32,
}

/// A machine instruction.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Inst {
    /// In bytes, 2 or 4.
    pub length: u32,
    pub class: Class,
    pub ops: Vec<Op>,
    /// What the decoder wants to be told when it looks at the instruction behind this one; 0 for
    /// nothing. For the conditions that an `it` hands out.
    pub context: u8,
    pub table: Option<Table>,
    /// Cycles on top if it jumps to where it always jumps, see [`InstructionSet::across`]. Set by whoever
    /// sees that place, 0 from the decoder.
    pub across: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roles {
    pub stack: Reg,
    /// What compilers keep a second pointer into the stack in.
    pub frame: Reg,
    /// Where a call leaves the way back.
    pub link: Reg,
}

/// Cycles of a core with memory that does not make it wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Costs {
    /// One whose guard does not hold.
    pub skipped: u32,
    pub simple: u32,
    pub multiply: u32,
    pub multiply_long: u32,
    pub divide: u32,
    /// The first word and each further one.
    pub load: [u32; 2],
    pub store: [u32; 2],
    /// On top for each load or store that finds no memory but a unit of the chip.
    pub unit_load: u32,
    pub unit_store: u32,
    /// On top for each load or store that reaches into a second word of memory.
    pub unaligned: u32,
    pub special: u32,
    pub barrier: u32,
    pub event: u32,
    pub float: u32,
    pub float_multiply: u32,
    pub float_chain: u32,
    pub float_divide: u32,
    /// On top for each jump that is taken.
    pub jump: u32,
}

impl Costs {
    /// All of an instruction whose guard holds, without a jump.
    pub fn of(&self, class: Class) -> u32 {
        let words = |[first, next]: [u32; 2], n: u8| first + next * u32::from(n.max(1) - 1);
        match class {
            Class::Simple => self.simple,
            Class::Multiply => self.multiply,
            Class::MultiplyLong => self.multiply_long,
            Class::Divide => self.divide,
            Class::Load(n) => words(self.load, n),
            Class::Store(n) => words(self.store, n),
            Class::Special => self.special,
            Class::Barrier => self.barrier,
            Class::Event => self.event,
            Class::Float => self.float,
            Class::FloatMultiply => self.float_multiply,
            Class::FloatChain => self.float_chain,
            Class::FloatDivide => self.float_divide,
            Class::Cycles(n) => u32::from(n),
        }
    }
}

/// What has to be known of a kind of core.
pub trait InstructionSet: Send + Sync {
    /// The instruction at the start of `code`, which holds everything up to the end of the memory, at
    /// the address `at`. `context` is what the instruction before it says of this one ([`Inst`]). None
    /// for anything the core does not have, and for one that is cut off.
    fn decode(&self, code: &[u8], at: u32, context: u8) -> Option<Inst>;
    fn roles(&self) -> Roles;
    fn costs(&self) -> Costs;
    /// The machine and the flags that an ELF file of such a program has.
    fn elf(&self) -> (u32, u32);
    /// Of the address of an instruction: 2 or 4.
    fn alignment(&self) -> u32;
    /// Cycles on top of a jump to an instruction of 4 bytes that begins in the middle of a word.
    fn across(&self) -> u32 {
        0
    }
    /// Files in `rt/` with the functions behind [`Op::Pure`], by name. The translated code includes them
    /// all; each belongs into `aot::FILES`.
    fn headers(&self) -> &'static [&'static str] {
        &[]
    }
    /// Instructions of two bytes that programs are known to put together in RAM at run time. They are
    /// understood there also when they stand nowhere in the image, unlike all others.
    fn composed(&self) -> Vec<u16> {
        Vec::new()
    }
}

impl Address {
    pub fn of(base: Reg, plus: i32) -> Address {
        Address { base: Value::Reg(base), plus }
    }
}

impl Test {
    pub fn holds(self, a: u32, b: u32) -> bool {
        match self {
            Test::Eq => a == b,
            Test::Ne => a != b,
            Test::Lt => (a as i32) < b as i32,
            Test::Ge => a as i32 >= b as i32,
            Test::Ltu => a < b,
            Test::Geu => a >= b,
        }
    }
    /// The answer that does not depend on what the values are.
    pub fn always(self, a: Value, b: Value) -> Option<bool> {
        match (a, b) {
            _ if a == b => Some(matches!(self, Test::Eq | Test::Ge | Test::Geu)),
            (Value::Const(a), Value::Const(b)) => Some(self.holds(a, b)),
            (_, Value::Const(0)) if matches!(self, Test::Ltu | Test::Geu) => Some(self == Test::Geu),
            _ => None,
        }
    }
}

impl Math {
    pub fn of(self, a: u32, b: u32) -> u32 {
        let (long, signed) = (|v: u32| i64::from(v as i32), b as i32);
        match self {
            Math::Add => a.wrapping_add(b),
            Math::Sub => a.wrapping_sub(b),
            Math::And => a & b,
            Math::Or => a | b,
            Math::Xor => a ^ b,
            Math::Sll => a << (b & 31),
            Math::Srl => a >> (b & 31),
            Math::Sra => (a as i32 >> (b & 31)) as u32,
            Math::Mul => a.wrapping_mul(b),
            Math::Mulh => ((long(a) * long(b)) >> 32) as u32,
            Math::Mulhsu => ((long(a) * i64::from(b)) >> 32) as u32,
            Math::Mulhu => ((u64::from(a) * u64::from(b)) >> 32) as u32,
            Math::Div if b == 0 => u32::MAX,
            Math::Div => (a as i32).wrapping_div(signed) as u32,
            Math::Divu => a.checked_div(b).unwrap_or(u32::MAX),
            Math::Rem if b == 0 => a,
            Math::Rem => (a as i32).wrapping_rem(signed) as u32,
            Math::Remu => a.checked_rem(b).unwrap_or(a),
        }
    }
}

impl Flags {
    pub fn opposite(self) -> Flags {
        match self {
            Flags::Eq => Flags::Ne,
            Flags::Ne => Flags::Eq,
            Flags::Hs => Flags::Lo,
            Flags::Lo => Flags::Hs,
            Flags::Mi => Flags::Pl,
            Flags::Pl => Flags::Mi,
            Flags::Vs => Flags::Vc,
            Flags::Vc => Flags::Vs,
            Flags::Hi => Flags::Ls,
            Flags::Ls => Flags::Hi,
            Flags::Ge => Flags::Lt,
            Flags::Lt => Flags::Ge,
            Flags::Gt => Flags::Le,
            Flags::Le => Flags::Gt,
        }
    }
    pub fn holds(self, n: bool, z: bool, c: bool, v: bool) -> bool {
        match self {
            Flags::Eq => z,
            Flags::Hs => c,
            Flags::Mi => n,
            Flags::Vs => v,
            Flags::Hi => c && !z,
            Flags::Ge => n == v,
            Flags::Gt => !z && n == v,
            other => !other.opposite().holds(n, z, c, v),
        }
    }
    /// The same for the flags that `a - b` leaves, as a comparison: of `b` with `a` if the second
    /// result is true. None where it is none.
    pub fn compares(self) -> Option<(Test, bool)> {
        Some(match self {
            Flags::Eq => (Test::Eq, false),
            Flags::Ne => (Test::Ne, false),
            Flags::Hs => (Test::Geu, false),
            Flags::Lo => (Test::Ltu, false),
            Flags::Hi => (Test::Ltu, true),
            Flags::Ls => (Test::Geu, true),
            Flags::Ge => (Test::Ge, false),
            Flags::Lt => (Test::Lt, false),
            Flags::Gt => (Test::Lt, true),
            Flags::Le => (Test::Ge, true),
            Flags::Mi | Flags::Pl | Flags::Vs | Flags::Vc => return None,
        })
    }
    pub fn reads(self) -> &'static [Reg] {
        match self {
            Flags::Eq | Flags::Ne => &[Z],
            Flags::Hs | Flags::Lo => &[C],
            Flags::Mi | Flags::Pl => &[N],
            Flags::Vs | Flags::Vc => &[V],
            Flags::Hi | Flags::Ls => &[C, Z],
            Flags::Ge | Flags::Lt => &[N, V],
            Flags::Gt | Flags::Le => &[N, Z, V],
        }
    }
}

impl Condition {
    pub fn reads(&self) -> Vec<Reg> {
        match self {
            Condition::Test(_, a, b) => registers([*a, *b]),
            Condition::Flags(f) => f.reads().to_vec(),
        }
    }
}

fn registers(values: impl IntoIterator<Item = Value>) -> Vec<Reg> {
    let register = |v| if let Value::Reg(r) = v { Some(r) } else { None };
    values.into_iter().filter_map(register).collect()
}

impl Op {
    /// The registers it writes.
    pub fn writes(&self) -> std::ops::Range<Reg> {
        match self {
            Op::Compare { .. } => N..V + 1,
            _ => self.result().map_or(0..0, |r| r..r + 1),
        }
    }
    /// The one that gets a value of 32 bits.
    pub fn result(&self) -> Option<Reg> {
        match *self {
            Op::Set { to, .. } | Op::Math { to, .. } | Op::Test { to, .. } => Some(to),
            Op::Choose { to, .. } | Op::Pure { to, .. } | Op::Load { to, .. } => Some(to),
            Op::Special { to, .. } => to,
            Op::Compare { .. }
            | Op::Store { .. }
            | Op::Divisor(_)
            | Op::Limit(_)
            | Op::Zeros { .. }
            | Op::When(_)
            | Op::Jump { .. }
            | Op::Event { .. } => None,
        }
    }
    /// The registers it reads, some of them more than once.
    pub fn reads(&self) -> Vec<Reg> {
        match self {
            Op::Set { from, .. } => registers([*from]),
            Op::Math { a, b, .. } | Op::Test { a, b, .. } | Op::Compare { a, b } => registers([*a, *b]),
            Op::Choose { when, yes, no, .. } => when.reads().into_iter().chain(registers([*yes, *no])).collect(),
            Op::Pure { of, .. } => registers(*of),
            Op::Load { at, .. } => registers([at.base]),
            Op::Store { from, at, .. } => registers([*from, at.base]),
            Op::Special { value, .. } => registers([*value]),
            Op::Divisor(by) | Op::Zeros { of: by, .. } => registers([*by]),
            Op::Limit(at) => registers([at.base]),
            Op::When(c) => c.reads(),
            Op::Jump { to, .. } => registers([*to]),
            Op::Event { arg, .. } => registers([*arg]),
        }
    }
    /// The model of the chip may be asked for it.
    pub fn may_reach_out(&self) -> bool {
        matches!(self, Op::Load { .. } | Op::Store { .. } | Op::Special { .. })
    }
}

impl Inst {
    pub fn new(length: u32, class: Class, ops: Vec<Op>) -> Inst {
        Inst { length, class, ops, context: 0, table: None, across: 0 }
    }
    /// What has to hold for it to do anything.
    pub fn guard(&self) -> Option<Condition> {
        if let Some(Op::When(c)) = self.ops.first() { Some(*c) } else { None }
    }
    pub fn jump(&self) -> Option<(Value, JumpKind)> {
        if let Some(Op::Jump { to, kind }) = self.ops.last() { Some((*to, *kind)) } else { None }
    }
    /// Where it jumps to, if that is written in it.
    pub fn target(&self) -> Option<u32> {
        if let Some((Value::Const(to), _)) = self.jump() { Some(to) } else { None }
    }
    pub fn event(&self) -> Option<Event> {
        if let Some(Op::Event { event, .. }) = self.ops.last() { Some(*event) } else { None }
    }
    /// Whether the program can go on behind it at once: no jump, or one that may not be taken.
    pub fn falls(&self) -> bool {
        self.jump().is_none() || self.ops.iter().any(|op| matches!(op, Op::When(_)))
    }
    /// Whether it ever comes to the instruction behind it. A call returns.
    pub fn goes_on(&self) -> bool {
        let leaves = matches!(self.jump(), Some((_, JumpKind::Goto | JumpKind::Return))) || self.event() == Some(Event::Return);
        !leaves || self.ops.iter().any(|op| matches!(op, Op::When(_)))
    }

    /// Whether it needs the floating-point unit, which may be off (`no_float` of `nh_cpu`): its
    /// registers appear in it.
    pub fn floats(&self) -> bool {
        let unit = |r: Reg| (FLOAT..FLAG).contains(&r) || r == FPSCR;
        self.ops.iter().any(|op| op.reads().into_iter().chain(op.writes()).any(unit))
    }

    /// So many cycles it may take beyond those of its class, as its registers have it.
    pub fn may_add(&self, costs: &Costs) -> u32 {
        let more = |op: &Op| match op {
            Op::Zeros { each, .. } => 32 * u32::from(*each),
            Op::Load { aligned: false, bytes: 2.., .. } | Op::Store { aligned: false, bytes: 2.., .. } => costs.unaligned,
            _ => 0,
        };
        self.ops.iter().map(more).sum()
    }

    /// What is wrong with it by the rules above, for the tests of a decoder.
    pub fn check(&self) -> Result<(), String> {
        if !matches!(self.length, 2 | 4) {
            return Err(format!("{} bytes", self.length));
        }
        let (mut held, mut lasting, mut out) = (BTreeSet::new(), false, false);
        for (i, op) in self.ops.iter().enumerate() {
            let last = i + 1 == self.ops.len();
            if matches!(op, Op::Jump { .. } | Op::Event { .. }) && !last {
                return Err(format!("something after {op:?}"));
            }
            if op.reads().into_iter().chain(op.writes()).any(|r| usize::from(r) >= REGISTERS) {
                return Err(format!("{op:?} names a register that does not exist"));
            }
            if let Some(r) = op.reads().into_iter().find(|r| *r >= TEMP && !held.contains(r)) {
                return Err(format!("{op:?} reads temporary {} before it is written", r - TEMP));
            }
            if (op.may_reach_out() && !out || matches!(op, Op::Divisor(_) | Op::Limit(_))) && lasting {
                return Err(format!("{op:?} may be put off after a register was written"));
            }
            out |= op.may_reach_out();
            lasting |= op.writes().any(|r| r < TEMP);
            held.extend(op.writes().filter(|r| *r >= TEMP));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags of a difference and the comparison that stands for them agree.
    #[test]
    fn flags_after_a_difference() {
        use Flags::*;
        let edges = [0u32, 1, 2, 0x7fff_fffe, 0x7fff_ffff, 0x8000_0000, 0x8000_0001, 0xffff_ffff];
        for (a, b) in edges.iter().flat_map(|a| edges.map(|b| (*a, b))) {
            let d = a.wrapping_sub(b);
            let v = (a as i32).checked_sub(b as i32).is_none();
            for f in [Eq, Ne, Hs, Lo, Mi, Pl, Vs, Vc, Hi, Ls, Ge, Lt, Gt, Le] {
                let holds = f.holds(d >> 31 == 1, d == 0, a >= b, v);
                assert_eq!(f.opposite().holds(d >> 31 == 1, d == 0, a >= b, v), !holds, "{f:?}");
                if let Some((t, turned)) = f.compares() {
                    assert_eq!(if turned { t.holds(b, a) } else { t.holds(a, b) }, holds, "{f:?} of {a:x} and {b:x}");
                }
            }
        }
    }

    #[test]
    fn what_an_instruction_must_not_do() {
        let one = Value::Const(1);
        let load = |to| Op::Load { to, bytes: 4, signed: false, at: Address::of(1, 0), aligned: true };
        let set = |to, from| Op::Set { to, from };
        let jump = Op::Jump { to: Value::Const(4), kind: JumpKind::Goto };
        let check = |ops: &[Op]| Inst::new(2, Class::Simple, ops.to_vec()).check();
        // Into temporaries first, then where they belong.
        check(&[load(TEMP), load(TEMP + 1), set(1, Value::Reg(TEMP)), set(2, Value::Reg(TEMP + 1)), jump]).unwrap();
        for bad in [&[jump, set(1, one)][..], &[set(1, one), load(2)], &[set(1, Value::Reg(TEMP))], &[set(REGISTERS as u8, one)]] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
    }
}
