//! What firmware gets from elsewhere: start-up code and `hal.h` for the chip,
//! drivers of the parts, routines for what the processor cannot do itself.

use super::sources::{Sources, hidden_file};
use super::{Unit, place};
use crate::cc::Cc;
use crate::thumb::Core;
use nihilo_ir::{BehaviorKind, Design, Diag, Diags, McuInfo, PartDef};
use nihilo_lang::Project;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const HAL: &str = include_str!("../../fw/hal.h");
/// What not every chip can do; each of these says so on one that cannot.
pub const HAL_HEADERS: &[(&str, &str)] = &[
    ("hal_can.h", include_str!("../../fw/hal_can.h")),
    ("hal_dac.h", include_str!("../../fw/hal_dac.h")),
    ("hal_encoder.h", include_str!("../../fw/hal_encoder.h")),
    ("hal_half.h", include_str!("../../fw/hal_half.h")),
    ("hal_i2s.h", include_str!("../../fw/hal_i2s.h")),
    ("hal_motor.h", include_str!("../../fw/hal_motor.h")),
    ("hal_sleep.h", include_str!("../../fw/hal_sleep.h")),
    ("hal_spi.h", include_str!("../../fw/hal_spi.h")),
    ("hal_store.h", include_str!("../../fw/hal_store.h")),
    ("hal_text.h", include_str!("../../fw/hal_text.h")),
    ("hal_timer.h", include_str!("../../fw/hal_timer.h")),
    ("hal_usb.h", include_str!("../../fw/hal_usb.h")),
];
/// Only chips with a Cortex-M have it.
const CORTEX: (&str, &str) = ("cortex.h", include_str!("../../fw/cortex.h"));
/// Compiled into every firmware.
const ROUTINES: &[(&str, &str)] = &[
    ("builtins.c", include_str!("../../fw/builtins.c")),
    ("softfloat.c", include_str!("../../fw/softfloat.c")),
    ("softfloat.h", include_str!("../../fw/softfloat.h")),
];
/// The same for a Cortex-M. Its script is included by those of the chips.
const OF_ARM: &[(&str, &str)] = &[
    ("arm.c", include_str!("../../fw/arm.c")),
    ("cortex.c", include_str!("../../fw/cortex.c")),
    ("cortex.ld", include_str!("../../fw/cortex.ld")),
];
/// Linked where it is missing.
pub const MATH: &str = "math.c";
/// Linked only for what nobody else defines: a package may bring start-up code of its own, and
/// firmware its own `sqrtf`.
const SPARE: &[&str] = &[MATH, "cortex.c"];

pub struct Packages {
    /// By `<package>/<file>`, so that the files of a package find each other.
    files: BTreeMap<String, Vec<u8>>,
    /// What is compiled, start-up code first. Of a driver also its package.
    units: Vec<(String, Option<String>)>,
    /// Headers of drivers, by the name firmware includes them with.
    drivers: BTreeMap<String, String>,
    /// The package of the chip, and its directory with what it adds to `hal.h`.
    pub chip: String,
    pub include: String,
    pub script_file: String,
    core: Option<Core>,
}

/// All of it on disk.
pub struct Placed {
    pub dir: PathBuf,
    pub units: Vec<Unit>,
    pub script: PathBuf,
    /// The directory of what does not come from a package.
    pub routines: PathBuf,
}

/// `.` in the name of a directory does nothing.
fn join(dir: &str, file: &str) -> String {
    let parts = [dir, file].into_iter().flat_map(|p| p.split('/')).filter(|p| !p.is_empty() && *p != ".");
    parts.collect::<Vec<_>>().join("/")
}

