//! `nihilo evolve`

use crate::stages::{sound, torn_left_out};
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use nihilo_lab::{Evolution, EvolveOptions, metric_unit};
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
        let torn: Diags = torn_left_out(&s.design).map(Diags::from).unwrap_or_default();
        let options = EvolveOptions { seed: self.seed, budget: self.budget };
        match nihilo_lab::explore(&s.project, &s.design, &options, &mut ctx.watch()) {
            Ok(e) => Ok(Outcome { text: table(&s.design, &e), result: result(&e), ..s.outcome(torn) }),
            Err(diags) => Ok(Outcome { refused: true, ..s.outcome(diags) }),
        }
    }
}

/// The report, and what the search left out.
fn result(e: &Evolution) -> serde_json::Value {
    let mut r = json!(e.report);
    for (name, n) in [("space", e.space), ("unlawful", e.unlawful), ("unseen", e.unseen)] {
        r[name] = json!(n);
    }
    r["settled"] = json!(e.settled);
    r["faults"] = json!(e.faults);
    r
}

/// Four digits; a cent is a lot for a part.
fn shown(m: &Metric, v: f64) -> String {
    match metric_unit(m) {
        _ if v.is_nan() => "not seen".into(),
        Unit::Usd => format!("{v:.4} USD"),
        u => format_si(format!("{v:.3e}").parse().unwrap_or(v), u),
    }
}

fn table(d: &Design, e: &Evolution) -> String {
    let r = &e.report;
    let row = |c: &Candidate, name: String| -> Vec<String> {
        let mut cells = vec![name];
        cells.extend(d.search.vars.iter().map(|v| {
            let path = &d.parts[v.part].path;
            c.choices.iter().find(|(p, _)| p == path).map_or(String::new(), |(_, q)| q.to_string())
        }));
        cells.extend(d.search.goals.iter().zip(&c.scores).map(|(g, s)| shown(&g.metric, *s)));
        cells.push(if c.feasible { String::new() } else { "does not hold".into() });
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
    for fault in &e.faults {
        let _ = writeln!(out, "now: {fault}");
    }
    if r.front.len() > SHOWN {
        let _ = writeln!(out, "and {} more", r.front.len() - SHOWN);
    }
    out + "\n" + &account(e) + &adopted(d)
}

/// How a variant gets into the source when the device does not declare the parts.
fn adopted(d: &Design) -> String {
    let elsewhere = |p: &&Part| p.path.contains('.') || p.inferred.is_some();
    let inner = d.search.vars.iter().map(|v| &d.parts[v.part]).find(elsewhere);
    let line = |p: &Part| {
        let value = p.value.map_or(String::new(), |v| format!(" {v}"));
        format!("Write the value of a part like {0} into the device as `value {0}{value}`.\n", p.path)
    };
    inner.map(line).unwrap_or_default()
}

/// How far the table can be trusted.
fn account(e: &Evolution) -> String {
    let mut out = format!("{} of {} variants simulated in {:.0} s", e.report.evaluated, e.space, e.report.host_seconds);
    if e.unlawful > 0 {
        let _ = write!(out, ", {} ruled out by laws", e.unlawful);
    }
    let _ = match (e.unseen, e.settled) {
        (0, _) => write!(out, "."),
        (n, true) => write!(out, ". Nothing better is to be expected of the other {n}."),
        (n, false) => write!(out, ". The budget ended the search: nobody looked at the other {n}."),
    };
    out + "\nEach numbered line keeps every limit and promise with every part at either end of its\ntolerance, and no variant tried beats it by more than what varies may differ.\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    fn evolution() -> (Design, Evolution) {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        let candidate = |ohms, usd, amps, feasible| Candidate {
            choices: vec![("rled".into(), Quantity::new(ohms, Unit::Ohm)), ("usb.cout".into(), Quantity::new(1e-6, Unit::Farad))],
            scores: vec![usd, amps, 1.0, f64::NAN, 1.0],
            feasible,
        };
        let report = EvolveReport {
            goals: ["cost", "supply-current", "peak-current dled", "ripple V3V3", "rise-time bus.sda"].map(String::from).to_vec(),
            baseline: candidate(1000.0, 4.87123, 0.0212345, false),
            front: vec![candidate(4700.0, 4.8, 0.0201, true), candidate(220.0, 4.7, 0.03, true)],
            evaluated: 40,
            host_seconds: 3.0,
        };
        let faults = vec!["`ripple V3V3` is 112mV, `require` allows ..100mV".to_string()];
        (c.design.unwrap(), Evolution { report, space: 250, unlawful: 10, unseen: 200, settled: false, faults })
    }

    #[test]
    fn a_table_of_variants() {
        let (d, e) = evolution();
        let text = table(&d, &e);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].contains("rled") && lines[0].contains("supply-current"), "{text}");
        assert!(lines[1].trim_start().starts_with("now") && lines[1].contains("1k") && lines[1].contains("21.23mA"), "{text}");
        assert!(lines[1].contains("4.8712 USD") && lines[1].contains("not seen") && lines[1].ends_with("does not hold"), "{text}");
        assert!(lines[2].contains("4.7k") && lines[3].contains("220"), "{text}");
        assert_eq!(lines[4], "now: `ripple V3V3` is 112mV, `require` allows ..100mV", "{text}");
        let account =
            "40 of 250 variants simulated in 3 s, 10 ruled out by laws. The budget ended the search: nobody looked at the other 200.";
        assert_eq!(lines[6], account, "{text}");
        assert!(text.ends_with("Write the value of a part like usb.cout into the device as `value usb.cout 10uF`.\n"), "{text}");
    }

    #[test]
    fn a_result_for_programs() {
        let r = result(&evolution().1);
        assert_eq!((&r["space"], &r["unlawful"], &r["unseen"], &r["evaluated"]), (&json!(250), &json!(10), &json!(200), &json!(40)));
        assert_eq!(r["settled"], json!(false));
        assert_eq!(r["baseline"]["scores"][3], json!(null));
        assert_eq!(r["front"][0]["choices"][0][0], json!("rled"));
    }
}
