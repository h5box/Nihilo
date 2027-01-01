//! From a design to an executable.

use crate::board::{self, Model};
use crate::body::{self, Driven};
use crate::cc::{Cc, Key, hash, sum_of};
use crate::firmware::Firmware;
use crate::host::{Host, NO_WEB};
use crate::session::Keeping;
use crate::{HEADERS, aot, circuit, native, session};
use nihilo_ir::{BehaviorKind, Design, Diag, Diags, PartId};
use nihilo_lang::Project;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Files of the runtime: scheduler, bus decoding, recordings, protocol.
pub const FILES: &[(&str, &str)] = &[
    ("board.h", include_str!("../rt/board.h")),
    ("core.h", include_str!("../rt/core.h")),
    ("core.c", include_str!("../rt/core.c")),
    ("cpu.c", include_str!("../rt/cpu.c")),
    ("nh_cortex.c", include_str!("../rt/nh_cortex.c")),
    ("bus.c", include_str!("../rt/bus.c")),
    ("talk.c", include_str!("../rt/talk.c")),
    ("shaft.c", include_str!("../rt/shaft.c")),
    // For the bodies of a machine, and for models that have some of their own.
    ("nh_bodies.c", include_str!("../rt/nh_bodies.c")),
    // Of the circuit too, which is another one in some tests.
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("story.c", include_str!("../rt/story.c")),
    ("eye.h", include_str!("../rt/eye.h")),
    ("eye.c", include_str!("../rt/eye.c")),
    ("tape.c", include_str!("../rt/tape.c")),
    ("serve.c", include_str!("../rt/serve.c")),
    ("host.h", include_str!("../rt/host.h")),
    ("nh_native.h", include_str!("../rt/nh_native.h")),
    ("native.h", include_str!("../rt/native.h")),
    ("native.c", include_str!("../rt/native.c")),
];

/// Pipes, time and memory, which each system has its own way for.
fn host_file(host: Host) -> (&'static str, &'static str) {
    let text = match host {
        Host::Windows => include_str!("../rt/host_windows.c"),
        Host::Linux | Host::Mac => include_str!("../rt/host_posix.c"),
        Host::Web => include_str!("../rt/web/host_web.c"),
    };
    ("host.c", text)
}

/// In a page a file of its own takes in one of the others as it is and adds to it.
const WEB: &[(&str, &str)] = &[
    ("page.h", include_str!("../rt/web/page.h")),
    ("page.c", include_str!("../rt/web/page.c")),
    ("tones.c", include_str!("../rt/web/tones.c")),
];
const TAKEN_IN: &[&str] = &["serve.c", "small.c"];

#[derive(Clone, Debug)]
pub struct Image {
    pub exe: PathBuf,
    /// Over the program itself: a comment more in the runtime or another cache gives the same.
    pub hash: String,
    /// Where its answers lie, if anybody wants them kept, see [`crate::session::keep_answers`].
    pub answers: Option<Keeping>,
    /// The sums that programs in it can say of themselves, see [`Firmware::program`], by the part that runs them.
    pub programs: Vec<(PartId, u32)>,
}

/// Firmware and simulator in one step.
pub fn build(p: &Project, d: &Design) -> Result<Image, Diags> {
    build_with(p, d, &crate::build_firmware(p, d)?)
}

/// The directory in the cache in which answers of simulators lie, a directory for each.
const ANSWERS: &str = "answers";

const NOTHING_RUNS_IT: &str = "there is firmware but no microcontroller to run it";

/// `d` may be a damaged copy of the design the firmware was built for: a pin
/// without a net is an open joint, a part without any a missing part, an added
/// harness resistor of 50 mΩ a solder bridge. `Part::pins` and `Net::pins` are
/// changed together. Dangling nets and unpowered parts are fine here, and only
/// the board object is new.
pub fn build_with(p: &Project, d: &Design, firmware: &[Firmware]) -> Result<Image, Diags> {
    build_driven(p, d, firmware, None)
}

/// For another system: whether the models of a device, and its firmware if there is some, compile and link there.
#[doc(hidden)]
pub fn build_for(host: Host, cc: &Cc, p: &Project, d: &Design, firmware: &[Firmware]) -> Result<PathBuf, Diags> {
    let pieces = Pieces { circuit_files: circuit::FILES, circuit: circuit::source(d)?, code: translated(d, firmware)?, bodies: None };
    let units = units_for(host, p, d, &pieces, cc)?;
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path)?.into_iter().map(|b| b.path).collect();
    program_for(host, cc, &objects).map(|(exe, _)| exe)
}

