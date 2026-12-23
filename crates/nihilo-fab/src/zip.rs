//! An archive that is the same every time.

/// Packs files into a ZIP archive without compressing them: drawings of a board
/// are small, and every program can read a stored file. All of them carry the
/// first day that the format knows, so equal files give equal archives.
pub fn archive(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    const VERSION: u16 = 20;
    const UNIX: u16 = 3 << 8;
    const FIRST_DAY: u16 = 1 << 5 | 1;
    const PLAIN_FILE: u32 = 0o100_644 << 16;
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, data) in files {
        let start = out.len() as u32;
        // What the entry before the file and the one in the directory share.
        let mut entry = Vec::new();
        put16(&mut entry, &[VERSION, 0, 0, 0, FIRST_DAY]);
        put32(&mut entry, &[crc32(data), data.len() as u32, data.len() as u32]);
        put16(&mut entry, &[name.len() as u16, 0]);

        out.extend(b"PK\x03\x04");
        out.extend(&entry);
        out.extend(name.as_bytes());
        out.extend(data);

        directory.extend(b"PK\x01\x02");
        put16(&mut directory, &[UNIX | VERSION]);
        directory.extend(&entry);
        put16(&mut directory, &[0, 0, 0]);
        put32(&mut directory, &[PLAIN_FILE, start]);
        directory.extend(name.as_bytes());
    }
    let (start, size, count) = (out.len() as u32, directory.len() as u32, files.len() as u16);
    out.extend(directory);
    out.extend(b"PK\x05\x06");
    put16(&mut out, &[0, 0, count, count]);
    put32(&mut out, &[size, start]);
    put16(&mut out, &[0]);
    out
}

fn put16(out: &mut Vec<u8>, values: &[u16]) {
    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

fn put32(out: &mut Vec<u8>, values: &[u32]) {
    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !data.iter().fold(!0, |c, b| TABLE[(c as u8 ^ b) as usize] ^ c >> 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum() {
        // The check value of CRC-32/ISO-HDLC.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }
}
