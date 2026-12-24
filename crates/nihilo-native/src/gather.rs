//! The packages of all devices of a machine in one registry.

use crate::cc::hash;
use nihilo_ir::PartDef;
use nihilo_lang::{Package, Project, Registry};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Two devices may have packages of one name that differ, or that differ in what they include. The
/// second one then gets another name, and what includes it says so.
pub struct Gathered<'a> {
    projects: &'a [&'a Project],
    /// Where each device lies: unlike the names of all the others.
    places: &'a [String],
    pub registry: Registry,
    /// Of each package under its own name: itself and all that it includes.
    contents: BTreeMap<String, String>,
    names: BTreeMap<(usize, String), String>,
}

impl<'a> Gathered<'a> {
    pub fn new(projects: &'a [&'a Project], places: &'a [String]) -> Gathered<'a> {
        Gathered { projects, places, registry: Registry::default(), contents: BTreeMap::new(), names: BTreeMap::new() }
    }

    /// A type of part of this device, with its package and its model under the names they have here.
    pub fn def(&mut self, design: usize, def: &PartDef) -> PartDef {
        let mut out = PartDef { package: self.package(design, &def.package), ..def.clone() };
        // Its model may lie in another package.
        if let Some(b) = &mut out.behavior
            && let Some((of, file)) = self.projects[design].registry.file(&def.package, &b.file)
            && of.path != def.package
        {
            b.file = format!("{}/{file}", self.package(design, &of.path));
        }
        out
    }

    fn package(&mut self, design: usize, path: &str) -> String {
        let all = &self.projects[design].registry;
        // What no package has is looked for when it is needed.
        let Some(own) = all.get(path) else { return path.into() };
        let key = (design, path.to_string());
        if let Some(name) = self.names.get(&key) {
            return name.clone();
        }
        let contents = contents(all, own);
        let same = self.contents.entry(path.to_string()).or_insert_with(|| contents.clone()) == &contents;
        let name = if same { path.to_string() } else { format!("{}/{path}", self.places[design]) };
        // Before what it includes, for that may include it in turn.
        self.names.insert(key, name.clone());
        let mut copy = Package { path: name.clone(), files: own.files.clone() };
        for file in own.files.keys() {
            let Some(text) = own.text(file) else { continue };
            let mut renamed = text.to_string();
            for (said, of, short) in all.included(own, text) {
                let there = self.package(design, &of.path);
                if there != of.path {
                    let new = if of.path == path { short.to_string() } else { format!("{there}/{short}") };
                    renamed = renamed.replace(&format!("\"{said}\""), &format!("\"{new}\""));
                }
            }
            if renamed != text {
                copy.files.insert(file.clone(), Cow::Owned(renamed.into_bytes()));
            }
        }
        self.registry.insert(copy);
        name
    }
}

/// A hash over a package and everything it includes in turn.
fn contents(all: &Registry, package: &Package) -> String {
    let mut found = vec![package];
    let mut at = 0;
    while let Some(p) = found.get(at).copied() {
        at += 1;
        for text in p.files.keys().filter_map(|f| p.text(f)) {
            for (_, of, _) in all.included(p, text) {
                if !found.iter().any(|f| f.path == of.path) {
                    found.push(of);
                }
            }
        }
    }
    let all: Vec<String> = found.iter().flat_map(|p| [p.path.clone(), p.sha256()]).collect();
    hash(all.iter().map(String::as_bytes))
}
