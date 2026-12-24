//! From instructions to operations, after the pseudocode in chapter A7 of the Armv7-M manual.

use super::insn::*;
use super::{Core, advanced};
use crate::ops::Value::{Const, Reg as R};
use crate::ops::{
    self, Access, Address, C, Class, Condition, Event, FLOAT, FPSCR, Flags, GE, Inst, JumpKind, MONITOR, N, Op, Q, TEMP, Test, V, Value, Z,
};

const SP: Reg = 13;
const LR: Reg = 14;
const PC: Reg = 15;

/// What `Event::Core` asks for, in the lowest byte of its argument; as in rt/nh_cortex.h.
pub const CORE_SEV: u32 = 1;
pub const CORE_MRS: u32 = 2;
pub const CORE_MSR: u32 = 3;
pub const CORE_FLOAT_MODE: u32 = 4;
pub const CORE_TEST_TARGET: u32 = 5;
pub const CORE_COPROCESSOR: u32 = 0x80;

/// Rounding, subnormals and NaNs in FPSCR, all of which have to stay 0.
const MODES: u32 = 0x07c0_0000;

struct Lower {
    core: Core,
    /// Of the instruction behind this one, and what reading PC gives.
    next: u32,
    pc: u32,
    ops: Vec<Op>,
    temps: ops::Reg,
}

type Math = ops::Math;

impl Lower {
    fn temp(&mut self) -> ops::Reg {
        self.temps += 1;
        TEMP + self.temps - 1
    }

    fn r(&self, r: Reg) -> Value {
        if r == PC { Const(self.pc) } else { R(r) }
    }

    fn set(&mut self, to: ops::Reg, from: Value) {
        self.ops.push(Op::Set { to, from });
    }

    /// A temporary with `a op b`, or what it is if that is known.
    fn math(&mut self, math: Math, a: Value, b: Value) -> Value {
        match (math, a, b) {
            (_, Const(a), Const(b)) => return Const(math.of(a, b)),
            (Math::Add | Math::Sub | Math::Or | Math::Xor | Math::Sll | Math::Srl | Math::Sra, a, Const(0)) => return a,
            (Math::Add | Math::Or | Math::Xor, Const(0), b) => return b,
            _ => {}
        }
        let to = self.temp();
        self.ops.push(Op::Math { to, math, a, b });
        R(to)
    }

    fn add(&mut self, a: Value, b: Value) -> Value {
        self.math(Math::Add, a, b)
    }

    fn test(&mut self, test: Test, a: Value, b: Value) -> Value {
        if let (Const(a), Const(b)) = (a, b) {
            return Const(test.holds(a, b).into());
        }
        let to = self.temp();
        self.ops.push(Op::Test { to, test, a, b });
        R(to)
    }

    fn pure(&mut self, name: &'static str, of: [Value; 3]) -> Value {
        let to = self.temp();
        self.ops.push(Op::Pure { to, name, of });
        R(to)
    }

    fn pure2(&mut self, name: &'static str, a: Value, b: Value) -> Value {
        self.pure(name, [a, b, Const(0)])
    }

    fn choose(&mut self, when: Condition, yes: Value, no: Value) -> Value {
        let to = self.temp();
        self.ops.push(Op::Choose { to, when, yes, no });
        R(to)
    }

    fn jump(&mut self, to: Value, kind: JumpKind) {
        self.ops.push(Op::Jump { to, kind });
    }

    /// To an address with the bit for Thumb. What has none becomes odd and raises an event.
    fn interwork(&mut self, to: Value, kind: JumpKind) {
        let to = self.math(Math::Xor, to, Const(1));
        self.jump(to, kind);
    }

    fn negative_and_zero(&mut self, r: Value) {
        let n = self.math(Math::Srl, r, Const(31));
        let z = self.test(Test::Eq, r, Const(0));
        self.set(N, n);
        self.set(Z, z);
    }

    /// Q stays 1 once it is.
    fn saturated(&mut self, over: Value) {
        let q = self.math(Math::Or, R(Q), over);
        self.set(Q, q);
    }

    /// Whether `a + b`, which is `r` in 32 bits, is something else with a sign.
    fn overflow(&mut self, a: Value, b: Value, r: Value) -> Value {
        let (a, b) = (self.math(Math::Xor, a, r), self.math(Math::Xor, b, r));
        let both = self.math(Math::And, a, b);
        self.math(Math::Srl, both, Const(31))
    }

    /// AddWithCarry: the sum, C and V. Without `carry` it is 0.
    fn sum(&mut self, a: Value, b: Value, carry: Option<Value>, flags: bool) -> (Value, Value, Value) {
        let first = self.add(a, b);
        let r = carry.map_or(first, |c| self.add(first, c));
        if !flags {
            return (r, Const(0), Const(0));
        }
        let mut c = self.test(Test::Ltu, first, a);
        if carry.is_some() {
            let again = self.test(Test::Ltu, r, first);
            c = self.math(Math::Or, c, again);
        }
        let v = self.overflow(a, b, r);
        (r, c, v)
    }

    fn not(&mut self, v: Value) -> Value {
        self.math(Math::Xor, v, Const(!0))
    }

    /// A register shifted by a number, and C after it if that is asked for and changes.
    fn shifted(&mut self, m: Value, shift: Shift, by: u8, carry: bool) -> (Value, Option<Value>) {
        let by = u32::from(by);
        if shift == Shift::Lsl && by == 0 {
            return (m, None);
        }
        let last = match shift {
            Shift::Lsl => 32 - by,
            Shift::Rrx => 0,
            _ => by - 1,
        };
        let c = carry.then(|| {
            let down = self.math(if shift == Shift::Asr { Math::Sra } else { Math::Srl }, m, Const(last));
            self.math(Math::And, down, Const(1))
        });
        let r = match shift {
            Shift::Lsl => self.math(Math::Sll, m, Const(by)),
            Shift::Lsr if by == 32 => Const(0),
            Shift::Lsr => self.math(Math::Srl, m, Const(by)),
            Shift::Asr => self.math(Math::Sra, m, Const(by.min(31))),
            Shift::Ror => self.rotated(m, by),
            Shift::Rrx => {
                let (top, rest) = (self.math(Math::Sll, R(C), Const(31)), self.math(Math::Srl, m, Const(1)));
                self.math(Math::Or, top, rest)
            }
        };
        (r, c)
    }

