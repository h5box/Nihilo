//! The instructions of the floating-point unit FPv4-SP, chapters A6 and A7 of the Armv7-M manual, and
//! what FPv5 adds, C2.4 of the Armv8-M manual (ARM DDI 0553). It calculates with single precision only; double registers are pairs that are moved.

use super::decode::Place;
use super::insn::*;

const SP: Reg = 13;
const PC: Reg = 15;

fn four(word: u32, at: u32) -> u8 {
    (word >> at & 15) as u8
}

fn bit(word: u32, at: u32) -> bool {
    word >> at & 1 != 0
}

fn only(ok: bool, insn: Insn) -> Option<Insn> {
    ok.then_some(insn)
}

/// A single register out of its four upper bits at `at` and its lowest one at `extra`.
fn register(w: u32, at: u32, extra: u32) -> Single {
    four(w, at) << 1 | u8::from(bit(w, extra))
}

/// VFPExpandImm
pub fn constant(imm8: u32) -> u32 {
    (imm8 & 0x80) << 24 | (if imm8 & 0x40 != 0 { 0x3e00_0000 } else { 0x4000_0000 }) | (imm8 & 0x3f) << 19
}

pub fn decode(w: u32, pc: u32) -> Option<Insn> {
    let double = match four(w, 8) {
        10 => false,
        11 => true,
        _ => return None,
    };
    match w >> 24 {
        0xec | 0xed if w >> 21 & 0x7f == 0x62 => pair(w, double),
        0xec | 0xed => memory(w, pc, double),
        0xee if bit(w, 4) => transfer(w, double),
        0xee if !double => calculate(w),
        _ => None,
    }
}

/// A6.4
fn calculate(w: u32) -> Option<Insn> {
    let (d, n, m) = (register(w, 12, 22), register(w, 16, 7), register(w, 0, 5));
    let other = bit(w, 6);
    let three = |op| Some(Insn::Float3 { op, d, n, m });
    match w >> 20 & 11 {
        0 => three(if other { Float3::Mls } else { Float3::Mla }),
        1 => three(if other { Float3::Nmla } else { Float3::Nmls }),
        2 => three(if other { Float3::Nmul } else { Float3::Mul }),
        3 => three(if other { Float3::Sub } else { Float3::Add }),
        8 if !other => three(Float3::Div),
        9 => three(if other { Float3::Fnma } else { Float3::Fnms }),
        10 => three(if other { Float3::Fms } else { Float3::Fma }),
        11 if !other => only(w & 0xa0 == 0, Insn::FloatImm { d, bits: constant(w >> 12 & 0xf0 | w & 15) }),
        11 => with_one(w, d, m),
        _ => None,
    }
}

fn with_one(w: u32, d: Single, m: Single) -> Option<Insn> {
    let upper = bit(w, 7);
    let two = |op| Some(Insn::Float2 { op, d, m });
    let convert = |what| Some(Insn::Convert { what, d, m });
    match w >> 16 & 15 {
        0 => two(if upper { Float2::Abs } else { Float2::Mov }),
        1 => two(if upper { Float2::Sqrt } else { Float2::Neg }),
        2 => convert(Convert::FromHalf { top: upper }),
        3 => convert(Convert::ToHalf { top: upper }),
        4 => Some(Insn::FloatCompare { d, m: Some(m), signals: upper }),
        5 => only(m == 0, Insn::FloatCompare { d, m: None, signals: upper }),
        6 => two(Float2::Round(if upper { Round::Z } else { Round::R })),
        7 => only(!upper, Insn::Float2 { op: Float2::Round(Round::X), d, m }),
        8 => convert(Convert::FromInt { signed: upper }),
        12 | 13 => convert(Convert::ToInt { signed: bit(w, 16), zero: upper }),
        op @ (10 | 11 | 14 | 15) => {
            let bits: u8 = if upper { 32 } else { 16 };
            let fraction = bits.checked_sub(four(w, 0) << 1 | u8::from(bit(w, 5)))?;
            let signed = op & 1 == 0;
            let what =
                if op & 4 == 0 { Convert::FromFixed { signed, bits, fraction } } else { Convert::ToFixed { signed, bits, fraction } };
            Some(Insn::Convert { what, d, m: d })
        }
        _ => None,
    }
}

