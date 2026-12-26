//! `nihilo small`

use crate::stages::{building, built, by_name, played, running};
use crate::{Context, Done, Outcome};
use nihilo_ir::{Diag, Diags, Fidelity, Scenario};
use nihilo_native::{RunOptions, build_firmware, small};
use serde_json::json;
use std::fmt::Write as _;

/// Seconds between two looks at the displays.
const LOOK_EVERY: f64 = 0.02;

#[derive(Clone, Debug, Default, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Small {
    /// Scenarios to play; all of them when none is named
    #[serde(default)]
    scenarios: Vec<String>,
}

impl Small {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let s = match running(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let d = &s.design;
        let there: Vec<&str> = d.scenarios.iter().map(|s| s.name.as_str()).collect();
        if there.is_empty() {
            let help = "write a `scenario`: what happens, and what has to be true; `nihilo explain language` shows how";
            return Err(Diag::error("E040", "the device has no scenario, so nothing tells whether its small form is right")
                .help(help)
                .into());
        }
        let chosen = if self.scenarios.is_empty() { (0..there.len()).collect() } else { by_name("scenario", &self.scenarios, &there)? };
        let scenarios: Vec<&Scenario> = chosen.iter().map(|&i| &d.scenarios[i]).collect();
        let mut found = Diags::default();
        let small = building("making the small form", &mut ctx.watch(), || small::build(&s.project, d, &build_firmware(&s.project, d)?))?;
        let (_, full) = built(&s, &mut found, &mut ctx.watch())?;
        let o = RunOptions { waves: Vec::new(), frames_every: Some(LOOK_EVERY) };
        let mut play = |image| played(&s, image, &scenarios, Fidelity::Fast, &o, &mut found, &mut ctx.watch()).runs;
        let (full, small) = (play(&full), play(&small));
        let mut text = String::new();
        let mut all = Vec::new();
        for sc in &scenarios {
            let of = |runs: &[nihilo_ir::SimReport]| runs.iter().find(|r| r.scenario == sc.name).cloned();
            let (Some(a), Some(b)) = (of(&full), of(&small)) else { continue };
            let apart = small::apart(d, &a, &b);
            let pace = |r: &nihilo_ir::SimReport| r.seconds / r.host_seconds.max(1e-9);
            let verdict = if apart.wrong.is_empty() { "same" } else { "DIFFERS" };
            let _ = writeln!(
                text,
                "{:12} {verdict}   {:.1} times real time instead of {:.1}; at most {:.1} us apart; supply {:.4} A, in full {:.4} A",
                sc.name,
                pace(&b),
                pace(&a),
                apart.late * 1e6,
                apart.small_amps,
                apart.amps
            );
            for w in &apart.wrong {
                let _ = writeln!(text, "  {w}");
                found.push(Diag::error("S043", format!("scenario `{}`: {w}", sc.name)));
            }
            all.push(json!({ "apart": apart, "pace": pace(&b), "pace_in_full": pace(&a) }));
        }
        Ok(Outcome { text, result: json!({ "scenarios": all }), ..s.outcome(found) })
    }
}