/// With bodies that the shafts on `d` move.
pub(crate) fn build_driven(p: &Project, d: &Design, firmware: &[Firmware], bodies: Option<&Driven>) -> Result<Image, Diags> {
    let bodies = bodies.map(|b| b.source(d));
    let pieces = Pieces { circuit_files: circuit::FILES, circuit: circuit::source(d)?, code: translated(d, firmware)?, bodies };
    Ok(Image { programs: firmware.iter().filter_map(|f| Some((f.chip, f.program?))).collect(), ..assemble(p, d, &pieces)? })
}

/// The small form as a module for a page, see `rt/web`.
pub(crate) fn build_page(p: &Project, d: &Design, firmware: &[Firmware], form: Form) -> Result<PathBuf, Diags> {
    let cc = compiler(p)?;
    if let Err(what) = cc.wasm_linker()? {
        return Err(Diag::error("T010", format!("clang {what}, and so no page can be made")).help(NO_WEB).into());
    }
    let pieces = small_pieces(d, firmware, form)?;
    let units = units_for(Host::Web, p, d, &pieces, &cc)?;
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path)?.into_iter().map(|b| b.path).collect();
    Host::Web.link(&cc, &objects).map_err(|said| in_packages(d, said))
}

/// With the small form of the circuit, see [`crate::small`], and with the bodies of a machine.
pub(crate) fn build_small(p: &Project, d: &Design, firmware: &[Firmware], form: Form, bodies: Option<&Driven>) -> Result<Image, Diags> {
    let bodies = bodies.map(|b| b.source(d));
    assemble(p, d, &Pieces { bodies, ..small_pieces(d, firmware, form)? })
}

fn small_pieces<'a>(d: &Design, firmware: &[Firmware], form: Form) -> Result<Pieces<'a>, Diags> {
    let native = form == Form::Native && firmware.iter().any(|f| f.native.is_some());
    let circuit = circuit::source_small(d, native)?;
    Ok(Pieces { circuit_files: circuit::SMALL, circuit, code: coded(d, firmware, form)?, bodies: None })
}

#[doc(hidden)]
pub fn translated(d: &Design, firmware: &[Firmware]) -> Result<Vec<Option<Code>>, Diags> {
    coded(d, firmware, Form::Flashed)
}

/// How the program of a controller is run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Form {
    /// Instruction by instruction, as it is flashed.
    Flashed,
    /// Compiled for this computer, where the package of the chip can do that.
    Native,
}

fn coded(d: &Design, firmware: &[Firmware], form: Form) -> Result<Vec<Option<Code>>, Diags> {
    // Such as when it was built for another design, in which the parts have other numbers.
    if firmware.iter().any(|f| !d.is_mcu(f.chip)) {
        return Err(Diag::error("C050", NOTHING_RUNS_IT).into());
    }
    let code = std::thread::scope(|scope| {
        let of = |chip| firmware.iter().find(|f| f.chip == chip);
        let threads: Vec<_> = d.mcus().map(|chip| of(chip).map(|f| scope.spawn(move || translate(d, f, form)))).collect();
        threads.into_iter().map(|t| t.map(|t| t.join().expect("a translation does not panic")).transpose()).collect::<Result<_, _>>()
    })?;
    Ok(code)
}

fn translate(d: &Design, f: &Firmware, form: Form) -> Result<Code, Diags> {
    let kind = d.def(f.chip).behavior.as_ref().map(|b| &b.kind);
    match (kind, board::soc(d, f.chip)) {
        (Some(BehaviorKind::Mcu(info)), Some(soc)) => match &f.native {
            Some(native) if form == Form::Native => Ok(Code {
                files: vec![("image.c".into(), native::image(f, info, &soc)?)],
                flash_bytes: f.flash_bytes,
                native: native.compiled(f, &soc),
            }),
            _ => Ok(Code { files: aot::translate(f, info, &soc)?, flash_bytes: f.flash_bytes, native: Vec::new() }),
        },
        _ => Err(Diag::error("C050", NOTHING_RUNS_IT).into()),
    }
}

/// What an image is made of besides the runtime and the models. Tests of the
/// runtime put something of their own in its place.
#[doc(hidden)]
pub struct Pieces<'a> {
    pub circuit_files: &'a [(&'a str, &'a str)],
    /// C text that belongs to the design.
    pub circuit: String,
    /// For each controller, in the order of the parts, if it is flashed.
    pub code: Vec<Option<Code>>,
    /// Tables for `rt/body.h`.
    pub bodies: Option<String>,
}

