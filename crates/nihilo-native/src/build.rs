//! From a design to an executable.

use crate::board::{self, Model};
use crate::cc::{Cc, HOST_FLAGS, Key};
use crate::firmware::Firmware;
use crate::{HEADERS, aot, circuit};
use nihilo_ir::{BehaviorKind, Design, Diag, Diags};
use nihilo_lang::Project;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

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
    // For models of machines.
    ("nh_bodies.h", include_str!("../rt/nh_bodies.h")),
    ("nh_bodies.c", include_str!("../rt/nh_bodies.c")),
    // Of the circuit too, which is another one in some tests.
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("story.c", include_str!("../rt/story.c")),
    ("tape.c", include_str!("../rt/tape.c")),
    ("serve.c", include_str!("../rt/serve.c")),
];

#[derive(Clone, Debug)]
pub struct Image {
    pub exe: PathBuf,
    /// Over everything that went into it.
    pub hash: String,
}

/// Firmware and simulator in one step.
pub fn build(p: &Project, d: &Design) -> Result<Image, Diags> {
    build_with(p, d, &crate::build_firmware(p, d)?)
}

/// `d` may be a damaged copy of the design the firmware was built for: a pin
/// without a net is an open joint, a part without any a missing part, an added
/// harness resistor of 50 mΩ a solder bridge. `Part::pins` and `Net::pins` are
/// changed together. Dangling nets and unpowered parts are fine here, and only
/// the board object is new.
pub fn build_with(p: &Project, d: &Design, firmware: &[Firmware]) -> Result<Image, Diags> {
    // `board::mcu` refuses a second controller until the runtime has a core for each.
    let code = match firmware.first() {
        Some(f) => Some(Code { files: translate(d, f)?, flash_bytes: f.flash_bytes }),
        None => None,
    };
    assemble(p, d, &Pieces { circuit_files: circuit::FILES, circuit: circuit::source(d)?, code })
}

fn translate(d: &Design, f: &Firmware) -> Result<Vec<(String, String)>, Diags> {
    let behavior = board::mcu(d)?.and_then(|part| d.def(part).behavior.as_ref());
    match behavior.map(|b| (&b.kind, &b.symbol)) {
        Some((BehaviorKind::Mcu(info), symbol)) => aot::translate(f, info, symbol),
        _ => Err(Diag::error("C050", "there is firmware but no microcontroller to run it").into()),
    }
}

/// What an image is made of besides the runtime and the models. Tests of the
/// runtime put something of their own in its place.
#[doc(hidden)]
pub struct Pieces<'a> {
    pub circuit_files: &'a [(&'a str, &'a str)],
    /// C text that belongs to the design.
    pub circuit: String,
    pub code: Option<Code>,
}

/// What the chip is flashed with, translated: C files that define `nh_image`.
#[doc(hidden)]
pub struct Code {
    pub files: Vec<(String, String)>,
    pub flash_bytes: u32,
}

/// A C file and the flags it is compiled with.
#[doc(hidden)]
pub type Unit = (PathBuf, Vec<String>);

#[doc(hidden)]
pub fn assemble(p: &Project, d: &Design, pieces: &Pieces) -> Result<Image, Diags> {
    let cc = compiler(p)?;
    // Other firmware changes few of the translated files, but the name of the
    // directory they are in.
    let translated: BTreeSet<&str> = pieces.code.iter().flat_map(|c| &c.files).map(|(name, _)| name.as_str()).collect();
    let is_code = |u: &Unit| u.0.file_name().and_then(|n| n.to_str()).is_some_and(|n| translated.contains(n));
    let (code, rest): (Vec<Unit>, Vec<Unit>) = units(p, d, pieces, &cc)?.into_iter().partition(is_code);
    let built = [cc.objects(&rest, Key::Path)?, cc.objects(&code, Key::Text)?].concat();
    let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
    let exe = cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").map_err(|said| in_packages(d, said))?;
    cc.tidy();
    let hash = exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    Ok(Image { exe, hash })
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
    Cc::new(&std::env::var_os("NIHILO_CACHE").map_or_else(|| p.build_dir().join("cache"), PathBuf::from))
}

/// Everything an image consists of.
#[doc(hidden)]
pub fn units(p: &Project, d: &Design, pieces: &Pieces, cc: &Cc) -> Result<Vec<Unit>, Diags> {
    let runtime: BTreeMap<&str, &str> = [HEADERS, FILES, pieces.circuit_files, aot::FILES].into_iter().flatten().copied().collect();
    let rt = cc.directory(&runtime)?;
    let flags: Vec<String> = HOST_FLAGS.iter().map(|f| f.to_string()).chain([format!("-I{}", rt.display())]).collect();
    let mut units: Vec<Unit> = Vec::new();

    let own = FILES.iter().filter(|(name, _)| !pieces.circuit_files.iter().any(|(other, _)| other == name));
    let compiled = own.chain(pieces.circuit_files).filter(|(name, _)| name.ends_with(".c"));
    units.extend(compiled.map(|(name, _)| (rt.join(name), flags.clone())));
    let models: BTreeSet<Model> = (0..d.parts.len()).filter_map(|part| Model::of(d, part)).collect();
    for m in &models {
        units.push(model_unit(p, cc, m, &flags)?);
    }
    let own = cc.directory([("board.c", board::source(d)?), ("wires.c", pieces.circuit.clone())])?;
    units.extend(["board.c", "wires.c"].map(|name| (own.join(name), flags.clone())));
    let code = pieces.code.as_ref();
    let mut files: Vec<(&str, String)> = code.iter().flat_map(|c| &c.files).map(|(name, text)| (name.as_str(), text.clone())).collect();
    files.push(("program.c", program(code)));
    let dir = cc.directory(files.iter().map(|(name, text)| (name, text)))?;
    units.extend(files.iter().filter(|(name, _)| name.ends_with(".c")).map(|(name, _)| (dir.join(name), flags.clone())));
    Ok(units)
}

/// Neither the board nor the code changes when the other does, so this stands
/// between them.
fn program(code: Option<&Code>) -> String {
    let (address, bytes) = code.map_or(("0", 0), |c| ("&nh_image", c.flash_bytes));
    format!("#include \"board.h\"\n\nconst nh_firmware *const nh_program = {address};\nconst uint32_t nh_program_bytes = {bytes};\n")
}

/// A model sees the files of the package it lies in, those of packages it includes
/// something of, and the names of its part type.
/// `package.nhl` is left out: a new price does not change how a part behaves.
fn model_unit(p: &Project, cc: &Cc, m: &Model, flags: &[String]) -> Result<Unit, Diag> {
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
    let names = cc.directory([("names.h", &m.names)])?.join("names.h");
    let mut flags = flags.to_vec();
    flags.push(format!("-I{}", dir.join(&package.path).display()));
    if packages.len() > 1 {
        flags.push(format!("-I{}", dir.display()));
    }
    flags.extend(["-include".to_string(), names.display().to_string()]);
    Ok((dir.join(&package.path).join(file), flags))
}
