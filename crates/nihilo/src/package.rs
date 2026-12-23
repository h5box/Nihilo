//! The production package: files, their hashes, and the state of the source they
//! were made from.

use crate::stages::{hex, turn};
use nihilo_ir::*;
use nihilo_lang::{LOCK_FILE, MANIFEST_FILE, Project};
use nihilo_mech::Solid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const DIR: &str = "fab";
pub const MANIFEST: &str = "manifest.json";

/// SHA-256 of every file the device is made from, by path below the project.
pub type Source = BTreeMap<String, String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub device: String,
    pub version: String,
    /// Version of Nihilo that made it.
    pub nihilo: String,
    pub quantity: u32,
    pub source: Source,
    pub files: Vec<Artifact>,
}

pub struct Package {
    manifest: Manifest,
    contents: Vec<Vec<u8>>,
}

impl Package {
    pub fn new(d: &Design, source: &Source) -> Package {
        let manifest = Manifest {
            device: d.name.clone(),
            version: d.version.clone(),
            nihilo: env!("CARGO_PKG_VERSION").into(),
            quantity: d.limits.quantity,
            source: source.clone(),
            files: Vec::new(),
        };
        Package { manifest, contents: Vec::new() }
    }

    pub fn add(&mut self, path: &str, what: &str, bytes: Vec<u8>) {
        let what = if what.is_empty() { by_ending(path) } else { what };
        let sha256 = sha256(&bytes);
        self.manifest.files.push(Artifact { path: path.into(), what: what.into(), bytes: bytes.len() as u64, sha256 });
        self.contents.push(bytes);
    }

    pub fn solid(&mut self, dir: &str, what: &str, s: &Solid) {
        self.add(&format!("{dir}/{}.step", s.name), &format!("{what}, exact"), s.step().into_bytes());
        self.add(&format!("{dir}/{}.stl", s.name), &format!("{what}, for a printer"), s.stl());
    }

    /// Writes everything beside the old package and then takes its place.
    pub fn write(mut self, p: &Project) -> Result<Vec<Artifact>, Diags> {
        let _turn = turn();
        let (dir, fresh) = (p.build_dir().join(DIR), p.build_dir().join("fab.new"));
        let failed = |path: &Path, e: std::io::Error| Diags::from(Diag::error("T001", format!("cannot write {}: {e}", path.display())));
        let clear = |path: &Path| if path.exists() { std::fs::remove_dir_all(path) } else { Ok(()) };
        clear(&fresh).map_err(|e| failed(&fresh, e))?;
        let manifest = serde_json::to_vec_pretty(&self.manifest).unwrap_or_default();
        let files = std::mem::take(&mut self.manifest.files);
        let named = files.iter().map(|f| f.path.as_str()).zip(&self.contents).chain([(MANIFEST, &manifest)]);
        for (name, bytes) in named {
            let path = fresh.join(name);
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
            made.map_err(|e| failed(&path, e))?;
        }
        clear(&dir).and_then(|()| std::fs::rename(&fresh, &dir)).map_err(|e| failed(&dir, e))?;
        Ok(files)
    }
}

fn by_ending(path: &str) -> &'static str {
    let ending = path.rsplit('.').next().unwrap_or_default().to_lowercase();
    match ending.as_str() {
        "zip" => "board files to upload",
        "csv" if path.ends_with("-bom.csv") => "parts for the assembler, to upload",
        "csv" if path.ends_with("-cpl.csv") => "places of the parts, to upload",
        "csv" => "everything there is to buy",
        "drl" => "holes",
        "kicad_pcb" | "kicad_pro" => "the board for KiCad",
        ending if ending.starts_with('g') => "one layer of the board",
        _ => "",
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The files that decide what is built: manifest, lock, everything beside the
/// hardware and firmware sources, what the firmware includes from elsewhere, and
/// the project's own packages.
pub fn source_state(p: &Project) -> Result<Source, Diags> {
    let device = &p.manifest.device;
    let mut names: Vec<String> = vec![MANIFEST_FILE.into(), LOCK_FILE.into()];
    let mut dirs = vec!["packages".to_string()];
    for file in device.firmware.iter().chain([&device.hardware]) {
        names.push(file.clone());
        dirs.extend(file.rsplit_once('/').map(|(dir, _)| dir.to_string()));
    }
    dirs.sort();
    dirs.dedup();
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(p.root.join(&dir)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // What an editor keeps beside a file it has open. The packages leave it out as well.
            if name.starts_with('.') {
                continue;
            }
            let name = format!("{dir}/{name}");
            if e.path().is_dir() { dirs.push(name) } else { names.push(name) }
        }
    }
    // What is wrong with the firmware is said where it is built.
    names.extend(nihilo_native::firmware_files(p).unwrap_or_default());
    names.sort();
    names.dedup();
    let mut out = Source::new();
    for name in names {
        match std::fs::read(p.root.join(&name)) {
            Ok(bytes) => out.insert(name, sha256(&bytes)),
            Err(e) => return Err(Diag::error("T001", format!("cannot read {name}: {e}")).into()),
        };
    }
    Ok(out)
}

