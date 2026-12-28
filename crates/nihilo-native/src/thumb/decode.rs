//! From bytes to instructions, after the encodings in chapters A5 and A7 of the Armv7-M Architecture
//! Reference Manual (ARM DDI 0403E), A5 and A6 of the Armv6-M one (ARM DDI 0419E), and C2 of the
//! Armv8-M one (ARM DDI 0553) for what that adds.
//!
//! What the manuals call UNPREDICTABLE is no instruction here: no compiler writes it, and to run it
//! would claim to know what it does.

use super::insn::*;

const SP: Reg = 13;
const PC: Reg = 15;

/// Where an instruction stands among those that an IT made conditional.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub conditional: bool,
    pub last: bool,
}

impl Place {
    pub const FREE: Place = Place { conditional: false, last: false };
    /// Nothing conditional may follow one that changes where the program goes.
    fn may_jump(self) -> bool {
        !self.conditional || self.last
    }
}

fn low(half: u16, at: u32) -> Reg {
    (half >> at & 7) as Reg
}

fn four(word: u32, at: u32) -> Reg {
    (word >> at & 15) as Reg
}

fn bit(word: u32, at: u32) -> bool {
    word >> at & 1 != 0
}

/// `ok` or nothing.
fn only(ok: bool, insn: Insn) -> Option<Insn> {
    ok.then_some(insn)
}

/// A number of `bits` bits with a sign.
fn signed(value: u32, bits: u32) -> i32 {
    (value << (32 - bits)) as i32 >> (32 - bits)
}

fn bad(r: Reg) -> bool {
    r == SP || r == PC
}

fn plain(m: Reg) -> Operand {
    Operand::Reg { m, shift: Shift::Lsl, by: 0 }
}

fn imm(value: u32) -> Operand {
    Operand::Imm { value, carry: None }
}

fn offset(n: Reg, by: i32) -> At {
    At { n, offset: Offset::Imm(by), before: true, back: false }
}

/// DecodeImmShift
fn shifted(kind: u32, by: u32) -> (Shift, u8) {
    match (kind & 3, by) {
        (0, _) => (Shift::Lsl, by as u8),
        (1, 0) => (Shift::Lsr, 32),
        (1, _) => (Shift::Lsr, by as u8),
        (2, 0) => (Shift::Asr, 32),
        (2, _) => (Shift::Asr, by as u8),
        (_, 0) => (Shift::Rrx, 1),
        _ => (Shift::Ror, by as u8),
    }
}

/// ThumbExpandImm_C, of `i:imm3:imm8`
fn expanded(imm12: u32) -> Option<Operand> {
    let byte = imm12 & 0xff;
    let value = match imm12 >> 8 & 15 {
        0 => byte,
        1..=3 if byte == 0 => return None,
        1 => byte << 16 | byte,
        2 => byte << 24 | byte << 8,
        3 => byte * 0x0101_0101,
        _ => {
            let value = (0x80 | byte & 0x7f).rotate_right(imm12 >> 7);
            return Some(Operand::Imm { value, carry: Some(value >> 31 != 0) });
        }
    };
    Some(imm(value))
}

