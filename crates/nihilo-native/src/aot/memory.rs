//! Where addresses lead: flash and RAM of the chip, a second RAM for data, whose bytes the model keeps behind those of
//! the first, and the windows through which the same bytes are seen
//! at other addresses.

use super::layout::NO_PAGE;
use super::refused;
use nihilo_ir::{Diag, McuInfo, MemoryCache};

/// So many bytes from the start of one of the two. Behind the RAM comes the one for data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Flash(u32),
    Ram(u32),
}

struct Window {
    base: u32,
    bytes: u32,
    of: Place,
    /// `no_lookup` and `no_allocate` of the package.
    beside: [bool; 2],
}

pub struct Memory {
    flash: (u32, u32),
    ram: (u32, u32),
    windows: Vec<Window>,
    /// Bytes of a page of the flash that the program can move, and which one is seen in each place.
    mapped: Option<(u32, Vec<u16>)>,
    cache: Option<MemoryCache>,
    data_cache: Option<MemoryCache>,
}

impl Memory {
    /// What is wrong with the memories of a chip otherwise.
    pub fn of(mcu: &McuInfo) -> Result<Memory, Diag> {
        let mut memory = Memory {
            flash: (mcu.flash_base, mcu.flash_bytes),
            ram: (mcu.ram_base, mcu.ram_bytes),
            windows: Vec::new(),
            mapped: None,
            cache: mcu.cache,
            data_cache: mcu.data_cache,
        };
        let windows = mcu.windows.iter().map(|w| ("a window", w.base, w.bytes));
        let second = mcu.data_ram.map(|m| ("the RAM for data", m.base, m.bytes));
        let all: Vec<_> = [("flash", mcu.flash_base, mcu.flash_bytes), ("RAM", mcu.ram_base, mcu.ram_bytes)]
            .into_iter()
            .chain(second)
            .chain(windows)
            .collect();
        for (i, &(name, base, bytes)) in all.iter().enumerate() {
            if !base.is_multiple_of(4) || !bytes.is_multiple_of(4) || bytes == 0 {
                return Err(refused(format!("{name} has {bytes} bytes at {base:#x}, which are not whole words")));
            }
            if base.checked_add(bytes - 1).is_none() {
                return Err(refused(format!("{name} has {bytes} bytes at {base:#x}, which is beyond 32 bits")));
            }
            let overlaps = |other: &&(&str, u32, u32)| base <= other.1 + (other.2 - 1) && other.1 <= base + (bytes - 1);
            if let Some(other) = all[..i].iter().find(overlaps) {
                let at = if name == "RAM" { String::new() } else { format!(" at {base:#x}") };
                return Err(refused(format!("{} and {name} overlap{at}", other.0)));
            }
        }
        for MemoryCache { bytes, line, ways, .. } in mcu.cache.into_iter().chain(mcu.data_cache) {
            let whole = line.is_power_of_two() && (4..=256).contains(&line) && ways > 0;
            let lines = if whole && bytes % line == 0 { bytes / line } else { 0 };
            if !(1..=4096).contains(&lines) || !lines.is_multiple_of(ways) {
                return Err(refused(format!("no cache has {bytes} bytes in lines of {line} and {ways} places for each")));
            }
        }
        if mcu.data_cache.is_some() && mcu.cache.is_none() {
            return Err(refused("there is a cache for data but none for instructions".into()));
        }
        if mcu.rewritable > mcu.flash_bytes {
            return Err(refused(format!("{} bytes of {} in the flash are rewritable", mcu.rewritable, mcu.flash_bytes)));
        }
        if mcu.mapped > 0
            && !(mcu.mapped.is_power_of_two()
                && mcu.mapped >= 1024
                && mcu.flash_bytes.is_multiple_of(mcu.mapped)
                && mcu.flash_bytes / mcu.mapped < 1 << 15)
        {
            return Err(refused(format!("the flash of {} bytes is mapped in pages of {}", mcu.flash_bytes, mcu.mapped)));
        }
        for b in &mcu.buses {
            if b.bytes == 0 || b.base.checked_add(b.bytes - 1).is_none() {
                return Err(refused(format!("a bus has {} bytes at {:#x}, which is nothing or beyond 32 bits", b.bytes, b.base)));
            }
        }
        for w in &mcu.windows {
            let Some(of) = memory.place(w.of, w.bytes) else {
                let what = format!("the window at {:#x} shows {} bytes from {:#x} on, which are neither all flash", w.base, w.bytes, w.of);
                return Err(refused(what + " nor all RAM"));
            };
            memory.windows.push(Window { base: w.base, bytes: w.bytes, of, beside: [w.no_lookup, w.no_allocate] });
        }
        if let Some(m) = mcu.data_ram {
            if mcu.ram_bytes.checked_add(m.bytes).is_none_or(|all| all > i32::MAX as u32) {
                return Err(refused(format!("the RAM and the RAM for data have {} and {} bytes, too many", mcu.ram_bytes, m.bytes)));
            }
            memory.windows.push(Window { base: m.base, bytes: m.bytes, of: Place::Ram(mcu.ram_bytes), beside: [false; 2] });
        }
        Ok(memory)
    }