    fn rotated(&mut self, m: Value, by: u32) -> Value {
        if by == 0 {
            return m;
        }
        let (low, high) = (self.math(Math::Srl, m, Const(by)), self.math(Math::Sll, m, Const(32 - by)));
        self.math(Math::Or, low, high)
    }

    fn data(&mut self, op: Data, s: bool, d: Reg, n: Reg, b: Operand) {
        let n = self.r(n);
        let logical = !matches!(op, Data::Add | Data::Adc | Data::Sbc | Data::Sub | Data::Rsb | Data::Cmn | Data::Cmp);
        let (b, shift_carry) = match b {
            Operand::Imm { value, carry } => (Const(value), carry.map(|c| Const(c.into()))),
            Operand::Reg { m, shift, by } => {
                let m = self.r(m);
                self.shifted(m, shift, by, s && logical)
            }
        };
        if matches!(op, Data::Sub | Data::Rsb | Data::Cmp) {
            let (a, b) = if op == Data::Rsb { (b, n) } else { (n, b) };
            let r = (op != Data::Cmp).then(|| if s || d == PC { self.math(Math::Sub, a, b) } else { self.direct(d, a, b) });
            if let Some(base) = r.filter(|r| d == SP && *r != R(SP)) {
                self.limited(Address { base, plus: 0 });
            }
            if s {
                self.ops.push(Op::Compare { a, b });
            }
            if let Some(r) = r.filter(|r| *r != R(d)) {
                self.result(d, r, JumpKind::Goto);
            }
            return;
        }
        let mut arithmetic = None;
        let mut keep = |(r, c, v)| {
            arithmetic = Some((c, v));
            r
        };
        if op == Data::Add
            && !s
            && d == SP
            && n == R(SP)
            && let Const(by) = b
            && by % 4 == 0
        {
            self.limited(Address::of(SP, by as i32));
            self.ops.push(Op::Math { to: SP, math: Math::Add, a: n, b });
            return;
        }
        let r = match op {
            Data::And | Data::Tst => self.math(Math::And, n, b),
            Data::Eor | Data::Teq => self.math(Math::Xor, n, b),
            Data::Orr => self.math(Math::Or, n, b),
            Data::Bic => {
                let b = self.not(b);
                self.math(Math::And, n, b)
            }
            Data::Orn => {
                let b = self.not(b);
                self.math(Math::Or, n, b)
            }
            Data::Mov => b,
            Data::Mvn => self.not(b),
            Data::Add | Data::Cmn => keep(self.sum(n, b, None, s)),
            Data::Adc => keep(self.sum(n, b, Some(R(C)), s)),
            Data::Sbc => {
                let b = self.not(b);
                keep(self.sum(n, b, Some(R(C)), s))
            }
            Data::Sub | Data::Rsb | Data::Cmp => unreachable!("done above"),
        };
        if d == SP {
            self.limited(Address { base: r, plus: 0 });
        }
        if s {
            self.negative_and_zero(r);
            match arithmetic {
                Some((c, v)) => {
                    self.set(C, c);
                    self.set(V, v);
                }
                None => {
                    if let Some(c) = shift_carry {
                        self.set(C, c);
                    }
                }
            }
        }
        match op {
            Data::Tst | Data::Teq | Data::Cmn => {}
            _ => self.result(d, r, if b == R(LR) && op == Data::Mov { JumpKind::Return } else { JumpKind::Goto }),
        }
    }

    /// The limits of the stacks came with Armv8-M, for all that moves the pointer but a load of it and MSR.
    fn limited(&mut self, sp: Address) {
        if self.core == Core::M33 {
            self.ops.push(Op::Limit(sp));
        }
    }

    /// `d = r`, where `d` may be PC, which makes it a jump, or SP, whose lowest two bits are always 0.
    fn result(&mut self, d: Reg, r: Value, kind: JumpKind) {
        match d {
            PC => {
                let to = self.math(Math::And, r, Const(!1));
                self.jump(to, kind);
            }
            SP => self.ops.push(Op::Math { to: SP, math: Math::And, a: r, b: Const(!3) }),
            _ => self.set(d, r),
        }
    }

    /// Of a stack pointer that stays a multiple of 4 it is one operation, as compilers move it.
    fn direct(&mut self, d: Reg, a: Value, b: Value) -> Value {
        if d == SP
            && a == R(SP)
            && let Const(by) = b
            && by % 4 == 0
        {
            self.limited(Address::of(SP, by.wrapping_neg() as i32));
            self.ops.push(Op::Math { to: SP, math: Math::Sub, a, b });
            return R(SP);
        }
        self.math(Math::Sub, a, b)
    }

    fn shift(&mut self, shift: Shift, s: bool, d: Reg, n: Reg, m: Reg) {
        let (value, carry) = match shift {
            Shift::Lsl => ("nh_lsl", "nh_lsl_carry"),
            Shift::Lsr => ("nh_lsr", "nh_lsr_carry"),
            Shift::Asr => ("nh_asr", "nh_asr_carry"),
            Shift::Ror | Shift::Rrx => ("nh_ror", "nh_ror_carry"),
        };
        let r = self.pure2(value, R(n), R(m));
        if s {
            let c = self.pure(carry, [R(n), R(m), R(C)]);
            self.negative_and_zero(r);
            self.set(C, c);
        }
        self.set(d, r);
    }

    /// Half of a register with its sign.
    fn half(&mut self, r: Reg, top: bool) -> Value {
        let up = if top { R(r) } else { self.math(Math::Sll, R(r), Const(16)) };
        self.math(Math::Sra, up, Const(16))
    }

