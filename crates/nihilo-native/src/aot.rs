//! Translates a firmware image into C; see `rt/nh_cpu.h` and `rt/interp.h`.

mod blocks;
mod calm;
mod code;
mod known;
mod layout;
mod loaded;
mod memory;
mod rounds;
mod table;

use crate::elf::{ARM, Elf, Segment};
use crate::firmware::Firmware;
use crate::ops::{Class, Costs, InstructionSet, Roles};
use crate::{rv32, thumb};
use blocks::{Block, Code, Finder, Insts};
use code::{Chunk, Source};
use layout::Layout;
use memory::Memory;
use nihilo_ir::{Diag, Diags, McuInfo, UnitBus};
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
    let (isa, mut memory) = check(f, mcu)?;
    let mut layout = Layout::of(&f.image, mcu, &memory);
    memory.mapped(mcu.mapped, layout.pages.clone());
    let unreadable = |why: String| Diag::error("T001", format!("cannot read {}: {why}", f.elf.display()));
    let bytes = std::fs::read(&f.elf).map_err(|e| unreadable(e.to_string()))?;
    let elf = Elf::parse(&bytes).map_err(unreadable)?;
    let isa = &*isa;
    if elf.machine != isa.elf().0 {
        return Err(refused(format!("{} is a program for another processor", f.elf.display())).into());
    }
    // Of what we have linked ourselves the segments say what goes to RAM.
    if elf.machine == ARM && elf.segments.len() == 1 {
        layout.copied.extend(loaded::pieces(&f.image, mcu, &memory));
    }
    let mut found = finder(&layout, mcu, isa, &elf);
    let functions = functions(&mut found, &elf);
    let mut in_ram = copied(&memory, isa, &elf, &layout);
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
    let about = About { mcu, memory: &memory, roles: isa.roles(), costs: isa.costs(), across: isa.across(), alignment: isa.alignment() };
    let loops = Loops::find(&insts, about);
    let from = Source { about, image: &f.image, data: &layout.data, insts: &insts, loops: &loops };
    let packed = pack(functions).into_iter().chain(pack(vec![copied]));
    let chunks: Vec<Chunk> = packed.enumerate().map(|(i, blocks)| Chunk::new(i, blocks, from)).collect();
    if chunks.len() > usize::from(u16::MAX) {
        // The map of the image has 16 bits for the number of a function.
        return Err(refused(format!("{} KiB are too much code", f.image.len() / 1024)).into());
    }

    let tables = Tables::of(&about, &found, &in_ram)?;
    let head = head(&layout, about, isa, soc);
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
    files.push(("image.c".into(), image(f, mcu, &head, &chunks, &tables, &layout)));
    Ok(files)
}

/// What all parts of the translation have to know of the chip.
#[derive(Clone, Copy)]
pub struct About<'a> {
    pub mcu: &'a McuInfo,
    pub memory: &'a Memory,
    pub roles: Roles,
    pub costs: Costs,
    pub across: u32,
    pub alignment: u32,
}

fn refused(why: String) -> Diag {
    Diag::error("S013", format!("the firmware cannot be translated: {why}"))
}

/// None for another kind of core.
fn risc_v(mcu: &McuInfo) -> Result<Option<rv32::Core>, Diag> {
    let core = rv32::Isa::parse(&mcu.isa).map(|isa| rv32::Core::new(isa, mcu.cycles.unwrap_or_default()));
    core.transpose().map_err(|why| refused(format!("its `cycles` cannot be: {why}")))
}

/// Refuses chips whose instructions nobody here understands.
pub fn instruction_set(mcu: &McuInfo) -> Result<Box<dyn InstructionSet>, Diag> {
    let unknown = || refused(format!("the instruction set `{}` is not known", mcu.isa));
    if let Some(core) = risc_v(mcu)? {
        return Ok(Box::new(core));
    }
    if mcu.cycles.is_some() && thumb::Core::parse(&mcu.isa).is_some() {
        return Err(refused(format!("`cycles` is for cores of RISC-V; those of `{}` are known", mcu.isa)));
    }
    let arm = || thumb::Core::parse(&mcu.isa).map(|core| Box::new(core) as Box<dyn InstructionSet>);
    arm().ok_or_else(|| {
        unknown().help(
            "known are rv32i and rv32e with the extensions m, c, zicsr and zifencei, and the cores cortex-m0plus, cortex-m3, cortex-m4 and cortex-m33",
        )
    })
}

