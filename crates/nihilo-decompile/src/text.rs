//! Text as the programs of this world write it.

/// Reads UTF-8 and UTF-16, with a mark at the beginning or without. What is
/// neither is taken as Latin-1, so that every file gives some text. None for
/// binary data.
pub fn decode(data: &[u8]) -> Option<String> {
    if let Some(rest) = data.strip_prefix(b"\xef\xbb\xbf") {
        return Some(String::from_utf8_lossy(rest).into_owned());
    }
    if let Some(rest) = data.strip_prefix(b"\xff\xfe") {
        return Some(utf16(rest, u16::from_le_bytes));
    }
    if let Some(rest) = data.strip_prefix(b"\xfe\xff") {
        return Some(utf16(rest, u16::from_be_bytes));
    }
    // Every second byte of Latin letters in UTF-16 is 0.
    let head = &data[..data.len().min(4096)];
    let zeros = |odd: usize| head.iter().skip(odd).step_by(2).filter(|b| **b == 0).count();
    let half = head.len() / 2;
    if half > 1 && zeros(1) * 10 > half * 9 && zeros(0) == 0 {
        return Some(utf16(data, u16::from_le_bytes));
    }
    if half > 1 && zeros(0) * 10 > half * 9 && zeros(1) == 0 {
        return Some(utf16(data, u16::from_be_bytes));
    }
    let control = head.iter().filter(|b| **b < 32 && !b"\t\n\r\x0c\x1a".contains(b)).count();
    if control * 50 > head.len() {
        return None;
    }
    Some(match std::str::from_utf8(data) {
        Ok(text) => text.to_string(),
        Err(_) => data.iter().map(|b| char::from(*b)).collect(),
    })
}

fn utf16(data: &[u8], number: fn([u8; 2]) -> u16) -> String {
    let units = data.chunks_exact(2).map(|c| number([c[0], c[1]]));
    char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        let text = "Name;Wert\r\nC1;10µF\r\n";
        let wide = |mark: bool, number: fn(u16) -> [u8; 2]| {
            let units = mark.then_some(0xfeff).into_iter().chain(text.encode_utf16());
            units.flat_map(number).collect::<Vec<u8>>()
        };
        let mut files = vec![text.as_bytes().to_vec(), [b"\xef\xbb\xbf", text.as_bytes()].concat()];
        for mark in [true, false] {
            files.extend([wide(mark, u16::to_le_bytes), wide(mark, u16::to_be_bytes)]);
        }
        // Windows writes the sign for micro as one byte.
        files.push(text.chars().map(|c| c as u8).collect());
        for f in files {
            assert_eq!(decode(&f).as_deref(), Some(text));
        }
        assert_eq!(decode(b""), Some(String::new()));
        assert_eq!(decode(&[0; 5000]), None);
        assert_eq!(decode(b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0"), None);
    }
}
