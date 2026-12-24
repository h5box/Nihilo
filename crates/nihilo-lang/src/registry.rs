//! Physical packages: directories with a `package.nhl` and whatever files it
//! refers to (models, drivers, catalogs). The standard registry is compiled
//! into the binary; a project may add its own under `packages/`.

use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/registry.rs"));
}

#[derive(Clone, Debug)]
pub struct Package {
    /// `sensor/sht40`
    pub path: String,
    pub files: BTreeMap<String, Cow<'static, [u8]>>,
}

impl Package {
    pub fn text(&self, file: &str) -> Option<&str> {
        std::str::from_utf8(self.files.get(file)?).ok()
    }
    /// Hash over names and contents, recorded in the lock file.
    pub fn sha256(&self) -> String {
        let mut h = Sha256::new();
        for (name, data) in &self.files {
            h.update((name.len() as u64).to_le_bytes());
            h.update(name);
            h.update((data.len() as u64).to_le_bytes());
            h.update(data);
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Registry {
    packages: BTreeMap<String, Package>,
}

impl Registry {
    /// The packages that ship with Nihilo. Setting `NIHILO_REGISTRY` to a
    /// directory replaces them, for people working on the registry itself.
    pub fn standard() -> Registry {
        let mut r = Registry::default();
        if let Some(dir) = std::env::var_os("NIHILO_REGISTRY") {
            r.add_dir(&PathBuf::from(dir));
            return r;
        }
        for (path, data) in embedded::FILES {
            r.add_file(&embedded_package_of(path), path, Cow::Borrowed(data));
        }
        r
    }

    /// Adds every package below `dir`; a package with a known path replaces the
    /// earlier one.
    pub fn add_dir(&mut self, dir: &Path) {
        let mut files = Vec::new();
        walk(dir, &mut files);
        let roots: Vec<PathBuf> = files
            .iter()
            .filter(|f| f.file_name().is_some_and(|n| n == "package.nhl"))
            .filter_map(|f| f.parent().map(Path::to_path_buf))
            .collect();
        for root in &roots {
            let Some(path) = relative(root, dir) else { continue };
            let mut pkg = Package { path: path.clone(), files: BTreeMap::new() };
            // The nearest package above a file, as in the standard registry.
            let own = |f: &&PathBuf| f.ancestors().skip(1).find(|a| roots.iter().any(|r| r == a)) == Some(root.as_path());
            for f in files.iter().filter(own) {
                if let (Some(rel), Ok(data)) = (relative(f, root), std::fs::read(f)) {
                    pkg.files.insert(rel, Cow::Owned(data));
                }
            }
            self.insert(pkg);
        }
    }

    pub fn insert(&mut self, p: Package) {
        self.packages.insert(p.path.clone(), p);
    }

    fn add_file(&mut self, package: &str, full: &str, data: Cow<'static, [u8]>) {
        if package.is_empty() {
            return;
        }
        let pkg = self.packages.entry(package.to_string()).or_insert_with(|| Package { path: package.to_string(), files: BTreeMap::new() });
        pkg.files.insert(full[package.len() + 1..].to_string(), data);
    }

    pub fn get(&self, path: &str) -> Option<&Package> {
        self.packages.get(path)
    }
    /// A file as a package names it: its own, or `switch/ts1187a/button.c` of another one.
    /// With the package that has it, and its name there.
    pub fn file<'a, 'n>(&'a self, package: &str, name: &'n str) -> Option<(&'a Package, &'n str)> {
        let has = |path: &str, name: &'n str| self.get(path).filter(|p| p.files.contains_key(name)).map(|p| (p, name));
        // The nearest package above a file, as everywhere.
        has(package, name).or_else(|| name.rmatch_indices('/').find_map(|(i, _)| has(&name[..i], &name[i + 1..])))
    }
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.packages.keys().map(String::as_str)
    }
}

/// The package a registry file belongs to: its nearest ancestor holding a
/// `package.nhl`.
fn embedded_package_of(file: &str) -> String {
    let mut dir = file;
    while let Some((parent, _)) = dir.rsplit_once('/') {
        let manifest = format!("{parent}/package.nhl");
        if embedded::FILES.binary_search_by(|(p, _)| (*p).cmp(manifest.as_str())).is_ok() {
            return parent.to_string();
        }
        dir = parent;
    }
    String::new()
}

fn relative(path: &Path, base: &Path) -> Option<String> {
    let rel = path.strip_prefix(base).ok()?;
    let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    Some(parts?.join("/"))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
            continue;
        }
        if p.is_dir() { walk(&p, out) } else { out.push(p) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_belongs_to_the_nearest_package() {
        let dir = std::env::temp_dir().join(format!("nihilo-registry-{}", std::process::id()));
        for file in ["a/package.nhl", "a/models/x.c", "a/b/package.nhl", "a/b/y.c", "loose.txt"] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap();
        }
        let mut r = Registry::default();
        r.add_dir(&dir);
        let files = |p: &str| r.get(p).unwrap().files.keys().cloned().collect::<Vec<_>>();
        assert_eq!(r.paths().collect::<Vec<_>>(), ["a", "a/b"]);
        assert_eq!((files("a"), files("a/b")), (vec!["models/x.c".into(), "package.nhl".into()], vec!["package.nhl".into(), "y.c".into()]));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
