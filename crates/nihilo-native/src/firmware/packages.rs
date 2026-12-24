//! What firmware gets from elsewhere: start-up code and `hal.h` for the chip,
//! drivers of the parts, routines for what the processor cannot do itself.

use super::sources::hidden_file;
use super::{Unit, place};
use crate::cc::Cc;
use nihilo_ir::{BehaviorKind, Design, Diag, Diags, McuInfo, PartDef};
use nihilo_lang::Project;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const HAL: &str = include_str!("../../fw/hal.h");
/// Compiled into every firmware.
const ROUTINES: &[(&str, &str)] = &[
    ("builtins.c", include_str!("../../fw/builtins.c")),
    ("softfloat.c", include_str!("../../fw/softfloat.c")),
    ("softfloat.h", include_str!("../../fw/softfloat.h")),
];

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
}

/// All of it on disk.
pub struct Placed {
    pub dir: PathBuf,
    pub units: Vec<Unit>,
    pub script: PathBuf,
}

/// `.` in the name of a directory does nothing.
fn join(dir: &str, file: &str) -> String {
    let parts = [dir, file].into_iter().flat_map(|p| p.split('/')).filter(|p| !p.is_empty() && *p != ".");
    parts.collect::<Vec<_>>().join("/")
}

impl Packages {
    pub fn of(p: &Project, d: &Design, chip: &PartDef, mcu: &McuInfo) -> Result<Packages, Diags> {
        let mut wrong = Diags::default();
        let mut found = Packages {
            files: BTreeMap::new(),
            units: Vec::new(),
            drivers: BTreeMap::new(),
            chip: chip.package.clone(),
            include: join(&chip.package, &mcu.include),
            script_file: join(&chip.package, &mcu.linker_script),
        };
        let mut with_drivers: Vec<&PartDef> = d.defs.iter().filter(|def| !def.drivers.is_empty()).collect();
        with_drivers.sort_by_key(|def| &def.package);
        // Two switches may bring the same driver.
        let mut known = BTreeSet::new();
        with_drivers.retain(|def| known.insert(driver(p, def)));
        for package in with_drivers.iter().map(|def| &def.package).chain([&chip.package]) {
            match p.registry.get(package) {
                Some(of) => found.files.extend(of.files.iter().map(|(name, bytes)| (join(package, name), bytes.to_vec()))),
                None => wrong.push(Diag::error("E010", format!("there is no package `{package}`"))),
            }
        }
        let start = mcu.startup.iter().map(|file| (&chip.package, file, false));
        let drivers = with_drivers.iter().flat_map(|def| def.drivers.iter().map(|file| (&def.package, file, true)));
        for (package, file, is_driver) in start.chain(drivers) {
            if let Err(d) = found.add(package, file, is_driver) {
                wrong.push(d);
            }
        }
        if !found.files.contains_key(&found.script_file) {
            wrong.push(no_file(&chip.package, &mcu.linker_script));
        }
        if wrong.has_errors() { Err(wrong) } else { Ok(found) }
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
        if name == "board.h" || name == "hal.h" {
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
        let routines = cc.directory(ROUTINES.iter().copied())?;
        let unit = |name: &str, file: PathBuf, spare: bool| Unit { name: name.into(), file, of_user: false, spare };
        let spare = |package: &Option<String>| package.as_ref().is_some_and(|p| !self.asked_for(p, texts));
        let mut units: Vec<Unit> = self.units.iter().map(|(u, package)| unit(u, dir.join(u), spare(package))).collect();
        units.extend(ROUTINES.iter().filter(|(name, _)| name.ends_with(".c")).map(|(name, _)| unit(name, routines.join(name), false)));
        Ok(Placed { units, script: dir.join(&self.script_file), dir })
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
        drivers.chain([("hal.h".to_string(), HAL.to_string())]).collect()
    }

    /// Everything `hal.h` declares, together with what the chip adds to it.
    pub fn hal_names(&self) -> BTreeSet<&str> {
        let of_chip = self.files.keys().filter(|f| f.ends_with(".h") && f.rsplit_once('/').is_some_and(|(dir, _)| dir == self.include));
        let texts = of_chip.filter_map(|f| self.text(f)).chain([HAL]);
        texts.flat_map(place::names).filter(|n| n.starts_with("hal_") || n.starts_with("HAL_")).collect()
    }

    /// Names of the headers of drivers.
    pub fn driver_headers(&self) -> impl Iterator<Item = &str> {
        self.drivers.keys().map(String::as_str)
    }
}

fn is_of(package: &str, file: &str) -> bool {
    file.strip_prefix(package).is_some_and(|rest| rest.starts_with('/'))
}

/// What a part lets firmware include: the name to include it with, and the file of its
/// package.
pub fn headers(p: &Project, def: &PartDef) -> Vec<(String, String)> {
    let last = |file: &String| file.rsplit('/').next().unwrap_or(file).to_string();
    let mut all: Vec<(String, String)> = def.drivers.iter().filter(|f| f.ends_with(".h")).map(|f| (last(f), f.clone())).collect();
    if let Some(BehaviorKind::Mcu(mcu)) = def.behavior.as_ref().map(|b| &b.kind) {
        let files = p.registry.get(&def.package).into_iter().flat_map(|of| of.files.keys()).filter(|f| f.ends_with(".h"));
        let dir = join("", &mcu.include);
        all.extend(
            files.filter(|f| dir.is_empty() || is_of(&dir, f)).map(|f| (f[dir.len()..].trim_start_matches('/').to_string(), f.clone())),
        );
    }
    all
}

/// The files that make the driver of a part.
fn driver<'a>(p: &'a Project, def: &PartDef) -> Vec<(&'a str, &'a [u8])> {
    let files = p.registry.get(&def.package).into_iter().flat_map(|of| &of.files);
    files.filter(|(name, _)| name.ends_with(".h") || def.drivers.contains(name)).map(|(name, bytes)| (name.as_str(), &bytes[..])).collect()
}

fn no_file(package: &str, file: &str) -> Diag {
    Diag::error("E023", format!("package `{package}` has no file `{file}`"))
}
