//! `nihilo faults`

use crate::check::checked;
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use nihilo_lab::faults::list::{self, Case, Fault};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Faults {
    /// Only these: faults such as `q always-on`, or parts, which means all of theirs
    #[serde(default)]
    faults: Vec<String>,
}

impl Faults {
    pub fn run(&self, ctx: &mut Context) -> Done {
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