impl Packages {
    /// `script`: the linker script, a file of the package of the chip.
    pub fn of(p: &Project, d: &Design, chip: &PartDef, mcu: &McuInfo, script: &str) -> Result<Packages, Diags> {
        let mut wrong = Diags::default();
        let mut found = Packages {
            files: BTreeMap::new(),
            units: Vec::new(),
            drivers: BTreeMap::new(),
            chip: chip.package.clone(),
            include: join(&chip.package, &mcu.include),
            script_file: join(&chip.package, script),
            core: Core::parse(&mcu.isa),
        };
        let of_parts = d.defs.iter().map(|def| (def.package.as_str(), &def.drivers[..]));
        let of_packages = d.libraries.iter().map(|l| (l.package.as_str(), &l.drivers[..]));
        let mut with_drivers: Vec<Named> = of_parts.chain(of_packages).filter(|(_, files)| !files.is_empty()).collect();
        with_drivers.sort_by_key(|(package, _)| *package);
        // Two switches may bring the same driver.
        let mut known = BTreeSet::new();
        with_drivers.retain(|named| known.insert(driver(p, *named)));
        let drivers: Vec<(&str, &str)> = with_drivers.iter().flat_map(|named| lies(p, *named)).collect();
        // A chip may share start-up code with another, whose package stands behind `use` in its own.
        let start = lies(p, (&chip.package, &mcu.startup));
        for package in drivers.iter().chain(&start).map(|(package, _)| *package).chain([chip.package.as_str()]) {
            match p.registry.get(package) {
                Some(_) if found.contain(package) => {}
                Some(of) => found.files.extend(of.files.iter().map(|(name, bytes)| (join(package, name), bytes.to_vec()))),
                None => wrong.push(Diag::error("E010", format!("there is no package `{package}`"))),
            }
        }
        let start = start.into_iter().map(|(package, file)| (package, file, false));
        for (package, file, is_driver) in start.chain(drivers.into_iter().map(|(package, file)| (package, file, true))) {
            if let Err(d) = found.add(package, file, is_driver) {
                wrong.push(d);
            }
        }
        if !found.files.contains_key(&found.script_file) {
            wrong.push(no_file(&chip.package, script));
        }
        if wrong.has_errors() { Err(wrong) } else { Ok(found) }
    }

    /// Adds the drivers of used packages of which the device has no part: the button may be on another board. Only what
    /// the sources include counts, and only if nothing else has that name.
    pub fn lend(&mut self, p: &Project, used: &[String], sources: &Sources) -> Result<(), Diags> {
        for name in sources.wanted() {
            if self.owner(name).is_some() {
                continue;
            }
            for of in used {
                let Some(files) = driver_with(p, of, name) else { continue };
                for (package, _) in &files {
                    if let Some(all) = p.registry.get(package).filter(|_| !self.contain(package)) {
                        self.files.extend(all.files.iter().map(|(name, bytes)| (join(package, name), bytes.to_vec())));
                    }
                }
                for (package, file) in &files {
                    self.add(package, file, true)?;
                }
                break;
            }
        }
        Ok(())
    }

    /// Takes a file that a package names.
    fn add(&mut self, package: &str, file: &str, is_driver: bool) -> Result<(), Diag> {
        let path = join(package, file);
        let Some(text) = self.files.get(&path) else { return Err(no_file(package, file)) };
        if let Some(d) = hidden_file(&path, &String::from_utf8_lossy(text)) {
            return Err(d);
        }
        if !file.ends_with(".h") {
            if !self.units.iter().any(|u| u.0 == path) {
                self.units.push((path, is_driver.then(|| package.to_string())));
            }
            return Ok(());
        }
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        if self.drivers.get(&name) == Some(&path) {
            return Ok(());
        }
        if let Some(other) = self.owner(&name) {
            let message = format!("`{name}` comes from package `{package}` and from {other}, so firmware cannot tell them apart");
            return Err(Diag::error("S010", message));
        }
        self.drivers.insert(name, path);
        Ok(())
    }

    /// Where a header comes from that firmware gets without having written it.
    pub fn owner(&self, name: &str) -> Option<String> {
        if ["board.h", "hal.h"].contains(&name) || self.more_headers().any(|more| more == name) {
            return Some("Nihilo".into());
        }
        let path = self.drivers.get(name).cloned().unwrap_or_else(|| join(&self.include, name));
        self.files.contains_key(&path).then(|| format!("a package, as `{path}`"))
    }

