//! Translates a firmware image into C; see `rt/nh_cpu.h` and `rt/interp.h`.

mod blocks;
mod calm;
mod code;
mod known;
mod rounds;
mod table;

use crate::elf::{ARM, Elf, Segment};
use crate::firmware::Firmware;
use crate::ops::{Costs, InstructionSet, Roles};
use crate::{rv32, thumb};
use blocks::{Block, Code, Finder, Insts};
use code::{Chunk, Source};
use nihilo_ir::{Diag, Diags, McuInfo};
use rounds::Loops;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::ops::Bound::{Excluded, Included};
use table::Table;

/// Files the translated code includes.
pub const FILES: &[(&str, &str)] = &[
    ("interp.h", include_str!("../rt/interp.h")),
    ("interp.c", include_str!("../rt/interp.c")),
    ("interp_rv32.h", include_str!("../rt/interp_rv32.h")),
    ("nh_thumb.h", include_str!("../rt/nh_thumb.h")),
];

/// Instructions in one C function, where clang is fastest: it has to follow the
/// registers through all blocks of a function at once, and on the other hand
/// every function loads and stores them.
const CHUNK: usize = 150;
/// Instructions in one C file, about half a second of clang.
const FILE: usize = 900;

/// C files by name, which together define `nh_image`. `soc` is the symbol of the
/// SoC model. Files of code that has not changed are the same as before.
pub fn translate(f: &Firmware, mcu: &McuInfo, soc: &str) -> Result<Vec<(String, String)>, Diags> {
    let isa = check(f, mcu)?;
    let unreadable = |why: String| Diag::error("T001", format!("cannot read {}: {why}", f.elf.display()));
    let bytes = std::fs::read(&f.elf).map_err(|e| unreadable(e.to_string()))?;
    let elf = Elf::parse(&bytes).map_err(unreadable)?;
    let isa = &*isa;
    if elf.machine != isa.elf().0 {
        return Err(refused(format!("{} is a program for another processor", f.elf.display())).into());
    }
    let mut found = finder(f, mcu, isa, &elf);
    let functions = functions(&mut found, &elf);
    let mut in_ram = copied(mcu, isa, &elf);
    let copied: BTreeMap<u32, Block> = in_ram.iter_mut().flat_map(|(_, finder)| finder.blocks(true)).map(|b| (b.start, b)).collect();
    let copied: Vec<Block> = copied.into_values().collect();
    let mut insts = Insts::new();
    for b in functions.iter().flatten().chain(&copied) {
        let mut context = 0;
        for (i, (at, inst)) in b.each().enumerate() {
            insts.insert(at, Code { inst: inst.clone(), context, copied: b.copied.as_ref().map(|bits| bits[i]) });
            context = inst.context;
        }
    }
    let about = About { mcu, roles: isa.roles(), costs: isa.costs(), alignment: isa.alignment() };
    let loops = Loops::find(&insts, about);
    let from = Source { about, image: &f.image, insts: &insts, loops: &loops };
    let packed = pack(functions).into_iter().chain(pack(vec![copied]));
    let chunks: Vec<Chunk> = packed.enumerate().map(|(i, blocks)| Chunk::new(i, blocks, from)).collect();
    if chunks.len() > usize::from(u16::MAX) {
        // The map of the image has 16 bits for the number of a function.
        return Err(refused(format!("{} KiB are too much code", f.image.len() / 1024)).into());
    }

    let tables = Tables::of(&about, &found, &in_ram)?;
    let head = head(f, about, isa, soc);
    let mut files = vec![("interpreter.c".to_string(), format!("{head}#include \"interp.c\"\n"))];
    let mut text = String::new();
    let mut size = 0;
    for (i, chunk) in chunks.iter().enumerate() {
        chunk.write(&mut text);
        size += chunk.addresses().count();
        if size >= FILE || i + 1 == chunks.len() {
            files.push((format!("code-{}.c", files.len()), format!("{head}#include \"interp.h\"\n{text}")));
            text.clear();
            size = 0;
        }
    }
    files.push(("image.c".into(), image(f, mcu, &head, &chunks, &tables)));
    Ok(files)
}

/// What all parts of the translation have to know of the chip.
#[derive(Clone, Copy)]
pub struct About<'a> {
    pub mcu: &'a McuInfo,
    pub roles: Roles,
    pub costs: Costs,
    pub alignment: u32,
}

fn refused(why: String) -> Diag {
    Diag::error("S013", format!("the firmware cannot be translated: {why}"))
}

/// Refuses chips whose instructions nobody here understands.
pub fn instruction_set(mcu: &McuInfo) -> Result<Box<dyn InstructionSet>, Diag> {
    let unknown = || refused(format!("the instruction set `{}` is not known", mcu.isa));
    let risc_v = || rv32::Isa::parse(&mcu.isa).map(|isa| Box::new(isa) as Box<dyn InstructionSet>);
    let arm = || thumb::Core::parse(&mcu.isa).map(|core| Box::new(core) as Box<dyn InstructionSet>);
    risc_v().or_else(arm).ok_or_else(|| {
        unknown().help("known are rv32i and rv32e with the extensions m, c, zicsr and zifencei, and the cores cortex-m0plus and cortex-m4")
    })
}

