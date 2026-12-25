//! The instructions of Armv6-M, Armv7E-M and Armv8-M, by the names of Arm's manuals.

/// R0 to R15.
pub type Reg = u8;
/// S0 to S31.
pub type Single = u8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Lsl,
    Lsr,
    Asr,
    Ror,
    /// By one, through the carry.
    Rrx,
}

/// The second operand of data processing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    /// `carry` is what the shifter makes of C, None where it leaves it alone.
    Imm { value: u32, carry: Option<bool> },
    /// `by` is 0 to 32.
    Reg { m: Reg, shift: Shift, by: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    And,
    Bic,
    Orr,
    Orn,
    Eor,
    Add,
    Adc,
    Sbc,
    Sub,
    Rsb,
    /// Without a first operand.
    Mov,
    Mvn,
    /// Without a result.
    Tst,
    Teq,
    Cmn,
    Cmp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Byte,
    Half,
    Word,
}

impl Size {
    pub fn bytes(self) -> u32 {
        match self {
            Size::Byte => 1,
            Size::Half => 2,
            Size::Word => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offset {
    Imm(i32),
    /// Shifted to the left by 0 to 3.
    Reg(Reg, u8),
}

/// `[n, offset]`, `[n, offset]!` or `[n], offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub n: Reg,
    pub offset: Offset,
    /// The offset counts for this access.
    pub before: bool,
    /// The sum goes into `n`.
    pub back: bool,
}

/// Part of a register that is made longer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extend {
    Byte,
    Half,
    /// Bytes 0 and 2, each to 16 bits.
    Bytes,
}

/// First letters of parallel additions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    S,
    Q,
    Sh,
    U,
    Uq,
    Uh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lanes {
    Add16,
    Asx,
    Sax,
    Sub16,
    Add8,
    Sub8,
}

/// Multiplications with 16 bits and those that keep the upper half. `a` is what is added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    /// SMULxy, SMLAxy: the upper half of `n`, of `m`.
    Halves(bool, bool),
    /// SMULWy, SMLAWy
    Wide(bool),
    /// SMUAD, SMLAD, with the halves of `m` exchanged
    Dual(bool),
    /// SMUSD, SMLSD
    DualSub(bool),
    /// SMMUL, SMMLA, rounded
    Top(bool),
    /// SMMLS
    TopSub(bool),
    /// USAD8, USADA8
    Differences,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Long {
    Smull,
    Umull,
    Smlal,
    Umlal,
    Umaal,
    /// SMLALxy
    Halves(bool, bool),
    /// SMLALD
    Dual(bool),
    /// SMLSLD
    DualSub(bool),
}

/// `d = op(m)`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bits {
    Clz,
    Rbit,
    Rev,
    Rev16,
    Revsh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saturating {
    Qadd,
    Qdadd,
    Qsub,
    Qdsub,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Nop,
    Yield,
    Wfe,
    Wfi,
    Sev,
    /// Does nothing on this core; the number.
    Other(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    Dsb,
    Dmb,
    Isb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float3 {
    Add,
    Sub,
    Mul,
    Nmul,
    Div,
    Mla,
    Mls,
    Nmla,
    Nmls,
    Fma,
    Fms,
    Fnma,
    Fnms,
    /// The larger or the smaller one, and the number where the other is none.
    Maxnm,
    Minnm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float2 {
    Mov,
    Abs,
    Neg,
    Sqrt,
    /// To a whole number: VRINTZ and its like. `X` differs from `R` only in the exceptions it collects.
    Round(Round),
}

/// Where a number goes that is not whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round {
    /// To the nearest, and away from 0 if two are.
    A,
    /// To the nearest, and to the even one of two.
    N,
    /// Up.
    P,
    /// Down.
    M,
    /// As FPSCR says.
    R,
    X,
    /// Towards 0.
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Convert {
    FromInt {
        signed: bool,
    },
    /// `zero`: towards 0 and not as FPSCR says.
    ToInt {
        signed: bool,
        zero: bool,
    },
    /// Rounded as the instruction says.
    Rounded {
        signed: bool,
        round: Round,
    },
    /// In place: 16 or 32 bits, so many of them behind the point.
    FromFixed {
        signed: bool,
        bits: u8,
        fraction: u8,
    },
    ToFixed {
        signed: bool,
        bits: u8,
        fraction: u8,
    },
    /// From and to the upper or the lower half.
    FromHalf {
        top: bool,
    },
    ToHalf {
        top: bool,
    },
}

/// The registers of VLDR, VLDM and their like: so many single ones from `first` on. `double` only says how
/// it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Singles {
    pub first: Single,
    pub count: u8,
    pub double: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insn {
    /// `d` counts not for the last four operations, `n` not for MOV and MVN.
    Data {
        op: Data,
        s: bool,
        d: Reg,
        n: Reg,
        b: Operand,
    },
    /// A shift by a register.
    Shift {
        shift: Shift,
        s: bool,
        d: Reg,
        n: Reg,
        m: Reg,
    },
    /// MOVW, and MOVT for the upper half.
    Mov16 {
        top: bool,
        d: Reg,
        imm: u16,
    },
    /// The address that is in it.
    Adr {
        d: Reg,
        to: u32,
    },
    Mul {
        s: bool,
        d: Reg,
        n: Reg,
        m: Reg,
    },
    Mla {
        d: Reg,
        n: Reg,
        m: Reg,
        a: Reg,
    },
    Mls {
        d: Reg,
        n: Reg,
        m: Reg,
        a: Reg,
    },
    Div {
        signed: bool,
        d: Reg,
        n: Reg,
        m: Reg,
    },
    Product {
        what: Product,
        d: Reg,
        n: Reg,
        m: Reg,
        a: Option<Reg>,
    },
    Long {
        what: Long,
        lo: Reg,
        hi: Reg,
        n: Reg,
        m: Reg,
    },
    /// `rotate` is 0, 8, 16 or 24; with `n` it is added.
    Extend {
        signed: bool,
        what: Extend,
        d: Reg,
        n: Option<Reg>,
        m: Reg,
        rotate: u8,
    },
    /// None clears: BFC.
    Insert {
        d: Reg,
        n: Option<Reg>,
        low: u8,
        width: u8,
    },
    Extract {
        signed: bool,
        d: Reg,
        n: Reg,
        low: u8,
        width: u8,
    },
    /// To so many bits.
    Saturate {
        signed: bool,
        d: Reg,
        bits: u8,
        n: Reg,
        shift: Shift,
        by: u8,
    },
    Saturate16 {
        signed: bool,
        d: Reg,
        bits: u8,
        n: Reg,
    },
    Bits {
        what: Bits,
        d: Reg,
        m: Reg,
    },
    Parallel {
        how: How,
        lanes: Lanes,
        d: Reg,
        n: Reg,
        m: Reg,
    },
    Saturating {
        what: Saturating,
        d: Reg,
        m: Reg,
        n: Reg,
    },
    Sel {
        d: Reg,
        n: Reg,
        m: Reg,
    },
    /// PKHTB with `top`, else PKHBT.
    Pack {
        top: bool,
        d: Reg,
        n: Reg,
        m: Reg,
        by: u8,
    },

    /// `user`: as if unprivileged (LDRT).
    Load {
        size: Size,
        signed: bool,
        t: Reg,
        at: At,
        user: bool,
    },
    Store {
        size: Size,
        t: Reg,
        at: At,
        user: bool,
    },
    /// From an address that is in it.
    LoadLiteral {
        size: Size,
        signed: bool,
        t: Reg,
        from: u32,
    },
    LoadDual {
        t: Reg,
        t2: Reg,
        at: At,
    },
    LoadDualLiteral {
        t: Reg,
        t2: Reg,
        from: u32,
    },
    StoreDual {
        t: Reg,
        t2: Reg,
        at: At,
    },
    /// `down`: the words lie below the address in `n` (LDMDB).
    LoadMany {
        n: Reg,
        registers: u16,
        down: bool,
        back: bool,
    },
    StoreMany {
        n: Reg,
        registers: u16,
        down: bool,
        back: bool,
    },
    LoadExclusive {
        size: Size,
        t: Reg,
        n: Reg,
        plus: u32,
        /// LDAEX: nothing behind it is seen before it.
        ordered: bool,
    },
    StoreExclusive {
        size: Size,
        d: Reg,
        t: Reg,
        n: Reg,
        plus: u32,
        ordered: bool,
    },
    /// LDA
    LoadOrdered {
        size: Size,
        t: Reg,
        n: Reg,
    },
    /// STL
    StoreOrdered {
        size: Size,
        t: Reg,
        n: Reg,
    },
    ClearExclusive,
    /// PLD, PLI: nothing here.
    Preload {
        instructions: bool,
        at: Option<At>,
        from: u32,
    },

    /// 0 to 13; 14 is always.
    Branch {
        condition: u8,
        to: u32,
    },
    Call {
        to: u32,
    },
    Bx {
        m: Reg,
    },
    Blx {
        m: Reg,
    },
    Table {
        half: bool,
        n: Reg,
        m: Reg,
    },
    Cbz {
        zero: bool,
        n: Reg,
        to: u32,
    },
    /// What the next one to four instructions ask for, in the form of ITSTATE.
    It {
        state: u8,
    },
    Hint(Hint),
    Barrier(Barrier, u8),
    Svc(u8),
    Bkpt(u8),
    Udf(u16),
    /// Interrupts on or off, for PRIMASK and FAULTMASK
    Cps {
        enable: bool,
        i: bool,
        f: bool,
    },
    Mrs {
        d: Reg,
        from: u8,
    },
    /// CDP, MCR, MRC, MCRR and MRRC with their second forms, for the coprocessors 0 to 7: the instruction itself.
    /// What it means the maker of the chip has decided.
    Coprocessor(u32),
    /// TT, TTT, TTA and TTAT: what the memory at an address allows. `user` is T, `other` is A.
    TestTarget {
        d: Reg,
        n: Reg,
        user: bool,
        other: bool,
    },
    /// `mask`: 2 for N Z C V Q, 1 for GE
    Msr {
        to: u8,
        mask: u8,
        n: Reg,
    },

    Float3 {
        op: Float3,
        d: Single,
        n: Single,
        m: Single,
    },
    Float2 {
        op: Float2,
        d: Single,
        m: Single,
    },
    FloatImm {
        d: Single,
        bits: u32,
    },
    /// VSEL: `n` where the condition holds, else `m`.
    FloatChoose {
        condition: u8,
        d: Single,
        n: Single,
        m: Single,
    },
    /// Without `m` with 0. `signals`: every NaN is an invalid operation (VCMPE).
    FloatCompare {
        d: Single,
        m: Option<Single>,
        signals: bool,
    },
    Convert {
        what: Convert,
        d: Single,
        m: Single,
    },
    FloatLoad {
        what: Singles,
        n: Reg,
        plus: i32,
    },
    FloatLoadLiteral {
        what: Singles,
        from: u32,
    },
    FloatStore {
        what: Singles,
        n: Reg,
        plus: i32,
    },
    FloatLoadMany {
        what: Singles,
        n: Reg,
        down: bool,
        back: bool,
    },
    FloatStoreMany {
        what: Singles,
        n: Reg,
        down: bool,
        back: bool,
    },
    /// `lane`: written as half of a double register.
    FloatToCore {
        t: Reg,
        n: Single,
        lane: bool,
    },
    CoreToFloat {
        t: Reg,
        n: Single,
        lane: bool,
    },
    FloatsToCore {
        t: Reg,
        t2: Reg,
        m: Single,
        double: bool,
    },
    CoreToFloats {
        t: Reg,
        t2: Reg,
        m: Single,
        double: bool,
    },
    /// `t` 15: only the flags, into those of the core.
    Vmrs {
        t: Reg,
    },
    Vmsr {
        t: Reg,
    },
}

impl Insn {
    /// Whether it needs the floating-point unit.
    pub fn is_float(&self) -> bool {
        use Insn::*;
        matches!(
            self,
            Float3 { .. }
                | Float2 { .. }
                | FloatImm { .. }
                | FloatChoose { .. }
                | FloatCompare { .. }
                | Convert { .. }
                | FloatLoad { .. }
                | FloatLoadLiteral { .. }
                | FloatStore { .. }
                | FloatLoadMany { .. }
                | FloatStoreMany { .. }
                | FloatToCore { .. }
                | CoreToFloat { .. }
                | FloatsToCore { .. }
                | CoreToFloats { .. }
                | Vmrs { .. }
                | Vmsr { .. }
        )
    }
}