/// What a chip is flashed with, translated: C files that define `nh_image`.
#[doc(hidden)]
#[derive(PartialEq)]
pub struct Code {
    pub files: Vec<(String, String)>,
    pub flash_bytes: u32,
    /// Files of the firmware itself, if it is compiled for this computer: each with a header in front of it, and its flags.
    pub native: Vec<(PathBuf, String, Vec<String>)>,
}

/// A C file and the flags it is compiled with.
#[doc(hidden)]
pub type Unit = (PathBuf, Vec<String>);

#[doc(hidden)]
pub fn assemble(p: &Project, d: &Design, pieces: &Pieces) -> Result<Image, Diags> {
    let cc = compiler(p)?;
    // Other firmware changes few of the translated files, but the name of the
    // directory they are in.
    let translated: BTreeSet<&str> = pieces.code.iter().flatten().flat_map(|c| &c.files).map(|(name, _)| name.as_str()).collect();
    let is_code = |u: &Unit| u.0.file_name().and_then(|n| n.to_str()).is_some_and(|n| translated.contains(n));
    let (code, rest): (Vec<Unit>, Vec<Unit>) = units(p, d, pieces, &cc)?.into_iter().partition(is_code);
    let built = [cc.objects(&rest, Key::Path)?, cc.objects(&code, Key::Text)?].concat();
    let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
    let (exe, alike) = program_for(Host::here(), &cc, &objects).map_err(|said| in_packages(d, said))?;
    cc.tidy();
    let hash = sum_of(&exe).ok_or_else(|| Diag::error("T001", format!("{} was there and cannot be read any more", exe.display())))?;
    let answers = session::keeping(results(p).join(ANSWERS))?.filter(|_| alike);
    Ok(Image { exe, hash, answers, programs: Vec::new() })
}

/// Links it, with mathematics of our own if a model asks the C library for some. And whether it says the same on every computer.
fn program_for(host: Host, cc: &Cc, objects: &[PathBuf]) -> Result<(PathBuf, bool), Diags> {
    let alike = |exe: &Path| std::fs::read(exe).is_ok_and(|bytes| is_the_same_everywhere(&bytes));
    let exe = host.link(cc, objects)?;
    if alike(&exe) {
        return Ok((exe, true));
    }
    let own = host.link_alike(cc, objects)?;
    let alike = alike(&own);
    Ok((own, alike))
}

/// Functions of the C library that each computer and each version of the library may round in its own way, see `rt/nh_math.h`.
const ROUNDED: [&str; 26] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "exp", "exp2", "expm1", "log",
    "log2", "log10", "log1p", "pow", "cbrt", "hypot", "erf", "erfc", "sincos",
];

/// Whether a program asks the C library only for what has one result. What another says may be believed only where it was said. The
/// names of what it asks for stand in it as they are, with a zero behind each, and on Windows a number in front.
fn is_the_same_everywhere(program: &[u8]) -> bool {
    let last_word = |n: &'_ [u8]| n.iter().rposition(|b| !(b' '..=b'~').contains(b)).map_or(0, |i| i + 1);
    let words = program.split(|b| *b == 0).map(|n| &n[last_word(n)..]);
    let names: BTreeSet<&[u8]> = words.map(|n| n.strip_prefix(b"_").unwrap_or(n)).collect();
    let single = |name: &str| format!("{name}f");
    !ROUNDED.iter().any(|name| names.contains(name.as_bytes()) || names.contains(single(name).as_bytes()))
}

/// The linker knows the models by the names they have in the image only.
fn in_packages(d: &Design, mut said: Diags) -> Diags {
    for m in (0..d.parts.len()).filter_map(|part| Model::of(d, part)) {
        let unknown = format!("undefined symbol: {}", m.own_symbol);
        for complaint in said.0.iter_mut().filter(|c| c.message == unknown) {
            let help = format!("`symbol` in package.nhl names what the file defines: `const nh_model {} = {{ .. }};`", m.symbol);
            *complaint = Diag::error("S010", format!("{}/{} does not define `{}`", m.package, m.file, m.symbol)).help(help);
        }
    }
    said
}

#[doc(hidden)]
pub fn compiler(p: &Project) -> Result<Cc, Diag> {
    Cc::shared(&results(p))
}

