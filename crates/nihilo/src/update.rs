//! `nihilo update`: takes the packages that come with this program into `nihilo.lock`, and says what is different. Nothing else does:
//! a device was judged with the packages that the file names.

use crate::check::save_lock;
use crate::diff::hashes;
use crate::{Context, Done, Outcome};
use nihilo_ir::{Diag, Diags};
use nihilo_lang::{Compiled, Found, LOCK_FILE, Lock, MachineProject, Project, compile, compile_machine};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Update {
    /// Only list what is different, and write nothing
    #[arg(long)]
    #[serde(default)]
    show: bool,
}

impl Update {
    pub fn run(&self, ctx: &mut Context) -> Done {
        match Found::load(&ctx.dir)? {
            Found::Device(p) => {
                let p = Project { any_package: true, ..*p };
                let c = compile(&p);
                let one = Renewed::of(p, c);
                let (text, result) = one.write(self.show, "")?;
                Ok(Outcome { refused: one.diags.has_errors(), diags: one.diags, sources: one.sources, text, result, ..Outcome::default() })
            }
            Found::Machine(m) => {
                let c = compile_machine(&MachineProject { any_package: true, ..m });
                let (mut all, mut text) = (serde_json::Map::new(), String::new());
                // Such as of a device that cannot be read. What is wrong with the machine itself keeps no lock file from being written.
                let mut out = Outcome { diags: Diags(c.diags.0.into_iter().filter(Diag::is_error).collect()), ..Outcome::default() };
                out.sources = c.sources;
                let devices: Vec<(String, Renewed)> =
                    c.devices.into_iter().map(|u| (u.place, Renewed::of(u.project, u.compiled))).collect();
                if devices.is_empty() {
                    return Ok(Outcome { refused: out.diags.has_errors(), text: "no device here has packages\n".into(), ..out });
                }
                // All or none: the machine was judged with all of them.
                let broken = devices.iter().any(|(_, d)| d.diags.has_errors());
                for (place, one) in devices {
                    let (said, result) = one.write(self.show || broken, &format!("{place}/"))?;
                    text += &said;
                    all.insert(place.clone(), result);
                    out.sources.extend(one.sources.into_iter().map(|(file, t)| (format!("{place}/{file}"), t)));
                    out.diags.extend(Diags(one.diags.0.into_iter().map(|d| within(d, &place)).collect()));
                }
                Ok(Outcome { refused: broken, text, result: json!({ "devices": all }), ..out })
            }
        }
    }
}

fn within(mut d: Diag, place: &str) -> Diag {
    if let Some(s) = &mut d.span {
        s.file = format!("{place}/{}", s.file);
    }
    d
}

/// A device with the packages that there are.
struct Renewed {
    project: Project,
    lock: Lock,
    /// The errors of its source with these packages.
    diags: Diags,
    sources: BTreeMap<String, String>,
}

impl Renewed {
    fn of(project: Project, mut c: Compiled) -> Renewed {
        c.diags.0.retain(Diag::is_error);
        Renewed { project, lock: c.lock, diags: c.diags, sources: c.sources }
    }

    /// Writes the lock file, if the device compiles and `only_show` does not hold, and says what is different.
    fn write(&self, only_show: bool, place: &str) -> Result<(String, Value), Diags> {
        let (was, is) = (&self.project.lock, &self.lock);
        let broken = self.diags.has_errors();
        let changes = hashes(&was.packages, &is.packages);
        // Without a design there are no pins to compare.
        let moved = |(name, old): (&String, &Vec<String>)| {
            let new = is.pins.get(name)?;
            (new != old).then(|| format!("{name}: pin {} -> {}", old.join("+"), new.join("+")))
        };
        let pins: Vec<String> = if broken { Vec::new() } else { was.pins.iter().filter_map(moved).collect() };
        let file = format!("{place}{LOCK_FILE}");
        let same = was == is;
        let writes = !only_show && !broken && !same;
        let mut text = String::new();
        if same {
            let _ = writeln!(text, "{file} names the packages that there are: nothing to do");
        } else {
            let n = changes.len();
            let _ = writeln!(
                text,
                "{file}: {n} package{} of it {} different",
                if n == 1 { "" } else { "s" },
                if n == 1 { "is" } else { "are" }
            );
            changes.iter().chain(&pins).for_each(|c| _ = writeln!(text, "  {c}"));
            let end = if broken {
                "nothing is written, for the device does not compile with them"
            } else if writes {
                "written. What was found with the packages of before does not hold for these: run check, sim, redteam and fab again"
            } else {
                "nothing is written; `nihilo update` takes them"
            };
            let _ = writeln!(text, "{end}");
        }
        if writes {
            save_lock(&Project { lock: is.clone(), ..self.project.clone() })?;
        }
        Ok((text, json!({ "packages": changes, "pins": pins, "written": writes })))
    }
}