/// An instruction of two bytes at `at`.
pub fn short(h: u16, at: u32, place: Place) -> Option<Insn> {
    let (s, pc) = (!place.conditional, at.wrapping_add(4));
    let (d, n, m) = (low(h, 0), low(h, 3), low(h, 6));
    let (byte, dn) = (u32::from(h & 0xff), low(h, 8));
    let data = |op, d, n, b| Insn::Data { op, s, d, n, b };
    Some(match h >> 11 {
        0..=2 => {
            let (shift, by) = shifted(u32::from(h >> 11), u32::from(h >> 6 & 31));
            // Without a shift it is MOVS, which has no form for use behind an IT.
            return only(s || h >> 6 != 0, data(Data::Mov, d, 0, Operand::Reg { m: n, shift, by }));
        }
        3 => {
            let b = if h & 0x400 == 0 { plain(m) } else { imm(m.into()) };
            data(if h & 0x200 == 0 { Data::Add } else { Data::Sub }, d, n, b)
        }
        4 => data(Data::Mov, dn, 0, imm(byte)),
        5 => Insn::Data { op: Data::Cmp, s: true, d: 0, n: dn, b: imm(byte) },
        6 => data(Data::Add, dn, dn, imm(byte)),
        7 => data(Data::Sub, dn, dn, imm(byte)),
        8 if h & 0x400 == 0 => {
            let shift = |shift| Insn::Shift { shift, s, d, n: d, m: n };
            let test = |op| Insn::Data { op, s: true, d: 0, n: d, b: plain(n) };
            match h >> 6 & 15 {
                0 => data(Data::And, d, d, plain(n)),
                1 => data(Data::Eor, d, d, plain(n)),
                2 => shift(Shift::Lsl),
                3 => shift(Shift::Lsr),
                4 => shift(Shift::Asr),
                5 => data(Data::Adc, d, d, plain(n)),
                6 => data(Data::Sbc, d, d, plain(n)),
                7 => shift(Shift::Ror),
                8 => test(Data::Tst),
                9 => data(Data::Rsb, d, n, imm(0)),
                10 => test(Data::Cmp),
                11 => test(Data::Cmn),
                12 => data(Data::Orr, d, d, plain(n)),
                13 => Insn::Mul { s, d, n, m: d },
                14 => data(Data::Bic, d, d, plain(n)),
                _ => data(Data::Mvn, d, 0, plain(n)),
            }
        }
        8 => {
            let (dn, m) = ((h >> 4 & 8) as Reg | d, (h >> 3 & 15) as Reg);
            let goes = dn != PC || place.may_jump();
            match h >> 8 & 3 {
                0 => return only(goes && (dn != PC || m != PC), Insn::Data { op: Data::Add, s: false, d: dn, n: dn, b: plain(m) }),
                1 => {
                    return only(
                        (dn >= 8 || m >= 8) && dn != PC && m != PC,
                        Insn::Data { op: Data::Cmp, s: true, d: 0, n: dn, b: plain(m) },
                    );
                }
                2 => return only(goes, Insn::Data { op: Data::Mov, s: false, d: dn, n: 0, b: plain(m) }),
                _ => {
                    let insn = if h & 0x80 == 0 { Insn::Bx { m } } else { Insn::Blx { m } };
                    return only(h & 7 == 0 && m != PC && place.may_jump(), insn);
                }
            }
        }
        9 => Insn::LoadLiteral { size: Size::Word, signed: false, t: dn, from: (pc & !3).wrapping_add(4 * byte) },
        10 | 11 => {
            let at = At { n, offset: Offset::Reg(m, 0), before: true, back: false };
            let store = |size| Insn::Store { size, t: d, at, user: false };
            let load = |size, signed| Insn::Load { size, signed, t: d, at, user: false };
            match h >> 9 & 7 {
                0 => store(Size::Word),
                1 => store(Size::Half),
                2 => store(Size::Byte),
                3 => load(Size::Byte, true),
                4 => load(Size::Word, false),
                5 => load(Size::Half, false),
                6 => load(Size::Byte, false),
                _ => load(Size::Half, true),
            }
        }
        12..=17 => {
            let size = [Size::Word, Size::Byte, Size::Half][usize::from(h >> 12) - 6];
            let at = offset(n, i32::from(h >> 6 & 31) * size.bytes() as i32);
            if h & 0x800 == 0 {
                Insn::Store { size, t: d, at, user: false }
            } else {
                Insn::Load { size, signed: false, t: d, at, user: false }
            }
        }
        18 => Insn::Store { size: Size::Word, t: dn, at: offset(SP, 4 * byte as i32), user: false },
        19 => Insn::Load { size: Size::Word, signed: false, t: dn, at: offset(SP, 4 * byte as i32), user: false },
        20 => Insn::Adr { d: dn, to: (pc & !3).wrapping_add(4 * byte) },
        21 => Insn::Data { op: Data::Add, s: false, d: dn, n: SP, b: imm(4 * byte) },
        22 | 23 => return miscellaneous(h, pc, place),
        24 => return only(byte != 0, Insn::StoreMany { n: dn, registers: byte as u16, down: false, back: true }),
        25 => return only(byte != 0, Insn::LoadMany { n: dn, registers: byte as u16, down: false, back: byte >> dn & 1 == 0 }),
        26 | 27 => match (h >> 8 & 15) as u8 {
            14 => Insn::Udf(byte as u16),
            15 => Insn::Svc(byte as u8),
            condition => return only(!place.conditional, Insn::Branch { condition, to: pc.wrapping_add_signed(2 * signed(byte, 8)) }),
        },
        28 => return only(place.may_jump(), Insn::Branch { condition: 14, to: pc.wrapping_add_signed(2 * signed(u32::from(h), 11)) }),
        _ => return None,
    })
}