/// Where whatever was worked out for this project is kept.
fn results(p: &Project) -> PathBuf {
    std::env::var_os("NIHILO_CACHE").map_or_else(|| p.build_dir().join("cache"), PathBuf::from)
}

/// Everything an image consists of.
#[doc(hidden)]
pub fn units(p: &Project, d: &Design, pieces: &Pieces, cc: &Cc) -> Result<Vec<Unit>, Diags> {
    units_for(Host::here(), p, d, pieces, cc)
}

fn units_for(host: Host, p: &Project, d: &Design, pieces: &Pieces, cc: &Cc) -> Result<Vec<Unit>, Diags> {
    let bodies: Vec<(&str, &str)> = body::headers().collect();
    let system: Vec<(&str, &str)> = [host_file(host)].into_iter().chain(WEB.iter().copied().filter(|_| host == Host::Web)).collect();
    let runtime: BTreeMap<&str, &str> =
        [HEADERS, FILES, &system, pieces.circuit_files, aot::FILES, &bodies].into_iter().flatten().copied().collect();
    let rt = cc.directory(&runtime)?;
    let mut flags = host.flags(cc)?;
    flags.push(format!("-I{}", rt.display()));
    let mut units: Vec<Unit> = Vec::new();

    let own = FILES.iter().filter(|(name, _)| !pieces.circuit_files.iter().any(|(other, _)| other == name));
    let compiled = own.chain(&system).chain(pieces.circuit_files).filter(|(name, _)| name.ends_with(".c"));
    let compiled = compiled.filter(|(name, _)| host != Host::Web || !TAKEN_IN.contains(name));
    units.extend(compiled.map(|(name, _)| (rt.join(name), flags.clone())));
    let models: BTreeSet<Model> = (0..d.parts.len()).filter_map(|part| Model::of(d, part)).collect();
    for m in &models {
        units.push(model_unit(p, d, cc, m, &flags)?);
    }
    let own = cc.directory([("board.c", board::source(d)?), ("wires.c", pieces.circuit.clone())])?;
    units.extend(["board.c", "wires.c"].map(|name| (own.join(name), flags.clone())));
    if let Some(tables) = &pieces.bodies {
        // Beside the runtime, whose objects are the same without them and hold the engine already.
        let mut files: Vec<(&str, &str)> = body::files().filter(|(name, _)| !FILES.iter().any(|(there, _)| there == name)).collect();
        files.push(("tables.c", tables));
        let dir = cc.directory(files.iter().copied())?;
        let here: Vec<String> = flags.iter().cloned().chain([format!("-I{}", dir.display())]).collect();
        let compiled = files.iter().map(|(name, _)| name).filter(|name| name.ends_with(".c"));
        units.extend(compiled.map(|name| (dir.join(name), here.clone())));
    }
    let mut images: Vec<&Code> = Vec::new();
    for code in pieces.code.iter().flatten() {
        // Two that are flashed with the same have one in common.
        if images.contains(&code) {
            continue;
        }
        let number = images.len();
        let file =
            |(name, text): &(String, String)| (name.clone(), if name.ends_with(".c") { numbered(text, number) } else { text.clone() });
        let files: Vec<(String, String)> = code.files.iter().map(file).collect();
        let dir = cc.directory(files.iter().map(|(name, text)| (name, text)))?;
        units.extend(files.iter().filter(|(name, _)| name.ends_with(".c")).map(|(name, _)| (dir.join(name), flags.clone())));
        for (file, head, own) in &code.native {
            let head = cc.directory([("names.h", head)])?.join("names.h");
            // Not the headers of the runtime: it has a `board.h` too.
            let own = [&host.flags(cc)?[..], own, &["-include".to_string(), head.display().to_string()]].concat();
            units.push((file.clone(), own));
        }
        images.push(code);
    }
    let dir = cc.directory([("program.c", program(&images, &pieces.code, pieces.bodies.is_some()))])?;
    units.push((dir.join("program.c"), flags));
    Ok(units)
}

/// Names of what makes up an image, the functions in it left aside; see `rt/interp.h`.
fn names_in_images() -> BTreeSet<&'static str> {
    let words = aot::FILES.iter().flat_map(|(_, text)| text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_'));
    words.filter_map(|w| w.strip_prefix("nh_image_")).filter(|name| !name.ends_with('_')).collect()
}

/// The same file for the second image and those after it, with names that differ from those of the
/// others.
fn numbered(text: &str, number: usize) -> String {
    if number == 0 {
        return text.to_string();
    }
    let names = names_in_images().into_iter().map(|name| format!("#define nh_image_{name} nh_image{number}_{name}\n"));
    let names: String = names.chain([format!("#define nh_image nh_image{number}\n")]).collect();
    names + &text.replace("nh_image_code_", &format!("nh_image{number}_code_"))
}

