//! `nihilo faults`

use crate::check::{checked, checked_machine};
use crate::stages::{torn_left_out, write_all};
use crate::{Context, Done, Outcome, verdict};
use nihilo_ir::*;
use nihilo_lab::faults::list::{self, Case, Fault};
use nihilo_lab::faults::{self, FaultsOptions, FaultsReport, ROUNDS};
use nihilo_lab::kept::Kept;
use nihilo_lang::{Found, MachineProject};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Faults {
    /// Only these: faults such as `q always-on`, or parts, which means all of theirs; in a machine with the unit before the part, `tip1/q`,
    /// or a unit, which means all of its board
    #[serde(default)]
    faults: Vec<String>,
    /// Name them and play none
    #[arg(long)]
    #[serde(default)]
    list: bool,
    /// Stop after the first moment (1), all moments (2) or second faults (3); what is excluded comes last
    #[arg(long, default_value_t = ROUNDS as u8, value_parser = clap::value_parser!(u8).range(1..=ROUNDS as i64))]
    #[serde(default = "rounds")]
    #[schemars(range(min = 1, max = ROUNDS))]
    rounds: u8,
}

fn rounds() -> u8 {
    ROUNDS as u8
}

impl Faults {
    pub fn run(&self, ctx: &mut Context) -> Done {
        if let Found::Machine(m) = Found::load(&ctx.dir)? {
            return self.machine(&m, ctx);
        }
        let (compiled, found) = checked(&ctx.project()?);
        let (mut diags, sources) = (compiled.diags, compiled.sources);
        diags.extend(found);
        diags.0.retain(|x| x.severity > Severity::Note);
        let d = match compiled.design {
            Some(d) if !diags.has_errors() => d,
            _ => return Ok(Outcome { diags, sources, text: "a device with errors has too many faults\n".into(), ..Outcome::default() }),
        };
        let all = list::faults(&d);
        let none = Safety::default();
        let excluded = match list::excluded(d.safety.as_ref().unwrap_or(&none), &d, &all) {
            Ok(x) => x,
            Err(e) => {
                diags.extend(e);
                return Ok(Outcome { diags, sources, ..Outcome::default() });
            }
        };
        let mut wanted = Vec::new();
        for name in &self.faults {
            wanted.extend(list::named(&d, &all, name).map_err(|e| Diags(vec![e]))?);
        }
        let cases = list::cases(&d, &all);
        let shown = |c: &&Case| wanted.is_empty() || c.faults.iter().any(|f| wanted.contains(f));
        if !self.list {
            return self.play(ctx, &d, diags, sources, &cases, &wanted);
        }
        let mut text = String::new();
        for c in cases.iter().filter(shown) {
            line(&all, c, &excluded, &mut text);
        }
        let parts = d.parts.iter().enumerate().filter(|(i, _)| all.iter().any(|f| f.part == *i)).count();
        let _ = writeln!(text, "\n{} single faults of {parts} parts make {} different circuits", all.len(), cases.len());
        let faults: Vec<Value> =
            cases.iter().filter(shown).flat_map(|c| c.faults.iter().map(|f| entry(&d, &all, c, *f, &excluded))).collect();
        let result = json!({ "faults": faults, "circuits": cases.len(), "parts": parts });
        Ok(Outcome { diags, sources, text, result, ..Outcome::default() })
    }
}