/// What the translation takes for granted.
fn check(f: &Firmware, mcu: &McuInfo) -> Result<Box<dyn InstructionSet>, Diag> {
    let isa = instruction_set(mcu)?;
    let memories = [("flash", mcu.flash_base, mcu.flash_bytes), ("RAM", mcu.ram_base, mcu.ram_bytes)];
    for (name, base, bytes) in memories {
        if !base.is_multiple_of(4) || !bytes.is_multiple_of(4) || bytes == 0 {
            return Err(refused(format!("{name} has {bytes} bytes at {base:#x}, which are not whole words")));
        }
        if base.checked_add(bytes - 1).is_none() {
            return Err(refused(format!("{name} has {bytes} bytes at {base:#x}, which is beyond 32 bits")));
        }
    }
    if mcu.flash_base < mcu.ram_base + (mcu.ram_bytes - 1) && mcu.ram_base < mcu.flash_base + (mcu.flash_bytes - 1) {
        return Err(refused("flash and RAM overlap".into()));
    }
    if f.base != mcu.flash_base || f.image.len() as u64 > u64::from(mcu.flash_bytes) {
        return Err(refused(format!("{} bytes at {:#x} are not in the flash of the chip", f.image.len(), f.base)));
    }
    Ok(isa)
}

fn length(blocks: &[Block]) -> usize {
    blocks.iter().map(|b| b.insts.len()).sum()
}

fn is_code(elf: &Elf, at: u32) -> bool {
    elf.sections.iter().any(|s| s.executable && at.wrapping_sub(s.address) < s.size)
}

/// The code of the image.
fn finder<'a>(f: &'a Firmware, mcu: &McuInfo, isa: &'a dyn InstructionSet, elf: &Elf) -> Finder<'a> {
    let mut finder = Finder::new(&f.image, f.base, isa);
    // An Arm core begins with a table of addresses.
    if elf.machine != ARM {
        finder.follow(mcu.flash_base);
    }
    finder.follow(elf.entry);
    for s in elf.symbols.iter().filter(|s| is_code(elf, s.address)) {
        if s.function {
            finder.function(s.address, s.size);
        } else {
            finder.follow(s.address);
        }
    }
    finder
}

/// The same in blocks, by functions of the firmware and by address.
fn functions(finder: &mut Finder, elf: &Elf) -> Vec<Vec<Block>> {
    let mut blocks = finder.blocks(false);
    let borders: BTreeSet<u32> = elf.symbols.iter().filter(|s| s.function).map(|s| s.address).collect();
    let same = |a: &Block, b: &Block| borders.range((Excluded(a.start), Included(b.start))).next().is_none();
    let roles = finder.isa.roles();
    let functions = blocks.chunk_by_mut(same).map(|f| {
        blocks::mark_frame(f, roles);
        f.to_vec()
    });
    functions.collect()
}

/// The code that the program copies to RAM.
fn copied<'a>(mcu: &McuInfo, isa: &'a dyn InstructionSet, elf: &'a Elf) -> Vec<(&'a Segment, Finder<'a>)> {
    let whole = |s: &&Segment| {
        let from = s.address.wrapping_sub(mcu.ram_base);
        from < mcu.ram_bytes && s.bytes.len() as u64 <= u64::from(mcu.ram_bytes - from)
    };
    let find = |s: &'a Segment| {
        let mut finder = Finder::new(&s.bytes, s.address, isa);
        elf.symbols.iter().filter(|f| f.function && is_code(elf, f.address)).for_each(|f| finder.function(f.address, f.size));
        (s, finder)
    };
    elf.segments.iter().filter(whole).map(find).filter(|(_, f)| !f.instructions().is_empty()).collect()
}

/// Blocks for one C function each. Going from one to the next takes a detour, so
/// a function of the firmware is cut only if it is too long.
fn pack(functions: Vec<Vec<Block>>) -> Vec<Vec<Block>> {
    let mut chunks: Vec<Vec<Block>> = Vec::new();
    let mut size = CHUNK;
    for f in functions {
        if size + length(&f) > CHUNK {
            size = CHUNK;
        }
        for b in f {
            if size + b.insts.len() > CHUNK {
                chunks.push(Vec::new());
                size = 0;
            }
            size += b.insts.len();
            chunks.last_mut().expect("the first block makes a chunk").push(b);
        }
    }
    chunks
}