    fn product(&mut self, what: Product, d: Reg, n: Reg, m: Reg, a: Option<Reg>) {
        let zero = a.map_or(Const(0), R);
        let dual = |l: &mut Lower, exchange: bool, name, over| {
            let m = if exchange { l.rotated(R(m), 16) } else { R(m) };
            let (r, over) = (l.pure(name, [R(n), m, zero]), l.pure(over, [R(n), m, zero]));
            l.saturated(over);
            r
        };
        let r = match what {
            Product::Halves(..) | Product::Wide(_) => {
                let p = match what {
                    Product::Halves(x, y) => {
                        let (n, m) = (self.half(n, x), self.half(m, y));
                        self.math(Math::Mul, n, m)
                    }
                    Product::Wide(y) => {
                        // The upper 32 of 48 bits
                        let m = if y { self.math(Math::And, R(m), Const(0xffff_0000)) } else { self.math(Math::Sll, R(m), Const(16)) };
                        self.math(Math::Mulh, R(n), m)
                    }
                    _ => unreachable!("handled by the other arms"),
                };
                match a {
                    None => p,
                    Some(a) => {
                        let r = self.add(p, R(a));
                        let over = self.overflow(p, R(a), r);
                        self.saturated(over);
                        r
                    }
                }
            }
            Product::Dual(x) => dual(self, x, "nh_smlad", "nh_smlad_over"),
            Product::DualSub(x) => dual(self, x, "nh_smlsd", "nh_smlsd_over"),
            Product::Top(false) if a.is_none() => self.math(Math::Mulh, R(n), R(m)),
            Product::Top(round) => self.pure(if round { "nh_smmlar" } else { "nh_smmla" }, [R(n), R(m), zero]),
            Product::TopSub(round) => self.pure(if round { "nh_smmlsr" } else { "nh_smmls" }, [R(n), R(m), zero]),
            Product::Differences => self.pure("nh_usada8", [R(n), R(m), zero]),
        };
        self.set(d, r);
    }

    /// Adds 64 bits to 64 bits.
    fn add_long(&mut self, (lo, hi): (Value, Value), (lo2, hi2): (Value, Value)) -> (Value, Value) {
        let low = self.add(lo, lo2);
        let carry = self.test(Test::Ltu, low, lo);
        let high = self.add(hi, hi2);
        (low, self.add(high, carry))
    }

    fn wide(&mut self, v: Value) -> (Value, Value) {
        (v, self.math(Math::Sra, v, Const(31)))
    }

    fn long(&mut self, what: Long, lo: Reg, hi: Reg, n: Reg, m: Reg) {
        let old = (R(lo), R(hi));
        let (a, b) = (R(n), R(m));
        let (low, high) = match what {
            Long::Smull | Long::Smlal | Long::Umull | Long::Umlal | Long::Umaal => {
                let upper = if matches!(what, Long::Smull | Long::Smlal) { Math::Mulh } else { Math::Mulhu };
                let p = (self.math(Math::Mul, a, b), self.math(upper, a, b));
                match what {
                    Long::Smlal | Long::Umlal => self.add_long(p, old),
                    Long::Umaal => {
                        let p = self.add_long(p, (R(lo), Const(0)));
                        self.add_long(p, (R(hi), Const(0)))
                    }
                    _ => p,
                }
            }
            Long::Halves(x, y) => {
                let (n, m) = (self.half(n, x), self.half(m, y));
                let p = self.math(Math::Mul, n, m);
                let p = self.wide(p);
                self.add_long(p, old)
            }
            Long::Dual(x) | Long::DualSub(x) => {
                let (n0, n1) = (self.half(n, false), self.half(n, true));
                let (m0, m1) = (self.half(m, x), self.half(m, !x));
                let first = self.math(Math::Mul, n0, m0);
                let mut second = self.math(Math::Mul, n1, m1);
                if matches!(what, Long::DualSub(_)) {
                    second = self.math(Math::Sub, Const(0), second);
                }
                let (first, second) = (self.wide(first), self.wide(second));
                let sum = self.add_long(first, old);
                self.add_long(sum, second)
            }
        };
        self.set(lo, low);
        self.set(hi, high);
    }

    fn extend(&mut self, signed: bool, what: Extend, d: Reg, n: Option<Reg>, m: Reg, rotate: u8) {
        let m = self.rotated(R(m), rotate.into());
        let r = match (what, signed) {
            (Extend::Byte, false) => self.math(Math::And, m, Const(0xff)),
            (Extend::Half, false) => self.math(Math::And, m, Const(0xffff)),
            (Extend::Bytes, false) => self.math(Math::And, m, Const(0x00ff_00ff)),
            (Extend::Bytes, true) => self.pure("nh_sxtb16", [m, Const(0), Const(0)]),
            (_, true) => {
                let by = Const(if what == Extend::Byte { 24 } else { 16 });
                let up = self.math(Math::Sll, m, by);
                self.math(Math::Sra, up, by)
            }
        };
        let r = match (n, what) {
            (None, _) => r,
            (Some(n), Extend::Bytes) => self.pure2("nh_sadd16", R(n), r),
            (Some(n), _) => self.add(R(n), r),
        };
        self.set(d, r);
    }

