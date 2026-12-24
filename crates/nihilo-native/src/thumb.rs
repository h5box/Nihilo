//! Armv6-M (Cortex-M0+) and Armv7E-M with single precision floating point (Cortex-M4F).

pub mod decode;
pub mod float;
pub mod insn;

pub use insn::Insn;

use decode::Place;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Core {
    M0Plus,
    M4F,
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
    if core == Core::M0Plus && !decode::is_small(&insn, long) {
        return None;
    }
    Some((insn, if long { 4 } else { 2 }))
}