/// 1011....
fn miscellaneous(h: u16, pc: u32, place: Place) -> Option<Insn> {
    let (d, m) = (low(h, 0), low(h, 3));
    let list = h & 0xff;
    match h >> 8 & 15 {
        0 => {
            let op = if h & 0x80 == 0 { Data::Add } else { Data::Sub };
            Some(Insn::Data { op, s: false, d: SP, n: SP, b: imm(4 * u32::from(h & 0x7f)) })
        }
        1 | 3 | 9 | 11 => {
            let by = u32::from(h >> 3 & 0x40 | h >> 2 & 0x3e);
            only(!place.conditional, Insn::Cbz { zero: h & 0x800 == 0, n: d, to: pc.wrapping_add(by) })
        }
        2 => {
            let what = if h & 0x40 == 0 { Extend::Half } else { Extend::Byte };
            Some(Insn::Extend { signed: h & 0x80 == 0, what, d, n: None, m, rotate: 0 })
        }
        4 | 5 => {
            let registers = list | (h & 0x100) << 6;
            only(registers != 0, Insn::StoreMany { n: SP, registers, down: true, back: true })
        }
        6 => {
            let (i, f) = (h & 2 != 0, h & 1 != 0);
            only(h & 0xe8 == 0x60 && h & 4 == 0 && (i || f) && !place.conditional, Insn::Cps { enable: h & 0x10 == 0, i, f })
        }
        10 => {
            let what = [Some(Bits::Rev), Some(Bits::Rev16), None, Some(Bits::Revsh)][usize::from(h >> 6 & 3)]?;
            Some(Insn::Bits { what, d, m })
        }
        12 | 13 => {
            let registers = list | (h & 0x100) << 7;
            let goes = registers >> 15 == 0 || place.may_jump();
            only(registers != 0 && goes, Insn::LoadMany { n: SP, registers, down: false, back: true })
        }
        14 => Some(Insn::Bkpt(list as u8)),
        15 if h & 15 == 0 => Some(Insn::Hint(hint((h >> 4 & 15) as u8))),
        15 => {
            let first = h >> 4 & 15;
            let always = first == 14 && (h & 15).count_ones() != 1;
            only(first != 15 && !always && !place.conditional, Insn::It { state: list as u8 })
        }
        _ => None,
    }
}

fn hint(number: u8) -> Hint {
    match number {
        0 => Hint::Nop,
        1 => Hint::Yield,
        2 => Hint::Wfe,
        3 => Hint::Wfi,
        4 => Hint::Sev,
        n => Hint::Other(n),
    }
}

/// Whether two more bytes belong to the instruction that begins with these.
pub fn is_long(h: u16) -> bool {
    h >> 11 >= 0b11101
}

/// An instruction of four bytes at `at`, the first two of them in the upper half.
pub fn long(w: u32, at: u32, place: Place) -> Option<Insn> {
    let pc = at.wrapping_add(4);
    if w >> 26 & 3 == 3 && four(w, 8) < 8 {
        return coprocessor(w);
    }
    match w >> 25 {
        0b1110100 if bit(w, 22) => dual(w, pc, place),
        0b1110100 => many(w, place),
        0b1110101 => register(w),
        0b1110110 | 0b1110111 => super::float::decode(w, pc),
        0b1111111 => super::float::unconditional(w, place),
        0b1111000..=0b1111011 if bit(w, 15) => control(w, pc, place),
        0b1111000 | 0b1111010 => immediate(w),
        0b1111001 | 0b1111011 => number(w, pc),
        0b1111100 => single(w, pc, place),
        0b1111101 if bit(w, 24) => multiply(w),
        0b1111101 => other(w),
        _ => None,
    }
}

