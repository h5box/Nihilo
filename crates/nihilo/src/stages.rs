//! What many commands begin with: a device without errors.

use crate::check::{checked, save_lock};
use crate::{Context, Outcome};
use nihilo_ir::*;
use nihilo_lang::{Project, closest};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A device that `check` has nothing against.
pub struct Sound {
    pub project: Project,
    pub design: Design,
    /// Warnings.
    pub diags: Diags,
    sources: BTreeMap<String, String>,
}

/// Compiles, checks and brings the lock file up to date. The inner `Err` is what
/// a command answers when the device has errors.
pub fn sound(ctx: &Context) -> Result<Result<Sound, Outcome>, Diags> {
    let mut project = ctx.project()?;
    let (compiled, found) = checked(&project);
    let (mut diags, sources) = (compiled.diags, compiled.sources);
    diags.extend(found);
    diags.0.retain(|x| x.severity > Severity::Note);
    let design = match compiled.design {
        Some(d) if !diags.has_errors() => d,
        _ => return Ok(Err(Outcome { diags, sources, text: "nothing is built from a device with errors\n".into(), ..Outcome::default() })),
    };
    if project.lock != compiled.lock {
        project.lock = compiled.lock;
        save_lock(&project)?;
    }
    Ok(Ok(Sound { project, design, diags, sources }))
}

impl Sound {
    /// Everything found, with the lines of source it points to.
    pub fn outcome(self, found: Diags) -> Outcome {
        let Sound { project, mut diags, mut sources, .. } = self;
        diags.extend(found);
        for file in diags.0.iter().filter_map(|d| d.span.as_ref()).map(|s| &s.file) {
            if !sources.contains_key(file)
                && let Ok(text) = std::fs::read_to_string(project.root.join(file))
            {
                sources.insert(file.clone(), text);
            }
        }
        Outcome { diags, sources, ..Outcome::default() }
    }
}

/// Finds things by name, complaining about all that do not exist.
pub fn by_name(what: &str, wanted: &[String], there: &[&str]) -> Result<Vec<usize>, Diags> {
    let mut diags = Diags::default();
    let mut found = Vec::new();
    for w in wanted {
        match there.iter().position(|t| t == w) {
            Some(i) if found.contains(&i) => {}
            Some(i) => found.push(i),
            None => {
                let d = Diag::error("E040", format!("the device has no {what} `{w}`"));
                diags.push(match closest(w, there.iter().copied()) {
                    Some(c) => d.help(format!("did you mean `{c}`?")),
                    None if there.len() < 40 => d.help(format!("it has {}", there.join(", "))),
                    None => d,
                });
            }
        }
    }
    if diags.0.is_empty() { Ok(found) } else { Err(diags) }
}

/// Writes generated files below `dir`, which is emptied first so that nothing
/// old is taken for new. Returns their paths relative to the project.
pub fn write_all(project: &Project, dir: &str, files: &[(String, Vec<u8>)]) -> Result<Vec<PathBuf>, Diags> {
    let root = project.build_dir().join(dir);
    let failed = |path: &Path, e: std::io::Error| Diags::from(Diag::error("T001", format!("cannot write {}: {e}", path.display())));
    if root.exists() {
        std::fs::remove_dir_all(&root).map_err(|e| failed(&root, e))?;
    }
    let mut out = Vec::new();
    for (name, bytes) in files {
        let path = root.join(name);
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
        made.map_err(|e| failed(&path, e))?;
        out.push(path.strip_prefix(&project.root).unwrap_or(&path).to_path_buf());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let there = ["V3V3", "GND", "bus.sda"];
        let ask = |names: &[&str]| by_name("net", &names.iter().map(|n| n.to_string()).collect::<Vec<_>>(), &there);
        assert_eq!(ask(&["bus.sda", "V3V3", "bus.sda"]).unwrap(), [2, 0]);
        let wrong = ask(&["V3V", "x", "GND"]).unwrap_err();
        let help: Vec<_> = wrong.0.iter().map(|d| d.help.clone().unwrap()).collect();
        assert_eq!(help, ["did you mean `V3V3`?", "it has V3V3, GND, bus.sda"]);
    }
}