    /// The same memories while these pages of the flash are seen, each `size` bytes.
    pub fn mapped(&mut self, size: u32, pages: Vec<u16>) {
        self.mapped = Some((size, pages)).filter(|(size, _)| *size > 0);
    }
    /// Where in the flash that lies which is seen so far from the start of its addresses.
    fn seen(&self, from: u32, bytes: u32) -> Option<Place> {
        let Some((size, pages)) = &self.mapped else { return Some(Place::Flash(from)) };
        let page = *pages.get((from / size) as usize)?;
        (page != NO_PAGE && from % size + bytes <= *size).then(|| Place::Flash(u32::from(page) * size + from % size))
    }

    /// Where so many bytes from an address on lie. None if they do not all lie in one memory.
    pub fn place(&self, address: u32, bytes: u32) -> Option<Place> {
        let within = |(base, size): (u32, u32)| {
            let from = address.wrapping_sub(base);
            (from < size && bytes <= size - from).then_some(from)
        };
        let window = |w: &Window| {
            within((w.base, w.bytes)).and_then(|from| match w.of {
                Place::Flash(at) => self.seen(at + from, bytes),
                Place::Ram(at) => Some(Place::Ram(at + from)),
            })
        };
        let whole = || within(self.ram).map(Place::Ram).or_else(|| within(self.flash).and_then(|from| self.seen(from, bytes)));
        whole().or_else(|| self.windows.iter().find_map(window))
    }
    pub fn ram(&self, address: u32, bytes: u32) -> Option<u32> {
        if let Some(Place::Ram(at)) = self.place(address, bytes) { Some(at) } else { None }
    }
    /// Whether these bytes of RAM can be code.
    pub fn runs(&self, address: u32, bytes: u32) -> bool {
        self.ram(address, bytes).is_some_and(|at| at < self.ram.1)
    }
    /// Of what is read as usual; the runtime looks after what goes around the cache.
    pub fn flash(&self, address: u32, bytes: u32) -> Option<u32> {
        let beside = |w: &Window| w.beside != [false; 2] && address.wrapping_sub(w.base) < w.bytes;
        match self.place(address, bytes) {
            Some(Place::Flash(at)) if !self.windows.iter().any(beside) => Some(at),
            _ => None,
        }
    }

    /// The lines of the cache, if there is one, through which so many bytes of code come from the flash.
    pub fn lines(&self, address: u32, bytes: u32) -> std::ops::Range<u32> {
        let at = self.place(address, bytes).and_then(|p| if let Place::Flash(at) = p { Some(at) } else { None });
        Self::lines_of(self.cache, at, bytes)
    }
    /// The same for what is read as data.
    pub fn data_lines(&self, address: u32, bytes: u32) -> std::ops::Range<u32> {
        Self::lines_of(self.data_cache.or(self.cache), self.flash(address, bytes), bytes)
    }
    fn lines_of(cache: Option<MemoryCache>, at: Option<u32>, bytes: u32) -> std::ops::Range<u32> {
        match (cache, at) {
            (Some(cache), Some(at)) => at / cache.line..(at + bytes - 1) / cache.line + 1,
            _ => 0..0,
        }
    }

    /// The windows as `nh_window` of `rt/interp.h`.
    pub fn windows(&self) -> impl Iterator<Item = String> {
        self.windows.iter().map(|w| {
            let (from, ram) = match w.of {
                Place::Flash(at) => (at, "false"),
                Place::Ram(at) => (at, "true"),
            };
            let [no_lookup, no_allocate] = w.beside;
            format!("{{{:#x}u, {}u, {from}u, {ram}, {no_lookup}, {no_allocate}}}", w.base, w.bytes)
        })
    }
}
