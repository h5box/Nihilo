//! Finished firmware that lies with the files, as one image of the flash.

use crate::intake::{File, Kind};
use nihilo_ir::{Diag, Diags};

/// No microcontroller of this kind has more flash.
const LARGEST_IMAGE: usize = 16 << 20;
/// What erased flash reads as.
const ERASED: u8 = 0xff;

pub struct Image {
    pub from: String,
    pub data: Vec<u8>,
}

/// The one image among the files, if there is one.
pub fn find(files: &[File], notes: &mut Diags) -> Option<Image> {
    let mut found: Vec<Image> = Vec::new();
    for f in files {
        let data = match f.kind {
            Kind::Binary => Ok(f.data.clone()),
            Kind::Elf => elf(&f.data),
            Kind::IntelHex => hex(&f.text),
            _ => continue,
        };
        match data {
            Ok(data) if data.len() > LARGEST_IMAGE => {
                notes.push(Diag::warning("D019", format!("{} is too large for the flash of a microcontroller; it is left out", f.path)));
            }
            Ok(data) if data.is_empty() => {}
            // The same image often comes as ELF and as HEX.
            Ok(data) if found.iter().any(|i| i.data == data) => {}
            Ok(data) => found.push(Image { from: f.path.clone(), data }),
            Err(e) => notes.push(Diag::warning("D019", format!("{} cannot be used as firmware: {e}", f.path))),
        }
    }
    if found.len() > 1 {
        let names: Vec<&str> = found.iter().map(|i| i.from.as_str()).collect();
        let text = format!("several images could be the firmware: {}; the first is taken", names.join(", "));
        notes.push(Diag::warning("D019", text).help("leave the others out, or replace fw/firmware.bin"));
    }
    found.into_iter().next()
}

/// Pieces of memory as one image, from the beginning of the flash they lie in.
fn joined(pieces: Vec<(u64, &[u8])>) -> Result<Vec<u8>, String> {
    let Some(first) = pieces.iter().map(|p| p.0).min() else { return Err("nothing in it goes into the flash".into()) };
    // Flash begins at 0 or at a round address such as 0x0800_0000.
    let start = first & !0x00ff_ffff;
    let end = pieces.iter().map(|p| p.0.saturating_add(p.1.len() as u64)).max().unwrap_or(first);
    let size = usize::try_from(end - start).unwrap_or(usize::MAX);
    if size > LARGEST_IMAGE {
        return Err(format!("it spreads over {} MB", size >> 20));
    }
    let mut out = vec![ERASED; size];
    for (at, data) in pieces {
        let at = (at - start) as usize;
        out[at..at + data.len()].copy_from_slice(data);
    }
    Ok(out)
}

/// The loadable segments of an ELF file at their addresses in flash.
fn elf(data: &[u8]) -> Result<Vec<u8>, String> {
    let cut = || "it is cut off".to_string();
    let byte = |i: usize| data.get(i).copied().ok_or_else(cut);
    if byte(5)? != 1 {
        return Err("it is not little-endian".into());
    }
    let wide = byte(4)? == 2;
    let number = |at: usize, n: usize| -> Result<u64, String> {
        let bytes = data.get(at..at.saturating_add(n)).ok_or_else(cut)?;
        Ok(bytes.iter().rev().fold(0, |v, b| v << 8 | u64::from(*b)))
    };
    let (table, size, count) =
        if wide { (number(0x20, 8)?, number(0x36, 2)?, number(0x38, 2)?) } else { (number(0x1c, 4)?, number(0x2a, 2)?, number(0x2c, 2)?) };
    let mut pieces = Vec::new();
    for i in 0..count {
        let at = usize::try_from(table.saturating_add(i * size)).map_err(|_| cut())?;
        let (offset, address, length) = if wide {
            (number(at + 8, 8)?, number(at + 24, 8)?, number(at + 32, 8)?)
        } else {
            (number(at + 4, 4)?, number(at + 12, 4)?, number(at + 16, 4)?)
        };
        const LOAD: u64 = 1;
        if number(at, 4)? != LOAD || length == 0 {
            continue;
        }
        let from = usize::try_from(offset).map_err(|_| cut())?;
        let to = from.checked_add(usize::try_from(length).map_err(|_| cut())?).ok_or_else(cut)?;
        pieces.push((address, data.get(from..to).ok_or_else(cut)?));
    }
    joined(pieces)
}

