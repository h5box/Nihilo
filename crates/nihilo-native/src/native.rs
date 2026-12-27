//! Firmware compiled for this computer, in place of its translation: see `rt/nh_native.h`.

use crate::elf::{Elf, Symbol};
use crate::firmware::Firmware;
use nihilo_ir::{Diag, McuInfo};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::PathBuf;

/// The header that stands in front of every file of the firmware.
pub const HEADER: &str = include_str!("../rt/nh_native.h");

/// Flags beside those of the runtime. `trace-pc` calls the runtime wherever the program may branch to, and `no-prune` in empty loops
/// too: so a loop that waits for a variable ends, and computing takes time. Floating point is that of the chip, one operation after the other.
const FLAGS: &str = "-std=gnu17 -O2 -ffreestanding -fno-builtin -funsigned-char -ffp-contract=off -fsanitize-coverage=trace-pc,bb,no-prune \
                     -DNIHILO_NATIVE -Wno-everything -Werror=int-to-pointer-cast -Werror=pointer-to-int-cast";

/// What the packages of chips define for the runtime.
const OWN: [&str; 3] = ["nh_native_begin", "nh_native_handlers", "nh_native_handlers_count"];

/// The files of a firmware, and what is needed to compile them again.
#[derive(Clone, Debug, PartialEq)]
pub struct Native {
    pub units: Vec<Unit>,
    /// Where headers are found, and macros.
    pub flags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub file: PathBuf,
    /// Its functions give way to those of the same name elsewhere.
    pub spare: bool,
    /// What it defines for others.
    pub names: BTreeSet<String>,
}

impl Unit {
    /// `object` is what clang made of it for the chip.
    pub fn of(file: PathBuf, spare: bool, object: &[u8]) -> Result<Unit, String> {
        let shown = |s: &Symbol| s.global && s.defined && !s.name.is_empty();
        let names = Elf::parse_object(object)?.symbols.into_iter().filter(shown).map(|s| s.name).collect();
        Ok(Unit { file, spare, names })
    }
}

/// What an image has in front of its names, so that nothing in it is called as something in another or in the runtime.
fn prefix(f: &Firmware, soc: &str) -> String {
    format!("fw_{}_{soc}_", &f.sha256[..12])
}

impl Native {
    /// A header for each file that gives its names the prefix, and the flags to compile it with.
    pub fn compiled(&self, f: &Firmware, soc: &str) -> Vec<(PathBuf, String, Vec<String>)> {
        let prefix = prefix(f, soc);
        let taken: BTreeSet<&str> = self.units.iter().filter(|u| !u.spare).flat_map(|u| &u.names).map(String::as_str).collect();
        let all: BTreeSet<&str> = self.units.iter().flat_map(|u| &u.names).map(String::as_str).chain(OWN).collect();
        let one = |u: &Unit| {
            let mut head = String::new();
            for name in &all {
                let spare = if u.spare && taken.contains(name) && u.names.contains(*name) { "spare_" } else { "" };
                let _ = writeln!(head, "#define {name} {prefix}{spare}{name}");
            }
            let _ = writeln!(head, "#pragma clang section bss = \"{prefix}bss\" data = \"{prefix}data\"");
            let flags = self.flags.iter().cloned().chain(FLAGS.split_whitespace().map(String::from)).collect();
            (u.file.clone(), head, flags)
        };
        self.units.iter().map(one).collect()
    }
}

/// The C file that defines `nh_image` for such a firmware.
pub fn image(f: &Firmware, mcu: &McuInfo, soc: &str) -> Result<String, Diag> {
    let prefix = prefix(f, soc);
    let [begin, handlers, count] = OWN.map(|name| format!("{prefix}{name}"));
    let mut out = format!("#include \"native.h\"\n#include \"nh_flash.h\"\n#define NH_FLASH_SIZE {}u\n", mcu.flash_bytes);
    let _ = writeln!(out, "NH_SOC_DECLARE({soc});\nextern const uint8_t nh_image_flash[NH_FLASH_SIZE];");
    crate::aot::write_bytes(&mut out, &f.image, mcu.flash_bytes);
    let _ = writeln!(
        out,
        "_Noreturn void {begin}(void);\nextern void (*const {handlers}[])(void);\nextern const uint32_t {count};\n\
         extern uint8_t __start_{prefix}data[] __attribute__((weak)), __stop_{prefix}data[] __attribute__((weak));\n\
         extern uint8_t __start_{prefix}bss[] __attribute__((weak)), __stop_{prefix}bss[] __attribute__((weak));"
    );
    let lines = |c: Option<nihilo_ir::MemoryCache>| c.map_or("0".into(), |c| format!("sizeof(NH_CACHE({}))", c.bytes / c.line));
    let _ = writeln!(
        out,
        "extern const nh_firmware nh_image;\n\
         static const nh_native native = {{{begin}, {handlers}, &{count}, __start_{prefix}data, __stop_{prefix}data, __start_{prefix}bss, \
         __stop_{prefix}bss, {soc}_read, {soc}_write, {soc}_csr, {soc}_event}};\n\
         static void run(nh_part *p, void *state) {{\n    nh_native_run(&native, &nh_image, p, state);\n}}\n\
         const nh_firmware nh_image = {{\n    .flash = nh_image_flash,\n    .flash_base = {:#x}u,\n    .flash_size = NH_FLASH_SIZE,\n    \
         .ram_base = {:#x}u,\n    .ram_size = {}u,\n    .stack_limit = {:#x}u,\n    .run = run,\n    .stack = 13,\n    .cache = {},\n    \
         .image_size = {}u,\n    .pages = {}u,\n    .data_cache = {},\n    .ram = {soc}_ram,\n    .stack_top = {:#x}u,\n}};",
        mcu.flash_base,
        mcu.ram_base,
        mcu.ram_bytes,
        mcu.ram_base.saturating_add(f.ram_bytes),
        lines(mcu.cache),
        f.image.len(),
        mcu.rewritable.div_ceil(crate::aot::PAGE),
        lines(mcu.data_cache),
        f.stack_top
    );
    Ok(out)
}
