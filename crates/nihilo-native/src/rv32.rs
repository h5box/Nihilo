//! Instructions of RV32 with E or I, M, C, Zicsr and Zifencei. Everything else,
//! what vendors add included, is no instruction.

/// What a chip understands beyond the basic instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Isa {
    /// Sixteen registers instead of 32.
    pub embedded: bool,
    pub multiply: bool,
    /// Has instructions of 2 bytes.
    pub compressed: bool,
}

impl Isa {
    /// `rv32ec`, `rv32imc_zicsr`. None if there is anything in it that this
    /// module does not know.
    pub fn parse(name: &str) -> Option<Isa> {
        let mut parts = name.split('_');
        let mut letters = parts.next()?.strip_prefix("rv32")?.chars().peekable();
        let embedded = match letters.next()? {
            'e' => true,
            'i' => false,
            _ => return None,
        };
        let multiply = letters.next_if_eq(&'m').is_some();
        let compressed = letters.next_if_eq(&'c').is_some();
        let known = letters.next().is_none() && parts.all(|p| matches!(p, "zicsr" | "zifencei"));
        known.then_some(Isa { embedded, multiply, compressed })
    }

    pub fn registers(self) -> u8 {
        if self.embedded { 16 } else { 32 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Math {
    Add,
    Sub,
    Sll,
    Slt,
    Sltu,
    Xor,
    Srl,
    Sra,
    Or,
    And,
    Mul,
    Mulh,
    Mulhsu,
    Mulhu,
    Div,
    Divu,
    Rem,
    Remu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test {
    Eq,
    Ne,
    Lt,
    Ge,
    Ltu,
    Geu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Csr {
    Write,
    Set,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `rd = imm`
    Lui,
    /// `rd = pc + imm`
    Auipc,
    Jal,
    Jalr,
    Branch(Test),
    Load {
        bytes: u32,
        signed: bool,
    },
    Store {
        bytes: u32,
    },
    /// `rd = rs1 op imm`
    MathImm(Math),
    /// `rd = rs1 op rs2`
    Math(Math),
    /// `imm` is the number of the register.
    Csr(Csr),
    /// The same with the value in place of `rs1`.
    CsrImm(Csr),
    /// Both kinds: nobody looks at the order of accesses here, and code is always
    /// fetched fresh.
    Fence,
    Ecall,
    Ebreak,
    Mret,
    Wfi,
}

impl Kind {
    /// The instruction after it is not, or not always, the next one.
    pub fn ends_block(self) -> bool {
        use Kind::*;
        matches!(self, Jal | Jalr | Branch(_) | Ecall | Ebreak | Mret | Wfi)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    pub kind: Kind,
    /// In bytes, 2 or 4.
    pub length: u32,
    /// Registers an instruction does not have are 0.
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
    /// Sign extended where the instruction does so; of `lui` and `auipc` already
    /// shifted.
    pub imm: i32,
}

/// Where registers and immediate lie in a 4-byte instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    R,
    I,
    Shift,
    S,
    B,
    U,
    J,
    /// Number in the upper 12 bits, not sign extended.
    Csr,
    /// Neither registers nor immediate that count.
    None,
}

/// A 4-byte instruction: `word & mask == bits`.
#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    pub mask: u32,
    pub bits: u32,
    pub kind: Kind,
    pub format: Format,
}

const fn row(mask: u32, bits: u32, kind: Kind, format: Format) -> Pattern {
    Pattern { mask, bits, kind, format }
}

/// Fixed: the opcode; also three bits above `rd`; also the upper seven bits.
const OPCODE: u32 = 0x0000_007f;
const FUNCT3: u32 = 0x0000_707f;
const FUNCT7: u32 = 0xfe00_707f;
const WHOLE: u32 = 0xffff_ffff;

pub const TABLE: &[Pattern] = &[
    row(OPCODE, 0x0000_0037, Kind::Lui, Format::U),
    row(OPCODE, 0x0000_0017, Kind::Auipc, Format::U),
    row(OPCODE, 0x0000_006f, Kind::Jal, Format::J),
    row(FUNCT3, 0x0000_0067, Kind::Jalr, Format::I),
    row(FUNCT3, 0x0000_0063, Kind::Branch(Test::Eq), Format::B),
    row(FUNCT3, 0x0000_1063, Kind::Branch(Test::Ne), Format::B),
    row(FUNCT3, 0x0000_4063, Kind::Branch(Test::Lt), Format::B),
    row(FUNCT3, 0x0000_5063, Kind::Branch(Test::Ge), Format::B),
    row(FUNCT3, 0x0000_6063, Kind::Branch(Test::Ltu), Format::B),
    row(FUNCT3, 0x0000_7063, Kind::Branch(Test::Geu), Format::B),
    row(FUNCT3, 0x0000_0003, Kind::Load { bytes: 1, signed: true }, Format::I),
    row(FUNCT3, 0x0000_1003, Kind::Load { bytes: 2, signed: true }, Format::I),
    row(FUNCT3, 0x0000_2003, Kind::Load { bytes: 4, signed: false }, Format::I),
    row(FUNCT3, 0x0000_4003, Kind::Load { bytes: 1, signed: false }, Format::I),
    row(FUNCT3, 0x0000_5003, Kind::Load { bytes: 2, signed: false }, Format::I),
    row(FUNCT3, 0x0000_0023, Kind::Store { bytes: 1 }, Format::S),
    row(FUNCT3, 0x0000_1023, Kind::Store { bytes: 2 }, Format::S),
    row(FUNCT3, 0x0000_2023, Kind::Store { bytes: 4 }, Format::S),
    row(FUNCT3, 0x0000_0013, Kind::MathImm(Math::Add), Format::I),
    row(FUNCT3, 0x0000_2013, Kind::MathImm(Math::Slt), Format::I),
    row(FUNCT3, 0x0000_3013, Kind::MathImm(Math::Sltu), Format::I),
    row(FUNCT3, 0x0000_4013, Kind::MathImm(Math::Xor), Format::I),
    row(FUNCT3, 0x0000_6013, Kind::MathImm(Math::Or), Format::I),
    row(FUNCT3, 0x0000_7013, Kind::MathImm(Math::And), Format::I),
    row(FUNCT7, 0x0000_1013, Kind::MathImm(Math::Sll), Format::Shift),
    row(FUNCT7, 0x0000_5013, Kind::MathImm(Math::Srl), Format::Shift),
    row(FUNCT7, 0x4000_5013, Kind::MathImm(Math::Sra), Format::Shift),
    row(FUNCT7, 0x0000_0033, Kind::Math(Math::Add), Format::R),
    row(FUNCT7, 0x4000_0033, Kind::Math(Math::Sub), Format::R),
    row(FUNCT7, 0x0000_1033, Kind::Math(Math::Sll), Format::R),
    row(FUNCT7, 0x0000_2033, Kind::Math(Math::Slt), Format::R),
    row(FUNCT7, 0x0000_3033, Kind::Math(Math::Sltu), Format::R),
    row(FUNCT7, 0x0000_4033, Kind::Math(Math::Xor), Format::R),
    row(FUNCT7, 0x0000_5033, Kind::Math(Math::Srl), Format::R),
    row(FUNCT7, 0x4000_5033, Kind::Math(Math::Sra), Format::R),
    row(FUNCT7, 0x0000_6033, Kind::Math(Math::Or), Format::R),
    row(FUNCT7, 0x0000_7033, Kind::Math(Math::And), Format::R),
    row(FUNCT7, 0x0200_0033, Kind::Math(Math::Mul), Format::R),
    row(FUNCT7, 0x0200_1033, Kind::Math(Math::Mulh), Format::R),
    row(FUNCT7, 0x0200_2033, Kind::Math(Math::Mulhsu), Format::R),
    row(FUNCT7, 0x0200_3033, Kind::Math(Math::Mulhu), Format::R),
    row(FUNCT7, 0x0200_4033, Kind::Math(Math::Div), Format::R),
    row(FUNCT7, 0x0200_5033, Kind::Math(Math::Divu), Format::R),
    row(FUNCT7, 0x0200_6033, Kind::Math(Math::Rem), Format::R),
    row(FUNCT7, 0x0200_7033, Kind::Math(Math::Remu), Format::R),
    // Fields the manual reserves in fences are to be ignored.
    row(FUNCT3, 0x0000_000f, Kind::Fence, Format::None),
    row(FUNCT3, 0x0000_100f, Kind::Fence, Format::None),
    row(FUNCT3, 0x0000_1073, Kind::Csr(Csr::Write), Format::Csr),
    row(FUNCT3, 0x0000_2073, Kind::Csr(Csr::Set), Format::Csr),
    row(FUNCT3, 0x0000_3073, Kind::Csr(Csr::Clear), Format::Csr),
    row(FUNCT3, 0x0000_5073, Kind::CsrImm(Csr::Write), Format::Csr),
    row(FUNCT3, 0x0000_6073, Kind::CsrImm(Csr::Set), Format::Csr),
    row(FUNCT3, 0x0000_7073, Kind::CsrImm(Csr::Clear), Format::Csr),
    row(WHOLE, 0x0000_0073, Kind::Ecall, Format::None),
    row(WHOLE, 0x0010_0073, Kind::Ebreak, Format::None),
    row(WHOLE, 0x3020_0073, Kind::Mret, Format::None),
    row(WHOLE, 0x1050_0073, Kind::Wfi, Format::None),
];

/// Bits `high` to `low` of `v`, moved to `to`.
fn bits(v: u32, high: u32, low: u32, to: u32) -> u32 {
    (v >> low & ((2u32 << (high - low)) - 1)) << to
}

/// Takes the lowest `width` bits as a signed number.
fn signed(v: u32, width: u32) -> i32 {
    (v << (32 - width)) as i32 >> (32 - width)
}

/// The instruction at the start of `code`, which holds at least two bytes of it.
/// None for anything the chip does not have, and for one that is cut off.
pub fn decode(code: &[u8], isa: Isa) -> Option<Op> {
    let half = u16::from_le_bytes(code.get(..2)?.try_into().ok()?);
    let op = if half & 3 == 3 {
        whole(u32::from_le_bytes(code.get(..4)?.try_into().ok()?))?
    } else if isa.compressed {
        compressed(half)?
    } else {
        return None;
    };
    let multiplies = matches!(op.kind, Kind::Math(m) if m as u8 >= Math::Mul as u8);
    let rs1 = if matches!(op.kind, Kind::CsrImm(_)) { 0 } else { op.rs1 };
    let highest = op.rd.max(rs1).max(op.rs2);
    (highest < isa.registers() && (isa.multiply || !multiplies)).then_some(op)
}

fn whole(w: u32) -> Option<Op> {
    let p = TABLE.iter().find(|p| w & p.mask == p.bits)?;
    let register = |low| bits(w, low + 4, low, 0) as u8;
    let (rd, rs1, rs2) = (register(7), register(15), register(20));
    let upper = w as i32 >> 20;
    let (rd, rs1, rs2, imm) = match p.format {
        Format::R => (rd, rs1, rs2, 0),
        Format::I => (rd, rs1, 0, upper),
        Format::Shift => (rd, rs1, 0, i32::from(rs2)),
        Format::Csr => (rd, rs1, 0, upper & 0xfff),
        Format::S => (0, rs1, rs2, upper & !31 | i32::from(rd)),
        Format::B => {
            let imm = bits(w, 31, 31, 12) | bits(w, 7, 7, 11) | bits(w, 30, 25, 5) | bits(w, 11, 8, 1);
            (0, rs1, rs2, signed(imm, 13))
        }
        Format::U => (rd, 0, 0, (w & 0xffff_f000) as i32),
        Format::J => {
            let imm = bits(w, 31, 31, 20) | bits(w, 19, 12, 12) | bits(w, 20, 20, 11) | bits(w, 30, 21, 1);
            (rd, 0, 0, signed(imm, 21))
        }
        Format::None => (0, 0, 0, 0),
    };
    Some(Op { kind: p.kind, length: 4, rd, rs1, rs2, imm })
}

/// Names after the manual: `x` and `y` are the registers x8 to x15 in the bits
/// from 2 and from 7 on, `d` and `s` whole registers.
fn compressed(h: u16) -> Option<Op> {
    const LOAD: Kind = Kind::Load { bytes: 4, signed: false };
    const STORE: Kind = Kind::Store { bytes: 4 };
    let h = u32::from(h);
    let (x, y) = (8 + bits(h, 4, 2, 0) as u8, 8 + bits(h, 9, 7, 0) as u8);
    let (d, s) = (bits(h, 11, 7, 0) as u8, bits(h, 6, 2, 0) as u8);
    let imm6 = signed(bits(h, 12, 12, 5) | bits(h, 6, 2, 0), 6);
    let op = |kind, rd, rs1, rs2, imm| Some(Op { kind, length: 2, rd, rs1, rs2, imm });
    match (h & 3, h >> 13) {
        // c.addi4spn; an offset of zero is reserved, and so is a word of zeros
        (0, 0) => {
            let imm = bits(h, 12, 11, 4) | bits(h, 10, 7, 6) | bits(h, 6, 6, 2) | bits(h, 5, 5, 3);
            if imm == 0 { None } else { op(Kind::MathImm(Math::Add), x, 2, 0, imm as i32) }
        }
        (0, 2 | 6) => {
            let imm = (bits(h, 12, 10, 3) | bits(h, 6, 6, 2) | bits(h, 5, 5, 6)) as i32;
            if h >> 13 == 2 { op(LOAD, x, y, 0, imm) } else { op(STORE, 0, y, x, imm) }
        }
        (1, 0) => op(Kind::MathImm(Math::Add), d, d, 0, imm6),
        // c.jal, c.j
        (1, link @ (1 | 5)) => {
            let imm = bits(h, 12, 12, 11) | bits(h, 11, 11, 4) | bits(h, 10, 9, 8) | bits(h, 8, 8, 10);
            let imm = imm | bits(h, 7, 7, 6) | bits(h, 6, 6, 7) | bits(h, 5, 3, 1) | bits(h, 2, 2, 5);
            op(Kind::Jal, u8::from(link == 1), 0, 0, signed(imm, 12))
        }
        (1, 2) => op(Kind::MathImm(Math::Add), d, 0, 0, imm6),
        // c.addi16sp and c.lui; reserved without an immediate
        (1, 3) if imm6 == 0 => None,
        (1, 3) if d == 2 => {
            let imm = bits(h, 12, 12, 9) | bits(h, 6, 6, 4) | bits(h, 5, 5, 6) | bits(h, 4, 3, 7) | bits(h, 2, 2, 5);
            op(Kind::MathImm(Math::Add), 2, 2, 0, signed(imm, 10))
        }
        (1, 3) => op(Kind::Lui, d, 0, 0, imm6 << 12),
        (1, 4) => match (bits(h, 11, 10, 0), bits(h, 12, 12, 0), bits(h, 6, 5, 0)) {
            (0, 0, _) => op(Kind::MathImm(Math::Srl), y, y, 0, i32::from(s)),
            (1, 0, _) => op(Kind::MathImm(Math::Sra), y, y, 0, i32::from(s)),
            (2, ..) => op(Kind::MathImm(Math::And), y, y, 0, imm6),
            (3, 0, 0) => op(Kind::Math(Math::Sub), y, y, x, 0),
            (3, 0, 1) => op(Kind::Math(Math::Xor), y, y, x, 0),
            (3, 0, 2) => op(Kind::Math(Math::Or), y, y, x, 0),
            (3, 0, 3) => op(Kind::Math(Math::And), y, y, x, 0),
            _ => None,
        },
        (1, test) => {
            let imm = bits(h, 12, 12, 8) | bits(h, 11, 10, 3) | bits(h, 6, 5, 6) | bits(h, 4, 3, 1) | bits(h, 2, 2, 5);
            op(Kind::Branch(if test == 6 { Test::Eq } else { Test::Ne }), 0, y, 0, signed(imm, 9))
        }
        (2, 0) if h & 0x1000 == 0 => op(Kind::MathImm(Math::Sll), d, d, 0, i32::from(s)),
        // c.lwsp
        (2, 2) if d != 0 => op(LOAD, d, 2, 0, (bits(h, 12, 12, 5) | bits(h, 6, 4, 2) | bits(h, 3, 2, 6)) as i32),
        (2, 4) => match (h & 0x1000 != 0, d, s) {
            (false, 0, 0) => None,
            (false, _, 0) => op(Kind::Jalr, 0, d, 0, 0),
            (false, ..) => op(Kind::Math(Math::Add), d, 0, s, 0),
            (true, 0, 0) => op(Kind::Ebreak, 0, 0, 0, 0),
            (true, _, 0) => op(Kind::Jalr, 1, d, 0, 0),
            (true, ..) => op(Kind::Math(Math::Add), d, d, s, 0),
        },
        // c.swsp
        (2, 6) => op(STORE, 0, 2, s, (bits(h, 12, 9, 2) | bits(h, 8, 7, 6)) as i32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_instruction_sets() {
        let isa = |embedded, multiply, compressed| Some(Isa { embedded, multiply, compressed });
        assert_eq!(Isa::parse("rv32ec"), isa(true, false, true));
        assert_eq!(Isa::parse("rv32emc"), isa(true, true, true));
        assert_eq!(Isa::parse("rv32i"), isa(false, false, false));
        assert_eq!(Isa::parse("rv32imc_zicsr_zifencei"), isa(false, true, true));
        for other in ["", "rv32", "rv32imac", "rv32cm", "rv64imc", "rv32imcc", "rv32imc_xw", "rv32imc_", "ilp32", "RV32EC"] {
            assert_eq!(Isa::parse(other), None, "{other}");
        }
    }

    /// No word means two things.
    #[test]
    fn patterns_do_not_overlap() {
        for (i, a) in TABLE.iter().enumerate() {
            assert_eq!(a.bits & !a.mask, 0, "{a:?}");
            for b in &TABLE[..i] {
                assert_ne!(a.bits & b.mask & a.mask, b.bits & a.mask & b.mask, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn what_a_chip_lacks_is_no_instruction() {
        let small = Isa { embedded: true, multiply: false, compressed: false };
        let large = Isa { embedded: false, multiply: true, compressed: true };
        // c.nop; mul x1, x1, x1; add x16, x1, x1; ecall cut off
        for code in [&[0x01, 0x00][..], &[0xb3, 0x80, 0x10, 0x02], &[0x33, 0x88, 0x10, 0x00]] {
            assert_eq!(decode(code, small), None, "{code:x?}");
            assert!(decode(code, large).is_some(), "{code:x?}");
        }
        assert_eq!(decode(&[0x73, 0x00], large), None);
        assert_eq!(decode(&[0x01], large), None);
        // csrwi mscratch, 31 names no register
        assert!(decode(&[0x73, 0xd0, 0x0f, 0x34], small).is_some());
    }
}