fn hex(text: &str) -> Result<Vec<u8>, String> {
    let mut pieces: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut base = 0u64;
    let mut ended = false;
    for (i, line) in text.lines().map(str::trim).enumerate().filter(|(_, l)| !l.is_empty()) {
        let bad = |what: &str| format!("line {}: {what}", i + 1);
        let digits = line.strip_prefix(':').filter(|d| d.len() % 2 == 0 && d.is_ascii()).ok_or_else(|| bad("not a record"))?;
        let bytes: Option<Vec<u8>> = (0..digits.len() / 2).map(|k| u8::from_str_radix(&digits[2 * k..2 * k + 2], 16).ok()).collect();
        let b = bytes.ok_or_else(|| bad("not a record"))?;
        if b.len() < 5 || b.len() != usize::from(b[0]) + 5 {
            return Err(bad("its length is wrong"));
        }
        if b.iter().fold(0u8, |s, b| s.wrapping_add(*b)) != 0 {
            return Err(bad("its checksum is wrong"));
        }
        let (address, data) = (u64::from(b[1]) << 8 | u64::from(b[2]), &b[4..b.len() - 1]);
        let high = || data.iter().fold(0u64, |v, b| v << 8 | u64::from(*b));
        match b[3] {
            0 => match pieces.last_mut() {
                Some((at, last)) if *at + last.len() as u64 == base + address => last.extend(data),
                _ => pieces.push((base + address, data.to_vec())),
            },
            1 => ended = true,
            2 => base = high() << 4,
            4 => base = high() << 16,
            3 | 5 => {}
            _ => return Err(bad("unknown kind of record")),
        }
    }
    if !ended {
        return Err("its end is missing".into());
    }
    joined(pieces.iter().map(|(at, d)| (*at, d.as_slice())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_files() {
        let text = ":10010000214601360121470136007EFE09D2190140\n:100110002146017E17C20001FF5F16002148011928\n:00000001FF\n";
        let image = hex(text).unwrap();
        assert_eq!(image.len(), 0x120);
        assert_eq!(&image[0x100..0x104], &[0x21, 0x46, 0x01, 0x36]);
        assert!(image[..0x100].iter().all(|b| *b == ERASED));
        // An address record, as for flash at 0x0800_0000.
        assert_eq!(hex(":020000040800F2\n:020000000102FB\n:00000001FF").unwrap(), [1, 2]);
        assert!(hex(":020000000102FC\n:00000001FF").unwrap_err().contains("checksum"));
        assert!(hex(":020000000102FB\n").unwrap_err().contains("end"));
        assert!(hex(":02000000").is_err());
        assert!(hex("").is_err());
    }

    #[test]
    fn elf_files() {
        // A header, one segment for the flash and one for memory that is cleared.
        let mut f = vec![0u8; 0x100];
        f[..7].copy_from_slice(b"\x7fELF\x01\x01\x01");
        let mut put = |at: usize, n: usize, v: u32| f[at..at + n].copy_from_slice(&v.to_le_bytes()[..n]);
        put(0x1c, 4, 0x34);
        put(0x2a, 2, 0x20);
        put(0x2c, 2, 2);
        for (k, v) in [1, 0xf0, 0x0800_0010, 0x0800_0010, 4, 4, 5, 4].into_iter().enumerate() {
            put(0x34 + 4 * k, 4, v);
        }
        for (k, v) in [1, 0, 0x2000_0000, 0x2000_0000, 0, 64, 6, 4].into_iter().enumerate() {
            put(0x54 + 4 * k, 4, v);
        }
        f[0xf0..0xf4].copy_from_slice(&[1, 2, 3, 4]);
        let image = elf(&f).unwrap();
        assert_eq!((image.len(), &image[0x10..]), (0x14, &[1u8, 2, 3, 4][..]));
        for n in 0..f.len() {
            let _ = elf(&f[..n]);
        }
        assert!(elf(&f[..0xf2]).unwrap_err().contains("cut off"));
    }
}