/// C2.4.40 of the Armv8-M manual and those around it. LDC and STC, with which a coprocessor would speak to the
/// memory, are missing: no chip here has one for them.
fn coprocessor(w: u32) -> Option<Insn> {
    let (t, t2, load) = (four(w, 12), four(w, 16), bit(w, 20));
    let fine = match w >> 24 & 3 {
        2 if !bit(w, 4) => true,
        2 => t != SP && (load || t != PC),
        0 if w >> 21 & 7 == 2 => !bad(t) && !bad(t2) && !(load && t == t2),
        _ => false,
    };
    only(fine, Insn::Coprocessor(w))
}

/// A5.3.5
fn many(w: u32, place: Place) -> Option<Insn> {
    let (n, registers, back, load) = (four(w, 16), w as u16, bit(w, 21), bit(w, 20));
    let down = match w >> 23 & 3 {
        1 => false,
        2 => true,
        _ => return None,
    };
    let inside = back && registers >> n & 1 != 0;
    let forbidden = if load { 0x2000 } else { 0xa000 };
    let both = load && registers >> 14 == 3;
    let goes = !load || registers >> 15 == 0 || place.may_jump();
    let fine = n != PC && registers.count_ones() >= 2 && registers & forbidden == 0 && !inside && !both && goes;
    only(fine, if load { Insn::LoadMany { n, registers, down, back } } else { Insn::StoreMany { n, registers, down, back } })
}

/// A5.3.6
fn dual(w: u32, pc: u32, place: Place) -> Option<Insn> {
    let (n, t, t2) = (four(w, 16), four(w, 12), four(w, 8));
    let (before, up, back, load) = (bit(w, 24), bit(w, 23), bit(w, 21), bit(w, 20));
    let by = 4 * (w & 0xff);
    if before || back {
        let by = if up { by as i32 } else { -(by as i32) };
        let at = At { n, offset: Offset::Imm(by), before, back };
        let registers = !bad(t) && !bad(t2) && !(back && (n == t || n == t2));
        return match (load, n == PC) {
            (true, true) => only(registers && t != t2 && !back, Insn::LoadDualLiteral { t, t2, from: (pc & !3).wrapping_add_signed(by) }),
            (true, false) => only(registers && t != t2, Insn::LoadDual { t, t2, at }),
            (false, _) => only(registers && n != PC, Insn::StoreDual { t, t2, at }),
        };
    }
    if !up {
        return match load {
            true => only(!bad(t) && n != PC && t2 == 15, Insn::LoadExclusive { size: Size::Word, t, n, plus: by, ordered: false }),
            false if t == PC && w & 0x3f == 0 => {
                only(n != PC && !bad(t2), Insn::TestTarget { d: t2, n, user: bit(w, 6), other: bit(w, 7) })
            }
            false => {
                let fine = !bad(t) && !bad(t2) && n != PC && t2 != n && t2 != t;
                only(fine, Insn::StoreExclusive { size: Size::Word, d: t2, t, n, plus: by, ordered: false })
            }
        };
    }
    let last = four(w, 0);
    match (w >> 4 & 15, load) {
        (half @ (0 | 1), true) => {
            only(t == 15 && t2 == 0 && n != SP && !bad(last) && place.may_jump(), Insn::Table { half: half == 1, n, m: last })
        }
        // The upper two bits: 1 exclusive, 2 ordered, 3 both.
        (how @ (4 | 5 | 8..=10 | 12..=14), _) => {
            let size = [Size::Byte, Size::Half, Size::Word][how as usize & 3];
            let ordered = how & 8 != 0;
            let fine = !bad(t) && n != PC && t2 == 15;
            if how & 4 == 0 {
                let insn = if load { Insn::LoadOrdered { size, t, n } } else { Insn::StoreOrdered { size, t, n } };
                return only(fine && last == 15, insn);
            }
            if load {
                return only(fine && last == 15, Insn::LoadExclusive { size, t, n, plus: 0, ordered });
            }
            let fine = fine && !bad(last) && last != n && last != t;
            only(fine, Insn::StoreExclusive { size, d: last, t, n, plus: 0, ordered })
        }
        _ => None,
    }
}

