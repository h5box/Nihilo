//! Translates a firmware image into C; see `rt/nh_cpu.h` and `rt/interp.h`.

mod blocks;
mod code;

use crate::elf::Elf;
use crate::firmware::Firmware;
use crate::rv32::Isa;
use blocks::{Block, Finder};
use code::Chunk;
use nihilo_ir::{Diag, Diags, McuInfo};
use std::fmt::Write;

/// Files the translated code includes.
pub const FILES: &[(&str, &str)] = &[("interp.h", include_str!("../rt/interp.h")), ("interp.c", include_str!("../rt/interp.c"))];

/// C files by name, which together define `nh_image`. `soc` is the symbol of the
/// SoC model.
pub fn translate(f: &Firmware, mcu: &McuInfo, soc: &str) -> Result<Vec<(String, String)>, Diags> {
    let refused = |why: String| Diag::error("S013", why);
    let isa = Isa::parse(&mcu.isa).ok_or_else(|| refused(format!("instruction set `{}`", mcu.isa)))?;
    let bytes = std::fs::read(&f.elf).map_err(|e| Diag::error("T001", format!("{}: {e}", f.elf.display())))?;
    let elf = Elf::parse(&bytes).map_err(|e| Diag::error("T001", format!("{}: {e}", f.elf.display())))?;
    let blocks = find(f, mcu, isa, &elf);
    let head = head(mcu, isa, soc);
    let per_chunk: usize = std::env::var("CHUNK").ok().and_then(|s| s.parse().ok()).unwrap_or(150);
    let per_file: usize = std::env::var("FILE").ok().and_then(|s| s.parse().ok()).unwrap_or(900);
    let mut chunks: Vec<&[Block]> = Vec::new();
    let mut from = 0;
    let mut size = 0;
    for (i, b) in blocks.iter().enumerate() {
        if size + b.ops.len() > per_chunk && i > from {
            chunks.push(&blocks[from..i]);
            (from, size) = (i, 0);
        }
        size += b.ops.len();
    }
    if from < blocks.len() {
        chunks.push(&blocks[from..]);
    }
    let mut files = vec![("interpreter.c".to_string(), format!("{head}#include \"interp.c\"\n"))];
    let mut text = String::new();
    let mut size = 0;
    for (number, blocks) in chunks.iter().enumerate() {
        Chunk { number, blocks }.write(&mut text);
        size += blocks.iter().map(|b| b.ops.len()).sum::<usize>();
        if size > per_file || number + 1 == chunks.len() {
            files.push((format!("code-{}.c", files.len()), format!("{head}#include \"interp.h\"\n{text}")));
            text.clear();
            size = 0;
        }
    }
    files.push(("image.c".into(), image(f, mcu, &head, &chunks)));
    Ok(files)
}

fn find(f: &Firmware, mcu: &McuInfo, isa: Isa, elf: &Elf) -> Vec<Block> {
    let mut finder = Finder::new(&f.image, f.base, isa);
    finder.follow(mcu.flash_base);
    finder.follow(elf.entry);
    let code = |at: u32| elf.sections.iter().any(|s| s.executable && at.wrapping_sub(s.address) < s.size);
    for s in elf.symbols.iter().filter(|s| code(s.address)) {
        if s.function {
            finder.function(s.address, s.size)
        }
    }
    finder.blocks()
}

fn head(mcu: &McuInfo, isa: Isa, soc: &str) -> String {
    let mut out = String::new();
    let mut define = |name: &str, value: String| {
        let _ = writeln!(out, "#define {name} {value}");
    };
    define("NH_SOC", soc.into());
    define("NH_FLASH_BASE", format!("{:#x}u", mcu.flash_base));
    define("NH_FLASH_SIZE", format!("{}u", mcu.flash_bytes));
    define("NH_RAM_BASE", format!("{:#x}u", mcu.ram_base));
    define("NH_RAM_SIZE", format!("{}u", mcu.ram_bytes));
    define("NH_REGISTERS", isa.registers().to_string());
    define("NH_MULTIPLY", u32::from(isa.multiply).to_string());
    define("NH_COMPRESSED", u32::from(isa.compressed).to_string());
    out
}

fn image(f: &Firmware, mcu: &McuInfo, head: &str, chunks: &[&[Block]]) -> String {
    let mut out = format!("{head}#include \"interp.h\"\n\nconst uint8_t nh_image_flash[NH_FLASH_SIZE] = {{\n");
    for line in f.image.chunks(32) {
        for b in line {
            let _ = write!(out, "{b},");
        }
        out.push('\n');
    }
    if (f.image.len() as u32) < mcu.flash_bytes {
        let _ = writeln!(out, "[{} ... {}] = 0xff", f.image.len(), mcu.flash_bytes - 1);
    }
    out.push_str("};\n\nconst uint32_t nh_image_map[NH_FLASH_SIZE / 2] = {\n");
    for (number, blocks) in chunks.iter().enumerate() {
        for (i, b) in blocks.iter().enumerate() {
            for (at, _) in b.each() {
                let v = if at == b.start { format!("NH_START({number}, {i})") } else { "NH_INSIDE".into() };
                let _ = write!(out, "[{}] = {v},", (at - mcu.flash_base) / 2);
            }
            out.push('\n');
        }
    }
    out.push_str("};\n\n");
    for i in 0..chunks.len() {
        let _ = writeln!(out, "nh_code nh_image_code_{i};");
    }
    out.push_str("nh_code *const nh_image_code[] = {\n");
    for i in 0..chunks.len() {
        let _ = writeln!(out, "    nh_image_code_{i},");
    }
    out.push_str("};\n");
    let limit = mcu.ram_base + f.ram_bytes;
    let _ = writeln!(
        out,
        "\nconst nh_firmware nh_image = {{nh_image_flash, NH_FLASH_BASE, NH_FLASH_SIZE, NH_RAM_BASE, NH_RAM_SIZE, {limit:#x}u, nh_image_run}};"
    );
    out
}
