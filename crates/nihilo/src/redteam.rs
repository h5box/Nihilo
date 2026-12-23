//! `nihilo redteam`

use crate::stages::sound;
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use nihilo_lab::RedteamOptions;
use serde_json::json;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Redteam {
    /// Attacks or kinds of attacks to run, by the names an earlier run printed; everything when nothing is named
    #[serde(default)]
    attacks: Vec<String>,
    /// Chooses the random moments and values; the same seed gives the same attacks
    #[arg(long, default_value_t = 1)]
    #[serde(default = "one")]
    seed: u64,
}

fn one() -> u64 {
    1
}

impl Redteam {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let options = RedteamOptions { seed: self.seed, only: self.attacks.clone() };
        let report = match nihilo_lab::redteam(&s.project, &s.design, &options, &mut ctx.watch()) {
            Ok(r) => r,
            Err(diags) => return Ok(Outcome { refused: true, ..s.outcome(diags) }),
        };
        let found = findings(&report);
        Ok(Outcome { text: text(&report, !self.attacks.is_empty()), result: json!(report), ..s.outcome(found) })
    }
}

/// What the attacks found. Whatever is worse than its kind tolerates is an error.
pub fn findings(r: &RedteamReport) -> Diags {
    let mut out = Diags::default();
    for a in &r.attacks {
        let severity = if a.verdict > a.tolerated { Severity::Error } else { Severity::Warning };
        for f in &a.findings {
            let mut f = f.clone();
            f.severity = f.severity.min(severity);
            f.message = format!("{}: {}", a.name, f.message);
            out.push(f);
        }
        if a.verdict > a.tolerated && !a.findings.iter().any(Diag::is_error) {
            let text = format!("{}: {}, and at most {} is acceptable", a.name, word(a.verdict), word(a.tolerated));
            out.push(Diag::error("R001", text).help(format!("`{}` repeats it", a.reproduce)));
        }
    }
    out
}

pub fn word(v: Verdict) -> &'static str {
    match v {
        Verdict::Unharmed => "unharmed",
        Verdict::Recovered => "recovered",
        Verdict::Stuck => "stuck",
        Verdict::Damaged => "damaged",
    }
}

/// One line per kind of attack; one per attack where something is wrong, or when
/// single ones were asked for.
pub fn text(r: &RedteamReport, all: bool) -> String {
    let mut out = String::new();
    let mut kinds: Vec<&str> = Vec::new();
    for a in &r.attacks {
        if !kinds.contains(&a.category.as_str()) {
            kinds.push(&a.category);
        }
    }
    let width = kinds.iter().map(|k| k.len()).max().unwrap_or(0);
    for kind in kinds {
        let of: Vec<&AttackResult> = r.attacks.iter().filter(|a| a.category == kind).collect();
        let bad = of.iter().filter(|a| a.verdict > a.tolerated).count();
        let count = |v: Verdict| of.iter().filter(|a| a.verdict == v).count();
        let verdicts = [Verdict::Unharmed, Verdict::Recovered, Verdict::Stuck, Verdict::Damaged];
        let seen: Vec<String> = verdicts.iter().filter(|v| count(**v) > 0).map(|v| format!("{} {}", count(*v), word(*v))).collect();
        let sign = if bad > 0 { "FAIL" } else { "ok  " };
        let _ = writeln!(out, "{sign}  {kind:width$}  {:4} attacks: {}", of.len(), seen.join(", "));
        for a in of.iter().filter(|a| all || a.verdict > a.tolerated) {
            let _ = writeln!(out, "        {}: {}   {}", a.name, word(a.verdict), a.reproduce);
        }
    }
    let _ = writeln!(out, "{} attacks, {:.0} s simulated in {:.0} s", r.attacks.len(), r.seconds, r.host_seconds);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_tolerated_is_no_error() {
        let attack = |name: &str, verdict, tolerated, findings| AttackResult {
            name: name.into(),
            category: name.split(' ').next().unwrap().into(),
            verdict,
            tolerated,
            findings,
            reproduce: format!("nihilo redteam '{name}'"),
            waves: Vec::new(),
        };
        let broken = Diag::error("R002", "mcu.PA1: 2 A through the protection");
        let r = RedteamReport {
            attacks: vec![
                attack("esd +8kV on link.P2", Verdict::Damaged, Verdict::Recovered, vec![broken.clone()]),
                attack("esd -8kV on link.P2", Verdict::Recovered, Verdict::Recovered, vec![broken]),
                attack("power-loss at 12ms", Verdict::Stuck, Verdict::Recovered, vec![]),
                attack("power-loss at 14ms", Verdict::Unharmed, Verdict::Recovered, vec![]),
            ],
            seconds: 9.0,
            host_seconds: 2.0,
        };
        let found = findings(&r);
        let seen: Vec<_> = found.0.iter().map(|f| (f.code.as_str(), f.severity)).collect();
        assert_eq!(seen, [("R002", Severity::Error), ("R002", Severity::Warning), ("R001", Severity::Error)]);
        let text = text(&r, false);
        assert!(text.contains("FAIL  esd            2 attacks: 1 recovered, 1 damaged\n"), "{text}");
        assert!(text.contains("power-loss at 12ms: stuck   nihilo redteam 'power-loss at 12ms'"), "{text}");
        assert!(!text.contains("at 14ms"), "{text}");
    }
}
