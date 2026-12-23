//! Unpacks deflated data (RFC 1951).

/// Longest code, in bits.
const MAX_BITS: usize = 15;
/// A block costs time even if nothing comes out of it. Real archives have one
/// for some ten thousand bytes.
const MAX_BLOCKS: usize = 100_000;

const LENGTH_BASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385,
    24577,
];
const DISTANCE_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// Order in which the lengths of the code for code lengths are stored.
const LENGTH_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    hold: u64,
    count: usize,
}

impl Bits<'_> {
    fn fill(&mut self) {
        while self.count <= 56 && self.at < self.data.len() {
            self.hold |= u64::from(self.data[self.at]) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    fn take(&mut self, n: usize) -> Option<usize> {
        if self.count < n {
            self.fill();
        }
        let value = (self.hold & ((1 << n) - 1)) as usize;
        self.drop(n).then_some(value)
    }

    fn drop(&mut self, n: usize) -> bool {
        if self.count < n {
            return false;
        }
        self.hold >>= n;
        self.count -= n;
        true
    }
}

/// A Huffman code as a table from the next `bits` bits to a symbol and the
/// length of its code; length 0 marks bits that no code begins with.
struct Code {
    bits: usize,
    table: Vec<(u16, u8)>,
}

impl Code {
    fn new(lengths: &[u8]) -> Option<Code> {
        let bits = usize::from(*lengths.iter().max()?).max(1);
        let mut next = [0usize; MAX_BITS + 2];
        for &l in lengths.iter().filter(|l| **l > 0) {
            next[usize::from(l) + 1] += 1;
        }
        for l in 1..=MAX_BITS {
            next[l + 1] = (next[l] + next[l + 1]) << 1;
        }
        let mut table = vec![(0, 0); 1 << bits];
        // `next[l]` is the first code of length `l`, before any is given away.
        for (symbol, &l) in lengths.iter().enumerate().filter(|(_, l)| **l > 0) {
            let length = usize::from(l);
            let code = next[length];
            next[length] += 1;
            if code >> length != 0 {
                return None;
            }
            let reversed = code.reverse_bits() >> (usize::BITS as usize - length);
            for slot in (reversed..table.len()).step_by(1 << length) {
                table[slot] = (symbol as u16, l);
            }
        }
        Some(Code { bits, table })
    }

    fn read(&self, bits: &mut Bits) -> Option<usize> {
        if bits.count < self.bits {
            bits.fill();
        }
        let (symbol, length) = self.table[(bits.hold & ((1 << self.bits) - 1)) as usize];
        (length > 0 && bits.drop(usize::from(length))).then_some(usize::from(symbol))
    }
}

fn fixed_codes() -> Option<(Code, Code)> {
    let mut lengths = [8u8; 288];
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    Some((Code::new(&lengths)?, Code::new(&[5; 30])?))
}

fn stored_codes(bits: &mut Bits) -> Option<(Code, Code)> {
    let (literals, distances, count) = (bits.take(5)? + 257, bits.take(5)? + 1, bits.take(4)? + 4);
    let mut lengths = [0u8; 19];
    for &i in &LENGTH_ORDER[..count] {
        lengths[i] = bits.take(3)? as u8;
    }
    let code = Code::new(&lengths)?;
    let mut lengths: Vec<u8> = Vec::with_capacity(literals + distances);
    while lengths.len() < literals + distances {
        let (value, times) = match code.read(bits)? {
            16 => (*lengths.last()?, 3 + bits.take(2)?),
            17 => (0, 3 + bits.take(3)?),
            18 => (0, 11 + bits.take(7)?),
            length => (length as u8, 1),
        };
        lengths.extend(std::iter::repeat_n(value, times));
    }
    if lengths.len() > literals + distances {
        return None;
    }
    Some((Code::new(&lengths[..literals])?, Code::new(&lengths[literals..])?))
}

/// None if the data are damaged or give more than `limit` bytes.
pub fn inflate(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut bits = Bits { data, at: 0, hold: 0, count: 0 };
    let mut out = Vec::new();
    for _ in 0..MAX_BLOCKS {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => copy(&mut bits, &mut out, limit)?,
            1 => {
                let (literals, distances) = fixed_codes()?;
                block(&mut bits, &literals, &distances, &mut out, limit)?;
            }
            2 => {
                let (literals, distances) = stored_codes(&mut bits)?;
                block(&mut bits, &literals, &distances, &mut out, limit)?;
            }
            _ => return None,
        }
        if last {
            return Some(out);
        }
    }
    None
}

/// A block that is not compressed.
fn copy(bits: &mut Bits, out: &mut Vec<u8>, limit: usize) -> Option<()> {
    let padding = bits.count % 8;
    bits.take(padding)?;
    let (length, inverse) = (bits.take(16)?, bits.take(16)?);
    if length != !inverse & 0xffff || out.len() + length > limit {
        return None;
    }
    for _ in 0..length {
        out.push(bits.take(8)? as u8);
    }
    Some(())
}

fn block(bits: &mut Bits, literals: &Code, distances: &Code, out: &mut Vec<u8>, limit: usize) -> Option<()> {
    loop {
        let symbol = literals.read(bits)?;
        if symbol < 256 {
            if out.len() >= limit {
                return None;
            }
            out.push(symbol as u8);
            continue;
        }
        if symbol == 256 {
            return Some(());
        }
        let i = symbol - 257;
        let length = usize::from(*LENGTH_BASE.get(i)?) + bits.take(usize::from(LENGTH_EXTRA[i]))?;
        let i = distances.read(bits)?;
        let distance = usize::from(*DISTANCE_BASE.get(i)?) + bits.take(usize::from(DISTANCE_EXTRA[i]))?;
        let from = out.len().checked_sub(distance)?;
        if out.len() + length > limit {
            return None;
        }
        // The source may reach into what is being written.
        for j in from..from + length {
            out.push(out[j]);
        }
    }
}