/// Files that are not the same in two states of the source.
pub fn changed<'a>(then: &'a Source, now: &'a Source) -> Vec<&'a str> {
    let names: BTreeSet<&str> = then.keys().chain(now.keys()).map(String::as_str).collect();
    names.into_iter().filter(|n| then.get(*n) != now.get(*n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Context, stages::sound};

    /// A project of these files, in a directory of its own.
    fn project(name: &str, files: &[(&str, &str)]) -> Project {
        let root = std::env::temp_dir().join(format!("nihilo-{name}-{}", std::process::id()));
        for (name, text) in files {
            std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            std::fs::write(root.join(name), text).unwrap();
        }
        Project::load(&root).unwrap()
    }

    #[test]
    fn the_state_covers_every_file_of_the_firmware() {
        let p = project(
            "state",
            &[
                ("nihilo.toml", "[device]\nname = \"x\"\nfirmware = [\"main.c\", \"fw/a.c\"]\n"),
                ("nihilo.lock", ""),
                ("hw/main.nhl", "device X { net GND ground }"),
                ("main.c", "#include \"limits.h\"\nint main(void) { }"),
                ("limits.h", "#define HOT 30"),
                ("fw/a.c", "#include \"../common/table.h\""),
                ("common/table.h", "1"),
                ("fw/.a.c.swp", "an editor has the file open"),
                ("notes.txt", "not part of the device"),
            ],
        );
        let source = source_state(&p).unwrap();
        let names: Vec<&str> = source.keys().map(String::as_str).collect();
        assert_eq!(names, ["common/table.h", "fw/a.c", "hw/main.nhl", "limits.h", "main.c", "nihilo.lock", "nihilo.toml"]);
        std::fs::write(p.root.join("limits.h"), "#define HOT 40").unwrap();
        std::fs::write(p.root.join("fw/b.h"), "").unwrap();
        assert_eq!(changed(&source, &source_state(&p).unwrap()), ["fw/b.h", "limits.h"]);
        assert_eq!(changed(&source, &source), [""; 0]);
        std::fs::remove_dir_all(&p.root).unwrap();
    }

    #[test]
    fn an_edit_behind_the_back_of_the_compiler_is_noticed() {
        let p = project(
            "edit",
            &[
                ("nihilo.toml", "[device]\nname = \"x\"\n"),
                ("hw/main.nhl", "use my/chip\ndevice X { net GND ground }"),
                ("packages/my/chip/package.nhl", "package \"1.0.0\"\n"),
            ],
        );
        let ctx = Context { dir: p.root.clone(), progress: &mut |_| {}, cancel: Default::default() };
        let Ok(Ok(s)) = sound(&ctx) else { panic!("nothing is wrong with it") };
        assert_eq!(s.outdated(&source_state(&p).unwrap()), [""; 0]);
        for file in ["hw/main.nhl", "packages/my/chip/package.nhl"] {
            std::fs::write(p.root.join(file), "// Something else.").unwrap();
        }
        assert_eq!(s.outdated(&source_state(&p).unwrap()), ["hw/main.nhl", "packages/my/chip/package.nhl"]);
        std::fs::remove_dir_all(&p.root).unwrap();
    }

    /// The MCP server runs commands side by side.
    #[test]
    fn packages_are_written_one_after_the_other() {
        let p = project("turns", &[("nihilo.toml", "[device]\nname = \"x\"\n"), ("hw/main.nhl", "device X { net GND ground }")]);
        let d = nihilo_lang::compile(&p).design.unwrap();
        let write = |mark: u8| {
            for _ in 0..20 {
                let mut package = Package::new(&d, &Source::new());
                (0..20).for_each(|i| package.add(&format!("electronics/{i}"), "x", vec![mark; 1000]));
                package.write(&p).unwrap();
            }
        };
        std::thread::scope(|s| {
            s.spawn(|| write(1));
            s.spawn(|| write(2));
        });
        let dir = p.build_dir().join(DIR);
        let m: Manifest = serde_json::from_slice(&std::fs::read(dir.join(MANIFEST)).unwrap()).unwrap();
        assert!(m.files.iter().all(|f| sha256(&std::fs::read(dir.join(&f.path)).unwrap()) == f.sha256));
        std::fs::remove_dir_all(&p.root).unwrap();
    }

    #[test]
    fn a_package_replaces_the_old_one() {
        let root = std::env::temp_dir().join(format!("nihilo-package-{}", std::process::id()));
        std::fs::create_dir_all(root.join("fw/sub")).unwrap();
        std::fs::create_dir_all(root.join("hw")).unwrap();
        std::fs::create_dir_all(root.join("build/fab/old")).unwrap();
        for (name, text) in [
            ("nihilo.toml", "[device]\nname = \"x\"\nfirmware = [\"fw/main.c\"]\n"),
            ("nihilo.lock", ""),
            ("hw/main.nhl", "device X { net GND ground }"),
            ("fw/main.c", "int main(void) { }"),
            ("fw/sub/table.h", "1"),
            ("notes.txt", "not part of the device"),
        ] {
            std::fs::write(root.join(name), text).unwrap();
        }
        let p = Project::load(&root).unwrap();
        let source = source_state(&p).unwrap();
        assert_eq!(source.keys().collect::<Vec<_>>(), ["fw/main.c", "fw/sub/table.h", "hw/main.nhl", "nihilo.lock", "nihilo.toml"]);

        let d = nihilo_lang::compile(&p).design.unwrap();
        let mut package = Package::new(&d, &source);
        package.add("electronics/x-bom.csv", "", b"a,b\n".to_vec());
        package.add("order.md", "how to order", b"1. wait\n".to_vec());
        let files = package.write(&p).unwrap();
        assert_eq!(files[0].what, "parts for the assembler, to upload");
        assert_eq!(files[1].sha256, sha256(b"1. wait\n"));
        assert!(!root.join("build/fab/old").exists() && !root.join("build/fab.new").exists());
        let text = std::fs::read(root.join("build/fab/manifest.json")).unwrap();
        let m: Manifest = serde_json::from_slice(&text).unwrap();
        assert_eq!((m.files, m.source), (files, source));
        std::fs::remove_dir_all(root).unwrap();
    }
}
