//! Numbers as `rt/serve.c` reads and writes them: packed, in the order of the
//! bytes of this machine.

#[derive(Clone, Debug, Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u32(&mut self, v: usize) {
        self.0.extend((v as u32).to_ne_bytes());
    }
    /// A number that may be missing, -1 then.
    pub fn index(&mut self, v: Option<usize>) {
        self.0.extend(v.map_or(-1, |v| v as i32).to_ne_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend(v.to_ne_bytes());
    }
    pub fn f64(&mut self, v: f64) {
        self.0.extend(v.to_ne_bytes());
    }
    pub fn text(&mut self, bytes: &[u8]) {
        self.u32(bytes.len());
        self.0.extend(bytes);
    }
}

/// What is left of an answer. `None`: less than was asked for.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|b| b[0])
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_ne_bytes)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_ne_bytes)
    }
    pub fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_ne_bytes)
    }
    pub fn f64(&mut self) -> Option<f64> {
        self.array().map(f64::from_ne_bytes)
    }
    pub fn text(&mut self) -> Option<&'a [u8]> {
        let length = self.u32()?;
        self.take(length as usize)
    }
}
