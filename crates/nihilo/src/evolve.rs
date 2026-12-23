//! `nihilo evolve`

use crate::stages::sound;
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use nihilo_lab::EvolveOptions;
use serde_json::json;
use std::fmt::Write as _;

/// Lines of the table; all of them are in the JSON result.
const SHOWN: usize = 12;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evolve {
    /// How many variants to simulate at most
    #[arg(long, default_value_t = EvolveOptions::default().budget)]
    #[serde(default = "budget")]
    budget: usize,
    /// Where the search begins; the same seed gives the same result
    #[arg(long, default_value_t = 1)]
    #[serde(default = "one")]
    seed: u64,
}

fn budget() -> usize {
    EvolveOptions::default().budget
}
fn one() -> u64 {
    1
}

impl Evolve {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        if s.design.search.vars.is_empty() {
            let help = "say in an `evolve` block what may vary and what counts; `nihilo explain language` shows how";
            return Err(Diag::error("E080", "there is nothing to vary").help(help).into());
        }
        let options = EvolveOptions { seed: self.seed, budget: self.budget };
        match nihilo_lab::evolve(&s.project, &s.design, &options, &mut ctx.watch()) {
            Ok(r) => Ok(Outcome { text: table(&s.design, &r), result: json!(r), ..s.outcome(Diags::default()) }),
            Err(diags) => Ok(Outcome { refused: true, ..s.outcome(diags) }),
        }
    }
}

/// What a goal is counted in.
fn unit(m: &Metric) -> Unit {
    match m {
        Metric::Cost => Unit::Usd,
        Metric::BomLines => Unit::One,
        Metric::SupplyCurrent | Metric::PartCurrent { .. } | Metric::PartPeakCurrent { .. } => Unit::Ampere,
        Metric::RiseTime { .. } => Unit::Second,
        Metric::Ripple { .. } => Unit::Volt,
    }
}

fn table(d: &Design, r: &EvolveReport) -> String {
    let score = |i: usize, v: f64| {
        let v: f64 = format!("{v:.3e}").parse().unwrap_or(v);
        d.search.goals.get(i).map_or_else(|| v.to_string(), |g| format_si(v, unit(&g.metric)))
    };
    let row = |c: &Candidate, name: String| -> Vec<String> {
        let mut cells = vec![name];
        cells.extend(d.search.vars.iter().map(|v| {
            let path = &d.parts[v.part].path;
            c.choices.iter().find(|(p, _)| p == path).map_or(String::new(), |(_, q)| q.to_string())
        }));
        cells.extend(c.scores.iter().enumerate().map(|(i, s)| score(i, *s)));
        cells.push(if c.feasible { String::new() } else { "breaks a limit or a promise".into() });
        cells
    };
    let mut head = vec![String::new()];
    head.extend(d.search.vars.iter().map(|v| d.parts[v.part].path.clone()));
    head.extend(r.goals.iter().cloned());
    head.push(String::new());
    let mut rows = vec![head, row(&r.baseline, "now".into())];
    rows.extend(r.front.iter().take(SHOWN).enumerate().map(|(i, c)| row(c, (i + 1).to_string())));

    let columns = rows[0].len();
    let width: Vec<usize> = (0..columns).map(|c| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0)).collect();
    let mut out = String::new();
    for r in &rows {
        let line: Vec<String> = r.iter().zip(&width).map(|(cell, w)| format!("{cell:>w$}")).collect();
        let _ = writeln!(out, "{}", line.join("  ").trim_end());
    }
    if r.front.len() > SHOWN {
        let _ = writeln!(out, "and {} more", r.front.len() - SHOWN);
    }
    let _ = writeln!(out, "\n{} variants tried in {:.0} s; none beats a line above in everything", r.evaluated, r.host_seconds);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    #[test]
    fn a_table_of_variants() {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        let d = c.design.unwrap();
        let candidate = |ohms, usd, amps, feasible| Candidate {
            choices: vec![("rled".into(), Quantity::new(ohms, Unit::Ohm)), ("usb.cout".into(), Quantity::new(1e-6, Unit::Farad))],
            scores: vec![usd, amps, 1.0, 1.0, 1.0],
            feasible,
        };
        let r = EvolveReport {
            goals: ["cost", "supply-current", "peak-current dled", "ripple V3V3", "rise-time bus.sda"].map(String::from).to_vec(),
            baseline: candidate(1000.0, 4.87123, 0.0212345, true),
            front: vec![candidate(4700.0, 4.8, 0.0201, true), candidate(220.0, 4.7, 0.03, false)],
            evaluated: 40,
            host_seconds: 3.0,
        };
        let text = table(&d, &r);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].contains("rled") && lines[0].contains("supply-current"), "{text}");
        assert!(lines[1].trim_start().starts_with("now") && lines[1].contains("1k") && lines[1].contains("21.23mA"), "{text}");
        assert!(lines[2].contains("4.7k") && lines[3].ends_with("breaks a limit or a promise"), "{text}");
    }
}
