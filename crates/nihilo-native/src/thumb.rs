//! Armv6-M (Cortex-M0+), Armv7-M (Cortex-M3), Armv7E-M with single precision floating point (Cortex-M4F) and Armv8-M Mainline
//! with the same, the DSP extension and without the Security Extension (Cortex-M33).

pub mod decode;
pub mod float;
pub mod insn;
pub mod lower;
pub mod timing;

pub use insn::Insn;

use crate::ops::{Costs, Inst, InstructionSet, Roles};

use decode::Place;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Core {
    M0Plus,
    M3,
    M4F,
    M33,
}

impl Core {
    /// By the name that clang takes for `-mcpu`.
    pub fn parse(name: &str) -> Option<Core> {
        match name {
            "cortex-m0plus" => Some(Core::M0Plus),
            "cortex-m3" => Some(Core::M3),
            "cortex-m4" => Some(Core::M4F),
            "cortex-m33" => Some(Core::M33),
            _ => None,
        }
    }

    /// What clang is told to compile for it.
    pub fn flags(self) -> &'static str {
        match self {
            Core::M0Plus => "--target=thumbv6m-none-eabi -mcpu=cortex-m0plus -mfloat-abi=soft",
            Core::M3 => "--target=thumbv7m-none-eabi -mcpu=cortex-m3 -mfloat-abi=soft",
            // errno: nobody reads it, and a root would be a call instead of an instruction.
            Core::M4F => "--target=thumbv7em-none-eabihf -mcpu=cortex-m4 -mfpu=fpv4-sp-d16 -mfloat-abi=hard -fno-math-errno",
            Core::M33 => "--target=thumbv8m.main-none-eabihf -mcpu=cortex-m33 -mfpu=fpv5-sp-d16 -mfloat-abi=hard -fno-math-errno",
        }
    }
}

/// The conditions that an IT hands out, B1.4.2: the condition of the next instruction in the upper four
/// bits, and what is left of the mask below. 0 when nobody waits for one.
pub fn advanced(state: u8) -> u8 {
    if state & 7 == 0 { 0 } else { state & 0xe0 | state << 1 & 0x1f }
}

pub fn place(state: u8) -> Place {
    Place { conditional: state & 15 != 0, last: state & 15 == 8 }
}

/// The instruction at the start of `code`, which stands at `at`, and its length in bytes.
pub fn decode(core: Core, code: &[u8], at: u32, state: u8) -> Option<(Insn, u32)> {
    let half = |i: usize| Some(u16::from_le_bytes([*code.get(i)?, *code.get(i + 1)?]));
    let first = half(0)?;
    let long = decode::is_long(first);
    let insn = if long {
        decode::long(u32::from(first) << 16 | u32::from(half(2)?), at, place(state))?
    } else {
        decode::short(first, at, place(state))?
    };
    if core == Core::M0Plus && !decode::is_small(&insn, long) || core == Core::M3 && decode::is_dsp_or_float(&insn) || core != Core::M33 && decode::is_later(&insn) {
        return None;
    }
    Some((insn, if long { 4 } else { 2 }))
}

/// Cycles from the tables of instructions in the technical reference manuals of the cores: 3.3.1 of
/// Arm DDI 0439 (Cortex-M4, r0p1) and its 7.2.3 for the floating-point unit, 3.3 of Arm DDI 0484
/// (Cortex-M0+, r0p1). Where they give a range: a division takes 2 to 12 cycles, here always 12, and
/// refilling the pipeline 1 to 3, here 2. What neighbours save each other is in `timing`.
const M4F: Costs = Costs {
    skipped: 1,
    simple: 1,
    multiply: 1,
    multiply_long: 2,
    divide: 12,
    load: [2, 1],
    store: [2, 1],
    unit_load: 0,
    unit_store: 0,
    unaligned: 0,
    special: 2,
    barrier: 1,
    event: 1,
    float: 1,
    float_multiply: 1,
    float_chain: 3,
    float_divide: 14,
    jump: 2,
};

/// 18.2 of Arm DDI 0337 (Cortex-M3, r1p1): 3 to 5 cycles for a product of 64 bits, here always 5, and 2 for one that is
/// added to something.
const M3: Costs = Costs { multiply_long: 5, ..M4F };

/// Without a unit for floating point and without a division. Its pipeline has two stages.
const M0_PLUS: Costs = Costs { multiply_long: 1, divide: 1, special: 3, barrier: 3, float_chain: 1, float_divide: 1, jump: 1, ..M4F };

/// ESTIMATE: Arm publishes no cycles for this core. These are those of the Cortex-M4 with the division of
/// 2 to 11 cycles. It takes some pairs of short instructions at once, which is not counted, so a program
/// needs rather less than is said here.
const M33: Costs = Costs { divide: 11, ..M4F };

impl InstructionSet for Core {
    fn decode(&self, code: &[u8], at: u32, context: u8) -> Option<Inst> {
        let (insn, length) = decode(*self, code, at, context)?;
        let mut inst = lower::lower(*self, &insn, length, at, context);
        if *self != Core::M0Plus {
            let next = code.get(length as usize..).and_then(|code| decode(*self, code, at.wrapping_add(length), inst.context));
            inst.class = timing::class(&self.costs(), &insn, &inst, next.map(|(insn, _)| insn).as_ref());
        } else {
            inst.class = timing::small_class(&self.costs(), &insn, &inst);
        }
        Some(inst)
    }
    fn roles(&self) -> Roles {
        Roles { stack: 13, frame: 7, link: 14 }
    }
    fn costs(&self) -> Costs {
        match self {
            Core::M0Plus => M0_PLUS,
            Core::M3 => M3,
            Core::M4F => M4F,
            Core::M33 => M33,
        }
    }
    fn elf(&self) -> (u32, u32) {
        // Version 5 of the interface; floating point in registers of its own.
        (crate::elf::ARM, 0x0500_0000 | if matches!(self, Core::M0Plus | Core::M3) { 0x200 } else { 0x400 })
    }
    fn alignment(&self) -> u32 {
        2
    }
    fn headers(&self) -> &'static [&'static str] {
        &["nh_thumb.h"]
    }
    /// The SDK of the RP2040 and the RP2350 chains the handlers of an interrupt with jumps that it writes into RAM
    /// (hardware_irq/irq.c): ADR R1, B, LDR R0 with a constant, BLX R0 and POP {R0, PC}.
    fn composed(&self) -> Vec<u16> {
        match self {
            Core::M0Plus | Core::M33 => [0xa100, 0x4801, 0x4780, 0xbd01].into_iter().chain(0xe000..=0xe7ff).collect(),
            Core::M3 | Core::M4F => Vec::new(),
        }
    }
}
