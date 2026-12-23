//! The production package: files, their hashes, and the state of the source they
//! were made from.

use crate::stages::hex;
use nihilo_ir::*;
use nihilo_lang::{LOCK_FILE, MANIFEST_FILE, Project};
use nihilo_mech::Solid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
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
/// hardware and firmware sources, and the project's own packages.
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
            let name = format!("{dir}/{}", e.file_name().to_string_lossy());
            if e.path().is_dir() { dirs.push(name) } else { names.push(name) }
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