    fn parallel(&mut self, how: How, lanes: Lanes, d: Reg, n: Reg, m: Reg) {
        macro_rules! names {
            ($($lanes:ident $name:literal)*) => {
                match (lanes, how) {
                    $(
                        (Lanes::$lanes, How::S) => (concat!("nh_s", $name), Some(concat!("nh_s", $name, "_ge"))),
                        (Lanes::$lanes, How::Q) => (concat!("nh_q", $name), None),
                        (Lanes::$lanes, How::Sh) => (concat!("nh_sh", $name), None),
                        (Lanes::$lanes, How::U) => (concat!("nh_u", $name), Some(concat!("nh_u", $name, "_ge"))),
                        (Lanes::$lanes, How::Uq) => (concat!("nh_uq", $name), None),
                        (Lanes::$lanes, How::Uh) => (concat!("nh_uh", $name), None),
                    )*
                }
            };
        }
        let (name, ge) = names!(Add16 "add16" Asx "asx" Sax "sax" Sub16 "sub16" Add8 "add8" Sub8 "sub8");
        let r = self.pure2(name, R(n), R(m));
        if let Some(ge) = ge {
            let ge = self.pure2(ge, R(n), R(m));
            self.set(GE, ge);
        }
        self.set(d, r);
    }

    fn saturating(&mut self, what: Saturating, d: Reg, m: Reg, n: Reg) {
        let mut b = R(n);
        if matches!(what, Saturating::Qdadd | Saturating::Qdsub) {
            b = self.pure2("nh_qadd", R(n), R(n));
            let plain = self.add(R(n), R(n));
            let over = self.test(Test::Ne, b, plain);
            self.saturated(over);
        }
        let less = matches!(what, Saturating::Qsub | Saturating::Qdsub);
        let r = self.pure2(if less { "nh_qsub" } else { "nh_qadd" }, R(m), b);
        let plain = self.math(if less { Math::Sub } else { Math::Add }, R(m), b);
        let over = self.test(Test::Ne, r, plain);
        self.saturated(over);
        self.set(d, r);
    }

    /// An access of a memory that this core reads and writes at any address, or not.
    fn picky(&self, size: Size) -> bool {
        self.core == Core::M0Plus && size != Size::Byte
    }

    /// Where to, and what goes back into the base register.
    fn address(&mut self, at: &At) -> (Address, Option<Value>) {
        let (base, by) = match at.offset {
            Offset::Imm(by) => (R(at.n), by),
            Offset::Reg(m, shift) => {
                let m = self.math(Math::Sll, R(m), Const(shift.into()));
                (self.add(R(at.n), m), 0)
            }
        };
        if at.back && at.n == SP {
            self.limited(Address { base, plus: by });
        }
        let back = at.back.then(|| self.add(base, Const(by as u32)));
        (Address { base, plus: if at.before { by } else { 0 } }, back)
    }

    fn load(&mut self, to: ops::Reg, bytes: u32, signed: bool, at: Address, aligned: bool) {
        self.ops.push(Op::Load { to, bytes, signed, at, aligned });
    }

    fn store(&mut self, from: Value, bytes: u32, at: Address, aligned: bool) {
        self.ops.push(Op::Store { from, bytes, at, aligned });
    }

    fn load_one(&mut self, t: Reg, size: Size, signed: bool, at: Address) {
        let to = if t == SP { self.temp() } else { t };
        self.load(to, size.bytes(), signed, at, self.picky(size));
        if t == SP {
            self.result(SP, R(to), JumpKind::Goto);
        }
    }

    /// Goes where a word from memory says.
    fn load_pc(&mut self, at: Address, back: Option<(Reg, Value)>, kind: JumpKind) {
        let to = self.temp();
        self.load(to, 4, false, at, self.core == Core::M0Plus);
        if let Some((n, back)) = back {
            self.set(n, back);
        }
        self.interwork(R(to), kind);
    }

    fn load_many(&mut self, n: Reg, registers: u16, down: bool, back: bool) {
        let total = 4 * registers.count_ones() as i32;
        let total = if down { -total } else { total };
        if back && n == SP {
            self.limited(Address::of(n, total));
        }
        let mut at = Address::of(n, total.min(0));
        if registers >> n & 1 != 0 {
            let base = self.temp();
            self.set(base, R(n));
            at.base = R(base);
        }
        for r in (0..PC).filter(|r| registers >> r & 1 != 0) {
            self.load(r, 4, false, at, true);
            at.plus += 4;
        }
        let to = (registers >> PC != 0).then(|| {
            let to = self.temp();
            self.load(to, 4, false, at, true);
            to
        });
        if back {
            self.set_sum(n, total);
        }
        if let Some(to) = to {
            self.interwork(R(to), JumpKind::Return);
        }
    }

    fn store_many(&mut self, n: Reg, registers: u16, down: bool, back: bool) {
        let total = 4 * registers.count_ones() as i32;
        if back && n == SP {
            self.limited(Address::of(n, if down { -total } else { total }));
        }
        let mut at = Address::of(n, if down { -total } else { 0 });
        for r in (0..PC).filter(|r| registers >> r & 1 != 0) {
            self.store(R(r), 4, at, true);
            at.plus += 4;
        }
        if back {
            self.set_sum(n, if down { -total } else { total });
        }
    }

    fn set_sum(&mut self, n: Reg, by: i32) {
        self.ops.push(Op::Math { to: n, math: Math::Add, a: R(n), b: Const(by as u32) });
    }

    /// Only one core is there, so an exclusive store fails only after an exception. Then it writes
    /// what stands there already, which nobody can tell from not writing.
    fn store_exclusive(&mut self, size: Size, d: Reg, t: Reg, n: Reg, plus: u32) {
        let (at, bytes) = (Address::of(n, plus as i32), size.bytes());
        let old = self.temp();
        self.load(old, bytes, false, at, true);
        let mine = Condition::Test(Test::Ne, R(MONITOR), Const(0));
        let word = self.choose(mine, R(t), R(old));
        self.store(word, bytes, at, true);
        let failed = self.test(Test::Eq, R(MONITOR), Const(0));
        self.set(MONITOR, Const(0));
        self.set(d, failed);
    }

    fn table(&mut self, half: bool, n: Reg, m: Reg) {
        let entry = self.temp();
        let at = if half { self.math(Math::Sll, R(m), Const(1)) } else { R(m) };
        let at = if n == PC {
            Address { base: at, plus: self.pc as i32 }
        } else {
            let base = self.add(R(n), at);
            Address { base, plus: 0 }
        };
        self.load(entry, if half { 2 } else { 1 }, false, at, false);
        let by = self.math(Math::Sll, R(entry), Const(1));
        let to = self.add(by, Const(self.pc));
        self.jump(to, JumpKind::Goto);
    }