/// The operations that the tables A5-10 and A5-22 share. `n` and `d` of 15 make others of some.
fn operation(number: u32, s: bool, n: Reg, d: Reg) -> Option<Data> {
    let tests = d == PC && s;
    Some(match number {
        0 if tests => Data::Tst,
        0 => Data::And,
        1 => Data::Bic,
        2 if n == PC => Data::Mov,
        2 => Data::Orr,
        3 if n == PC => Data::Mvn,
        3 => Data::Orn,
        4 if tests => Data::Teq,
        4 => Data::Eor,
        8 if tests => Data::Cmn,
        8 => Data::Add,
        10 => Data::Adc,
        11 => Data::Sbc,
        13 if tests => Data::Cmp,
        13 => Data::Sub,
        14 => Data::Rsb,
        _ => return None,
    })
}

/// Which registers an operation takes, beside the second operand. The stack pointer goes into sums only.
fn takes(op: Data, d: Reg, n: Reg, small_shift: bool) -> bool {
    match op {
        Data::Mov | Data::Mvn => !bad(d),
        Data::Tst | Data::Teq => !bad(n),
        Data::Cmn | Data::Cmp => n != PC,
        Data::Add | Data::Sub => n != PC && d != PC && (d != SP || n == SP && small_shift),
        _ => !bad(d) && !bad(n),
    }
}

/// A5.3.11
fn register(w: u32) -> Option<Insn> {
    let (number, s, n, d, m) = (w >> 21 & 15, bit(w, 20), four(w, 16), four(w, 8), four(w, 0));
    let by = w >> 10 & 0x1c | w >> 6 & 3;
    if bit(w, 15) {
        return None;
    }
    if number == 6 {
        let top = bit(w, 5);
        let by = if top && by == 0 { 32 } else { by as u8 };
        return only(!s && !bit(w, 4) && !bad(d) && !bad(n) && !bad(m), Insn::Pack { top, d, n, m, by });
    }
    let op = operation(number, s, n, d)?;
    let (shift, by) = shifted(w >> 4, by);
    let insn = Insn::Data { op, s, d, n, b: Operand::Reg { m, shift, by } };
    if op == Data::Mov && !s && shift == Shift::Lsl && by == 0 {
        return only(d != PC && m != PC && !(d == SP && m == SP), insn);
    }
    only(!bad(m) && takes(op, d, n, shift == Shift::Lsl && by <= 3), insn)
}

fn imm12(w: u32) -> u32 {
    w >> 15 & 0x800 | w >> 4 & 0x700 | w & 0xff
}

/// A5.3.1
fn immediate(w: u32) -> Option<Insn> {
    let (s, n, d) = (bit(w, 20), four(w, 16), four(w, 8));
    let op = operation(w >> 21 & 15, s, n, d)?;
    only(takes(op, d, n, true), Insn::Data { op, s, d, n, b: expanded(imm12(w))? })
}

/// A5.3.3
fn number(w: u32, pc: u32) -> Option<Insn> {
    let (n, d) = (four(w, 16), four(w, 8));
    let value = imm12(w);
    let by = (w >> 10 & 0x1c | w >> 6 & 3) as u8;
    let last = (w & 31) as u8;
    let half = (w >> 4 & 0xf000 | value) as u16;
    // Two bits that have to be 0 in fields of bits.
    let clean = !bit(w, 26) && !bit(w, 5);
    match w >> 20 & 31 {
        0 if n == PC => only(!bad(d), Insn::Adr { d, to: (pc & !3).wrapping_add(value) }),
        10 if n == PC => only(!bad(d), Insn::Adr { d, to: (pc & !3).wrapping_sub(value) }),
        op @ (0 | 10) => {
            let op = if op == 0 { Data::Add } else { Data::Sub };
            only(takes(op, d, n, true), Insn::Data { op, s: false, d, n, b: imm(value) })
        }
        4 => only(!bad(d), Insn::Mov16 { top: false, d, imm: half }),
        12 => only(!bad(d), Insn::Mov16 { top: true, d, imm: half }),
        op @ (16 | 18 | 24 | 26) => {
            let signed = op < 24;
            if op & 2 != 0 && by == 0 {
                let bits = (w & 15) as u8 + u8::from(signed);
                return only(clean && !bit(w, 4) && !bad(d) && !bad(n), Insn::Saturate16 { signed, d, bits, n });
            }
            let shift = if op & 2 == 0 { Shift::Lsl } else { Shift::Asr };
            only(clean && !bad(d) && !bad(n), Insn::Saturate { signed, d, bits: last + u8::from(signed), n, shift, by })
        }
        op @ (20 | 28) => {
            only(clean && !bad(d) && !bad(n) && by + last < 32, Insn::Extract { signed: op == 20, d, n, low: by, width: last + 1 })
        }
        22 => {
            let n = if n == PC { None } else { Some(n) };
            only(clean && !bad(d) && n != Some(SP) && last >= by, Insn::Insert { d, n, low: by, width: (last + 1).wrapping_sub(by) })
        }
        _ => None,
    }
}