    pub fn contain(&self, package: &str) -> bool {
        self.files.keys().any(|f| is_of(package, f))
    }

    /// Whether one of these texts includes a header of a package, or nobody can
    /// because it has none.
    fn asked_for(&self, package: &str, texts: &[&str]) -> bool {
        let mut headers = self.drivers.iter().filter(|(_, path)| is_of(package, path)).map(|(name, _)| name.as_str()).peekable();
        headers.peek().is_none() || headers.any(|h| texts.iter().any(|t| t.contains(h)))
    }

    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.files.values().filter_map(|t| std::str::from_utf8(t).ok())
    }

    pub fn text(&self, file: &str) -> Option<&str> {
        std::str::from_utf8(self.files.get(file)?).ok()
    }

    /// `texts` are those of the user.
    pub fn place(&self, cc: &Cc, texts: &[&str]) -> Result<Placed, Diag> {
        let dir = cc.directory(&self.files)?;
        let of_core = if self.core.is_some() { OF_ARM } else { &[] };
        let math = [(MATH, include_str!("../../fw/math.c"))];
        let all = [ROUTINES, of_core, &math].concat();
        let routines = cc.directory(all.iter().copied())?;
        let unit = |name: &str, file: PathBuf, spare: bool| Unit { name: name.into(), file, of_user: false, spare };
        let spare = |package: &Option<String>| package.as_ref().is_some_and(|p| !self.asked_for(p, texts));
        let mut units: Vec<Unit> = self.units.iter().map(|(u, package)| unit(u, dir.join(u), spare(package))).collect();
        units.extend(
            all.iter().filter(|(name, _)| name.ends_with(".c")).map(|(name, _)| unit(name, routines.join(name), SPARE.contains(name))),
        );
        Ok(Placed { units, script: dir.join(&self.script_file), routines, dir })
    }

    /// What firmware can include besides `board.h`. A driver is included where it
    /// lies, so that it finds headers it needs for itself and firmware does not.
    pub fn headers(&self, dir: &Path) -> Vec<(String, String)> {
        let there = |path: &String| {
            let path = dir.join(path).display().to_string();
            // No way to write a quotation mark between two of them.
            if path.contains('"') { format!("#include <{path}>\n") } else { format!("#include \"{path}\"\n") }
        };
        let drivers = self.drivers.iter().map(|(name, path)| (name.clone(), there(path)));
        let own = [("hal.h", HAL)].into_iter().chain(self.more()).map(|(name, text)| (name.to_string(), text.to_string()));
        drivers.chain(own).collect()
    }

    /// Everything `hal.h` declares, together with what the chip adds to it.
    pub fn hal_names(&self) -> BTreeSet<&str> {
        let of_chip = self.files.keys().filter(|f| f.ends_with(".h") && f.rsplit_once('/').is_some_and(|(dir, _)| dir == self.include));
        let texts = of_chip.filter_map(|f| self.text(f)).chain([HAL]);
        texts.flat_map(place::names).filter(|n| n.starts_with("hal_") || n.starts_with("HAL_")).collect()
    }

    /// Which of the headers beside `hal.h` declares this.
    pub fn beside_hal(name: &str) -> Option<&'static str> {
        HAL_HEADERS.iter().find(|(_, text)| place::names(text).contains(name)).map(|(header, _)| *header)
    }

    /// Names of the headers beside `hal.h`.
    pub fn more_headers(&self) -> impl Iterator<Item = &'static str> + use<> {
        self.more().map(|(name, _)| name)
    }

    fn more(&self) -> impl Iterator<Item = (&'static str, &'static str)> + use<> {
        HAL_HEADERS.iter().copied().chain(self.core.map(|_| CORTEX))
    }

    /// Names of the headers of drivers.
    pub fn driver_headers(&self) -> impl Iterator<Item = &str> {
        self.drivers.keys().map(String::as_str)
    }
}

