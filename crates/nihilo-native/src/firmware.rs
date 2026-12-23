//! The firmware of a device, compiled and linked for the real chip.

mod explain;
mod header;
mod packages;
mod place;
mod sources;

use crate::aot;
use crate::cc::{Built, Cc, Key, parallel};
use crate::elf::{Elf, Section};
use header::Header;
use nihilo_ir::{BehaviorKind, Design, Diag, Diags, McuInfo, PartId};
use nihilo_lang::Project;
use packages::Packages;
use serde_json::json;
use sha2::{Digest, Sha256};
use sources::Sources;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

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
    /// What clang has to say about the sources.
    pub warnings: Diags,
}

/// None for a device without a microcontroller or without sources.
pub fn build_firmware(p: &Project, d: &Design) -> Result<Option<Firmware>, Diags> {
    let Some(chip) = d.mcu().filter(|_| !d.firmware.sources.is_empty()) else { return Ok(None) };
    let chip = d.def(chip);
    let Some(BehaviorKind::Mcu(mcu)) = chip.behavior.as_ref().map(|b| &b.kind) else {
        let why = format!("package `{}` does not say how firmware for {} is made", chip.package, chip.name);
        return Err(Diag::error("E023", why).help("it needs a section `mcu { .. }`").into());
    };
    aot::instruction_set(mcu)?;

    let packages = Packages::of(p, d, chip, mcu);
    let sources = Sources::of(p, &d.firmware.sources, packages.as_ref().ok());
    let macros = sources::macros(&d.firmware.defines);
    let (packages, sources, macros) = all(packages, sources, macros)?;
    let cc = Cc::new(&std::env::var_os("NIHILO_CACHE").map_or_else(|| p.build_dir().join("cache"), PathBuf::from))?;
    Job { p, mcu, cc, header: Header::of(d), packages, sources, macros }.run().map(Some)
}

/// Three results in one, or what is wrong with any of them.
fn all<A, B, C>(a: Result<A, Diags>, b: Result<B, Diags>, c: Result<C, Diags>) -> Result<(A, B, C), Diags> {
    match (a, b, c) {
        (Ok(a), Ok(b), Ok(c)) => Ok((a, b, c)),
        (a, b, c) => {
            let mut wrong = Diags::default();
            [a.err(), b.err(), c.err()].into_iter().flatten().for_each(|e| wrong.extend(e));
            Err(wrong)
        }
    }
}

/// A C file on its way through clang.
struct Unit {
    /// As messages call it.
    name: String,
    file: PathBuf,
    /// Not from a package.
    of_user: bool,
}

struct Job<'a> {
    p: &'a Project,
    mcu: &'a McuInfo,
    cc: Cc,
    header: Header,
    packages: Packages,
    sources: Sources,
    /// Arguments for the macros of `nihilo.toml`.
    macros: Vec<String>,
}

