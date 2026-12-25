//! A program that knows its own length and checksum, for loaders that start only what is whole.
//!
//! It asks for them with a section `.sealed` that begins with four words: a mark, the checksum, the length
//! and a version, `loader_head` in registry/firmware/bus-loader. The length counts from this section to
//! the last byte that goes into the flash, in double words. The checksum is CRC-32 of IEEE 802.3 over everything
//! behind it, where what the linker leaves out counts as erased.

use crate::elf::Elf;

const SECTION: &str = ".sealed";
/// The mark and the checksum itself
const BEFORE: u32 = 8;

/// None if the program does not ask for it.
pub fn seal(file: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let elf = Elf::parse(file)?;
    let Some(head) = elf.sections.iter().find(|s| s.name == SECTION && s.size >= 16) else { return Ok(None) };
    let stored = |at: u32| elf.segments.iter().find(|s| at.wrapping_sub(s.stored) < s.bytes.len() as u32);
    let own = stored(head.address).ok_or("the section `.sealed` is not in the flash")?;
    let ends = |s: &crate::elf::Segment| u64::from(s.stored) + s.bytes.len() as u64;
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