fn is_of(package: &str, file: &str) -> bool {
    file.strip_prefix(package).is_some_and(|rest| rest.starts_with('/'))
}

/// A package and the files for firmware that it or a part of it names.
type Named<'a> = (&'a str, &'a [String]);

/// These files, with the package each of them lies in.
fn lies<'a>(p: &'a Project, (package, files): Named<'a>) -> Vec<(&'a str, &'a str)> {
    // What is nowhere is reported as missing in the package that names it.
    let place = |file: &'a String| p.registry.file(package, file).map_or((package, file.as_str()), |(of, name)| (&of.path, name));
    files.iter().map(place).collect()
}

/// The files of the driver in this package that has a header of this name: what the package or a part of it
/// names, or all C files at the top of a package that names neither.
pub fn driver_with(p: &Project, package: &str, header: &str) -> Option<Vec<(String, String)>> {
    let named = |file: &str| file.rsplit('/').next() == Some(header);
    let info = nihilo_lang::describe(p, package).ok()?;
    let owned = |(package, file): (&str, &str)| (package.to_string(), file.to_string());
    if info.parts.is_empty() && info.drivers.is_empty() {
        let files = p.registry.get(package)?.files.keys().filter(|f| !f.contains('/') && (f.ends_with(".c") || f.ends_with(".h")));
        let files: Vec<_> = files.map(|f| owned((package, f))).collect();
        return files.iter().any(|(_, f)| named(f)).then_some(files);
    }
    let of_parts = info.parts.iter().map(|x| lies(p, (&x.def.package, &x.def.drivers)));
    let mut all = of_parts.chain([lies(p, (package, &info.drivers))]);
    let files = all.find(|files| files.iter().any(|(_, f)| f.ends_with(".h") && named(f)))?;
    Some(files.into_iter().map(owned).collect())
}

/// A header that comes with a part.
pub struct PartHeader {
    /// What firmware includes it with.
    pub name: String,
    /// Where it lies, and its name there.
    pub package: String,
    pub file: String,
}

pub fn headers(p: &Project, def: &PartDef) -> Vec<PartHeader> {
    let header = |name: &str, package: &str, file: &str| PartHeader { name: name.into(), package: package.into(), file: file.into() };
    let drivers = lies(p, (&def.package, &def.drivers)).into_iter().filter(|(_, file)| file.ends_with(".h"));
    let mut all: Vec<PartHeader> = drivers.map(|(package, file)| header(file.rsplit('/').next().unwrap_or(file), package, file)).collect();
    if let Some(BehaviorKind::Mcu(mcu)) = def.behavior.as_ref().map(|b| &b.kind) {
        let files = p.registry.get(&def.package).into_iter().flat_map(|of| of.files.keys()).filter(|f| f.ends_with(".h"));
        let dir = join("", &mcu.include);
        all.extend(
            files.filter(|f| dir.is_empty() || is_of(&dir, f)).map(|f| header(f[dir.len()..].trim_start_matches('/'), &def.package, f)),
        );
    }
    all
}

/// The files that make the driver of a part.
fn driver<'a>(p: &'a Project, named: Named<'a>) -> BTreeSet<(&'a str, &'a [u8])> {
    let named = lies(p, named);
    let packages: BTreeSet<&str> = named.iter().map(|(package, _)| *package).collect();
    let files =
        packages.iter().filter_map(|path| p.registry.get(path)).flat_map(|of| of.files.iter().map(move |(name, bytes)| (of, name, bytes)));
    let counts = |of: &str, name: &str| name.ends_with(".h") || named.contains(&(of, name));
    files.filter(|(of, name, _)| counts(&of.path, name)).map(|(_, name, bytes)| (name.as_str(), &bytes[..])).collect()
}

fn no_file(package: &str, file: &str) -> Diag {
    Diag::error("E023", format!("package `{package}` has no file `{file}`"))
}
