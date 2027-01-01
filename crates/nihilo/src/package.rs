//! The production package: files, their hashes, and the state of the source they
//! were made from.

use crate::stages::{hex, turn};
use nihilo_ir::*;
use nihilo_lang::{BOARD_FILE, COPPER_FILE, LOCK_FILE, MANIFEST_FILE, Project, read_file};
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
    /// What an interrupted command had not worked out yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lacks: Option<String>,
    /// Hash of all of the above, so that a line that is missing does not go unnoticed.
    #[serde(default)]
    pub seal: String,
}

impl Manifest {
    pub fn sum(&self) -> String {
        sha256(&serde_json::to_vec(&Manifest { seal: String::new(), ..self.clone() }).unwrap_or_default())
    }
}

pub struct Package {
    manifest: Manifest,
    contents: Vec<Vec<u8>>,
}

impl Package {
    pub fn new(d: &Design, source: &Source) -> Package {
        Package::named(&d.name, &d.version, d.limits.quantity, source)
    }

    /// Of a device or of a machine.
    pub fn named(name: &str, version: &str, quantity: u32, source: &Source) -> Package {
        let manifest = Manifest {
            device: name.into(),
            version: version.into(),
            nihilo: env!("CARGO_PKG_VERSION").into(),
            quantity,
            source: source.clone(),
            files: Vec::new(),
            lacks: None,
            seal: String::new(),
        };
        Package { manifest, contents: Vec::new() }
    }

    pub fn add(&mut self, path: &str, what: &str, bytes: Vec<u8>) {
        let what = if what.is_empty() { by_ending(path) } else { what };
        let sha256 = sha256(&bytes);
        self.manifest.files.push(Artifact { path: path.into(), what: what.into(), bytes: bytes.len() as u64, sha256 });
        self.contents.push(bytes);
    }

    /// Says that it is not all there will be: `but no test yet`.
    pub fn lacks(&mut self, what: &str) {
        self.manifest.lacks = Some(what.into());
    }

    pub fn solid(&mut self, dir: &str, what: &str, s: &Solid) {
        self.add(&format!("{dir}/{}.step", s.name), &format!("{what}, exact"), s.step().into_bytes());
        self.add(&format!("{dir}/{}.stl", s.name), &format!("{what}, for a printer"), s.stl());
    }

    /// Writes everything beside the old package and then takes its place. A file that
    /// somebody put into the old one, such as the results of a production test, moves on.
    pub fn write(self, p: &Project) -> Result<Vec<Artifact>, Diags> {
        self.write_to(&p.build_dir())
    }

    pub fn write_to(mut self, build: &Path) -> Result<Vec<Artifact>, Diags> {
        let _turn = turn(build);
        let [dir, fresh, old] = [DIR, "fab.new", "fab.old"].map(|name| build.join(name));
        let clear = |path: &Path| if path.exists() { std::fs::remove_dir_all(path) } else { Ok(()) };
        // Interrupted between the last two steps, the time before.
        if old.exists() && !dir.exists() {
            std::fs::rename(&old, &dir).map_err(|e| failed(&dir, e))?;
        }
        clear(&fresh).and_then(|()| clear(&old)).map_err(|e| failed(&fresh, e))?;
        self.manifest.seal = self.manifest.sum();
        if let Err(e) = self.fill(&fresh, &dir) {
            // Most likely the disk is full: half a package would keep it so.
            let _ = clear(&fresh);
            return Err(e.into());
        }
        if dir.exists() {
            std::fs::rename(&dir, &old).map_err(|e| failed(&old, e))?;
        }
        std::fs::rename(&fresh, &dir).and_then(|()| clear(&old)).map_err(|e| failed(&dir, e))?;
        Ok(self.manifest.files)
    }

