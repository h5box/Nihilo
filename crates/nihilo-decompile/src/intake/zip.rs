//! Reads zip archives.

use super::inflate::inflate;

/// Why an archive, or a file in it, cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The directory at the end of the archive is missing or makes no sense.
    Damaged,
    Encrypted,
    /// Number of the way it is packed.
    Method(u16),
    TooLarge,
}

pub struct Entry<'a> {
    pub name: String,
    packed: &'a [u8],
    method: u16,
    /// Bytes when unpacked.
    pub size: usize,
    crc: u32,
    encrypted: bool,
}

impl Entry<'_> {
    pub fn unpack(&self, limit: usize) -> Result<Vec<u8>, Fault> {
        if self.encrypted {
            return Err(Fault::Encrypted);
        }
        if self.size > limit {
            return Err(Fault::TooLarge);
        }
        let data = match self.method {
            0 => self.packed.to_vec(),
            // More than the directory promises is as wrong as less.
            8 => inflate(self.packed, self.size).ok_or(Fault::Damaged)?,
            other => return Err(Fault::Method(other)),
        };
        if data.len() != self.size || crc32(&data) != self.crc {
            return Err(Fault::Damaged);
        }
        Ok(data)
    }
}

/// The files of an archive in the order of its directory; folders are left out.
pub fn entries(data: &[u8]) -> Result<Vec<Entry<'_>>, Fault> {
    let end = end_of_directory(data).ok_or(Fault::Damaged)?;
    let (count, mut at) = (u16_at(data, end + 10), u32_at(data, end + 16));
    let (Some(count), Some(start)) = (count, at.as_mut()) else { return Err(Fault::Damaged) };
    let mut out = Vec::new();
    for _ in 0..count {
        let (entry, next) = entry(data, *start as usize).ok_or(Fault::Damaged)?;
        *start = next as u32;
        if !entry.name.ends_with('/') {
            out.push(entry);
        }
    }
    Ok(out)
}

/// The record at the end of an archive may be followed by a comment.
fn end_of_directory(data: &[u8]) -> Option<usize> {
    let last = data.len().checked_sub(22)?;
    let first = last.saturating_sub(0xffff);
    (first..=last).rev().find(|&i| data[i..].starts_with(b"PK\x05\x06"))
}

/// The entry of the directory at `at`, and where the next one begins.
fn entry(data: &[u8], at: usize) -> Option<(Entry<'_>, usize)> {
    if !data.get(at..)?.starts_with(b"PK\x01\x02") {
        return None;
    }
    let u16_at = |i: usize| u16_at(data, at + i);
    let u32_at = |i: usize| u32_at(data, at + i);
    let name_end = at + 46 + usize::from(u16_at(28)?);
    let name = data.get(at + 46..name_end)?;
    let next = name_end + usize::from(u16_at(30)?) + usize::from(u16_at(32)?);
    let (packed, local) = (u32_at(20)? as usize, u32_at(42)? as usize);
    // Name and extra field may have another length here than in the directory.
    if !data.get(local..)?.starts_with(b"PK\x03\x04") {
        return None;
    }
    let begin = local + 30 + usize::from(self::u16_at(data, local + 26)?) + usize::from(self::u16_at(data, local + 28)?);
    let entry = Entry {
        name: String::from_utf8_lossy(name).replace('\\', "/"),
        packed: data.get(begin..begin.checked_add(packed)?)?,
        method: u16_at(10)?,
        size: u32_at(24)? as usize,
        crc: u32_at(16)?,
        encrypted: u16_at(8)? & 1 != 0,
    };
    Some((entry, next))
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, entry) in table.iter_mut().enumerate() {
        *entry = (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 });
    }
    !data.iter().fold(!0u32, |c, &b| table[usize::from(c as u8 ^ b)] ^ (c >> 8))
}
