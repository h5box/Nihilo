//! Bytes inside JSON.

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = chunk.iter().fold(0u32, |g, b| g << 8 | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            let digit = DIGITS[(group >> (18 - 6 * i)) as usize & 63];
            out.push(if i <= chunk.len() { digit as char } else { '=' });
        }
    }
    out
}

/// `None` unless `text` is what [`encode`] makes.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for chunk in text.as_bytes().chunks(4) {
        let used = chunk.iter().position(|c| *c == b'=').unwrap_or(4);
        if chunk.len() < 4 || used < 2 || chunk[used..].iter().any(|c| *c != b'=') {
            return None;
        }
        let mut group = 0u32;
        for c in chunk {
            let digit = if *c == b'=' { 0 } else { DIGITS.iter().position(|d| d == c)? };
            group = group << 6 | digit as u32;
        }
        out.extend(&group.to_be_bytes()[1..used]);
    }
    (encode(&out) == text).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples of RFC 4648.
    #[test]
    fn known_texts() {
        for (plain, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(encode(plain.as_bytes()), text);
            assert_eq!(decode(text).as_deref(), Some(plain.as_bytes()));
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(decode(&encode(&all)), Some(all));
        for wrong in ["Zg=", "Z===", "Zh==", "Zm9v Zg", "Zg==Zg==", "=m9v", "Zm9ü"] {
            assert_eq!(decode(wrong), None, "{wrong}");
        }
    }
}
