//! `nihilo check`

use crate::{Context, Done, Outcome, solids};
use nihilo_ir::*;
use nihilo_lang::{Compiled, Project, compile};
use serde_json::{Value, json};
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Also list every part with its value and every net with its pins
    #[arg(long)]
    #[serde(default)]
    netlist: bool,
    /// Fail instead of updating nihilo.lock, for continuous integration
    #[arg(long)]
    #[serde(default)]
    locked: bool,
}

impl Check {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let mut project = ctx.project()?;
        let (compiled, found) = checked(&project);
        let mut diags = compiled.diags;
        // What inference added is part of the answer, not a complaint.
        diags.0.retain(|x| x.severity > Severity::Note || !x.code.starts_with('I'));
        let Some(d) = &compiled.design else {
            return Ok(Outcome { diags, sources: compiled.sources, ..Outcome::default() });
        };
        diags.extend(found);
        let (solids, unmade) = solids::made(&compiled.solids);
        diags.extend(unmade);
        let (gears, gear_numbers, weak) = solids::gears(&compiled.gears, &compiled.solids);
        diags.extend(weak);

        if project.lock != compiled.lock && !diags.has_errors() {
            if self.locked {
                diags.push(
                    Diag::error("E013", format!("{} is out of date", nihilo_lang::LOCK_FILE))
                        .help("run `nihilo check` without --locked and commit the file"),
                );
            } else {
                project.lock = compiled.lock;
                save_lock(&project)?;
            }
        }

        let mut text = summary(d);
        text.push_str(&solids::list(&solids));
        text.push_str(&gears);
        for n in &d.notes {
            let _ = writeln!(text, "  {} {}", n.code, n.message);
        }
        if self.netlist {
            text.push_str(&netlist(d));
        }
        let mut result = json!({
            "device": d.name,
            "version": d.version,
            "parts": d.real_parts().count(),
            "nets": d.nets.len(),
            "parts_usd": d.parts_usd(d.limits.quantity),
            "quantity": d.limits.quantity,
            "added": d.notes,
            "solids": solids::numbers(&solids),
            "gears": gear_numbers,
        });
        if self.netlist {
            result["netlist"] = netlist_json(d);
        }
        Ok(Outcome { diags, sources: compiled.sources, text, result, ..Outcome::default() })
    }
}

/// Front end and static laws in one go.
pub fn checked(project: &Project) -> (Compiled, Diags) {
    let c = compile(project);
    let found = c.design.as_ref().map(nihilo_check::check).unwrap_or_default();
    (c, found)
}

pub fn save_lock(project: &Project) -> Result<(), Diags> {
    project.save_lock().map_err(|e| Diags(vec![Diag::error("T001", format!("cannot write {}: {e}", nihilo_lang::LOCK_FILE))]))
}

/// `sentinel 0.1.0: 34 parts, 21 nets, parts cost 4.87 USD at 100 pieces`
pub fn summary(d: &Design) -> String {
    let mut s = format!("{} {}: {} parts, {} nets", d.name, d.version, d.real_parts().count(), d.nets.len());
    let n = d.limits.quantity;
    let _ = match d.parts_usd(n) {
        Some(usd) => writeln!(s, ", parts cost {usd:.2} USD per device at {n} pieces"),
        None => writeln!(s),
    };
    s
}

fn netlist(d: &Design) -> String {
    let mut s = String::new();
    let width = |f: &dyn Fn(PartId) -> usize| (0..d.parts.len()).map(f).max().unwrap_or(0);
    let path = width(&|p| d.parts[p].path.len());
    let ty = width(&|p| d.def(p).name.len());
    s.push('\n');
    for (id, p) in d.parts.iter().enumerate() {
        let value = p.value.map(|v| v.to_string()).unwrap_or_default();
        let _ = writeln!(s, "{:5} {:path$}  {:ty$}  {value:10} {}", p.refdes, p.path, d.def(id).name, p.source.mpn);
    }
    s.push('\n');
    let name = d.nets.iter().map(|n| n.name.len()).max().unwrap_or(0);
    for n in &d.nets {
        let pins: Vec<String> = n.pins.iter().map(|r| d.pin_path(*r)).collect();
        let _ = writeln!(s, "{:name$}  {}", n.name, pins.join(" "));
    }
    s
}

fn netlist_json(d: &Design) -> Value {
    let parts: Vec<Value> = (d.parts.iter().enumerate())
        .map(|(id, p)| {
            json!({
                "path": p.path, "refdes": p.refdes, "type": d.def(id).name,
                "value": p.value, "mpn": p.source.mpn, "inferred": p.inferred,
            })
        })
        .collect();
    let nets: Vec<Value> = (d.nets.iter())
        .map(|n| {
            let pins: Vec<String> = n.pins.iter().map(|r| d.pin_path(*r)).collect();
            json!({ "name": n.name, "kind": n.kind, "volts": n.volts, "pins": pins })
        })
        .collect();
    let functions: Vec<Value> = (d.functions.iter())
        .map(|f| {
            let pins: serde_json::Map<String, Value> =
                f.pins.iter().map(|(role, p)| (role.clone(), json!(d.def(f.part).pins[*p].name))).collect();
            json!({ "name": f.label, "interface": f.interface, "peripheral": f.peripheral, "pins": pins })
        })
        .collect();
    json!({ "parts": parts, "nets": nets, "functions": functions })
}