/// What the translation takes for granted.
fn check(f: &Firmware, mcu: &McuInfo) -> Result<(Box<dyn InstructionSet>, Memory), Diag> {
    let isa = instruction_set(mcu)?;
    let memory = Memory::of(mcu)?;
    if f.base != mcu.flash_base || f.image.len() as u64 > u64::from(mcu.flash_bytes) {
        return Err(refused(format!("{} bytes at {:#x} are not in the flash of the chip", f.image.len(), f.base)));
    }
    Ok((isa, memory))
}

fn length(blocks: &[Block]) -> usize {
    blocks.iter().map(|b| b.insts.len()).sum()
}

fn is_code(elf: &Elf, at: u32) -> bool {
    elf.sections.iter().any(|s| s.executable && at.wrapping_sub(s.address) < s.size)
}

/// The code of the image.
fn finder<'a>(layout: &'a Layout, mcu: &McuInfo, isa: &'a dyn InstructionSet, elf: &Elf) -> Finder<'a> {
    let mut finder = Finder::new(&layout.seen, mcu.flash_base, isa);
    if !layout.code.is_empty() {
        layout.code.iter().for_each(|(at, bytes)| finder.function(*at, *bytes));
        return finder;
    }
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
fn copied<'a>(memory: &Memory, isa: &'a dyn InstructionSet, elf: &'a Elf, layout: &'a Layout) -> Vec<(&'a Segment, Finder<'a>)> {
    let whole = |s: &&Segment| memory.runs(s.address, s.bytes.len() as u32);
    let find = |s: &'a Segment| {
        let mut finder = Finder::new(&s.bytes, s.address, isa);
        elf.symbols.iter().filter(|f| f.function && is_code(elf, f.address)).for_each(|f| finder.function(f.address, f.size));
        (s, finder)
    };
    let loaded = layout.copied.iter().map(|s| {
        let mut finder = Finder::new(&s.bytes, s.address, isa);
        finder.function(s.address, s.size);
        if elf.machine == ARM {
            loaded::functions(&layout.seen, s).into_iter().for_each(|at| finder.function(at, 0));
        }
        (s, finder)
    });
    elf.segments.iter().filter(whole).map(find).chain(loaded).filter(|(_, f)| !f.instructions().is_empty()).collect()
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

