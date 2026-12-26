//! `nihilo small`

use crate::stages::{building, built, by_name, played, running};
use crate::{Context, Done, Outcome};
use nihilo_ir::{Diag, Diags, Fidelity, Scenario, SimReport};
use nihilo_native::small::{self, Numbers};
use nihilo_native::{RunOptions, build_firmware};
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
        let o = RunOptions { waves: Vec::new(), frames_every: Some(LOOK_EVERY), readings: true };
        let mut play = |image, which: &[&Scenario], how| played(&s, image, which, how, &o, &mut found, &mut ctx.watch()).runs;
        let (whole, small) = (play(&full, &scenarios, Fidelity::Fast), play(&small, &scenarios, Fidelity::Fast));
        let of = |runs: &[SimReport], sc: &Scenario| runs.iter().find(|r| r.scenario == sc.name).cloned();
        // Whether the full runs agree among themselves is asked only where the small form does not agree with one.
        let open = |sc: &&Scenario| {
            let (Some(a), Some(b)) = (of(&whole, sc), of(&small, sc)) else { return false };
            let apart = small::apart(d, &a, &b, None);
            apart.readings.different > 0 || !apart.wrong.is_empty()
        };
        let doubtful: Vec<&Scenario> = scenarios.iter().copied().filter(open).collect();
        let fine = if doubtful.is_empty() { Vec::new() } else { play(&full, &doubtful, Fidelity::Exact) };
        let mut text = String::new();
        let mut all = Vec::new();
        for sc in &scenarios {
            let (Some(a), Some(b)) = (of(&whole, sc), of(&small, sc)) else { continue };
            let apart = small::apart(d, &a, &b, of(&fine, sc).as_ref());
            let pace = |r: &SimReport| r.seconds / r.host_seconds.max(1e-9);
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
            let numbers = |what: &str, small: &Numbers, full: Option<&Numbers>| {
                let full = full.map_or(String::new(), |f| format!("; fine and coarse in full {} by {:.3}", f.different, f.most));
                format!("  {what}: {} of {} differ, by {:.3} at most{full}\n", small.different, small.all, small.most)
            };
            if apart.readings.different > 0 {
                text += &numbers("steps of converters", &apart.readings, apart.readings_in_full.as_ref());
            }
            if apart.figures.different > 0 {
                text += &numbers("numbers in texts", &apart.figures, apart.figures_in_full.as_ref());
            }
            for w in &apart.wrong {
                let _ = writeln!(text, "  {w}");
                found.push(Diag::error("S043", format!("scenario `{}`: {w}", sc.name)));
            }
            all.push(json!({ "apart": apart, "pace": pace(&b), "pace_in_full": pace(&a) }));
        }
        Ok(Outcome { text, result: json!({ "scenarios": all }), ..s.outcome(found) })
    }
}
