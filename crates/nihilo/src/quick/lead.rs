//! Whoever leads the joints, in full: the machine as it is, its bodies, cables and buses, with a joint of a few numbers in the place of each board that turns
//! one. So its program is seen from the first line to the last, and answers the scenario itself.

use super::judge::wrong;
use super::listed;
use crate::sim::Sim;
use crate::watch::Set;
use crate::{Context, play};
use nihilo_ir::machine::{Machine, MachineScenario};
use nihilo_ir::{CheckResult, Design, Diag, Diags};
use nihilo_lang::{CompiledMachine, Found, MachineProject, compile, replace_file};
use nihilo_motion::machine::Moving;
use nihilo_motion::watch::{Seen, Sort, StandIn};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub struct Led {
    pub passed: bool,
    pub diags: Diags,
    /// Of each joint of the set how far it was from where the few numbers had it: rad or m, and s.
    pub far: Vec<(f64, f64)>,
    /// What it says to each expectation, by its text.
    pub checks: Vec<CheckResult>,
    pub result: Value,
}

/// The machine whose boards at the joints become others.
pub struct Machinery<'a> {
    pub c: &'a CompiledMachine,
    pub project: &'a MachineProject,
    pub set: &'a Set,
    pub moving: &'a Moving,
}

struct Other<'a> {
    c: &'a CompiledMachine,
    m: &'a Machine,
    project: &'a MachineProject,
    root: &'a Path,
    set: &'a Set,
}

/// Plays `sc` with `leaders` in full. The `Err` says why nobody can.
pub fn lead(of: &Machinery, sc: &MachineScenario, seen: &Seen, leaders: &[usize], ctx: &mut Context) -> Result<Led, Diag> {
    let Machinery { c, project, set, moving } = *of;
    let m = c.machine.as_ref().ok_or_else(|| wrong("there is no machine"))?;
    let root = project.root.as_path();
    let shown = format!("build/judge/{}-led", sc.name);
    let place = root.join(&shown);
    Other { c, m, project, root, set }.write(&place)?;
    let who = listed(leaders, |i| m.units[*i].name.as_str());
    ctx.watch().say(format!("playing {who} in full, with joints of a few numbers"));
    let mut inner = Context { dir: place.clone(), progress: ctx.progress, cancel: ctx.cancel.clone() };
    let first = |d: &Diags| d.0.iter().find(|d| d.is_error()).cloned();
    let sim = Sim::whole(&sc.name).run(&mut inner).map_err(|d| first(&d).unwrap_or_else(|| wrong("it has not been played")))?;
    if ctx.cancelled() {
        return Err(Diag::error("T011", "interrupted"));
    }
    let run = sim.result["runs"].as_array().and_then(|r| r.first()).filter(|_| !sim.refused);
    let Some(run) = run else { return Err(first(&sim.diags).unwrap_or_else(|| wrong("it has not been played"))) };
    let way = place.join(format!("build/sim/{}/motion.csv", sc.name));
    let table = std::fs::read_to_string(&way).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", way.display())))?;
    let full = play::read(m, moving, "motion.csv", &table)?.motion;
    let off = |(j, course): (&nihilo_motion::watch::Member, &nihilo_motion::watch::Course)| {
        let track = &full.links[j.link].angle;
        let each = seen.at.iter().zip(&course.angle).map(|(at, x)| ((full.read_at(track, *at) - x).abs(), *at));
        each.fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a })
    };
    let far: Vec<(f64, f64)> = set.show.joints.iter().zip(&seen.joints).map(off).collect();
    let mut diags = Diags::default();
    for d in sim.diags.0.iter().filter(|d| d.is_error()) {
        // The lines of its source are those of the machine; its words are not.
        let said = d.message.strip_prefix(&format!("{}: ", sc.name)).unwrap_or(&d.message);
        diags.push(Diag { message: format!("{}: {who} in full: {said}", sc.name), span: None, ..d.clone() });
    }
    let checks: Vec<CheckResult> = serde_json::from_value(run["checks"].clone()).unwrap_or_default();
    let result = json!({ "units": leaders.iter().map(|i| &m.units[*i].name).collect::<Vec<_>>(), "passed": run["passed"], "run": shown,
        "apart": set.show.joints.iter().zip(&far).map(|(j, (x, at))| (j.name.clone(), json!({ "most": x, "at": at }))).collect::<BTreeMap<_, _>>() });
    Ok(Led { passed: run["passed"] == true, diags, far, checks, result })
}