impl Faults {
    /// Of each board once, however many units are such a board: what breaks on it was never another unit's.
    fn machine(&self, project: &MachineProject, ctx: &mut Context) -> Done {
        let (c, mut diags) = checked_machine(project, false, ctx.progress)?;
        diags.0.retain(|x| x.severity > Severity::Note);
        let mut out = Outcome { diags, sources: c.sources.clone(), ..Outcome::default() };
        let Some(m) = c.machine.as_ref().filter(|_| !out.diags.has_errors()) else {
            out.text = "a machine with errors has too many faults\n".into();
            return Ok(out);
        };
        let mut asked = verdict::asked(m, &self.faults).map_err(|name| verdict::no_unit(m, &name, "q always-on"))?;
        // Whoever asks for none by name hears which of them say nothing of their safety, and the faults of the others.
        let silent = |design: &usize| m.designs[*design].safety.is_none();
        if self.faults.is_empty() && !self.list && !asked.keys().all(silent) {
            for design in asked.keys().filter(|design| silent(design)) {
                let text =
                    format!("what happens when a part of {} breaks is not judged: nothing says what has to hold then", m.places[*design]);
                out.diags.push(Diag::warning("H001", text).help("write `safety { .. }` in the device; docs/LANGUAGE.md, \"Safety\""));
            }
            asked.retain(|design, _| !silent(design));
        }
        let ask = |names: &[String], ctx: &mut Context| Faults { faults: names.to_vec(), ..self.clone() }.run(ctx);
        let all = verdict::each_board(&c, m, &asked, ctx, &mut out, ask)?;
        out.result = json!({ "boards": all });
        Ok(out)
    }

    fn play(
        &self,
        ctx: &mut Context,
        d: &Design,
        mut diags: Diags,
        sources: BTreeMap<String, String>,
        cases: &[Case],
        wanted: &[usize],
    ) -> Done {
        if d.safety.is_none() {
            let text = "nothing says what has to hold when a part breaks";
            diags.push(
                Diag::error("H001", text)
                    .help("write `safety { .. }` in the device, with one line that fits it; docs/LANGUAGE.md, \"Safety\""),
            );
            return Ok(Outcome { diags, sources, ..Outcome::default() });
        }
        let only = (0..cases.len()).filter(|c| cases[*c].faults.iter().any(|f| wanted.contains(f))).collect();
        let options = FaultsOptions { only, rounds: usize::from(self.rounds), ..FaultsOptions::default() };
        let project = ctx.project()?;
        let report = match faults::faults(&project, d, &options, &Kept::new(&project, "faults"), &mut ctx.watch()) {
            Ok(r) => r,
            Err(e) => {
                diags.extend(e);
                return Ok(Outcome { diags, sources, ..Outcome::default() });
            }
        };
        let files = [("faults.md".to_string(), report.page().into_bytes()), ("faults.json".to_string(), json_bytes(&report))];
        write_all(&project.build_dir(), "faults", &files)?;
        diags.extend(report.diags.clone());
        diags.0.extend(torn_left_out(d));
        let text = format!("{}build/faults/faults.md has every row\n", report.summary());
        Ok(Outcome { diags, sources, text, result: json!(report), ..Outcome::default() })
    }
}

fn json_bytes(r: &FaultsReport) -> Vec<u8> {
    let mut text = serde_json::to_string_pretty(r).unwrap_or_default();
    text.push('\n');
    text.into_bytes()
}

/// `q open`, then what comes to the same, and why it cannot happen here.
fn line(all: &[Fault], c: &Case, excluded: &BTreeMap<usize, &Exclusion>, out: &mut String) {
    let (first, same) = (&all[c.faults[0]], &c.faults[1..]);
    out.push_str(&first.name);
    if let Some(share) = first.share {
        let _ = write!(out, "  {:.0} %", share * 100.0);
    }
    if !same.is_empty() {
        let names: Vec<&str> = same.iter().map(|f| all[*f].name.as_str()).collect();
        let _ = write!(out, "  = {}", names.join(" = "));
    }
    if let Some(x) = c.faults.iter().find_map(|f| excluded.get(f)) {
        let _ = write!(out, "  excluded: {}", x.reason);
    }
    out.push('\n');
}

fn entry(d: &Design, all: &[Fault], c: &Case, i: usize, excluded: &BTreeMap<usize, &Exclusion>) -> Value {
    let f = &all[i];
    json!({
        "name": f.name,
        "part": d.parts[f.part].path,
        "element": f.element,
        "mode": f.mode,
        "share": f.share,
        "source": (!f.source.is_empty()).then_some(&f.source),
        "same_as": (c.faults[0] != i).then(|| &all[c.faults[0]].name),
        "excluded": excluded.get(&i).map(|x| &x.reason),
    })
}
