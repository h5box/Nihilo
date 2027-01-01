//! The firmware of a device, compiled and linked for the real chip.

mod explain;
mod header;
mod lines;
mod packages;
mod place;
mod seal;
mod sources;
mod uf2;

pub use lines::{Places, name_places};
pub use packages::{HAL_HEADERS, headers};

use crate::aot;
use crate::cc::{Built, Cc, Key, parallel};
use crate::elf::{Elf, Section, Segment};
use crate::native::{self, Native};
use crate::ops::InstructionSet;
use crate::thumb::Core;
use header::Header;
use nihilo_ir::{BehaviorKind, Design, Diag, Diags, FirmwareSpec, McuInfo, PartId};
use nihilo_lang::Project;
use packages::Packages;
use serde_json::json;
use sha2::{Digest, Sha256};
use sources::Sources;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Firmware {
    /// The controller it is for.
    pub chip: PartId,
    /// What is flashed, from `base` on.
    pub image: Vec<u8>,
    pub base: u32,
    /// What is loaded into the RAM instead, with its address: then `image` is empty.
    pub loaded: Option<(u32, Vec<u8>)>,
    /// The family of its UF2 file, if the chip takes one.
    pub uf2: Option<u32>,
    pub elf: PathBuf,
    /// Of the image, or of what is loaded.
    pub sha256: String,
    pub flash_bytes: u32,
    /// Static data. Unknown and therefore 0 for a finished image.
    pub ram_bytes: u32,
    /// So much of it gets its first values from flash.
    pub filled_bytes: u32,
    /// Where the stack begins, `_estack` of the linker script: what lies above is not the program's. The end of the RAM
    /// if the file does not say it.
    pub stack_top: u32,
    /// Parts whose value the sources use through `board.h`.
    pub value_parts: Vec<PartId>,
    /// What clang has to say about the sources.
    pub warnings: Diags,
    /// The sum over itself that it can say, with `firmware/live`: whoever hears it knows whether a board has just this program.
    pub program: Option<u32>,
    /// The same sources for this computer, if the package of the chip can do that.
    pub native: Option<Native>,
}

/// The files of the project that its firmware is compiled from, headers included.
pub fn firmware_files(p: &Project) -> Result<Vec<String>, Diags> {
    let listed: Vec<String> = p.manifest.firmware_files().into_iter().map(String::from).collect();
    // An image stands alone: it is no source among others.
    let (images, sources): (Vec<String>, Vec<String>) = listed.into_iter().partition(|f| f.ends_with(".bin"));
    let mut all: BTreeSet<String> = BTreeSet::new();
    for listed in images.into_iter().map(|image| vec![image]).chain((!sources.is_empty()).then_some(sources)) {
        all.extend(Sources::of(p, &listed, None)?.files.into_keys());
    }
    Ok(all.into_iter().collect())
}

/// The text that the firmware of a controller includes as `board.h`.
pub fn board_header(d: &Design, chip: PartId) -> String {
    Header::of(d, chip).text(false)
}

/// The same device whose drivers let `hal_millis()` begin at `ms`: it counts in 32 bits, and the end of them comes
/// after 49.7 days. A finished image knows nothing of it.
pub fn clock_from(d: &Design, ms: u32) -> Design {
    let mut d = d.clone();
    for f in d.firmware.iter_mut().filter(|f| f.image().is_none()) {
        f.defines.insert("HAL_BEGINS_MS".into(), format!("{ms}u"));
    }
    d
}

/// One for each controller that has any, in the order of the parts.
pub fn build_firmware(p: &Project, d: &Design) -> Result<Vec<Firmware>, Diags> {
    let (mut all, mut wrong) = (Vec::new(), Diags::default());
    for spec in &d.firmware {
        match build_one(p, d, spec) {
            Ok(f) => all.push(f),
            // With several it matters whose memory is too small.
            Err(why) if d.firmware.len() > 1 => why.0.into_iter().for_each(|x| wrong.push(x.about(&d.parts[spec.chip].path))),
            Err(why) => wrong.extend(why),
        }
    }
    if wrong.has_errors() { Err(wrong) } else { Ok(all) }
}

fn build_one(p: &Project, d: &Design, spec: &FirmwareSpec) -> Result<Firmware, Diags> {
    build_with_lines(p, d, spec, None)
}

