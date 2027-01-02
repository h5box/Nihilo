//! Physical packages: directories with a `package.nhl` and whatever files it
//! refers to (models, drivers, catalogs). The standard registry is compiled
//! into the binary; a project may add its own under `packages/`.

use crate::prices::{PRICES_FILE, Prices};
use nihilo_ir::{Diag, Diags};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
    /// What the parts cost whose package does not say it.
    pub prices: Arc<Prices>,
    /// What could not be read. A package without one of its files would fail for a reason
    /// that nobody sees.
    pub problems: Diags,
}

impl Registry {
    /// The packages that ship with Nihilo. Setting `NIHILO_REGISTRY` to a
    /// directory replaces them, for people working on the registry itself.
    pub fn standard() -> Registry {
        let mut r = Registry::default();
        if let Some(dir) = std::env::var_os("NIHILO_REGISTRY") {
            let dir = PathBuf::from(dir);
            r.add_dir(&dir);
            if !dir.is_dir() {
                r.problems.push(Diag::error("T001", format!("NIHILO_REGISTRY: {} is no directory", dir.display())));
            }
            return r;
        }
        for (path, data) in embedded::FILES {
            if *path == PRICES_FILE {
                r.take_prices(path, data);
            }
            r.add_file(&embedded_package_of(path), path, Cow::Borrowed(data));
        }
        r
    }

    fn take_prices(&mut self, file: &str, data: &[u8]) {
        match std::str::from_utf8(data) {
            Ok(text) => Arc::make_mut(&mut self.prices).read(file, text, &mut self.problems),
            Err(_) => self.problems.push(Diag::error("E023", format!("{file} is not UTF-8 text"))),
        }
    }

