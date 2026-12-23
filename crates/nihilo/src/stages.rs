//! What many commands begin with: a device without errors.

use crate::check::{checked, save_lock};
use crate::package::{Source, sha256};
use crate::{Context, Outcome};
use nihilo_fab::LayoutOptions;
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lang::{Project, closest};
use nihilo_native::{Firmware, Image, build_firmware, build_with};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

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
    // What updates the lock file is said, all other notes are for `check`.
    diags.0.retain(|x| x.severity > Severity::Note || x.code == "E012");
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

    /// Files that say something else by now than what this device was compiled from.
    pub fn outdated<'a>(&self, now: &'a Source) -> Vec<&'a str> {
        // The compiler names the files of a package without the directory `packages`.
        let read = |file: &str| self.sources.get(file.strip_prefix("packages/").unwrap_or(file));
        let differs = |file: &str, hash: &str| read(file).is_some_and(|text| sha256(text.as_bytes()) != hash);
        now.iter().filter(|(file, hash)| differs(file, hash)).map(|(file, _)| file.as_str()).collect()
    }
}

/// Firmware and simulator. What the compiler warns of goes to `found`.
pub fn built(s: &Sound, found: &mut Diags) -> Result<(Option<Firmware>, Image), Diags> {
    let firmware = build_firmware(&s.project, &s.design)?;
    if let Some(f) = &firmware {
        found.extend(f.warnings.clone());
    }
    let image = build_with(&s.project, &s.design, firmware.as_ref())?;
    Ok((firmware, image))
}

/// The layout of the device; from the cache when nothing it depends on changed.
pub fn laid_out(s: &Sound, o: &LayoutOptions, w: &mut Watch) -> Result<Layout, Diags> {
    let key = layout_key(&s.design, o);
    let file = s.project.build_dir().join("cache/layout").join(format!("{key}.json"));
    let kept = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(l) = kept {
        return Ok(l);
    }
    w.say("placing and routing the board");
    let l = nihilo_fab::layout(&s.design, o)?;
    // A cache that cannot be written costs time, nothing else.
    if let Some(dir) = file.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let _ = std::fs::write(&file, serde_json::to_vec(&l).unwrap_or_default());
    }
    Ok(l)
}

/// Hash over everything a layout can depend on: the design without what only
/// other stages read, the options, and this very program.
fn layout_key(d: &Design, o: &LayoutOptions) -> String {
    let mut d = d.clone();
    d.scenarios.clear();
    d.notes.clear();
    d.search = SearchSpace::default();
    d.firmware = FirmwareSpec::default();
    d.limits = Limits::default();
    d.defs.iter_mut().for_each(|x| x.span = None);
    d.nets.iter_mut().for_each(|x| x.origin = None);
    d.parts.iter_mut().for_each(|x| x.origin = None);
    let program = std::env::current_exe().and_then(std::fs::metadata).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&d).expect("a design can be written as JSON"));
    hash.update(format!("{o:?} {program:?}"));
    hex(&hash.finalize())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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

/// Commands that replace a directory take turns: the MCP server runs them side by
/// side.
pub fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes generated files below `dir`, which is emptied first so that nothing
/// old is taken for new. Returns their paths relative to the project.
pub fn write_all(project: &Project, dir: &str, files: &[(String, Vec<u8>)]) -> Result<Vec<PathBuf>, Diags> {
    let _turn = turn();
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

    /// The first `fab` works with the layout it made, the next one with what the cache
    /// kept of it.
    #[test]
    fn a_kept_layout_is_the_same() {
        let at = |x_mm| Placement { part: 0, x_mm, y_mm: 7.8999999999999995, rot_deg: 0.0, layer: Layer::Top };
        let l = Layout { placements: [27.099999999999998, 13.299999999999999, 19.099999999999998].map(at).to_vec(), ..Layout::default() };
        let kept: Layout = serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert_eq!(kept.placements, l.placements);
    }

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