fn head(f: &Firmware, about: About, isa: &dyn InstructionSet, soc: &str) -> String {
    let (mut out, mcu) = (String::new(), about.mcu);
    let mut define = |name: &str, value: String| {
        let _ = writeln!(out, "#define {name} {value}");
    };
    define("NH_SOC", soc.into());
    define("NH_FLASH_BASE", format!("{:#x}u", mcu.flash_base));
    define("NH_FLASH_SIZE", format!("{}u", mcu.flash_bytes));
    define("NH_RAM_BASE", format!("{:#x}u", mcu.ram_base));
    define("NH_RAM_SIZE", format!("{}u", mcu.ram_bytes));
    define("NH_STACK_REGISTER", about.roles.stack.to_string());
    define("NH_MAP_SIZE", format!("{}u", mapped(f, mcu)));
    if let Some(isa) = rv32::Isa::parse(&mcu.isa) {
        define("NH_RV32", "1".into());
        define("NH_REGISTERS", isa.registers().to_string());
        define("NH_MULTIPLY", u32::from(isa.multiply).to_string());
        define("NH_COMPRESSED", u32::from(isa.compressed).to_string());
    }
    for name in isa.headers() {
        let _ = writeln!(out, "#include \"{name}\"");
    }
    out
}

/// Whether the interpreter can decode this by itself. Any other code has to stand in the image, in
/// the same words, before it is written to RAM.
fn decodes(mcu: &McuInfo) -> bool {
    rv32::Isa::parse(&mcu.isa).is_some()
}

/// The part of the flash that the maps are about: as much as is used, and a power of two, so that
/// little changes when the image grows by little.
fn mapped(f: &Firmware, mcu: &McuInfo) -> u32 {
    (f.image.len() as u32).max(1 << 12).next_power_of_two().min(mcu.flash_bytes)
}

/// Everything about the image that is no function: its bytes, what stands where, what each
/// instruction does.
fn image(f: &Firmware, mcu: &McuInfo, head: &str, chunks: &[Chunk], table: &Tables) -> String {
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
    // Code that overlaps may meet, so two blocks can have the same end.
    let mut map: BTreeMap<u32, String> = BTreeMap::new();
    for (number, chunk) in chunks.iter().enumerate() {
        map.extend(chunk.addresses().map(|at| (at, "NH_INSIDE".into())));
        map.extend(chunk.starts().map(|(at, n)| (at, format!("NH_START({number}, {n})"))));
    }
    let (copied, kept): (Vec<_>, Vec<_>) = map.iter().partition(|(at, _)| at.wrapping_sub(mcu.ram_base) < mcu.ram_bytes);
    let mut list = |head: &str, first: u32, places: &[(&u32, &String)]| {
        let _ = write!(out, "\n}};\n\n{head} = {{{}", if places.is_empty() { "NH_UNKNOWN" } else { "" });
        for (at, what) in places {
            let line = if *what == "NH_INSIDE" { "" } else { "\n" };
            let _ = write!(out, "{line}[{}] = {what},", (*at - first) / 2);
        }
    };
    list("const uint32_t nh_image_map[NH_MAP_SIZE / 2]", mcu.flash_base, &kept);
    let (first, size) = (table.copied_base, 2 * table.copied.len());
    list(&format!("const uint32_t nh_image_copied_map[{}]", table.copied.len().max(1)), first, &copied);
    out.push_str("\n};\n\n");
    let _ = writeln!(out, "const uint32_t nh_image_copied_base = {first:#x}u, nh_image_copied_size = {size}u;\n");
    table.table.write(&mut out, &table.flash, &table.copied);
    for i in 0..chunks.len() {
        let _ = writeln!(out, "nh_code nh_image_code_{i};");
    }
    out.push_str("nh_code *const nh_image_code[] = {\n");
    for i in 0..chunks.len() {
        let _ = writeln!(out, "    nh_image_code_{i},");
    }
    out.push_str("    NULL,\n};\n");
    // Static data may reach to the very end of the address space.
    let limit = mcu.ram_base.saturating_add(f.ram_bytes);
    let _ = writeln!(
        out,
        "\nconst nh_firmware nh_image = {{nh_image_flash, NH_FLASH_BASE, NH_FLASH_SIZE, NH_RAM_BASE, NH_RAM_SIZE, {limit:#x}u, nh_image_run, NH_STACK_REGISTER}};"
    );
    out
}

/// What every instruction does, by halfwords of the image and of the code in RAM.
struct Tables {
    table: Table,
    flash: Vec<u32>,
    copied_base: u32,
    copied: Vec<u32>,
}

impl Tables {
    fn of(about: &About, found: &Finder, in_ram: &[(&Segment, Finder)]) -> Result<Tables, Diag> {
        let mut table = Table::new(about, !decodes(about.mcu));
        let flash = table.read(found, true);
        let mut each: BTreeMap<u32, u32> = BTreeMap::new();
        for (segment, finder) in in_ram {
            let entries = table.read(finder, false);
            each.extend((segment.address..).step_by(2).zip(entries).filter(|(_, entry)| *entry != 0));
        }
        table.check().map_err(|n| refused(format!("its instructions need {n} functions")))?;
        let copied_base = each.keys().next().copied().unwrap_or(0);
        let mut copied = vec![0; each.keys().last().map_or(0, |last| (last - copied_base) as usize / 2 + 1)];
        each.iter().for_each(|(at, entry)| copied[(at - copied_base) as usize / 2] = *entry);
        Ok(Tables { table, flash, copied_base, copied })
    }
}
