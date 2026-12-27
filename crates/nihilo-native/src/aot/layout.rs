//! What stands at the addresses of a processor while its program runs, where that is not simply the flash from its
//! start on: a chip that is `mapped` lets its loader say which page is seen where.
//!
//! Known are the images that Espressif's tools write: a loader, a table of partitions, and an application whose
//! segments name the addresses for which they were linked (Espressif, ESP-IDF Programming Guide, "App Image Format"
//! and "Partition Tables"). What is found here decides about speed only: the loader itself runs and does what it does,
//! and as long as something else is seen than what stands here the program is interpreted.

use super::PAGE;
use super::memory::{Memory, Place};
use crate::elf::Segment;
use nihilo_ir::McuInfo;
use std::borrow::Cow;
use std::ops::Range;

/// `NH_NO_PAGE` of `rt/nh_cpu.h`
pub const NO_PAGE: u16 = u16::MAX;

pub struct Layout<'a> {
    /// What the core sees from the start of the addresses of the flash on.
    pub seen: Cow<'a, [u8]>,
    /// Which page of the flash is seen in each. Empty if the program cannot move them.
    pub pages: Vec<u16>,
    /// Code within `seen`, first address and bytes, where no symbols say it.
    pub code: Vec<(u32, u32)>,
    /// What the loaders copy to RAM as code.
    pub copied: Vec<Segment>,
    /// Bytes of the image that are not the program but its data, for instance settings that it keeps. In whole pages of
    /// `NH_PAGE_BYTES`.
    pub data: Vec<Range<u32>>,
}

/// Where the tools of Espressif put the table, and what begins an entry and an image.
const PARTITIONS: usize = 0x8000;
const PARTITION: [u8; 2] = [0xaa, 0x50];
const IMAGE: u8 = 0xe9;
const IMAGE_HEAD: usize = 24;

impl<'a> Layout<'a> {
    pub fn of(image: &'a [u8], mcu: &McuInfo, memory: &Memory) -> Layout<'a> {
        let pages = mcu.flash_bytes.checked_div(mcu.mapped).unwrap_or(0) as u16;
        let as_it_is =
            Layout { seen: Cow::Borrowed(image), pages: (0..pages).collect(), code: Vec::new(), copied: Vec::new(), data: erased(image) };
        if pages == 0 || image.first() != Some(&IMAGE) {
            return as_it_is;
        }
        let page = mcu.mapped;
        let mut layout = Layout { pages: vec![NO_PAGE; pages.into()], seen: Cow::Borrowed(&[]), ..as_it_is };
        let mut seen = Vec::new();
        for (from, address, bytes) in application(image).iter().flat_map(|at| segments(image, *at)) {
            match memory.place(address, bytes.len() as u32) {
                Some(Place::Flash(to)) if to % page == from % page && !bytes.is_empty() => {
                    let first = to / page;
                    for n in 0..=(to + bytes.len() as u32 - 1) / page - first {
                        layout.pages[(first + n) as usize] = (from / page + n) as u16;
                    }
                    if address == mcu.flash_base + to {
                        layout.code.push((address, bytes.len() as u32));
                    }
                }
                _ => layout.runs(address, bytes, mcu, memory),
            }
        }
        for (_, address, bytes) in segments(image, 0) {
            layout.runs(address, bytes, mcu, memory);
        }
        for (n, at) in layout.pages.iter().enumerate().filter(|(_, at)| **at != NO_PAGE) {
            let from = usize::from(*at) * page as usize;
            let bytes = image.get(from..image.len().min(from + page as usize)).unwrap_or_default();
            let to = n * page as usize;
            seen.resize(seen.len().max(to + bytes.len()), 0xff);
            seen[to..to + bytes.len()].copy_from_slice(bytes);
        }
        layout.seen = Cow::Owned(seen);
        layout.data = data(image);
        layout
    }

    /// A segment for the RAM. These chips have other addresses for its code than for its data, a window.
    fn runs(&mut self, address: u32, bytes: &[u8], mcu: &McuInfo, memory: &Memory) {
        let size = bytes.len() as u32;
        let data = address.wrapping_sub(mcu.ram_base) < mcu.ram_bytes;
        let taken = self.copied.iter().any(|s| address < s.address + s.size && s.address < address + size);
        if size > 0 && !data && !taken && memory.runs(address, size) {
            self.copied.push(Segment { address, stored: address, bytes: bytes.to_vec(), offset: 0, size });
        }
    }
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn partitions(image: &[u8]) -> impl Iterator<Item = &[u8; 32]> {
    image.get(PARTITIONS..).unwrap_or_default().as_chunks::<32>().0.iter().take_while(|e| e[..2] == PARTITION)
}

/// The partitions within the image for anything but an application. What a segment of a program lies in is none, whatever the
/// table says.
fn data(image: &[u8]) -> Vec<Range<u32>> {
    let program: Vec<Range<u32>> = std::iter::once(0)
        .chain(application(image))
        .flat_map(|at| segments(image, at))
        .map(|(from, _, bytes)| from..from + bytes.len() as u32)
        .collect();
    let within = |e: &[u8; 32]| {
        let (from, size) = (word(e, 4)?, word(e, 8)?);
        let (from, to) = (from.checked_next_multiple_of(PAGE)?, from.checked_add(size)? / PAGE * PAGE);
        let free = !program.iter().any(|p| p.start < to && from < p.end);
        (from < to && (from as usize) < image.len() && free).then_some(from..to)
    };
    partitions(image).filter(|e| e[2] != 0).filter_map(within).collect()
}

/// The pages in which nothing is programmed, as between two parts of a program that a linker has set apart: no program stands
/// there, and firmware may keep settings in them.
fn erased(image: &[u8]) -> Vec<Range<u32>> {
    let mut found: Vec<Range<u32>> = Vec::new();
    // What follows the last byte of an image is erased as well.
    for (n, page) in image.chunks(PAGE as usize).enumerate() {
        let from = n as u32 * PAGE;
        match found.last_mut() {
            _ if page.iter().any(|b| *b != 0xff) => {}
            Some(last) if last.end == from => last.end += PAGE,
            _ => found.push(from..from + PAGE),
        }
    }
    found
}

/// Where the application begins that a loader starts as long as nobody has chosen another one: `factory`, or else the
/// first one that can be replaced over the air.
fn application(image: &[u8]) -> Option<usize> {
    let apps = partitions(image).filter(|e| e[2] == 0 && e[3] < 0x20);
    word(apps.min_by_key(|e| e[3])?, 4).map(|at| at as usize)
}

/// Of the image at `at`: where each lies in the flash, the address that it is for, and its bytes.
fn segments(image: &[u8], at: usize) -> Vec<(u32, u32, &[u8])> {
    let mut found = Vec::new();
    let Some(count) = image.get(at..).filter(|i| i.first() == Some(&IMAGE)).and_then(|i| i.get(1)) else { return found };
    let mut at = at + IMAGE_HEAD;
    for _ in 0..*count {
        let (Some(address), Some(size)) = (word(image, at), word(image, at + 4)) else { break };
        let Some(bytes) = image.get(at + 8..).and_then(|rest| rest.get(..size as usize)) else { break };
        if address.checked_add(size).is_none() {
            break;
        }
        found.push(((at + 8) as u32, address, bytes));
        at += 8 + size as usize;
    }
    found
}
