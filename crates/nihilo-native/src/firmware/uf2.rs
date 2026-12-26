//! Files of the format UF2, which some chips take as a USB drive: https://github.com/microsoft/uf2

/// Bytes of the program in a block: what the ROM of the RP2040 wants, and every other loader takes.
const PAYLOAD: usize = 256;
const BLOCK: usize = 512;
const FAMILY_IS_NAMED: u32 = 0x2000;

/// `gap` fills the last block.
pub fn blocks(base: u32, bytes: &[u8], family: u32, gap: u8) -> Vec<u8> {
    let count = bytes.len().div_ceil(PAYLOAD);
    let mut out = Vec::with_capacity(count * BLOCK);
    for (n, part) in bytes.chunks(PAYLOAD).enumerate() {
        let at = base + (n * PAYLOAD) as u32;
        for word in [0x0a32_4655, 0x9e5d_5157, FAMILY_IS_NAMED, at, PAYLOAD as u32, n as u32, count as u32, family] {
            out.extend(word.to_le_bytes());
        }
        out.extend(part);
        out.resize(n * BLOCK + 32 + PAYLOAD, gap);
        out.resize((n + 1) * BLOCK - 4, 0);
        out.extend(0x0ab1_6f30u32.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    /// Byte for byte the first and the last field of the table "File format" on the page of the format.
    #[test]
    fn a_block_is_that_of_the_format() {
        let all = super::blocks(0x2000_0000, &[7; 257], 0xe48b_ff56, 0xff);
        assert_eq!(all.len(), 1024);
        assert_eq!(&all[..8], b"UF2\nWQ]\x9e");
        let word = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap());
        assert_eq!([8, 12, 16, 20, 24, 28].map(word), [0x2000, 0x2000_0000, 256, 0, 2, 0xe48b_ff56]);
        assert_eq!([512 + 12, 512 + 20, 508, 1020].map(word), [0x2000_0100, 1, 0x0ab1_6f30, 0x0ab1_6f30]);
        assert_eq!((all[32], all[287], all[288]), (7, 7, 0));
        assert_eq!((all[544], all[545], all[799], all[800]), (7, 0xff, 0xff, 0));
    }
}
