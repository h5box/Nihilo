//! For build scripts: a sum over the text that a result comes from, so that results of earlier commands can be kept under it and a word
//! on a page takes none of them away.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Of a constant with a sum: its name, the crates that a result comes from, and what other files have a part in it.
pub type Result<'a> = (&'a str, &'a [&'a str], &'a [&'a str]);

/// Beside `src`: what is compiled into programs of its own.
const RUNTIMES: [&str; 1] = ["rt"];

/// Writes `made_by.rs` for `include!`.
pub fn write(results: &[Result]) {
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo says it"));
    let crates = here.join("..");
    let lock = here.join("../../Cargo.lock");
    println!("cargo::rerun-if-changed={}", lock.display());
    let locked = packages(&fs::read_to_string(&lock).expect("there is a lock file"));
    let compiler = std::process::Command::new(env::var_os("RUSTC").unwrap_or("rustc".into())).arg("-V").output();
    let compiler = compiler.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
    let mut out = String::new();
    for (name, of, own) in results {
        let mut sum = Sum::new();
        sum.take(compiler.as_bytes());
        for package in closure(of, &locked, &crates) {
            match locked.get(&package) {
                Some(p) if p.source => sum.take(p.text.as_bytes()),
                _ => {
                    let dir = crates.join(&package);
                    sum.files(&dir.join("src"));
                    RUNTIMES.map(|rt| dir.join(rt)).iter().filter(|rt| rt.is_dir()).for_each(|rt| sum.files(rt));
                }
            }
        }
        own.iter().for_each(|file| sum.files(&here.join(file)));
        out += &format!("pub const {name}: &str = \"{}\";\n", sum.said());
    }
    let to = PathBuf::from(env::var("OUT_DIR").expect("cargo says it")).join("made_by.rs");
    fs::write(to, out).expect("cargo lets it write there");
}

struct Package {
    source: bool,
    needs: Vec<String>,
    /// As the lock file has it.
    text: String,
}

/// `name version` or `name`, as the lock file writes what a package needs.
fn packages(lock: &str) -> BTreeMap<String, Package> {
    let mut all = BTreeMap::new();
    for text in lock.split("[[package]]").skip(1) {
        let value =
            |key: &str| text.lines().find_map(|l| Some(l.strip_prefix(key)?.strip_prefix(" = \"")?.trim_end_matches('"').to_string()));
        let (Some(name), Some(version)) = (value("name"), value("version")) else { continue };
        let needs = text.split_once("dependencies = [").map_or("", |(_, l)| l.split(']').next().unwrap_or(""));
        let needs = needs.split('"').skip(1).step_by(2).map(String::from).collect();
        let one = || Package { source: value("source").is_some(), needs: Vec::clone(&needs), text: text.trim().to_string() };
        all.insert(format!("{name} {version}"), one());
        // Without a version where there is only one.
        all.insert(name, one());
    }
    all
}

/// These and all they need. Of ours the manifest says it: the lock file names what only their tests need as well.
fn closure(of: &[&str], locked: &BTreeMap<String, Package>, crates: &Path) -> BTreeSet<String> {
    let mut left: Vec<String> = of.iter().map(|x| x.to_string()).collect();
    let mut all = BTreeSet::new();
    while let Some(next) = left.pop() {
        let Some(p) = locked.get(&next).filter(|_| !all.contains(&next)) else { continue };
        if p.source {
            left.extend(p.needs.iter().cloned());
        } else {
            let manifest = crates.join(&next).join("Cargo.toml");
            println!("cargo::rerun-if-changed={}", manifest.display());
            let text = fs::read_to_string(&manifest).unwrap_or_default();
            let needed = text.split_once("[dependencies]").map_or("", |(_, l)| l.split("\n[").next().unwrap_or(""));
            let name = |l: &str| l.split(['.', ' ', '=']).next().unwrap_or("").to_string();
            let named: BTreeSet<String> = needed.lines().map(name).collect();
            left.extend(p.needs.iter().filter(|n| named.contains(n.split(' ').next().unwrap_or(""))).cloned());
        }
        all.insert(next);
    }
    all
}

/// FNV-1a with 128 bits. Nobody makes two texts of ours meet on purpose.
struct Sum(u128);

impl Sum {
    fn new() -> Sum {
        Sum(0x6c62272e07bb014262b821756295c58d)
    }

    fn take(&mut self, bytes: &[u8]) {
        for b in (bytes.len() as u64).to_le_bytes().iter().chain(bytes) {
            self.0 = (self.0 ^ *b as u128).wrapping_mul(0x0000000001000000000000000000013b);
        }
    }

    /// A file, or all below a directory, each with its name.
    fn files(&mut self, at: &Path) {
        println!("cargo::rerun-if-changed={}", at.display());
        if at.is_dir() {
            let mut inside: Vec<PathBuf> = fs::read_dir(at).into_iter().flatten().flatten().map(|e| e.path()).collect();
            inside.sort();
            inside.iter().for_each(|p| self.files(p));
        } else {
            self.take(at.file_name().unwrap_or_default().as_encoded_bytes());
            self.take(&fs::read(at).unwrap_or_else(|e| panic!("{}: {e}", at.display())));
        }
    }

    fn said(&self) -> String {
        format!("{:032x}", self.0)
    }
}