    fn event(&mut self, event: Event, arg: u32) {
        self.ops.push(Op::Event { event, arg: Const(arg) });
    }

    fn special(&mut self, to: Option<Reg>, number: u8, access: Access, value: Value, write: bool) {
        self.ops.push(Op::Special { to, number: number.into(), access, value, write });
    }

    fn mrs(&mut self, d: Reg, from: u8) {
        match from {
            // APSR alone needs nobody else.
            0 | 2 => {
                let mut all = Const(0);
                for (flag, by) in [(N, 31), (Z, 30), (C, 29), (V, 28), (Q, 27), (GE, 16)] {
                    let bit = self.math(Math::Sll, R(flag), Const(by));
                    all = self.math(Math::Or, all, bit);
                }
                self.set(d, all);
            }
            16..=19 => self.special(Some(d), from, Access::Set, Const(0), false),
            _ => self.event(Event::Core, CORE_MRS | u32::from(from) << 8 | u32::from(d) << 16),
        }
    }

    fn msr(&mut self, to: u8, mask: u8, n: Reg) {
        match to {
            0..=3 => {
                let flag = |l: &mut Lower, flag, by, bits| {
                    let down = l.math(Math::Srl, R(n), Const(by));
                    let v = l.math(Math::And, down, Const(bits));
                    l.set(flag, v);
                };
                if mask & 2 != 0 {
                    for (f, by) in [(N, 31), (Z, 30), (C, 29), (V, 28), (Q, 27)] {
                        if f != Q || self.core != Core::M0Plus {
                            flag(self, f, by, 1);
                        }
                    }
                }
                if mask & 1 != 0 {
                    flag(self, GE, 16, 15);
                }
            }
            // IPSR and EPSR cannot be written.
            5..=7 => {}
            16..=19 => self.special(None, to, Access::Write, R(n), true),
            _ => self.event(Event::Core, CORE_MSR | u32::from(to) << 8 | u32::from(n) << 16),
        }
    }