/// FPv5: these stand behind no IT.
pub fn unconditional(w: u32, place: Place) -> Option<Insn> {
    if w >> 24 != 0xfe || four(w, 8) != 10 || bit(w, 4) || place.conditional {
        return None;
    }
    let (d, n, m) = (register(w, 12, 22), register(w, 16, 7), register(w, 0, 5));
    let (upper, other) = (bit(w, 7), bit(w, 6));
    if !bit(w, 23) {
        // EQ, VS, GE, GT
        let condition = [0, 6, 10, 12][(w >> 20 & 3) as usize];
        return only(!other, Insn::FloatChoose { condition, d, n, m });
    }
    let round = [Round::A, Round::N, Round::P, Round::M][(w >> 16 & 3) as usize];
    match w >> 20 & 3 {
        0 => Some(Insn::Float3 { op: if other { Float3::Minnm } else { Float3::Maxnm }, d, n, m }),
        3 if other && w >> 18 & 3 == 2 => only(!upper, Insn::Float2 { op: Float2::Round(round), d, m }),
        3 if other && w >> 18 & 3 == 3 => Some(Insn::Convert { what: Convert::Rounded { signed: upper, round }, d, m }),
        _ => None,
    }
}

/// A6.6
fn transfer(w: u32, double: bool) -> Option<Insn> {
    let (t, load, what) = (four(w, 12), bit(w, 20), w >> 21 & 7);
    if what == 7 && !double {
        // FPSCR is the only one of these registers that programs can have.
        let fine = four(w, 16) == 1 && w & 0xef == 0 && t != SP;
        return only(fine && (load || t != PC), if load { Insn::Vmrs { t } } else { Insn::Vmsr { t } });
    }
    if w & 0x6f != 0 || t == SP || t == PC {
        return None;
    }
    let n = match (double, what) {
        (false, 0) => register(w, 16, 7),
        // D0 to D15 is all there is.
        (true, 0 | 1) if !bit(w, 7) => four(w, 16) << 1 | what as u8,
        _ => return None,
    };
    Some(if load { Insn::FloatToCore { t, n, lane: double } } else { Insn::CoreToFloat { t, n, lane: double } })
}

/// A6.7
fn pair(w: u32, double: bool) -> Option<Insn> {
    let (t, t2, load) = (four(w, 12), four(w, 16), bit(w, 20));
    let m = if double { four(w, 0) << 1 } else { register(w, 0, 5) };
    let registers = t != SP && t != PC && t2 != SP && t2 != PC && !(load && t == t2);
    let fine = registers && w >> 4 & 13 == 1 && if double { !bit(w, 5) } else { m != 31 };
    only(fine, if load { Insn::FloatsToCore { t, t2, m, double } } else { Insn::CoreToFloats { t, t2, m, double } })
}

/// A6.5
fn memory(w: u32, pc: u32, double: bool) -> Option<Insn> {
    let (n, load, back, up) = (four(w, 16), bit(w, 20), bit(w, 21), bit(w, 23));
    let words = w & 0xff;
    if double && bit(w, 22) {
        return None;
    }
    let first = if double { four(w, 12) << 1 } else { register(w, 12, 22) };
    if bit(w, 24) && !back {
        let plus = if up { 4 * words as i32 } else { -4 * words as i32 };
        let what = Singles { first, count: 1 + u8::from(double), double };
        return match (load, n == PC) {
            (true, true) => Some(Insn::FloatLoadLiteral { what, from: (pc & !3).wrapping_add_signed(plus) }),
            (true, false) => Some(Insn::FloatLoad { what, n, plus }),
            (false, _) => only(n != PC, Insn::FloatStore { what, n, plus }),
        };
    }
    let down = bit(w, 24);
    let (count, what) = (words as u8, Singles { first, count: words as u8, double });
    // Down only with the sum written back; an odd number of words is FLDMX, which is no longer used.
    let fine = down != up && words != 0 && u32::from(first) + words <= 32 && !(double && count & 1 != 0) && n != PC;
    only(fine, if load { Insn::FloatLoadMany { what, n, down, back } } else { Insn::FloatStoreMany { what, n, down, back } })
}