/// A5.3.4
fn control(w: u32, pc: u32, place: Place) -> Option<Insn> {
    let (sign, j1, j2) = (w >> 26 & 1, w >> 13 & 1, w >> 11 & 1);
    if bit(w, 12) {
        let far = sign << 24 | (j1 ^ sign ^ 1) << 23 | (j2 ^ sign ^ 1) << 22 | (w >> 16 & 0x3ff) << 12 | (w & 0x7ff) << 1;
        let to = pc.wrapping_add_signed(signed(far, 25));
        return only(place.may_jump(), if bit(w, 14) { Insn::Call { to } } else { Insn::Branch { condition: 14, to } });
    }
    if bit(w, 14) {
        return None;
    }
    let condition = four(w, 22);
    if condition < 14 {
        let by = sign << 20 | j2 << 19 | j1 << 18 | (w >> 16 & 0x3f) << 12 | (w & 0x7ff) << 1;
        return only(!place.conditional, Insn::Branch { condition, to: pc.wrapping_add_signed(signed(by, 21)) });
    }
    let (n, d, special) = (four(w, 16), four(w, 8), (w & 0xff) as u8);
    match w >> 20 & 0x7f {
        0x38 => {
            let mask = (w >> 10 & 3) as u8;
            let fine = !bit(w, 13) && w & 0x300 == 0 && !bad(n) && mask != 0 && (mask == 2 || special < 4);
            only(fine && is_special(special), Insn::Msr { to: special, mask, n })
        }
        0x3a if w & 0xffff_ff00 == 0xf3af_8000 => {
            let number = special;
            // DBG has a range of its own.
            Some(Insn::Hint(if number < 0xf0 { hint(number) } else { Hint::Other(number) }))
        }
        0x3b if w & 0xffff_ff00 == 0xf3bf_8f00 => match special >> 4 {
            2 => only(special & 15 == 15, Insn::ClearExclusive),
            4 => Some(Insn::Barrier(Barrier::Dsb, special & 15)),
            5 => Some(Insn::Barrier(Barrier::Dmb, special & 15)),
            6 => Some(Insn::Barrier(Barrier::Isb, special & 15)),
            _ => None,
        },
        0x3e => only(n == 15 && !bit(w, 13) && !bad(d) && is_special(special), Insn::Mrs { d, from: special }),
        0x7f if bit(w, 13) => Some(Insn::Udf((w >> 4 & 0xf000 | w & 0xfff) as u16)),
        _ => None,
    }
}

/// B5.1.1
fn is_special(number: u8) -> bool {
    matches!(number, 0..=3 | 5..=11 | 16..=20)
}