    /// Adds every package below `dir` and the prices beside them; a package with a known path replaces the
    /// earlier one.
    pub fn add_dir(&mut self, dir: &Path) {
        let mut files = Vec::new();
        let unread = |path: &Path, why: &dyn Display| {
            let shown = dir.parent().and_then(|above| path.strip_prefix(above).ok()).unwrap_or(path);
            Diag::error("T001", format!("cannot read {}: {why}", shown.display()))
        };
        // A project need not have packages of its own.
        if dir.exists() {
            walk(dir, &mut Vec::new(), &mut files, &mut |path, e| self.problems.push(unread(path, &e)));
        }
        let prices = dir.join(PRICES_FILE);
        if files.contains(&prices) {
            match read_file(&prices) {
                Ok(data) => self.take_prices(&format!("{}/{PRICES_FILE}", dir.file_name().unwrap_or_default().to_string_lossy()), &data),
                Err(e) => self.problems.push(unread(&prices, &e)),
            }
        }
        let roots: Vec<PathBuf> = files
            .iter()
            .filter(|f| f.file_name().is_some_and(|n| n == "package.nhl"))
            .filter_map(|f| f.parent().map(Path::to_path_buf))
            .collect();
        // Every file belongs to the nearest package above it, as in the standard registry.
        let mut own: BTreeMap<&Path, Vec<&PathBuf>> = roots.iter().map(|r| (r.as_path(), Vec::new())).collect();
        for f in &files {
            if let Some(root) = f.ancestors().skip(1).find(|a| own.contains_key(a)) {
                own.entry(root).or_default().push(f);
            }
        }
        for root in &roots {
            let Some(path) = relative(root, dir) else {
                self.problems.push(unread(root, &NOT_TEXT));
                continue;
            };
            if path.is_empty() {
                let base = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let text = format!("{base}/package.nhl is in no package: its name is that of the directories below {base}");
                let help =
                    format!("move it to a directory of its own, such as {base}/sensor/my-light/package.nhl for `use sensor/my-light`");
                self.problems.push(Diag::error("E010", text).help(help));
                continue;
            }
            let mut pkg = Package { path: path.clone(), files: BTreeMap::new() };
            for &f in &own[root.as_path()] {
                match (relative(f, root), read_file(f)) {
                    (Some(rel), Ok(data)) => _ = pkg.files.insert(rel, Cow::Owned(data)),
                    (None, _) => self.problems.push(unread(f, &NOT_TEXT)),
                    (_, Err(e)) => self.problems.push(unread(f, &e)),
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
    /// What a text of this package includes from packages: how it says so, the package that has it, and its name there.
    pub fn included<'a, 't>(&'a self, package: &Package, text: &'t str) -> Vec<(&'t str, &'a Package, &'t str)> {
        let said = |line: &'t str| line.trim_start().strip_prefix("#include").and_then(|l| l.split('"').nth(1));
        let found = |name: &'t str| self.file(&package.path, name).map(|(of, short)| (name, of, short));
        nihilo_ir::lines(text).filter_map(said).filter_map(found).collect()
    }
    /// A file and what it includes in turn, of its package by the name there and of
    /// others by the full one: `#include "model/regmap/regmap.h"`. What is nowhere is left out.
    pub fn with_includes<'a>(&'a self, package: &'a Package, file: &str) -> Vec<(&'a Package, String)> {
        let mut files = vec![(package, file.to_string())];
        let mut at = 0;
        while let Some((of, file)) = files.get(at).cloned() {
            at += 1;
            for (_, of, name) in self.included(of, of.text(&file).unwrap_or_default()) {
                if !files.iter().any(|(p, f)| p.path == of.path && f == name) {
                    files.push((of, name.to_string()));
                }
            }
        }
        files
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

/// Directory of a package with the device that tests it.
pub const TESTS: &str = "test";

const NOT_TEXT: &str = "its name is no text in UTF-8";

/// `above` has the real paths of the directories that lead to this one: a link back to
/// one of them would go round for ever.
fn walk(dir: &Path, above: &mut Vec<PathBuf>, out: &mut Vec<PathBuf>, unread: &mut dyn FnMut(&Path, std::io::Error)) {
    let real = match dir.canonicalize() {
        Ok(real) => real,
        Err(e) => return unread(dir, e),
    };
    if above.iter().any(|a| a.starts_with(&real)) {
        return;
    }
    let entries = std::fs::read_dir(dir).and_then(|all| all.map(|e| Ok(e?.path())).collect::<std::io::Result<Vec<PathBuf>>>());
    let mut paths = match entries {
        Ok(paths) => paths,
        Err(e) => return unread(dir, e),
    };
    paths.sort();
    above.push(real);
    for p in paths {
        // Beside a package lies the device that tests it. It changes nothing for whoever uses
        // the package, so it is neither embedded nor part of the hash in the lock file.
        let tests = p.file_name().is_some_and(|n| n == TESTS) && dir.join("package.nhl").is_file();
        if tests || p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
            continue;
        }
        if p.is_dir() { walk(&p, above, out, unread) } else { out.push(p) }
    }
    above.pop();
}

/// Reads a file, but nothing else that has a path: a pipe or a device may keep everybody
/// waiting, or never end.
pub fn read_file(path: &Path) -> std::io::Result<Vec<u8>> {
    let about = std::fs::metadata(path)?;
    // What is wrong with a directory the system says itself.
    if !about.is_file() && !about.is_dir() {
        return Err(std::io::Error::other("it is not a file"));
    }
    std::fs::read(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_belongs_to_the_nearest_package() {
        let dir = std::env::temp_dir().join(format!("nihilo-registry-{}", std::process::id()));
        for file in [
            "a/package.nhl",
            "a/models/x.c",
            "a/b/package.nhl",
            "a/b/y.c",
            "a/test/main.nhl",
            "a/test/packages/c/package.nhl",
            "test/d/package.nhl",
            "loose.txt",
        ] {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap();
        }
        let mut r = Registry::default();
        r.add_dir(&dir);
        let files = |p: &str| r.get(p).unwrap().files.keys().cloned().collect::<Vec<_>>();
        assert_eq!(r.paths().collect::<Vec<_>>(), ["a", "a/b", "test/d"], "the device in a/test is no part of a");
        assert!(r.problems.0.is_empty(), "{:?}", r.problems);
        assert_eq!((files("a"), files("a/b")), (vec!["models/x.c".into(), "package.nhl".into()], vec!["package.nhl".into(), "y.c".into()]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_that_go_round() {
        let dir = std::env::temp_dir().join(format!("nihilo-links-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("packages/a")).unwrap();
        std::fs::create_dir_all(dir.join("shared")).unwrap();
        std::fs::write(dir.join("packages/a/package.nhl"), "a").unwrap();
        std::fs::write(dir.join("shared/package.nhl"), "b").unwrap();
        for (to, name) in [(".", "x"), (".", "y"), ("..", "a/up"), ("/", "all"), ("../shared", "b")] {
            std::os::unix::fs::symlink(to, dir.join("packages").join(name)).unwrap();
        }
        let mut r = Registry::default();
        r.add_dir(&dir.join("packages"));
        assert_eq!(r.paths().collect::<Vec<_>>(), ["a", "b"]);
        assert!(read_file(Path::new("/dev/zero")).unwrap_err().to_string().contains("not a file"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_cannot_be_read_is_told() {
        let dir = std::env::temp_dir().join(format!("nihilo-unread-{}", std::process::id())).join("packages");
        let mut none = Registry::default();
        none.add_dir(&dir);
        assert!(none.problems.0.is_empty(), "a project without packages");
        std::fs::create_dir_all(dir.join("a")).unwrap();
        for file in ["package.nhl", "a/package.nhl"] {
            std::fs::write(dir.join(file), "").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink("nowhere", dir.join("a/model.c")).unwrap();
        let mut r = Registry::default();
        r.add_dir(&dir);
        let mut said: Vec<&str> = r.problems.0.iter().map(|d| &d.message[..]).collect();
        #[cfg(unix)]
        assert!(said.remove(0).starts_with("cannot read packages/a/model.c: "), "{said:?}");
        assert!(said.remove(0).starts_with("packages/package.nhl is in no package"), "{said:?}");
        assert_eq!((said, r.paths().collect::<Vec<_>>()), (vec![], vec!["a"]));
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}
