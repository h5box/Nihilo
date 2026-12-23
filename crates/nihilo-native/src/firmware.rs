//! The firmware of a device, compiled and linked for the real chip.

use nihilo_ir::{Design, Diags, PartId};
use nihilo_lang::Project;
use std::path::PathBuf;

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

/// None for a device without a microcontroller or without sources.
pub fn build_firmware(_p: &Project, _d: &Design) -> Result<Option<Firmware>, Diags> {
    Ok(None)
}
