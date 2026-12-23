//! Numbers as text that is short and quick to read back: whole numbers of
//! variable length, compressed in the block format of LZ4, in base64. The
//! reader is `unpack` in `view/base.js`.

use nihilo_ir::base64;

/// A list of whole numbers, most of them small.
#[derive(Clone, Debug, Default)]
pub struct Numbers(pub Vec<u8>);

impl Numbers {
    /// Seven bits a byte, the lowest first; the top bit says that more follow.
    pub fn put(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.0.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.0.push(v as u8);
    }

    /// The sign goes to the lowest bit, so that small negative numbers stay short.
    pub fn put_signed(&mut self, v: i64) {
        self.put(((v << 1) ^ (v >> 63)) as u64);
    }

    pub fn text(&self) -> String {
        blob(&self.0)
    }
}

/// Bytes as text: their number, then an LZ4 block.
pub fn blob(bytes: &[u8]) -> String {
    let mut out = Numbers::default();
    out.put(bytes.len() as u64);
    compress(bytes, &mut out.0);
    base64::encode(&out.0)
}

const SHORTEST: usize = 4;
/// The format wants the last bytes as they are and no repetition starting later
/// than this before the end.
const LAST_LITERALS: usize = 5;
const NO_MATCH_AFTER: usize = 12;
const FARTHEST: usize = 0xffff;
const HASH_BITS: u32 = 16;

fn compress(input: &[u8], out: &mut Vec<u8>) {
    let word = |i: usize| u32::from_le_bytes([input[i], input[i + 1], input[i + 2], input[i + 3]]);
    let slot = |w: u32| (w.wrapping_mul(2_654_435_761) >> (32 - HASH_BITS)) as usize;
    // Where each hash was seen last, plus one.
    let mut seen = vec![0usize; 1 << HASH_BITS];
    let (mut at, mut waiting) = (0, 0);
    while at + NO_MATCH_AFTER < input.len() {
        let w = word(at);
        let before = std::mem::replace(&mut seen[slot(w)], at + 1);
        let from = before.wrapping_sub(1);
        if before == 0 || at - from > FARTHEST || word(from) != w {
            at += 1;
            continue;
        }
        let end = input.len() - LAST_LITERALS;
        let mut length = SHORTEST;
        while at + length < end && input[from + length] == input[at + length] {
            length += 1;
        }
        sequence(out, &input[waiting..at], Some((at - from, length)));
        // Every fourth place is enough to find the next repetition.
        for i in (at + 1..(at + length).min(input.len() - NO_MATCH_AFTER)).step_by(4) {
            seen[slot(word(i))] = i + 1;
        }
        at += length;
        waiting = at;
    }
    sequence(out, &input[waiting..], None);
}

/// Bytes as they are, then `(how far back, how many)` to repeat.
fn sequence(out: &mut Vec<u8>, literals: &[u8], again: Option<(usize, usize)>) {
    let more = again.map_or(0, |(_, length)| length - SHORTEST);
    out.push((literals.len().min(15) << 4 | more.min(15)) as u8);
    let rest = |out: &mut Vec<u8>, n: usize| {
        if let Some(n) = n.checked_sub(15) {
            out.extend(std::iter::repeat_n(255, n / 255));
            out.push((n % 255) as u8);
        }
    };
    rest(out, literals.len());
    out.extend(literals);
    if let Some((back, _)) = again {
        out.extend((back as u16).to_le_bytes());
        rest(out, more);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 15 in a token means that more bytes follow, up to the first below 255.
    fn length(b: &[u8], at: &mut usize, short: u8) -> usize {
        let mut n = usize::from(short);
        while short == 15 {
            *at += 1;
            n += usize::from(b[*at - 1]);
            if b[*at - 1] < 255 {
                break;
            }
        }
        n
    }

    /// The reader, as the format describes it.
    fn read(text: &str) -> Vec<u8> {
        let b = base64::decode(text).unwrap();
        let head = b.iter().position(|x| *x < 0x80).unwrap() + 1;
        let size = b[..head].iter().rev().fold(0, |n, x| n << 7 | usize::from(x & 0x7f));
        let (mut at, mut out) = (head, Vec::new());
        while at < b.len() {
            let token = b[at];
            at += 1;
            let literals = length(&b, &mut at, token >> 4);
            out.extend(&b[at..at + literals]);
            at += literals;
            if at == b.len() {
                break;
            }
            let back = usize::from(b[at]) | usize::from(b[at + 1]) << 8;
            at += 2;
            for _ in 0..length(&b, &mut at, token & 15) + SHORTEST {
                out.push(out[out.len() - back]);
            }
        }
        assert_eq!(out.len(), size);
        out
    }

    #[test]
    fn what_goes_in_comes_out() {
        let mut state = 1u64;
        let mut random = move || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (state >> 33) as u8
        };
        for size in [0, 1, 4, 11, 12, 13, 14, 15, 16, 17, 40, 300, 5000, 70_000, 200_000] {
            let noise: Vec<u8> = (0..size).map(|_| random()).collect();
            let same = vec![7u8; size];
            let period: Vec<u8> = (0..size).map(|i| (i * i % 97) as u8).collect();
            let far: Vec<u8> = (0..size).map(|i| noise[i % size.min(66_000)]).collect();
            for bytes in [&noise, &same, &period, &far] {
                assert_eq!(&read(&blob(bytes)), bytes, "{size}");
            }
            if size == 200_000 {
                assert!(blob(&same).len() < 1200 && blob(&period).len() < 3000 && blob(&noise).len() < size * 4 / 3 + 1200);
            }
        }
    }

    #[test]
    fn whole_numbers() {
        let mut n = Numbers::default();
        for v in [0, 1, -1, 63, -64, 64, i64::MAX, i64::MIN] {
            n.put_signed(v);
        }
        n.put(u64::MAX);
        assert_eq!(n.0[..7], [0, 2, 1, 126, 127, 128, 1]);
        assert_eq!(n.0.len(), 7 + 3 * 10);
    }
}