    /// All files, and those that somebody put into the old package.
    fn fill(&self, fresh: &Path, old: &Path) -> Result<(), Diag> {
        let manifest = serde_json::to_vec_pretty(&self.manifest).unwrap_or_default();
        let named = self.manifest.files.iter().map(|f| f.path.as_str()).zip(&self.contents).chain([(MANIFEST, &manifest)]);
        for (name, bytes) in named {
            let path = fresh.join(name);
            let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
            made.map_err(|e| failed(&path, e))?;
        }
        for name in foreign(old)? {
            let path = fresh.join(&name);
            if !path.exists() {
                let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::copy(old.join(&name), &path));
                made.map_err(|e| failed(&path, e))?;
            }
        }
        Ok(())
    }
}

fn failed(path: &Path, e: std::io::Error) -> Diag {
    Diag::error("T001", format!("cannot write {}: {e}", path.display()))
}

/// What the test station keeps beside its program.
pub fn of_station(name: &str) -> bool {
    name.starts_with("test/") && (name.ends_with(".csv") || name.ends_with(".json"))
}

/// Files in a package that its manifest does not know. If nobody can read the manifest,
/// what the test station keeps: board files of an earlier name must not get into a new
/// package.
pub fn foreign(dir: &Path) -> Result<Vec<String>, Diag> {
    let manifest = std::fs::read(dir.join(MANIFEST)).ok().and_then(|text| serde_json::from_slice::<Manifest>(&text).ok());
    let own: Option<BTreeSet<String>> = manifest.map(|m| m.files.into_iter().map(|f| f.path).collect());
    let is_foreign = |name: &String| name != MANIFEST && own.as_ref().map_or_else(|| of_station(name), |own| !own.contains(name));
    Ok(files_below(dir, vec![String::new()])?.into_iter().filter(is_foreign).collect())
}

/// Every file in these directories below `root` and in theirs, except what an editor
/// keeps beside a file it has open. One that is not there has none.
pub fn files_below(root: &Path, mut dirs: Vec<String>) -> Result<Vec<String>, Diag> {
    let mut names = Vec::new();
    while let Some(dir) = dirs.pop() {
        let path = root.join(&dir);
        let unread = |e: std::io::Error| Diag::error("T001", format!("cannot read {}: {e}", path.display()));
        let entries = match std::fs::read_dir(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            other => other.map_err(unread)?,
        };
        for e in entries {
            let e = e.map_err(unread)?;
            let file = e.file_name().to_string_lossy().into_owned();
            if file.starts_with('.') {
                continue;
            }
            let name = if dir.is_empty() { file } else { format!("{dir}/{file}") };
            let path = e.path();
            if path.is_dir() {
                // Not round and round through a link.
                let to = path.canonicalize();
                let here = root.join(&dir).canonicalize();
                if to.is_ok_and(|to| here.is_ok_and(|here| !here.starts_with(to))) {
                    dirs.push(name);
                }
            } else if path.is_file() || path.metadata().is_err() {
                // A link to nowhere is a file that is missing; pipes and the like are none.
                names.push(name)
            }
        }
    }
    names.sort();
    Ok(names)
}