    fn one(&mut self, insn: &Insn) -> (Class, Option<ops::Table>) {
        let mut class = Class::Simple;
        let mut table = None;
        match *insn {
            Insn::Data { op, s, d, n, b } => self.data(op, s, d, n, b),
            Insn::Shift { shift, s, d, n, m } => self.shift(shift, s, d, n, m),
            Insn::Mov16 { top: false, d, imm } => self.set(d, Const(imm.into())),
            Insn::Mov16 { top: true, d, imm } => {
                let low = self.math(Math::And, R(d), Const(0xffff));
                let r = self.math(Math::Or, low, Const(u32::from(imm) << 16));
                self.set(d, r);
            }
            Insn::Adr { d, to } => self.set(d, Const(to)),
            Insn::Mul { s, d, n, m } => {
                class = Class::Multiply;
                let r = self.math(Math::Mul, R(n), R(m));
                if s {
                    self.negative_and_zero(r);
                }
                self.set(d, r);
            }
            Insn::Mla { d, n, m, a } | Insn::Mls { d, n, m, a } => {
                class = Class::MultiplyLong;
                let p = self.math(Math::Mul, R(n), R(m));
                let math = if matches!(insn, Insn::Mla { .. }) { Math::Add } else { Math::Sub };
                let r = self.math(math, R(a), p);
                self.set(d, r);
            }
            Insn::Div { signed, d, n, m } => {
                class = Class::Divide;
                self.ops.push(Op::Divisor(R(m)));
                let q = self.math(if signed { Math::Div } else { Math::Divu }, R(n), R(m));
                let r = self.choose(Condition::Test(Test::Eq, R(m), Const(0)), Const(0), q);
                self.set(d, r);
            }
            Insn::Product { what, d, n, m, a } => {
                class = Class::Multiply;
                self.product(what, d, n, m, a);
            }
            Insn::Long { what, lo, hi, n, m } => {
                class = Class::Multiply;
                self.long(what, lo, hi, n, m);
            }
            Insn::Extend { signed, what, d, n, m, rotate } => self.extend(signed, what, d, n, m, rotate),
            Insn::Insert { d, n, low, width } => {
                let mask = (!0 >> (32 - u32::from(width))) << low;
                let mut r = self.math(Math::And, R(d), Const(!mask));
                if let Some(n) = n {
                    let up = self.math(Math::Sll, R(n), Const(low.into()));
                    let part = self.math(Math::And, up, Const(mask));
                    r = self.math(Math::Or, r, part);
                }
                self.set(d, r);
            }
            Insn::Extract { signed, d, n, low, width } => {
                let up = self.math(Math::Sll, R(n), Const(u32::from(32 - low - width)));
                let r = self.math(if signed { Math::Sra } else { Math::Srl }, up, Const(u32::from(32 - width)));
                self.set(d, r);
            }
            Insn::Saturate { signed, d, bits, n, shift, by } => {
                let (v, _) = self.shifted(R(n), shift, by, false);
                let r = self.pure2(if signed { "nh_ssat" } else { "nh_usat" }, v, Const(bits.into()));
                let over = self.test(Test::Ne, r, v);
                self.saturated(over);
                self.set(d, r);
            }
            Insn::Saturate16 { signed, d, bits, n } => {
                let r = self.pure2(if signed { "nh_ssat16" } else { "nh_usat16" }, R(n), Const(bits.into()));
                let over = self.test(Test::Ne, r, R(n));
                self.saturated(over);
                self.set(d, r);
            }
            Insn::Bits { what, d, m } => {
                let name = match what {
                    Bits::Clz => "nh_clz",
                    Bits::Rbit => "nh_rbit",
                    Bits::Rev => "nh_rev",
                    Bits::Rev16 => "nh_rev16",
                    Bits::Revsh => "nh_revsh",
                };
                let r = self.pure2(name, R(m), Const(0));
                self.set(d, r);
            }
            Insn::Parallel { how, lanes, d, n, m } => self.parallel(how, lanes, d, n, m),
            Insn::Saturating { what, d, m, n } => self.saturating(what, d, m, n),
            Insn::Sel { d, n, m } => {
                let r = self.pure("nh_sel", [R(n), R(m), R(GE)]);
                self.set(d, r);
            }
            Insn::Pack { top, d, n, m, by } => {
                let (m, _) = self.shifted(R(m), if top { Shift::Asr } else { Shift::Lsl }, by, false);
                let (keep, take) = if top { (0xffff_0000, 0xffff) } else { (0xffff, 0xffff_0000) };
                let (n, m) = (self.math(Math::And, R(n), Const(keep)), self.math(Math::And, m, Const(take)));
                let r = self.math(Math::Or, n, m);
                self.set(d, r);
            }

            Insn::Load { size, signed, t, at, .. } => {
                class = Class::Load(1);
                let (address, back) = self.address(&at);
                if t == PC {
                    let kind = if at.n == SP && !at.before { JumpKind::Return } else { JumpKind::Goto };
                    self.load_pc(address, back.map(|b| (at.n, b)), kind);
                } else {
                    self.load_one(t, size, signed, address);
                    if let Some(back) = back {
                        self.set(at.n, back);
                    }
                }
            }
            Insn::Store { size, t, at, .. } => {
                class = Class::Store(1);
                let (address, back) = self.address(&at);
                self.store(R(t), size.bytes(), address, self.picky(size));
                if let Some(back) = back {
                    self.set(at.n, back);
                }
            }
            Insn::LoadLiteral { size, signed, t, from } => {
                class = Class::Load(1);
                let at = Address { base: Const(from), plus: 0 };
                if t == PC {
                    self.load_pc(at, None, JumpKind::Goto);
                } else {
                    self.load_one(t, size, signed, at);
                }
            }
            Insn::LoadDual { t, t2, at } => {
                class = Class::Load(2);
                let (address, back) = self.address(&at);
                let first = if t == at.n { self.temp() } else { t };
                self.load(first, 4, false, address, true);
                self.load(t2, 4, false, Address { plus: address.plus + 4, ..address }, true);
                if first != t {
                    self.set(t, R(first));
                }
                if let Some(back) = back {
                    self.set(at.n, back);
                }
            }
            Insn::LoadDualLiteral { t, t2, from } => {
                class = Class::Load(2);
                self.load(t, 4, false, Address { base: Const(from), plus: 0 }, true);
                self.load(t2, 4, false, Address { base: Const(from), plus: 4 }, true);
            }
            Insn::StoreDual { t, t2, at } => {
                class = Class::Store(2);
                let (address, back) = self.address(&at);
                self.store(R(t), 4, address, true);
                self.store(R(t2), 4, Address { plus: address.plus + 4, ..address }, true);
                if let Some(back) = back {
                    self.set(at.n, back);
                }
            }
            Insn::LoadMany { n, registers, down, back } => {
                // One cycle more than words.
                class = Class::Load(registers.count_ones() as u8);
                self.load_many(n, registers, down, back);
            }
            Insn::StoreMany { n, registers, down, back } => {
                class = Class::Store(registers.count_ones() as u8);
                self.store_many(n, registers, down, back);
            }
            // One core sees its accesses in their order anyway; these want an address that is aligned.
            Insn::LoadOrdered { size, t, n } => {
                class = Class::Load(1);
                self.load(t, size.bytes(), false, Address::of(n, 0), size != Size::Byte);
            }
            Insn::StoreOrdered { size, t, n } => {
                class = Class::Store(1);
                self.store(R(t), size.bytes(), Address::of(n, 0), size != Size::Byte);
            }
            Insn::LoadExclusive { size, t, n, plus, .. } => {
                class = Class::Load(1);
                self.load(t, size.bytes(), false, Address::of(n, plus as i32), size != Size::Byte);
                self.set(MONITOR, Const(1));
            }
            Insn::StoreExclusive { size, d, t, n, plus, .. } => {
                class = Class::Store(1);
                self.store_exclusive(size, d, t, n, plus);
            }
            Insn::ClearExclusive => self.set(MONITOR, Const(0)),
            Insn::Preload { .. } => {}

            Insn::Branch { condition, to } => {
                if let Some(flags) = condition_of(condition) {
                    self.ops.push(Op::When(Condition::Flags(flags)));
                }
                self.jump(Const(to), JumpKind::Goto);
            }
            Insn::Call { to } => {
                self.set(LR, Const(self.next | 1));
                self.jump(Const(to), JumpKind::Call);
            }
            Insn::Bx { m } => self.interwork(R(m), if m == LR { JumpKind::Return } else { JumpKind::Goto }),
            Insn::Blx { m } => {
                let to = self.math(Math::Xor, R(m), Const(1));
                self.set(LR, Const(self.next | 1));
                self.jump(to, JumpKind::Call);
            }
            Insn::Table { half, n, m } => {
                class = Class::Load(1);
                self.table(half, n, m);
                table = (n == PC).then_some(ops::Table { base: self.pc, bytes: if half { 2 } else { 1 } });
            }
            Insn::Cbz { zero, n, to } => {
                let test = if zero { Test::Eq } else { Test::Ne };
                self.ops.push(Op::When(Condition::Test(test, R(n), Const(0))));
                self.jump(Const(to), JumpKind::Goto);
            }
            Insn::It { .. } => {}
            Insn::Hint(hint) => match hint {
                Hint::Wfi => {
                    class = Class::Event;
                    self.event(Event::Wait, 0);
                }
                Hint::Wfe => {
                    class = Class::Event;
                    self.event(Event::WaitEvent, 0);
                }
                Hint::Sev => {
                    class = Class::Event;
                    self.event(Event::Core, CORE_SEV);
                }
                Hint::Nop | Hint::Yield | Hint::Other(_) => {}
            },
            Insn::Barrier(..) => class = Class::Barrier,
            Insn::Svc(n) => {
                class = Class::Event;
                self.event(Event::Call, n.into());
            }
            Insn::Bkpt(n) => {
                class = Class::Event;
                self.event(Event::Break, n.into());
            }
            Insn::Udf(n) => {
                class = Class::Event;
                self.event(Event::Illegal, if n < 0x100 { 0xde00 | u32::from(n) } else { 0xf7f0_a000 | u32::from(n) });
            }
            Insn::Cps { enable, i, f } => {
                class = Class::Special;
                let access = if enable { Access::Clear } else { Access::Set };
                for number in [(i, 16), (f, 19)].into_iter().filter(|x| x.0).map(|x| x.1) {
                    self.special(None, number, access, Const(1), true);
                }
            }
            Insn::Coprocessor(w) => {
                class = Class::Event;
                self.event(Event::Core, CORE_COPROCESSOR | w >> 28 & 1 | !w >> 24 & 2 | w << 8);
            }
            Insn::TestTarget { d, n, user, other } => {
                class = Class::Event;
                let form = u32::from(user) | u32::from(other) << 1;
                self.event(Event::Core, CORE_TEST_TARGET | form << 8 | u32::from(d) << 16 | u32::from(n) << 20);
            }
            Insn::Mrs { d, from } => {
                class = Class::Special;
                self.mrs(d, from);
            }
            Insn::Msr { to, mask, n } => {
                class = Class::Special;
                self.msr(to, mask, n);
            }
            _ => class = self.float(insn),
        }
        (class, table)
    }

