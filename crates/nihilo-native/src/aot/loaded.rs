//! Code that a program copies to RAM when it starts, where nobody says so: a finished image has no segments. The start-up code
//! has three numbers beside each other among its constants, from where in the flash, to where in RAM, and up to where, and what
//! is copied lies at the end of the image, one piece behind the other. Both together find the pieces. A wrong one costs a
//! little time of clang and nothing else: before a block in RAM runs, it is held against what stands there.

use super::memory::Memory;
use crate::elf::Segment;
use nihilo_ir::McuInfo;
use std::collections::BTreeSet;

/// So many words before and behind the first of the three numbers the others may stand.
const NEAR: usize = 4;
/// Bytes between two pieces at most, which linkers put at limits of 8.
const GAP: u32 = 8;
/// So many bytes of an empty flash behind the last piece are its end, too.
const EMPTY: usize = 64;
/// What is smaller is no code worth its translation.
const LEAST: u32 = 16;

/// Pieces to which the image has addresses of functions as Thumb writes them, with bit 0 set. For the other processors nothing
/// tells such an address from one of data.
pub fn pieces(image: &[u8], mcu: &McuInfo, memory: &Memory) -> Vec<Segment> {
    let words: Vec<u32> = image.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
    let size = image.len() as u32;
    let mut found = BTreeSet::new();
    for (i, from) in words.iter().enumerate() {
        let from = from.wrapping_sub(mcu.flash_base);
        if from >= size || !from.is_multiple_of(4) {
            continue;
        }
        let near = &words[i.saturating_sub(NEAR)..words.len().min(i + NEAR + 1)];
        for to in near.iter().filter(|to| to.is_multiple_of(4) && memory.ram(**to, 4).is_some()) {
            let bytes = near.iter().map(|end| end.wrapping_sub(*to)).filter(|n| n.is_multiple_of(4) && (LEAST..=size - from).contains(n));
            found.extend(bytes.filter(|n| memory.ram(*to, *n).is_some()).map(|n| (from, *to, n)));
        }
    }
    let empty = |end: u32| image[end as usize..].iter().take(EMPTY).all(|b| *b == 0xff);
    let mut taken: Vec<(u32, u32, u32)> = Vec::new();
    // From the end of the image on: each one ends where the image does or where another one begins.
    for (from, to, bytes) in found.into_iter().rev() {
        let (end, at) = (from + bytes, memory.ram(to, bytes));
        let follows = taken.iter().any(|t| (end..end + GAP).contains(&t.0));
        let overlaps = |t: &(u32, u32, u32)| {
            let there = memory.ram(t.1, t.2);
            (from < t.0 + t.2 && t.0 < end) || (at < there.map(|a| a + t.2) && there < at.map(|a| a + bytes))
        };
        if (follows || empty(end)) && !taken.iter().any(overlaps) {
            taken.push((from, to, bytes));
        }
    }
    let is_code = |to: u32, bytes: u32| words.iter().any(|w| w & 1 == 1 && w.wrapping_sub(to) < bytes);
    let code = taken.into_iter().filter(|(_, to, bytes)| memory.runs(*to, *bytes) && is_code(*to, *bytes));
    let segment = |(from, to, bytes): (u32, u32, u32)| Segment {
        address: to,
        stored: mcu.flash_base + from,
        bytes: image[from as usize..(from + bytes) as usize].to_vec(),
        offset: from,
        size: bytes,
    };
    code.map(segment).collect()
}

/// The functions among them that the image knows by their address.
pub fn functions(image: &[u8], piece: &Segment) -> BTreeSet<u32> {
    let words = image.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w));
    words.filter(|w| w & 1 == 1 && w.wrapping_sub(piece.address) < piece.size).map(|w| w & !1).collect()
}