fn by_ending(path: &str) -> &'static str {
    let ending = path.rsplit('.').next().unwrap_or_default().to_lowercase();
    match ending.as_str() {
        "zip" => "board files to upload",
        "csv" if path.ends_with("-bom.csv") => "parts for the assembler, to upload",
        "csv" if path.ends_with("-cpl.csv") => "places of the parts, to upload",
        "csv" => "everything there is to buy",
        "drl" => "holes",
        "kicad_pcb" | "kicad_pro" | "kicad_dru" => "the board for KiCad",
        ending if ending.starts_with('g') => "one layer of the board",
        _ => "",
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The files that decide what is built: manifest, lock, the finished board, everything beside the
/// hardware and firmware sources, what the firmware includes from elsewhere, and
/// the project's own packages.
pub fn source_state(p: &Project) -> Result<Source, Diags> {
    let m = &p.manifest;
    let mut names: Vec<String> = vec![MANIFEST_FILE.into(), LOCK_FILE.into()];
    names.extend([BOARD_FILE, COPPER_FILE].map(String::from).into_iter().filter(|f| p.root.join(f).exists()));
    let mut dirs = vec!["packages".to_string()];
    for file in m.firmware_files().into_iter().chain([m.device.hardware.as_str()]) {
        names.push(file.to_string());
        dirs.extend(file.rsplit_once('/').map(|(dir, _)| dir.to_string()));
    }
    dirs.sort();
    dirs.dedup();
    names.extend(files_below(&p.root, dirs)?);
    // What is wrong with the firmware is said where it is built.
    names.extend(nihilo_native::firmware_files(p).unwrap_or_default());
    names.extend(crate::arranged::file(&p.root));
    names.sort();
    names.dedup();
    let mut out = Source::new();
    for name in names {
        match read_file(&p.root.join(&name)) {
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

    #[test]
    fn a_directory_that_cannot_be_read_is_no_empty_one() {
        let p = project("unread", &[("nihilo.toml", "[device]\nname = \"x\"\n"), ("hw/main.nhl", ""), ("build/fab", "a file")]);
        let below = |name: &str| files_below(&p.root, vec![name.into()]).map_err(|d| d.code);
        assert_eq!(below("nowhere"), Ok(vec![]));
        assert_eq!(below("build/fab"), Err("T001".into()));
        std::fs::remove_dir_all(&p.root).unwrap();
    }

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

    #[cfg(unix)]
    #[test]
    fn links_that_go_round() {
        let p = project(
            "round",
            &[("nihilo.toml", "[device]\nname = \"x\"\n"), ("nihilo.lock", ""), ("hw/main.nhl", "device X { net GND ground }")],
        );
        for (to, name) in [(".", "hw/x"), (".", "hw/y"), ("/", "hw/all")] {
            std::os::unix::fs::symlink(to, p.root.join(name)).unwrap();
        }
        assert_eq!(source_state(&p).unwrap().into_keys().collect::<Vec<_>>(), ["hw/main.nhl", "nihilo.lock", "nihilo.toml"]);
        std::os::unix::fs::symlink("nowhere", p.root.join("hw/gone.nhl")).unwrap();
        assert!(source_state(&p).is_err());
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
        assert_eq!((m.files, &m.source), (files, &source));

        // Results of tested boards survive, what the package brought itself does not.
        std::fs::create_dir_all(root.join("build/fab/test")).unwrap();
        std::fs::write(root.join("build/fab/test/results-x.csv"), "1,PASS\n").unwrap();
        std::fs::write(root.join("build/fab/order.md"), "changed by hand").unwrap();
        let mut package = Package::new(&d, &source);
        package.add("order.md", "how to order", b"2. pay\n".to_vec());
        package.write(&p).unwrap();
        let below = files_below(&root.join("build"), vec![String::new()]).unwrap();
        assert_eq!(below, ["fab/manifest.json", "fab/order.md", "fab/test/results-x.csv", "turn"]);
        assert_eq!(std::fs::read(root.join("build/fab/order.md")).unwrap(), b"2. pay\n");

        // Nobody knows any more what belonged to the old package, which had another name.
        std::fs::create_dir_all(root.join("build/fab/electronics")).unwrap();
        std::fs::write(root.join("build/fab/electronics/y-gerber.zip"), "another board").unwrap();
        std::fs::write(root.join("build/fab/test/jig-key-2.stl"), "of another jig").unwrap();
        std::fs::write(root.join("build/fab/manifest.json"), "{}").unwrap();
        let mut package = Package::new(&d, &source);
        package.add("order.md", "how to order", b"3. wait\n".to_vec());
        package.write(&p).unwrap();
        assert_eq!(files_below(&root.join("build"), vec![String::new()]).unwrap(), below);
        std::fs::remove_dir_all(root).unwrap();
    }
}