fn head(layout: &Layout, about: About, isa: &dyn InstructionSet, soc: &str) -> String {
    let (mut out, mcu) = (String::new(), about.mcu);
    let core = risc_v(mcu).ok().flatten();
    let mut define = |name: &str, value: String| {
        let _ = writeln!(out, "#define {name} {value}");
    };
    define("NH_SOC", soc.into());
    define("NH_FLASH_BASE", format!("{:#x}u", mcu.flash_base));
    define("NH_FLASH_SIZE", format!("{}u", mcu.flash_bytes));
    define("NH_RAM_BASE", format!("{:#x}u", mcu.ram_base));
    define("NH_RAM_SIZE", format!("{}u", mcu.ram_bytes));
    let windows: Vec<String> = about.memory.windows().collect();
    define("NH_WINDOWS", windows.len().to_string());
    if !windows.is_empty() {
        define("NH_WINDOW_LIST", windows.join(", "));
    }
    define("NH_MAPPED", format!("{}u", mcu.mapped));
    define("NH_PAGES", mcu.rewritable.div_ceil(PAGE).to_string());
    let cache = mcu.cache.map_or((0, 0, 0), |c| (c.bytes / c.line, c.line, c.ways));
    define("NH_CACHE_LINES", cache.0.to_string());
    if cache.0 > 0 {
        define("NH_CACHE_LINE", format!("{}u", cache.1));
        define("NH_CACHE_WAYS", format!("{}u", cache.2));
        define("NH_CACHE_OLDEST", u8::from(mcu.cache.is_some_and(|c| c.oldest)).to_string());
    }
    let data = mcu.data_cache.map_or((0, 0, 0), |c| (c.bytes / c.line, c.line, c.ways));
    define("NH_DATA_LINES", data.0.to_string());
    if data.0 > 0 {
        define("NH_DATA_LINE", format!("{}u", data.1));
        define("NH_DATA_WAYS", format!("{}u", data.2));
        define("NH_DATA_OLDEST", u8::from(mcu.data_cache.is_some_and(|c| c.oldest)).to_string());
    }
    define("NH_STACK_REGISTER", about.roles.stack.to_string());
    define("NH_MAP_SIZE", format!("{}u", in_maps(layout, mcu)));
    define("NH_TAKES_JUMP", (1 + about.costs.jump).to_string());
    define("NH_UNIT_LOAD", about.costs.unit_load.to_string());
    define("NH_UNIT_STORE", about.costs.unit_store.to_string());
    // An Arm core has stores that let the next instruction overlap.
    let quickest = core.map_or(1, |_| about.costs.of(Class::Store(1)) + about.costs.unit_store);
    let quickest = mcu.buses.iter().map(|b| b.store.into()).fold(quickest, u32::min);
    // What it takes beyond the first word from RAM, which may be less than nothing.
    let more = |all: u8, usual: [u32; 2]| i64::from(all) - i64::from(usual[0]);
    let bus = |b: &UnitBus| {
        let (load, store) = (more(b.load, about.costs.load), more(b.store, about.costs.store));
        format!("{{{:#x}u, {}u, {load}, {store}}}", b.base, b.bytes)
    };
    define("NH_BUSES", mcu.buses.len().to_string());
    if !mcu.buses.is_empty() {
        define("NH_BUS_LIST", mcu.buses.iter().map(bus).collect::<Vec<_>>().join(", "));
    }
    define("NH_QUICKEST_STORE", quickest.to_string());
    define("NH_TAKES_UNALIGNED", about.costs.unaligned.to_string());
    define("NH_TAKES_ACROSS", about.across.to_string());
    if let Some(core) = core {
        let isa = core.isa;
        define("NH_RV32", "1".into());
        core.defines().into_iter().for_each(|(name, cycles)| define(name, cycles.to_string()));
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
fn in_maps(layout: &Layout, mcu: &McuInfo) -> u32 {
    (layout.seen.len() as u32).max(1 << 12).next_power_of_two().min(mcu.flash_bytes)
}

/// `NH_PAGE_BYTES` of `rt/nh_cpu.h`.
pub(crate) const PAGE: u32 = 1024;

/// From here on, clang takes seconds for the erased flash behind an image if it is written in C.
const LARGE: usize = 1 << 18;

/// The image, and what is erased behind it.
pub(crate) fn write_bytes(out: &mut String, image: &[u8], flash_bytes: u32) {
    let lines: Vec<String> = image.chunks(32).map(|l| l.iter().map(u8::to_string).collect::<Vec<_>>().join(",")).collect();
    let erased = flash_bytes as usize - image.len();
    if erased >= LARGE {
        // The name of the array may be a macro, see `build.rs`.
        out.push_str(
            "#ifdef __ELF__\n#define NH_TEXT_OF(name) #name\n#define NH_TEXT(name) NH_TEXT_OF(name)\n\
             __asm__(\".pushsection .rodata\\n.balign 16\\n.globl \" NH_TEXT(nh_image_flash) \"\\n\" NH_TEXT(nh_image_flash) \":\\n\"\n",
        );
        for line in &lines {
            let _ = writeln!(out, "    \".byte {line}\\n\"");
        }
        let _ = writeln!(out, "    \".fill {erased}, 1, 0xff\\n.popsection\");\n#else");
    }
    out.push_str("const uint8_t nh_image_flash[NH_FLASH_SIZE] = {\n");
    for line in &lines {
        let _ = writeln!(out, "{line},");
    }
    if erased > 0 {
        let _ = writeln!(out, "[{} ... {}] = 0xff,", image.len(), flash_bytes - 1);
    }
    out.push_str("};\n");
    if erased >= LARGE {
        out.push_str("#endif\n");
    }
}

/// Everything about the image that is no function: its bytes, what stands where, what each
/// instruction does.
fn image(f: &Firmware, mcu: &McuInfo, head: &str, chunks: &[Chunk], table: &Tables, layout: &Layout) -> String {
    let mut out = format!("{head}#include \"interp.h\"\n\n");
    write_bytes(&mut out, &f.image, mcu.flash_bytes);
    // Code that overlaps may meet, so two blocks can have the same end.
    let mut map: BTreeMap<u32, String> = BTreeMap::new();
    for (number, chunk) in chunks.iter().enumerate() {
        map.extend(chunk.addresses().map(|at| (at, "NH_INSIDE".into())));
        map.extend(chunk.starts().map(|(at, n)| (at, format!("NH_START({number}, {n})"))));
    }
    let mut list = |head: &str, places: &[(u32, &String)]| {
        let _ = write!(out, "\n{head} = {{{}", if places.is_empty() { "NH_UNKNOWN" } else { "" });
        for (number, what) in places {
            let line = if *what == "NH_INSIDE" { "" } else { "\n" };
            let _ = write!(out, "{line}[{number}] = {what},");
        }
        out.push_str("\n};\n");
    };
    let kept: Vec<_> = map.iter().filter(|(at, _)| at.wrapping_sub(mcu.flash_base) < mcu.flash_bytes).collect();
    list(
        "const uint32_t nh_image_map[NH_MAP_SIZE / 2]",
        &kept.into_iter().map(|(at, what)| ((at - mcu.flash_base) / 2, what)).collect::<Vec<_>>(),
    );
    let in_piece = |p: &Piece| {
        map.range(p.base..)
            .take_while(|(at, _)| *at - p.base < p.bytes)
            .map(|(at, what)| (p.first + (at - p.base) / 2, what))
            .collect::<Vec<_>>()
    };
    let copied: Vec<_> = table.pieces.iter().flat_map(in_piece).collect();
    list(&format!("const uint32_t nh_image_copied_map[{}]", table.copied.len().max(1)), &copied);
    out.push_str("\nconst nh_piece nh_image_pieces[] = {");
    for Piece { base, bytes, first } in &table.pieces {
        let _ = write!(out, "{{{base:#x}u, {bytes}u, {first}u}}, ");
    }
    let _ = writeln!(out, "{{0, 0, 0}}}};\nconst uint32_t nh_image_pieces_count = {};\n", table.pieces.len());
    table.table.write(&mut out, &table.flash, &table.copied);
    for i in 0..chunks.len() {
        let _ = writeln!(out, "nh_code nh_image_code_{i};");
    }
    out.push_str("nh_code *const nh_image_code[] = {\n");
    for i in 0..chunks.len() {
        let _ = writeln!(out, "    nh_image_code_{i},");
    }
    out.push_str("    NULL,\n};\n");
    let _ = writeln!(
        out,
        "static const uint16_t expected[] = {{{}}};",
        if layout.pages.is_empty() { "0".into() } else { layout.pages.iter().map(u16::to_string).collect::<Vec<_>>().join(", ") }
    );
    let data_in_image: Vec<String> = layout.data.iter().map(|d| format!("{{{}u, {}u}}", d.start, d.end)).collect();
    let _ = writeln!(
        out,
        "static const nh_range data_in_image[] = {{{}}};",
        if data_in_image.is_empty() { "{0, 0}".into() } else { data_in_image.join(", ") }
    );
    let loaded = match &f.loaded {
        Some((base, bytes)) => {
            out.push_str("static const uint8_t loaded[] = {\n");
            for line in bytes.chunks(32) {
                let _ = writeln!(out, "{},", line.iter().map(u8::to_string).collect::<Vec<_>>().join(","));
            }
            out.push_str("};\n");
            format!("loaded, {base:#x}u, sizeof loaded")
        }
        None => "NULL, 0, 0".into(),
    };
    // Static data may reach to the very end of the address space.
    let limit = mcu.ram_base.saturating_add(f.ram_bytes);
    let cache = if mcu.cache.is_some() { "sizeof(nh_lines)" } else { "0" };
    let data = if mcu.data_cache.is_some() { "sizeof(nh_data)" } else { "0" };
    let _ = writeln!(
        out,
        "\nconst nh_firmware nh_image = {{nh_image_flash, NH_FLASH_BASE, NH_FLASH_SIZE, NH_RAM_BASE, NH_RAM_SIZE, {limit:#x}u, nh_image_run, NH_STACK_REGISTER, {cache}, {}u, NH_PAGES, {data}, NH_CALL(ram), {:#x}u, NH_MAPPED, expected, data_in_image, {}u, {loaded}}};",
        f.image.len(),
        f.stack_top,
        layout.data.len()
    );
    out
}

/// What every instruction does, by halfwords of the image and of the code in RAM.
struct Tables {
    table: Table,
    flash: Vec<u32>,
    pieces: Vec<Piece>,
    /// Those of all pieces, one after the other.
    copied: Vec<u32>,
}

/// Code that the program copies to RAM.
struct Piece {
    base: u32,
    bytes: u32,
    /// The number of its first halfword in the tables.
    first: u32,
}

impl Tables {
    fn of(about: &About, found: &Finder, in_ram: &[(&Segment, Finder)]) -> Result<Tables, Diag> {
        let mut table = Table::new(about, !decodes(about.mcu));
        let flash = table.read(found, true);
        table.expect(found.isa);
        let (mut pieces, mut copied) = (Vec::new(), Vec::new());
        for (segment, finder) in in_ram {
            let entries = table.read(finder, false);
            // Data may stand around it.
            let (Some(from), Some(last)) = (entries.iter().position(|e| *e != 0), entries.iter().rposition(|e| *e != 0)) else { continue };
            let entries = &entries[from..=last];
            let first = copied.len() as u32;
            pieces.push(Piece { base: segment.address + 2 * from as u32, bytes: 2 * entries.len() as u32, first });
            copied.extend(entries);
        }
        table.check().map_err(|n| refused(format!("its instructions need {n} functions")))?;
        Ok(Tables { table, flash, pieces, copied })
    }
}