    fn negated(&mut self, v: Value) -> Value {
        self.math(Math::Xor, v, Const(0x8000_0000))
    }

    fn float3(&mut self, op: Float3, d: Single, n: Single, m: Single) -> Class {
        let [d0, n, m] = [d, n, m].map(|s| R(FLOAT + s));
        let (r, class) = match op {
            Float3::Add => (self.pure2("nh_fadd", n, m), Class::Float),
            Float3::Sub => (self.pure2("nh_fsub", n, m), Class::Float),
            Float3::Mul => (self.pure2("nh_fmul", n, m), Class::FloatMultiply),
            Float3::Nmul => {
                let p = self.pure2("nh_fmul", n, m);
                (self.negated(p), Class::FloatMultiply)
            }
            Float3::Div => (self.pure2("nh_fdiv", n, m), Class::FloatDivide),
            // Rounded after the product and after the sum.
            Float3::Mla | Float3::Mls | Float3::Nmla | Float3::Nmls => {
                let mut p = self.pure2("nh_fmul", n, m);
                if matches!(op, Float3::Mls | Float3::Nmla) {
                    p = self.negated(p);
                }
                let d0 = if matches!(op, Float3::Nmla | Float3::Nmls) { self.negated(d0) } else { d0 };
                (self.pure2("nh_fadd", d0, p), Class::FloatChain)
            }
            Float3::Fma | Float3::Fms | Float3::Fnma | Float3::Fnms => {
                let n = if matches!(op, Float3::Fms | Float3::Fnma) { self.negated(n) } else { n };
                let d0 = if matches!(op, Float3::Fnma | Float3::Fnms) { self.negated(d0) } else { d0 };
                (self.pure("nh_ffma", [d0, n, m]), Class::FloatChain)
            }
            Float3::Maxnm => (self.pure2("nh_fmaxnm", n, m), Class::Float),
            Float3::Minnm => (self.pure2("nh_fminnm", n, m), Class::Float),
        };
        self.set(FLOAT + d, r);
        class
    }

    fn convert(&mut self, what: Convert, d: Single, m: Single) {
        let (old, m) = (R(FLOAT + d), R(FLOAT + m));
        let half = |l: &mut Lower, top: bool, v| if top { l.math(Math::Srl, v, Const(16)) } else { l.math(Math::And, v, Const(0xffff)) };
        let fixed = |l: &mut Lower, name, bits: u8, fraction: u8| l.pure(name, [m, Const(bits.into()), Const(fraction.into())]);
        let r = match what {
            Convert::FromInt { signed: true } => self.pure2("nh_from_signed", m, Const(0)),
            Convert::FromInt { signed: false } => self.pure2("nh_from_unsigned", m, Const(0)),
            Convert::ToInt { signed: true, zero: true } => self.pure2("nh_to_signed", m, Const(0)),
            Convert::ToInt { signed: false, zero: true } => self.pure2("nh_to_unsigned", m, Const(0)),
            Convert::ToInt { signed: true, zero: false } => self.pure2("nh_round_signed", m, Const(0)),
            Convert::ToInt { signed: false, zero: false } => self.pure2("nh_round_unsigned", m, Const(0)),
            Convert::Rounded { signed, round } => {
                let whole = self.rounded(m, round);
                self.pure2(if signed { "nh_to_signed" } else { "nh_to_unsigned" }, whole, Const(0))
            }
            Convert::FromFixed { signed: true, bits, fraction } => fixed(self, "nh_from_fixed", bits, fraction),
            Convert::FromFixed { signed: false, bits, fraction } => fixed(self, "nh_from_fixed_unsigned", bits, fraction),
            Convert::ToFixed { signed: true, bits, fraction } => fixed(self, "nh_to_fixed", bits, fraction),
            Convert::ToFixed { signed: false, bits, fraction } => fixed(self, "nh_to_fixed_unsigned", bits, fraction),
            Convert::FromHalf { top } => {
                let v = half(self, top, m);
                self.pure2("nh_from_half", v, Const(0))
            }
            Convert::ToHalf { top } => {
                let mut v = self.pure2("nh_to_half", m, Const(0));
                if top {
                    v = self.math(Math::Sll, v, Const(16));
                }
                let rest = self.math(Math::And, old, Const(if top { 0xffff } else { 0xffff_0000 }));
                self.math(Math::Or, rest, v)
            }
        };
        self.set(FLOAT + d, r);
    }