impl Other<'_> {
    /// The directory of the device that stands for that of a unit, and how it is told which one it is.
    fn stands_in(&self, k: usize) -> Result<(PathBuf, &StandIn), Diag> {
        let (j, file) = (&self.set.show.joints[k], &self.set.numbers[k]);
        let Some(s) = &j.numbers.stand_in else {
            return Err(wrong(format!("{} names no `stand_in` for the board at {}", file.display(), j.name)));
        };
        Ok((self.root.join(file).parent().unwrap_or(self.root).join(&s.device), s))
    }

    fn write(&self, place: &Path) -> Result<(), Diag> {
        let failed = |at: &Path, e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", at.display()));
        let main = self.root.join("hw/main.nhl");
        let mut text = std::fs::read_to_string(&main).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", main.display())))?;
        // By the name that the manifest has for the device of the real board.
        let mut devices: BTreeMap<String, PathBuf> = BTreeMap::new();
        for (name, dir) in &self.project.manifest.devices {
            devices.insert(name.clone(), self.project.root.join(dir));
        }
        // Those within need no line there; from the other directory they do.
        for place in &self.m.places {
            if let (false, Some(dir)) = (devices.contains_key(place), self.project.device_dir(place)) {
                devices.insert(place.clone(), dir);
            }
        }
        let mut changed: BTreeMap<usize, Design> = BTreeMap::new();
        for (k, j) in self.set.show.joints.iter().enumerate() {
            let Some(drive) = &self.m.joints[self.set.joints[k]].drive else { continue };
            if let Sort::Servo(_) = j.numbers.sort {
                // It hangs on the one that is played.
                continue;
            }
            let (dir, s) = self.stands_in(k)?;
            let unit = &self.m.units[drive.unit];
            if let std::collections::btree_map::Entry::Vacant(e) = changed.entry(unit.design) {
                let real = std::fs::canonicalize(&self.c.devices[unit.design].project.root).ok();
                let named = devices.iter_mut().find(|(_, at)| std::fs::canonicalize(at.as_path()).ok() == real && real.is_some());
                let Some((_, at)) = named else {
                    return Err(wrong(format!(
                        "nihilo.toml has no name for the device of {}, so no other can stand in its place",
                        unit.name
                    )));
                };
                *at = dir.clone();
                e.insert(self.stand_in(&dir, s, k)?);
            }
            let sets: String =
                s.takes.iter().filter_map(|(word, to)| Some(format!("set {}.{to} {}; ", s.part, unit.defines.get(word)?))).collect();
            text = changed_unit(&text, &unit.name, &sets, &changed[&unit.design])
                .ok_or_else(|| wrong(format!("hw/main.nhl has no line `{}: ..` of its own to put another board in", unit.name)))?;
        }
        copy(self.root, place).map_err(|e| failed(place, e))?;
        replace_file(&place.join("hw/main.nhl"), text).map_err(|e| failed(place, e))?;
        let mut manifest = String::from("[machine]\nname = \"led\"\nversion = \"0.0.0\"\n\n[machine.devices]\n");
        for (name, dir) in devices {
            let at = std::fs::canonicalize(&dir).unwrap_or(dir);
            let _ = writeln!(manifest, "{name:?} = {:?}", at.display().to_string());
        }
        replace_file(&place.join("nihilo.toml"), manifest).map_err(|e| failed(place, e))
    }

    /// The device in `dir`, if its part has the numbers that the joint is moved with.
    fn stand_in(&self, dir: &Path, s: &StandIn, k: usize) -> Result<Design, Diag> {
        let file = &self.set.numbers[k];
        let Found::Device(project) = Found::load(dir).map_err(|d| d.0.into_iter().next().unwrap_or_else(|| wrong("it cannot be read")))?
        else {
            return Err(wrong(format!("{} is no device", s.device)));
        };
        let compiled = compile(&project);
        if let Some(d) = compiled.diags.0.iter().find(|d| d.is_error()) {
            return Err(Diag { message: format!("{}: {}", s.device, d.message), span: None, ..d.clone() });
        }
        let d = compiled.design.ok_or_else(|| wrong(format!("{} has no device", s.device)))?;
        let part = d.part_by_path(&s.part).ok_or_else(|| wrong(format!("{} has no part `{}`", s.device, s.part)))?;
        let text = std::fs::read_to_string(self.root.join(file))
            .map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", file.display())))?;
        let told: Value = serde_json::from_str(&text).map_err(|e| wrong(format!("{}: {e}", file.display())))?;
        let params = &d.parts[part].params;
        let mut all = vec![("ratio".to_string(), told["ratio"].as_f64()), ("inertia".to_string(), told["rotor"].as_f64())];
        all.extend(told["numbers"].as_object().into_iter().flatten().map(|(name, v)| (name.clone(), v.as_f64())));
        // The one that its firmware is built with is told to each unit.
        all.retain(|(name, _)| name != "fast");
        for (name, v) in all {
            let there = params.get(&name).map(|q| q.value);
            if there != v {
                let shown = |x: Option<f64>| x.map_or("nothing".to_string(), |x| x.to_string());
                let text = format!("{}/{} has {} for `{name}`, and {} says {}", s.device, s.part, shown(there), file.display(), shown(v));
                return Err(wrong(text));
            }
        }
        Ok(d)
    }
}