/// A5.3.7 to A5.3.10
fn single(w: u32, pc: u32, place: Place) -> Option<Insn> {
    let (n, t, m) = (four(w, 16), four(w, 12), four(w, 0));
    let (is_signed, long, load) = (bit(w, 24), bit(w, 23), bit(w, 20));
    let size = [Size::Byte, Size::Half, Size::Word].into_iter().nth((w >> 21 & 3) as usize)?;
    if is_signed && (!load || size == Size::Word) {
        return None;
    }
    let mut user = false;
    let (mut at, mut from) = (None, 0);
    if n == PC {
        if !load {
            return None;
        }
        let by = (w & 0xfff) as i32;
        from = (pc & !3).wrapping_add_signed(if long { by } else { -by });
    } else if long {
        at = Some(offset(n, (w & 0xfff) as i32));
    } else if !bit(w, 11) {
        if w >> 6 & 31 != 0 || bad(m) {
            return None;
        }
        at = Some(At { n, offset: Offset::Reg(m, (w >> 4 & 3) as u8), before: true, back: false });
    } else {
        let (before, up, back) = (bit(w, 10), bit(w, 9), bit(w, 8));
        if !before && !back {
            return None;
        }
        let by = (w & 0xff) as i32;
        user = before && up && !back;
        at = Some(At { n, offset: Offset::Imm(if up { by } else { -by }), before, back });
    }
    let back = at.is_some_and(|a| a.back);
    if load && t == PC && size != Size::Word {
        // Hints. Those for halfwords name nothing that this core has.
        return only(size == Size::Byte && !back && !user, Insn::Preload { instructions: is_signed, at, from });
    }
    let goes = t != PC || load && size == Size::Word && !user && place.may_jump();
    if !goes || t == SP && (size != Size::Word || user) || back && n == t {
        return None;
    }
    Some(match (load, at) {
        (true, Some(at)) => Insn::Load { size, signed: is_signed, t, at, user },
        (true, None) => Insn::LoadLiteral { size, signed: is_signed, t, from },
        (false, at) => Insn::Store { size, t, at: at?, user },
    })
}

/// A5.3.12 to A5.3.15
fn other(w: u32) -> Option<Insn> {
    let (n, d, m) = (four(w, 16), four(w, 8), four(w, 0));
    let (first, second) = (w >> 20 & 15, w >> 4 & 15);
    if w >> 12 & 15 != 15 || bad(d) || bad(m) {
        return None;
    }
    if first < 8 && second == 0 {
        let shift = [Shift::Lsl, Shift::Lsr, Shift::Asr, Shift::Ror][first as usize >> 1];
        return only(!bad(n), Insn::Shift { shift, s: first & 1 != 0, d, n, m });
    }
    if first < 6 && second & 12 == 8 {
        let what = [Extend::Half, Extend::Bytes, Extend::Byte][first as usize >> 1];
        let n = if n == PC { None } else { Some(n) };
        return only(n != Some(SP), Insn::Extend { signed: first & 1 == 0, what, d, n, m, rotate: 8 * (second & 3) as u8 });
    }
    if first < 8 || bad(n) {
        return None;
    }
    if second < 8 {
        let how = [Some(How::S), Some(How::Q), Some(How::Sh), None, Some(How::U), Some(How::Uq), Some(How::Uh), None];
        let lanes = match first & 7 {
            0 => Lanes::Add8,
            1 => Lanes::Add16,
            2 => Lanes::Asx,
            4 => Lanes::Sub8,
            5 => Lanes::Sub16,
            6 => Lanes::Sax,
            _ => return None,
        };
        return Some(Insn::Parallel { how: how[second as usize]?, lanes, d, n, m });
    }
    match (first, second) {
        (8, 8..=11) => {
            let what = [Saturating::Qadd, Saturating::Qdadd, Saturating::Qsub, Saturating::Qdsub][second as usize - 8];
            Some(Insn::Saturating { what, d, m, n })
        }
        (9, 8..=11) => {
            let what = [Bits::Rev, Bits::Rev16, Bits::Rbit, Bits::Revsh][second as usize - 8];
            only(n == m, Insn::Bits { what, d, m })
        }
        (10, 8) => Some(Insn::Sel { d, n, m }),
        (11, 8) => only(n == m, Insn::Bits { what: Bits::Clz, d, m }),
        _ => None,
    }
}

