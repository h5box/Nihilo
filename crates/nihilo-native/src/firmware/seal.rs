//! A program that knows its own length and checksum, for loaders that start only what is whole.
//!
//! It asks for them with a section `.sealed` that begins with four words: a mark, the checksum, the length
//! and a version, `loader_head` in registry/firmware/bus-loader. The length counts from this section to
//! the last byte that goes into the flash, in double words. The checksum is CRC-32 of IEEE 802.3 over everything
//! behind it, where what the linker leaves out counts as erased.

use crate::elf::{Elf, Segment};

const SECTION: &str = ".sealed";
/// The mark and the checksum itself
const BEFORE: u32 = 8;

/// None if the program does not ask for it.
pub fn seal(file: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let elf = Elf::parse(file)?;
    let Some(head) = elf.sections.iter().find(|s| s.name == SECTION && s.size >= 16) else { return Ok(None) };
    let stored = |at: u32| elf.segments.iter().find(|s| at.wrapping_sub(s.stored) < s.bytes.len() as u32);
    let own = stored(head.address).ok_or("the section `.sealed` is not in the flash")?;
    let ends = |s: &Segment| u64::from(s.stored) + s.bytes.len() as u64;
    let behind = elf.segments.iter().filter(|s| !s.bytes.is_empty() && ends(s) > u64::from(head.address));
    let end = behind.clone().map(ends).max().unwrap_or(0);
    let bytes = (end - u64::from(head.address)).next_multiple_of(8);
    let mut image = vec![0xff; usize::try_from(bytes).map_err(|_| "the program is too long to be sealed")?];
    for s in behind {
        let skipped = head.address.saturating_sub(s.stored) as usize;
        let from = s.stored.saturating_sub(head.address) as usize;
        image[from..from + s.bytes.len() - skipped].copy_from_slice(&s.bytes[skipped..]);
    }
    let length = (bytes as u32).to_le_bytes();
    image[8..12].copy_from_slice(&length);
    let sum = crc32(&image[BEFORE as usize..]).to_le_bytes();
    let at = own.offset as usize + (head.address - own.stored) as usize;
    let mut sealed = file.to_vec();
    let place = sealed.get_mut(at + 4..at + 12).ok_or("the section `.sealed` lies outside of the file")?;
    place[..4].copy_from_slice(&sum);
    place[4..].copy_from_slice(&length);
    // A loader reads whole double words, and what is not in the file is erased, like here.
    Ok(Some(sealed))
}

/// The word by which a program can say which one it is, see registry/firmware/live.
const NAME: &str = "nh_program";

/// Where that word is: its segment, and how far from the beginning of it.
fn word(elf: &Elf) -> Option<(&Segment, usize)> {
    let at = elf.symbols.iter().find(|s| s.name == NAME && s.defined && s.size == 4)?.address;
    elf.segments.iter().find_map(|s| Some((s, at.checked_sub(s.address)? as usize)).filter(|(s, within)| within + 4 <= s.bytes.len()))
}

/// What a finished program says.
pub fn told(elf: &Elf) -> Option<u32> {
    let (own, within) = word(elf)?;
    Some(u32::from_le_bytes(own.bytes[within..within + 4].try_into().ok()?))
}

/// Writes there the sum over all that goes into the chip, addresses and bytes, with this word as 0. None if the program has no such word.
pub fn stamp(file: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let elf = Elf::parse(file)?;
    let Some((own, within)) = word(&elf) else { return Ok(None) };
    let mut said = Vec::new();
    for s in elf.segments.iter().filter(|s| !s.bytes.is_empty()) {
        said.extend(s.stored.to_le_bytes());
        let from = said.len();
        said.extend(&s.bytes);
        if std::ptr::eq(s, own) {
            said[from + within..from + within + 4].fill(0);
        }
    }
    let mut stamped = file.to_vec();
    let at = own.offset as usize + within;
    let place = stamped.get_mut(at..at + 4).ok_or("the word `nh_program` lies outside of the file")?;
    place.copy_from_slice(&crc32(&said).to_le_bytes());
    Ok(Some(stamped))
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |sum, b| (0..8).fold(sum ^ u32::from(*b), |sum, _| if sum & 1 == 0 { sum >> 1 } else { sum >> 1 ^ 0xedb8_8320 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The check value that every catalogue of checksums gives for this one
    #[test]
    fn the_known_sum() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn a_program_without_a_place_for_it_stays() {
        let isa = crate::thumb::Core::parse("cortex-m4").unwrap();
        assert_eq!(seal(&Elf::wrap(&[1, 2, 3, 4], 0x0800_0000, &isa)), Ok(None));
    }
}