/// With `lines`, clang also says from which line of the sources each instruction is; what that is goes there.
fn build_with_lines(p: &Project, d: &Design, spec: &FirmwareSpec, lines: Option<&mut Vec<PathBuf>>) -> Result<Firmware, Diags> {
    let chip = d.def(spec.chip);
    let Some(BehaviorKind::Mcu(mcu)) = chip.behavior.as_ref().map(|b| &b.kind) else {
        let why = format!("package `{}` does not say how firmware for {} is made", chip.package, chip.name);
        return Err(Diag::error("E023", why).help("it needs a section `mcu { .. }`").into());
    };
    let isa = aot::instruction_set(mcu)?;
    let cc = Cc::shared(&std::env::var_os("NIHILO_CACHE").map_or_else(|| p.build_dir().join("cache"), PathBuf::from));
    let mut made = if let Some(file) = spec.image() {
        if spec.ram {
            let why = format!("`{file}` is an image of the flash, and nihilo.toml wants it in the RAM");
            return Err(Diag::error("C050", why).help("name the C files, or take out `memory = \"ram\"`").into());
        }
        finished(&sources::image(p, file)?, mcu, &*isa, &cc?)?
    } else {
        let script = if spec.ram { mcu.ram_script.as_deref().ok_or_else(|| not_loaded(chip))? } else { &mcu.linker_script };
        let mut packages = Packages::of(p, d, chip, mcu, script);
        let sources = Sources::of(p, &spec.sources, packages.as_ref().ok());
        if let (Ok(packages), Ok(sources)) = (&mut packages, &sources) {
            packages.lend(p, &d.used, sources)?;
        }
        let macros = sources::macros(&spec.defines);
        let (packages, sources, macros) = all(packages, sources, macros)?;
        Job { p, mcu, cc: cc?, header: Header::of(d, spec.chip), packages, sources, macros }.run(lines)?
    };
    made.chip = spec.chip;
    Ok(made)
}

fn not_loaded(chip: &nihilo_ir::PartDef) -> Diag {
    let why = format!("nihilo.toml wants the firmware in the RAM, but {} takes no program there", chip.name);
    Diag::error("C050", why).help("take out `memory = \"ram\"`: then it is flashed")
}

/// What somebody else has built. Nothing is known about it but its bytes, so all of
/// them count as code.
fn finished(image: &[u8], mcu: &McuInfo, isa: &dyn InstructionSet, cc: &Cc) -> Result<Firmware, Diags> {
    if image.len() > mcu.flash_bytes as usize {
        return Err(too_large("flash", image.len() as u64, mcu.flash_bytes).into());
    }
    let dir = cc.directory([("firmware.elf", Elf::wrap(image, mcu.flash_base, isa))])?;
    Firmware::read(&dir.join("firmware.elf"), mcu)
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
    /// Nobody asks for it: it is linked only where something it defines is missing, and
    /// firmware can use its names for functions of its own.
    spare: bool,
}