    /// FPSCR rounds to the nearest: the model of the core refuses other modes.
    fn rounded(&mut self, v: Value, round: Round) -> Value {
        let name = match round {
            Round::A => "nh_frinta",
            Round::N | Round::R | Round::X => "nh_frintn",
            Round::P => "nh_frintp",
            Round::M => "nh_frintm",
            Round::Z => "nh_frintz",
        };
        self.pure2(name, v, Const(0))
    }

    fn float_many(&mut self, what: Singles, at: Address, load: bool) {
        for i in 0..what.count {
            let (s, at) = (FLOAT + what.first + i, Address { plus: at.plus + 4 * i32::from(i), ..at });
            if load { self.load(s, 4, false, at, true) } else { self.store(R(s), 4, at, true) }
        }
    }

    fn float(&mut self, insn: &Insn) -> Class {
        match *insn {
            Insn::Float3 { op, d, n, m } => return self.float3(op, d, n, m),
            Insn::Float2 { op, d, m } => {
                let v = R(FLOAT + m);
                let r = match op {
                    Float2::Mov => v,
                    Float2::Abs => self.math(Math::And, v, Const(0x7fff_ffff)),
                    Float2::Neg => self.negated(v),
                    Float2::Sqrt => self.pure2("nh_fsqrt", v, Const(0)),
                    Float2::Round(round) => self.rounded(v, round),
                };
                self.set(FLOAT + d, r);
                return if op == Float2::Sqrt { Class::FloatDivide } else { Class::Float };
            }
            Insn::FloatImm { d, bits } => self.set(FLOAT + d, Const(bits)),
            Insn::FloatChoose { condition, d, n, m } => {
                let when = Condition::Flags(condition_of(condition).expect("one of four"));
                let v = self.choose(when, R(FLOAT + n), R(FLOAT + m));
                self.set(FLOAT + d, v);
            }
            Insn::FloatCompare { d, m, .. } => {
                let flags = self.pure2("nh_fcmp", R(FLOAT + d), m.map_or(Const(0), |m| R(FLOAT + m)));
                let rest = self.math(Math::And, R(FPSCR), Const(0x0fff_ffff));
                let all = self.math(Math::Or, rest, flags);
                self.set(FPSCR, all);
            }
            Insn::Convert { what, d, m } => self.convert(what, d, m),
            Insn::FloatLoad { what, n, plus } => {
                self.float_many(what, Address::of(n, plus), true);
                return Class::Load(what.count);
            }
            Insn::FloatStore { what, n, plus } => {
                self.float_many(what, Address::of(n, plus), false);
                return Class::Store(what.count);
            }
            Insn::FloatLoadLiteral { what, from } => {
                self.float_many(what, Address { base: Const(from), plus: 0 }, true);
                return Class::Load(what.count);
            }
            Insn::FloatLoadMany { what, n, down, back } | Insn::FloatStoreMany { what, n, down, back } => {
                let load = matches!(insn, Insn::FloatLoadMany { .. });
                let total = 4 * i32::from(what.count);
                let total = if down { -total } else { total };
                if back && n == SP {
                    self.limited(Address::of(n, total));
                }
                self.float_many(what, Address::of(n, total.min(0)), load);
                if back {
                    self.set_sum(n, total);
                }
                return if load { Class::Load(what.count) } else { Class::Store(what.count) };
            }
            Insn::FloatToCore { t, n, .. } => self.set(t, R(FLOAT + n)),
            Insn::CoreToFloat { t, n, .. } => self.set(FLOAT + n, R(t)),
            Insn::FloatsToCore { t, t2, m, .. } => {
                self.set(t, R(FLOAT + m));
                self.set(t2, R(FLOAT + m + 1));
            }
            Insn::CoreToFloats { t, t2, m, .. } => {
                self.set(FLOAT + m, R(t));
                self.set(FLOAT + m + 1, R(t2));
            }
            Insn::Vmrs { t: PC } => {
                for (flag, by) in [(N, 31), (Z, 30), (C, 29), (V, 28)] {
                    let down = self.math(Math::Srl, R(FPSCR), Const(by));
                    let v = self.math(Math::And, down, Const(1));
                    self.set(flag, v);
                }
            }
            Insn::Vmrs { t } => self.set(t, R(FPSCR)),
            Insn::Vmsr { t } => {
                let v = self.math(Math::And, R(t), Const(0xf000_009f));
                let modes = self.math(Math::And, R(t), Const(MODES));
                self.set(FPSCR, v);
                self.ops.push(Op::When(Condition::Test(Test::Ne, modes, Const(0))));
                self.event(Event::Core, CORE_FLOAT_MODE);
            }
            _ => unreachable!("{insn:?} does not belong to the floating-point unit"),
        }
        Class::Float
    }
}

/// None for always.
fn condition_of(number: u8) -> Option<Flags> {
    use Flags::*;
    [Eq, Ne, Hs, Lo, Mi, Pl, Vs, Vc, Hi, Ls, Ge, Lt, Gt, Le].get(usize::from(number)).copied()
}

/// The instruction of `length` bytes at `at`, with the conditions `state` of an IT before it.
pub fn lower(core: Core, insn: &Insn, length: u32, at: u32, state: u8) -> Inst {
    let mut l = Lower { core, next: at.wrapping_add(length), pc: at.wrapping_add(4), ops: Vec::new(), temps: 0 };
    if let Some(flags) = condition_of(state >> 4).filter(|_| state != 0) {
        l.ops.push(Op::When(Condition::Flags(flags)));
    }
    let (class, table) = l.one(insn);
    let context = if let Insn::It { state } = insn { *state } else { advanced(state) };
    Inst { length, class, ops: l.ops, context, table, across: 0 }
}
