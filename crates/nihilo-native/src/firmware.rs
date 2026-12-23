//! The firmware of a device, compiled and linked for the real chip.

use crate::elf::{Elf, Section};
use nihilo_ir::{Design, Diag, Diags, McuInfo, PartId};
use nihilo_lang::Project;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Firmware {
    /// What is flashed, from `base` on.
    pub image: Vec<u8>,
    pub base: u32,
    pub elf: PathBuf,
    /// Of the image.
    pub sha256: String,
    pub flash_bytes: u32,
    /// Static data.
    pub ram_bytes: u32,
    /// Parts whose value the sources use through `board.h`.
    pub value_parts: Vec<PartId>,
}

impl Firmware {
    /// What a linked file puts into the memories of a chip.
    pub fn read(elf: &Path, mcu: &McuInfo) -> Result<Firmware, Diags> {
        let unreadable = |why: String| Diag::error("T001", format!("cannot read {}: {why}", elf.display()));
        let file = std::fs::read(elf).map_err(|e| unreadable(e.to_string()))?;
        let file = Elf::parse(&file).map_err(unreadable)?;
        let ram_bytes = static_data(&file.sections, mcu)?;
        let image = image(&file, mcu)?;
        Ok(Firmware {
            base: mcu.flash_base,
            elf: elf.to_path_buf(),
            sha256: Sha256::digest(&image).iter().map(|b| format!("{b:02x}")).collect(),
            flash_bytes: image.len() as u32,
            ram_bytes,
            value_parts: Vec::new(),
            image,
        })
    }
}

/// The complaint about a memory that is too small.
fn too_large(memory: &str, needed: u64, available: u32) -> Diag {
    let more = needed.saturating_sub(u64::from(available));
    Diag::error("S012", format!("the firmware needs {needed} bytes of {memory}, the chip has {available}"))
        .help(format!("save {more} bytes, or take a larger chip"))
        .data(json!({ "memory": memory, "needed": needed, "available": available }))
}

/// Flash from its start to the last byte somebody put there. Gaps stay erased.
fn image(elf: &Elf, mcu: &McuInfo) -> Result<Vec<u8>, Diag> {
    let mut image = Vec::new();
    for s in elf.segments.iter().filter(|s| !s.bytes.is_empty()) {
        let Some(from) = s.stored.checked_sub(mcu.flash_base).filter(|from| *from < mcu.flash_bytes) else {
            let message = format!("the linker script puts {} bytes to {:#x}, where the chip has no flash", s.bytes.len(), s.stored);
            return Err(Diag::error("S012", message).help("start values of variables need a place in flash: `> RAM AT > FLASH`"));
        };
        let end = u64::from(from) + s.bytes.len() as u64;
        if end > u64::from(mcu.flash_bytes) {
            return Err(too_large("flash", end, mcu.flash_bytes));
        }
        if image.len() < end as usize {
            image.resize(end as usize, 0xff);
        }
        image[from as usize..end as usize].copy_from_slice(&s.bytes);
    }
    Ok(image)
}

/// Bytes from the start of RAM that are taken before the stack comes. Vendors'
/// linker scripts keep room for stack and heap in sections of these names.
fn static_data(sections: &[Section], mcu: &McuInfo) -> Result<u32, Diag> {
    let reserved = |s: &Section| [".stack", ".heap"].iter().any(|n| s.name.starts_with(n));
    let inside = |s: &&Section| s.allocated && s.size > 0 && s.address >= mcu.ram_base && s.address - mcu.ram_base < mcu.ram_bytes;
    let ends = sections.iter().filter(inside).filter(|s| !reserved(s)).map(|s| u64::from(s.address - mcu.ram_base) + u64::from(s.size));
    let needed = ends.max().unwrap_or(0);
    if needed > u64::from(mcu.ram_bytes) {
        return Err(too_large("RAM", needed, mcu.ram_bytes));
    }
    Ok(needed as u32)
}

/// None for a device without a microcontroller or without sources.
pub fn build_firmware(_p: &Project, _d: &Design) -> Result<Option<Firmware>, Diags> {
    Ok(None)
}