/// How the linker scripts know the n-th file of the program.
fn program_file(n: usize) -> String {
    format!("program-{n:03}.o")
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
    fn run(&self, lines: Option<&mut Vec<PathBuf>>) -> Result<Firmware, Diags> {
        let own = self.cc.directory(&self.sources.files)?;
        let texts: Vec<&str> = self.sources.texts().chain(self.macros.iter().map(String::as_str)).collect();
        let others = self.packages.place(&self.cc, &texts)?;
        let user = self.sources.units.iter().map(|u| Unit { name: u.clone(), file: own.join(u), of_user: true, spare: false });
        // The user's files last: what does not change keeps its address then, and
        // its translation.
        let units: Vec<Unit> = others.units.into_iter().chain(user).collect();
        let origins = [own, others.dir];
        let flags = self.flags(&origins, false)?;

        let built = match &lines {
            Some(_) => self.with_lines(&units, &flags)?,
            None => self.compile(&units, &flags)?,
        };
        let objects = self.called(&units, &built)?;
        let some = |spare: bool| units.iter().zip(&objects).filter(move |(u, _)| u.spare == spare).map(|(_, o)| o.clone());
        let elf = self.cc.program(&Vec::from_iter(some(false)), &self.link_flags(&others.script, &others.routines, some(true)), "elf");
        let elf = elf.map_err(|e| explain::linking(e, self, &units, &objects))?;
        let mut f = Firmware::read(&self.sealed(&elf.path)?, self.mcu)?;
        if f.image.is_empty() && f.loaded.is_none() {
            let script = &self.packages.script_file;
            return Err(Diag::error("S010", format!("the linker script `{script}` keeps nothing of the firmware")).into());
        }
        if let Some(lines) = lines {
            lines.extend(origins);
            return Ok(f);
        }
        f.warnings = self.warnings(&units, &built, &flags, &origins)?;
        f.warnings.extend(elf.warnings.clone());
        f.value_parts = self.value_parts(&units, &origins)?;
        if self.mcu.native && f.loaded.is_none() {
            let mut native = self.native(&units, &objects, &others.routines, &origins)?;
            native.flags.push(format!("-DNIHILO_FILLED_WORDS={}", f.filled_bytes.div_ceil(4)));
            native.flags.extend(f.program.map(|sum| format!("-DNIHILO_PROGRAM={sum:#x}u")));
            native.flags.push(format!("-DNIHILO_ZEROED_WORDS={}", f.ram_bytes.saturating_sub(f.filled_bytes).div_ceil(4)));
            f.native = Some(native);
        }
        Ok(f)
    }

    /// The objects as the linker gets them: those of the user under names that a linker script can tell from the others.
    fn called(&self, units: &[Unit], built: &[Built]) -> Result<Vec<PathBuf>, Diag> {
        let mut users = Vec::new();
        for b in units.iter().zip(built).filter(|(u, _)| u.of_user).map(|(_, b)| b) {
            let bytes = std::fs::read(&b.path).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", b.path.display())))?;
            users.push((program_file(users.len()), bytes));
        }
        let dir = self.cc.directory(users)?;
        let mut number = 0..;
        let mut place = |u: &Unit, b: &Built| match u.of_user {
            true => number.next().map_or_else(|| b.path.clone(), |n: usize| dir.join(program_file(n))),
            false => b.path.clone(),
        };
        Ok(units.iter().zip(built).map(|(u, b)| place(u, b)).collect())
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
        const OF_FILES: [&str; 3] = ["__FILE", "__BASE_FILE", "__builtin_FILE"];
        if self.texts().any(|t| OF_FILES.iter().any(|name| t.contains(name))) {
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

    /// The files of the user, of the packages and what a C library would bring, without what stands in for instructions that a
    /// chip lacks.
    fn native(&self, units: &[Unit], objects: &[PathBuf], routines: &Path, origins: &[PathBuf]) -> Result<Native, Diag> {
        let wanted = |file: &Path| file.parent() != Some(routines) || file.file_name().is_some_and(|name| name == packages::MATH);
        let of = |(u, object): (&Unit, &PathBuf)| {
            let unreadable = |why: String| Diag::error("T001", format!("cannot read {}: {why}", object.display()));
            let bytes = std::fs::read(object).map_err(|e| unreadable(e.to_string()))?;
            native::Unit::of(u.file.clone(), u.spare, &bytes).map_err(unreadable)
        };
        let units = units.iter().zip(objects).filter(|(u, _)| wanted(&u.file)).map(of).collect::<Result<_, _>>()?;
        let mut headers = self.packages.headers(&origins[1]);
        headers.push(("board.h".into(), self.header.text(false)));
        headers.push(("nh_native.h".into(), native::HEADER.into()));
        let mut flags: Vec<String> = self.mcu.cflags.iter().filter(|f| f.starts_with("-D")).cloned().collect();
        flags.push(format!("-I{}", self.cc.directory(headers)?.display()));
        flags.push(format!("-I{}", origins[1].join(&self.packages.include).display()));
        flags.extend(self.macros.iter().cloned());
        Ok(Native { units, flags })
    }

    fn link_flags(&self, script: &Path, routines: &Path, spare: impl Iterator<Item = PathBuf>) -> Vec<String> {
        let mut flags = target(self.mcu);
        // -O0: strings stay with the file that has them. Joined ones lie in the order of their hashes, and one more would move them all.
        flags.extend(["-nostdlib", "-fuse-ld=lld", "-Wl,--gc-sections", "-Wl,-O0"].map(String::from));
        flags.extend(self.mcu.cflags.iter().cloned());
        // For scripts that include others.
        for dir in script.parent().into_iter().chain([routines]) {
            flags.push(format!("-L{}", dir.display()));
        }
        flags.push(format!("-T{}", script.display()));
        // Lines of functions that nobody needs must not look like those at address 0.
        flags.extend(["-Xlinker", "-z", "-Xlinker", "dead-reloc-in-nonalloc=.debug_line=0xffffffff"].map(String::from));
        flags.push("-Wl,--start-lib".into());
        flags.extend(spare.map(|o| o.display().to_string()));
        flags.push("-Wl,--end-lib".into());
        flags
    }

    /// The program with its own length and checksum inside, if it has a place for them.
    fn sealed(&self, elf: &Path) -> Result<PathBuf, Diag> {
        let bytes = std::fs::read(elf).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", elf.display())))?;
        let wrong = |why| Diag::error("S010", why);
        // The sum for loaders is over the other one, too.
        let stamped = seal::stamp(&bytes).map_err(wrong)?;
        let sealed = seal::seal(stamped.as_ref().unwrap_or(&bytes)).map_err(wrong)?;
        let Some(sealed) = sealed.or(stamped) else { return Ok(elf.to_path_buf()) };
        Ok(self.cc.directory([("firmware.elf", sealed)])?.join("firmware.elf"))
    }

    fn compile(&self, units: &[Unit], flags: &[String]) -> Result<Vec<Built>, Diags> {
        self.nothing_hidden(units, flags)?;
        let units: Vec<(PathBuf, Vec<String>)> = units.iter().map(|u| (u.file.clone(), flags.to_vec())).collect();
        self.cc.objects(&units, Key::Text).map_err(|e| explain::compiling(e, self))
    }

    /// The same objects with their lines. These are of just these sources: [`Key::Text`] would take those of
    /// a text whose lines stood elsewhere.
    fn with_lines(&self, units: &[Unit], flags: &[String]) -> Result<Vec<Built>, Diags> {
        let flags = [flags, &["-gline-tables-only".to_string(), "-gdwarf-4".to_string()]].concat();
        let units: Vec<(PathBuf, Vec<String>)> = units.iter().map(|u| (u.file.clone(), flags.clone())).collect();
        self.cc.objects(&units, Key::Path)
    }

    /// Files from outside would be in the image without anybody noticing them, nor when
    /// they change.
    fn nothing_hidden(&self, units: &[Unit], flags: &[String]) -> Result<(), Diags> {
        let one = |u: &Unit| -> Result<Vec<Diag>, Diag> {
            // What does not compile is reported by the compiler.
            let Ok(text) = self.cc.preprocess(&u.file, flags) else { return Ok(Vec::new()) };
            let mut wrong: Vec<Diag> = self
                .cc
                .foreign(&text)?
                .iter()
                .map(|path| {
                    Diag::error("S010", format!("{} includes `{path}`, which does not lie in the project", u.name))
                        .help("copy it into the project")
                })
                .collect();
            if text.assembles
                && let Ok(made) = self.cc.listing(&u.file, flags, Key::Text)
            {
                let text = std::fs::read(&made.path).unwrap_or_default();
                if let Some(directive) = sources::reads_a_file(&String::from_utf8_lossy(&text)) {
                    wrong.push(sources::not_supported(directive).about(&u.name));
                }
            }
            Ok(wrong)
        };
        let mut wrong = Diags::default();
        for found in parallel(units, one) {
            found?.into_iter().for_each(|d| wrong.push(d));
        }
        if wrong.has_errors() { Err(wrong) } else { Ok(()) }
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
        let said = parallel(units, |u| self.cc.preprocess(&u.file, &flags).map(|p| p.said));
        // A file that only fails with marked macros may use any of them.
        let Ok(said) = said.into_iter().collect::<Result<Vec<String>, Diags>>() else {
            return Ok(self.header.parts(|_| true));
        };
        let used: BTreeSet<&str> = said.iter().flat_map(|s| expanded(s)).collect();
        Ok(self.header.parts(|name| used.contains(name)))
    }
}

/// Lets clang leave a directory out of names it puts into the image.
fn without_origin(dir: &Path) -> Result<String, Diag> {
    let dir = dir.display().to_string();
    if dir.contains('=') {
        // clang takes the first one for the end of the path.
        let why = format!("`__FILE__` would put the directory into the image, and clang cannot leave out one with `=`: {dir}");
        return Err(Diag::error("S010", why).help("rename it, or name another place for what is compiled in NIHILO_COMPILED"));
    }
    Ok(format!("-fmacro-prefix-map={dir}/="))
}

fn target(mcu: &McuInfo) -> Vec<String> {
    if let Some(core) = Core::parse(&mcu.isa) {
        return core.flags().split_whitespace().map(String::from).collect();
    }
    let isa = if mcu.isa.contains("zicsr") { mcu.isa.clone() } else { format!("{}_zicsr", mcu.isa) };
    let abi = if mcu.isa.starts_with("rv32e") { "ilp32e" } else { "ilp32" };
    vec!["--target=riscv32-unknown-none-elf".into(), format!("-march={isa}"), format!("-mabi={abi}")]
}

/// The marked macros of `board.h` that a file expands. clang reports them as
/// deprecated.
fn expanded(said: &str) -> impl Iterator<Item = &str> {
    // fw/main.c:3:28: warning: macro 'BOARD_RTOP_OHMS' has been marked as deprecated: ..
    said.lines().filter_map(|line| Some(line.split_once(": macro '")?.1.split_once("' has been marked as deprecated")?.0))
}

impl Firmware {
    /// What a linked file puts into the memories of a chip. Which one that is, the file does not say:
    /// whoever knows sets `chip`.
    pub fn read(elf: &Path, mcu: &McuInfo) -> Result<Firmware, Diags> {
        let unreadable = |why: String| Diag::error("T001", format!("cannot read {}: {why}", elf.display()));
        let file = std::fs::read(elf).map_err(|e| unreadable(e.to_string()))?;
        let file = Elf::parse(&file).map_err(unreadable)?;
        let ram_bytes = static_data(&file.sections, mcu)?;
        let loaded = loaded(&file, mcu);
        let image = if loaded.is_some() { Vec::new() } else { image(&file, mcu)? };
        let end = mcu.ram_base.saturating_add(mcu.ram_bytes);
        let copied = |s: &&Segment| s.address != s.stored && s.address.wrapping_sub(mcu.ram_base) < mcu.ram_bytes;
        let filled_bytes = file.segments.iter().filter(copied).map(|s| s.bytes.len() as u32).sum();
        let inside = |at: &u32| *at > mcu.ram_base.saturating_add(ram_bytes) && *at <= end;
        Ok(Firmware {
            chip: 0,
            base: mcu.flash_base,
            elf: elf.to_path_buf(),
            sha256: Sha256::digest(loaded.as_ref().map_or(&image, |(_, bytes)| bytes)).iter().map(|b| format!("{b:02x}")).collect(),
            flash_bytes: image.len() as u32,
            ram_bytes,
            filled_bytes,
            stack_top: file.symbols.iter().find(|s| s.name == "_estack").map(|s| s.address).filter(inside).unwrap_or(end),
            value_parts: Vec::new(),
            warnings: Diags::default(),
            image,
            loaded,
            uf2: mcu.uf2,
            program: seal::told(&file),
            native: None,
        })
    }

    /// What a user carries to the chip: the ends of the names, and the bytes. The first is what `program` of a package
    /// writes.
    pub fn files(&self) -> Vec<(&'static str, Vec<u8>)> {
        let uf2 = |base, bytes: &[u8], gap| self.uf2.map(|family| ("uf2", uf2::blocks(base, bytes, family, gap)));
        match &self.loaded {
            Some((base, bytes)) => vec![uf2(*base, bytes, 0).unwrap_or_else(|| ("bin", bytes.clone()))],
            None => [("bin", self.image.clone())].into_iter().chain(uf2(self.base, &self.image, 0xff)).collect(),
        }
    }

    /// How many bytes there are to flash or to load.
    pub fn bytes(&self) -> usize {
        self.loaded.as_ref().map_or(self.image.len(), |(_, bytes)| bytes.len())
    }
}

/// The complaint about a memory that is too small.
fn too_large(memory: &str, needed: u64, available: u32) -> Diag {
    let more = needed.saturating_sub(u64::from(available));
    Diag::error("S012", format!("the firmware needs {needed} bytes of {memory}, the chip has {available}"))
        .help(format!("save {more} bytes, or take a larger chip"))
        .data(json!({ "memory": memory, "needed": needed, "available": available }))
}

/// A program all of which lies in the RAM, and only on a chip that takes one: its bytes in one piece, from the lowest
/// address on, where it begins. Gaps are 0.
fn loaded(elf: &Elf, mcu: &McuInfo) -> Option<(u32, Vec<u8>)> {
    mcu.ram_script.as_ref()?;
    let all: Vec<_> = elf.segments.iter().filter(|s| !s.bytes.is_empty()).collect();
    let inside = |s: &&Segment| s.stored == s.address && s.stored.checked_sub(mcu.ram_base).is_some_and(|at| at < mcu.ram_bytes);
    if !all.iter().all(inside) {
        return None;
    }
    let base = all.iter().map(|s| s.stored).min()?;
    let mut bytes = Vec::new();
    for s in all {
        let (from, to) = ((s.stored - base) as usize, (s.stored - base) as usize + s.bytes.len());
        bytes.resize(bytes.len().max(to), 0);
        bytes[from..to].copy_from_slice(&s.bytes);
    }
    Some((base, bytes))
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