/// Neither the board, the code nor the bodies change when another does, so this stands
/// between them.
fn program(images: &[&Code], chips: &[Option<Code>], bodies: bool) -> String {
    let name = |i: usize| if i == 0 { "nh_image".to_string() } else { format!("nh_image{i}") };
    let others: String = (1..images.len()).map(|i| format!("extern const nh_firmware {};\n", name(i))).collect();
    let row = |chip: &Option<Code>| {
        let image = chip.as_ref().and_then(|c| images.iter().position(|i| *i == c).map(|i| (name(i), c.flash_bytes)));
        image.map_or("    {0, 0},\n".to_string(), |(name, bytes)| format!("    {{&{name}, {bytes}}},\n"))
    };
    let rows: String = chips.iter().map(row).collect();
    let bodies = if bodies { "&nh_body" } else { "NULL" };
    let programs = format!("{others}const nh_program nh_programs[] = {{\n{rows}    {{0, 0}},\n}};\n");
    format!("#include \"core.h\"\n\n{programs}const nh_mover *const nh_moves = {bodies};\n")
}

/// The sum over the text of all models of a device and of what they include. The design does not have it.
pub fn text_of_models(p: &Project, d: &Design) -> String {
    let models: BTreeSet<Model> = (0..d.parts.len()).filter_map(|part| Model::of(d, part)).collect();
    let mut files: BTreeMap<(&str, String), &[u8]> = BTreeMap::new();
    for (package, file) in models.iter().filter_map(|m| p.registry.file(&m.package, &m.file)) {
        for (of, name) in p.registry.with_includes(package, file) {
            files.insert((&of.path, name.clone()), of.files.get(&name).map_or(&[], |bytes| bytes));
        }
    }
    hash(files.iter().flat_map(|((package, name), bytes)| [package.as_bytes(), name.as_bytes(), bytes]))
}

/// A model sees the files of the package it lies in, those of packages it includes
/// something of, and the names of its part type.
/// `package.nhl` is left out: a new price does not change how a part behaves.
fn model_unit(p: &Project, d: &Design, cc: &Cc, m: &Model, flags: &[String]) -> Result<Unit, Diag> {
    let missing = || Diag::error("S010", format!("package `{}` has no file `{}`", m.package, m.file)).about(&m.package);
    let (package, file) = p.registry.file(&m.package, &m.file).ok_or_else(missing)?;
    let mut packages = vec![package];
    for (of, _) in p.registry.with_includes(package, file) {
        if !packages.iter().any(|p| p.path == of.path) {
            packages.push(of);
        }
    }
    let files = packages.iter().flat_map(|p| p.files.iter().map(move |(name, text)| (p, name, text)));
    let files = files.filter(|(_, name, _)| *name != "package.nhl");
    let dir = cc.directory(files.map(|(p, name, text)| (format!("{}/{name}", p.path), text)))?;
    let names = cc.directory([("names.h", m.names.clone() + &board::soc_names(d, m))])?.join("names.h");
    let mut flags = flags.to_vec();
    flags.push(format!("-I{}", dir.join(&package.path).display()));
    if packages.len() > 1 {
        flags.push(format!("-I{}", dir.display()));
    }
    flags.extend(["-include".to_string(), names.display().to_string()]);
    Ok((dir.join(&package.path).join(file), flags))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_asks_the_library_for_a_sine() {
        assert!(is_the_same_everywhere(b"\x7fELF\0sqrt\0floor\0nh_sin\0sinus\0cosine of\0"));
        assert!(!is_the_same_everywhere(b"\x7fELF\0sqrt\0sin\0floor\0"));
        assert!(!is_the_same_everywhere(b"\0_powf\0") && !is_the_same_everywhere(b"MZ\0\x41\x05log\0"));
        assert!(is_the_same_everywhere(b"\0what it says goes to the log\0"));
    }

    /// Two images in one program must have no name in common.
    #[test]
    fn every_name_of_an_image_is_known() {
        let known = names_in_images();
        for text in [include_str!("aot.rs"), include_str!("aot/code.rs")] {
            for rest in text.split("nh_image_").skip(1) {
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                assert!(name == "code_" || known.contains(name.as_str()), "nh_image_{name} would be the same in all images");
            }
        }
    }
}