impl Job<'_> {
    fn run(&self) -> Result<Firmware, Diags> {
        let own = self.cc.directory(&self.sources.files)?;
        let others = self.packages.place(&self.cc)?;
        let user = self.sources.units.iter().map(|u| Unit { name: u.clone(), file: own.join(u), of_user: true });
        // The user's files last: what does not change keeps its address then, and
        // its translation.
        let units: Vec<Unit> = others.units.into_iter().chain(user).collect();
        let origins = [own, others.dir];
        let flags = self.flags(&origins, false)?;

        let built = self.compile(&units, &flags)?;
        let objects: Vec<PathBuf> = built.iter().map(|b| b.path.clone()).collect();
        let elf = self.cc.link(&objects, &self.link_flags(&others.script), "elf");
        let elf = elf.map_err(|e| explain::linking(e, self, &units, &objects))?;
        let mut f = Firmware::read(&elf, self.mcu)?;
        if f.image.is_empty() {
            let script = &self.packages.script_file;
            return Err(Diag::error("S010", format!("the linker script `{script}` keeps nothing of the firmware")).into());
        }
        f.warnings = self.warnings(&units, &built, &flags, &origins)?;
        f.value_parts = self.value_parts(&units, &origins)?;
        Ok(f)
    }

    /// Arguments for clang. With `marked`, it reports each use of the value of a
    /// part.
    fn flags(&self, origins: &[PathBuf], marked: bool) -> Result<Vec<String>, Diag> {
        let mut flags = target(self.mcu);
        // -nostdlibinc: a C library that happens to be installed must not be found.
        // date-time: the same sources have to give the same image tomorrow.
        let fixed = "-std=gnu17 -Os -ffreestanding -fno-builtin -nostdlibinc -ffunction-sections -fdata-sections \
                     -Wall -Wextra -Werror=date-time";
        flags.extend(fixed.split_whitespace().map(String::from));
        flags.extend(self.mcu.cflags.iter().cloned());
        if self.texts().any(|t| t.contains("_FILE")) {
            // For __FILE__ and its relatives: the directories have other names
            // after each change, and on each machine.
            for dir in origins {
                flags.push(without_origin(dir)?);
            }
        }
        let mut headers = self.packages.headers(&origins[1]);
        headers.push(("board.h".into(), self.header.text(marked)));
        flags.push(format!("-I{}", self.cc.directory(headers)?.display()));
        flags.push(format!("-I{}", origins[1].join(&self.packages.include).display()));
        flags.extend(self.macros.iter().cloned());
        Ok(flags)
    }

    fn link_flags(&self, script: &Path) -> Vec<String> {
        let mut flags = target(self.mcu);
        flags.extend(["-nostdlib", "-fuse-ld=lld", "-Wl,--gc-sections"].map(String::from));
        flags.extend(self.mcu.cflags.iter().cloned());
        if let Some(dir) = script.parent() {
            // For scripts that include others.
            flags.push(format!("-L{}", dir.display()));
        }
        flags.push(format!("-T{}", script.display()));
        flags
    }

    fn compile(&self, units: &[Unit], flags: &[String]) -> Result<Vec<Built>, Diags> {
        let units: Vec<(PathBuf, Vec<String>)> = units.iter().map(|u| (u.file.clone(), flags.to_vec())).collect();
        self.cc.objects(&units, Key::Text).map_err(|e| explain::compiling(e, self))
    }

    /// Everything somebody wrote for this firmware, macros of the manifest too.
    fn texts(&self) -> impl Iterator<Item = &str> {
        self.sources.texts().chain(self.packages.texts()).chain(self.macros.iter().map(String::as_str))
    }

    /// What clang found about files that compile. An object may come from an
    /// earlier text with other line numbers, so those with warnings get objects
    /// that belong to these very sources.
    fn warnings(&self, units: &[Unit], built: &[Built], flags: &[String], origins: &[PathBuf]) -> Result<Diags, Diags> {
        let named = units.iter().zip(built).filter(|(_, b)| !b.warnings.0.is_empty());
        let named: Vec<PathBuf> = named.map(|(u, _)| u.file.clone()).collect();
        let version: Vec<String> = origins.iter().filter_map(|dir| Some(dir.file_name()?.to_string_lossy().into_owned())).collect();
        let flags = [flags, &[format!("-DNIHILO_SOURCES={}", version.join("_"))]].concat();
        let mut found = Diags::default();
        for b in parallel(&named, |file| self.cc.object(file, &flags, Key::Text)) {
            found.extend(b?.warnings);
        }
        Ok(found)
    }

    /// The parts whose values the preprocessed sources depend on.
    fn value_parts(&self, units: &[Unit], origins: &[PathBuf]) -> Result<Vec<PartId>, Diag> {
        if !self.header.can_matter(|word| self.texts().any(|t| t.contains(word))) {
            return Ok(Vec::new());
        }
        // Whoever switches the report off may use everything.
        let hushed = |t: &str| t.contains("ignored") && (t.contains("-Wdeprecated") || t.contains("-Weverything"));
        if self.texts().any(hushed) {
            return Ok(self.header.parts(|_| true));
        }
        let mut flags = self.flags(origins, true)?;
        flags.retain(|f| f != "-w");
        flags.extend(["-Wdeprecated-pragma", "-Wsystem-headers"].map(String::from));
        let used = parallel(units, |u| expanded(&u.file, &flags));
        let used: BTreeSet<String> = used.into_iter().collect::<Result<Vec<_>, Diag>>()?.into_iter().flatten().collect();
        Ok(self.header.parts(|name| used.contains(name)))
    }
}

/// Lets clang leave a directory out of names it puts into the image.
fn without_origin(dir: &Path) -> Result<String, Diag> {
    let dir = dir.display().to_string();
    if dir.contains('=') {
        // clang takes the first one for the end of the path.
        let why = format!("`__FILE__` would put the directory into the image, and clang cannot leave out one with `=`: {dir}");
        return Err(Diag::error("S010", why).help("rename it, or name another place for the cache in NIHILO_CACHE"));
    }
    Ok(format!("-fmacro-prefix-map={dir}/="))
}

fn target(mcu: &McuInfo) -> Vec<String> {
    let isa = if mcu.isa.contains("zicsr") { mcu.isa.clone() } else { format!("{}_zicsr", mcu.isa) };
    let abi = if mcu.isa.starts_with("rv32e") { "ilp32e" } else { "ilp32" };
    vec!["--target=riscv32-unknown-none-elf".into(), format!("-march={isa}"), format!("-mabi={abi}")]
}

/// The marked macros of `board.h` that a file expands. clang reports them as
/// deprecated.
fn expanded(file: &Path, flags: &[String]) -> Result<BTreeSet<String>, Diag> {
    let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
    let mut run = Command::new(&clang);
    run.args(flags).args(["-fno-color-diagnostics", "-fno-caret-diagnostics", "-E", "-P"]).arg(file);
    let out = run.output().map_err(|e| Diag::error("T010", format!("cannot run `{clang}`: {e}")))?;
    let said = String::from_utf8_lossy(&out.stderr);
    // fw/main.c:3:28: warning: macro 'BOARD_RTOP_OHMS' has been marked as deprecated: ..
    let name = |line: &str| Some(line.split_once("warning: macro '")?.1.split_once("' has been marked as deprecated")?.0.to_string());
    Ok(said.lines().filter_map(name).collect())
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
            warnings: Diags::default(),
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
    if !elf.sections.iter().any(|s| s.allocated && s.size > 0) {
        // The linker loads its own headers then.
        return Ok(image);
    }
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