/// `text` with the unit `name` as another device: what its firmware was built with goes, `sets` come, and of the parts that its block names those that the
/// other device has not go as well.
fn changed_unit(text: &str, name: &str, sets: &str, other: &Design) -> Option<String> {
    let head = format!("{name}:");
    let mut at = 0;
    let line = text.split_inclusive('\n').find_map(|line| {
        let here = at;
        at += line.len();
        line.trim_start().starts_with(&head).then(|| here + line.len() - line.trim_start().len())
    })?;
    let from = line + head.len();
    let rest = &text[from..];
    let device = from + rest.len() - rest.trim_start().len();
    let ends = device + text[device..].find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))?;
    let mut behind = &text[ends..];
    if let Some(args) = behind.strip_prefix('(') {
        behind = &args[args.find(')')? + 1..];
    }
    let mut out = format!("{} {{ {sets}", &text[..ends]);
    let Some(block) = behind.trim_start_matches(' ').strip_prefix('{') else {
        out += "}";
        return Some(out + behind);
    };
    let close = block.find('}')?;
    for (i, line) in block[..close].split('\n').enumerate() {
        out += if i > 0 { "\n" } else { "" };
        let kept = |s: &&str| -> bool {
            let part = |w: &str| other.part_by_path(w.split('.').next().unwrap_or(w)).is_some();
            let mut words = s.split_whitespace();
            match (words.next(), words.next()) {
                (Some("set"), Some(what)) => part(what),
                _ => true,
            }
        };
        let statements = line.split(';').filter(kept).filter_map(|s| {
            let mut words = s.split_whitespace();
            let Some(word @ ("without" | "with")) = words.next() else { return Some(s.to_string()) };
            let there: Vec<&str> = words.filter(|w| other.part_by_path(w).is_some()).collect();
            (!there.is_empty()).then(|| format!(" {word} {}", there.join(" ")))
        });
        out += &statements.collect::<Vec<_>>().join(";");
    }
    Some(out + &block[close..])
}

/// All files of a machine but its build and the devices within, which are named by where they are.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (at, name) = (e.path(), e.file_name());
        if at.is_dir() {
            if name != "build" && !name.to_string_lossy().starts_with('.') && !at.join("nihilo.toml").is_file() {
                copy(&at, &to.join(name))?;
            }
        } else if name != "nihilo.lock" {
            replace_file(&to.join(name), std::fs::read(&at)?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_becomes_another_device() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24/numbers");
        let Ok(Found::Device(mut project)) = Found::load(&dir) else { panic!("it is a device") };
        project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry"));
        let other = compile(&project).design.unwrap();
        let text = "machine A {\n    j1: Joint(NUMBER: 1, FAST: 2.15) { on base at 0mm 0mm 20mm; mass 40g; without source plug; set end.number 15; set relay.stuck 1 }\n    j2: Joint(NUMBER: 2)\n}\n";
        let one = changed_unit(text, "j1", "set m.node 1; ", &other).unwrap();
        assert_eq!(
            one,
            "machine A {\n    j1: Joint { set m.node 1;  on base at 0mm 0mm 20mm; mass 40g; set end.number 15}\n    j2: Joint(NUMBER: 2)\n}\n"
        );
        let two = changed_unit(&one, "j2", "set m.node 2; ", &other).unwrap();
        assert!(two.ends_with("    j2: Joint { set m.node 2; }\n}\n"), "{two}");
        assert_eq!(changed_unit(text, "j3", "", &other), None);
    }
}