/// A5.3.16 and A5.3.17
fn multiply(w: u32) -> Option<Insn> {
    let (n, a, d, m) = (four(w, 16), four(w, 12), four(w, 8), four(w, 0));
    let (what, how) = (w >> 20 & 15, w >> 4 & 15);
    let (x, y) = (how & 2 != 0, how & 1 != 0);
    if bad(n) || bad(d) || bad(m) || a == SP {
        return None;
    }
    if what < 8 {
        let add = if a == PC { None } else { Some(a) };
        let product = |what| Some(Insn::Product { what, d, n, m, a: add });
        return match (what, how) {
            (0, 0) => Some(add.map_or(Insn::Mul { s: false, d, n, m }, |a| Insn::Mla { d, n, m, a })),
            (0, 1) => add.map(|a| Insn::Mls { d, n, m, a }),
            (1, 0..=3) => product(Product::Halves(x, y)),
            (2, 0 | 1) => product(Product::Dual(y)),
            (3, 0 | 1) => product(Product::Wide(y)),
            (4, 0 | 1) => product(Product::DualSub(y)),
            (5, 0 | 1) => product(Product::Top(y)),
            (6, 0 | 1) if add.is_some() => product(Product::TopSub(y)),
            (7, 0) => product(Product::Differences),
            _ => None,
        };
    }
    if let (9 | 11, 15) = (what, how) {
        return only(a == 15, Insn::Div { signed: what == 9, d, n, m });
    }
    let what = match (what, how) {
        (8, 0) => Long::Smull,
        (10, 0) => Long::Umull,
        (12, 0) => Long::Smlal,
        (12, 8..=11) => Long::Halves(x, y),
        (12, 12 | 13) => Long::Dual(y),
        (13, 12 | 13) => Long::DualSub(y),
        (14, 0) => Long::Umlal,
        (14, 6) => Long::Umaal,
        _ => return None,
    };
    only(a != PC && a != d, Insn::Long { what, lo: a, hi: d, n, m })
}

/// Whether it came with Armv8-M: the ordered accesses, the limits of the two stacks (10 and 11), TT, what
/// FPv5 adds to FPv4, and the coprocessors of the maker of a chip.
pub fn is_later(insn: &Insn) -> bool {
    match insn {
        Insn::LoadOrdered { .. } | Insn::StoreOrdered { .. } | Insn::FloatChoose { .. } | Insn::TestTarget { .. } => true,
        // The other cores have nothing that would answer.
        Insn::Coprocessor(_) => true,
        Insn::LoadExclusive { ordered, .. } | Insn::StoreExclusive { ordered, .. } => *ordered,
        Insn::Mrs { from: special, .. } | Insn::Msr { to: special, .. } => matches!(special, 10 | 11),
        Insn::Float3 { op, .. } => matches!(op, Float3::Maxnm | Float3::Minnm),
        Insn::Float2 { op, .. } => matches!(op, Float2::Round(_)),
        Insn::Convert { what, .. } => matches!(what, Convert::Rounded { .. }),
        _ => false,
    }
}

/// Whether Armv7-M has it only with the DSP extension or with a unit for floating point (A1.4, A5.3 and table A5-15 ff. of
/// its manual), so that a Cortex-M3 does not.
pub fn is_dsp_or_float(insn: &Insn) -> bool {
    match insn {
        Insn::Product { .. } | Insn::Parallel { .. } | Insn::Saturating { .. } | Insn::Saturate16 { .. } => true,
        Insn::Sel { .. } | Insn::Pack { .. } => true,
        Insn::Long { what, .. } => !matches!(what, Long::Smull | Long::Umull | Long::Smlal | Long::Umlal),
        Insn::Extend { what, n, .. } => n.is_some() || *what == Extend::Bytes,
        // The flags GE
        Insn::Msr { mask, .. } => mask & 1 != 0,
        _ => insn.is_float(),
    }
}

/// Whether Armv6-M has it, A5.2 and A5.3 of its manual. `long`: it has four bytes.
pub fn is_small(insn: &Insn, long: bool) -> bool {
    match insn {
        Insn::Call { .. } | Insn::Barrier(..) | Insn::Udf(_) => true,
        Insn::Mrs { from, .. } => long && matches!(from, 0..=3 | 5..=9 | 16 | 20),
        Insn::Msr { to, mask, .. } => long && *mask == 2 && matches!(to, 0..=3 | 5..=9 | 16 | 20),
        Insn::It { .. } | Insn::Cbz { .. } => false,
        Insn::Cps { f, .. } => !f,
        // It has the stack pointer in sums and these registers for MOV, and flags with each.
        _ => !long,
    }
}
