//! `nihilo small`

use crate::stages::{Sound, building, built, by_name, played, running};
use crate::{Context, Done, Outcome};
use nihilo_ir::{Diag, Diags, Fidelity, Scenario, SimReport, Unit, format_si};
use nihilo_native::build::Image;
use nihilo_native::small::{self, Numbers, Range};
use nihilo_native::{RunOptions, broken_promises, build_firmware, final_word, findings};
use serde_json::json;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Small {
    /// Scenarios to play; all of them when none is named
    #[serde(default)]
    scenarios: Vec<String>,
    /// Play them in the small form alone, which takes a fraction of the time. A scenario in which the board leaves what
    /// the form has been tried with is played in full instead, and that is told
    #[arg(long)]
    #[serde(default)]
    play: bool,
}

/// What stands in build/small/form.json: for which program the small form is, and with what it has been tried.
#[derive(serde::Serialize, serde::Deserialize)]
struct Form {
    image: String,
    /// In which it was the same as in full,
    same: Vec<String>,
    /// and in which it was not.
    differs: Vec<String>,
    range: Option<Range>,
}

impl Form {
    fn file(s: &Sound) -> PathBuf {
        s.project.build_dir().join("small").join("form.json")
    }

    fn write(&self, s: &Sound) -> Result<(), Diag> {
        let file = Form::file(s);
        let text = serde_json::to_string_pretty(self).expect("names and numbers");
        let done =
            std::fs::create_dir_all(file.parent().expect("it lies in a directory")).and_then(|()| std::fs::write(&file, text + "\n"));
        done.map_err(|e| Diag::error("T001", format!("cannot write {}: {e}", file.display())))
    }

    /// What is there already for the same program still holds, but not for the scenarios that were played now.
    fn with_those_before(mut self, s: &Sound) -> Form {
        let Some(before) = Form::read(s).filter(|f| f.image == self.image) else { return self };
        let now: BTreeSet<String> = self.same.iter().chain(&self.differs).cloned().collect();
        let other = |all: Vec<String>| all.into_iter().filter(|name| !now.contains(name)).collect::<Vec<_>>();
        self.same.extend(other(before.same));
        self.differs.extend(other(before.differs));
        self.range = match (self.range, before.range) {
            (Some(a), Some(b)) => Some(a.and(b)),
            (a, b) => a.or(b),
        };
        self
    }

    fn read(s: &Sound) -> Option<Form> {
        serde_json::from_str(&std::fs::read_to_string(Form::file(s)).ok()?).ok()
    }

    /// The range of the form of this very program, if it may be used.
    fn range(s: &Sound, image: &Image) -> Result<Range, Diag> {
        let not = |why: String| Diag::error("S044", why).help("play it in both forms first: `nihilo small`");
        let Some(form) = Form::read(s) else {
            return Err(not("nobody has compared the small form of this device with the device".into()));
        };
        if form.image != image.hash {
            return Err(not("the device, its firmware, a package or this program has changed since its small form was compared".into()));
        }
        match form.range {
            Some(range) if form.differs.is_empty() => Ok(range),
            _ => Err(not(format!("the small form of this device is not the same as the device in {}", form.differs.join(", ")))),
        }
    }
}

impl Small {
    /// Only the small form, and in full what leaves its range.
    fn play(s: Sound, small: &Image, names: &[String], ctx: &mut Context) -> Done {
        let d = &s.design;
        let scenarios: Vec<&Scenario> = d.scenarios.iter().filter(|sc| names.contains(&sc.name)).collect();
        let range = Form::range(&s, small)?;
        let mut found = Diags::default();
        let o = RunOptions { within: range.within(d), ..RunOptions::default() };
        let mut runs = played(&s, small, &scenarios, Fidelity::Fast, &o, &mut found, &mut ctx.watch()).runs;
        let of = |r: &SimReport| scenarios.iter().copied().find(|sc| sc.name == r.scenario);
        let left: Vec<(usize, &Scenario, String)> = (0..runs.len())
            .filter_map(|i| {
                let sc = of(&runs[i])?;
                let (at, words) = range.left(d, sc, &runs[i])?;
                Some((i, sc, format!("at {}: {words}", format_si(at, Unit::Second))))
            })
            .collect();
        found.extend(broken_promises(
            d,
            &runs.iter().enumerate().filter(|(i, _)| left.iter().all(|l| l.0 != *i)).map(|(_, r)| r.clone()).collect::<Vec<_>>(),
        ));
        if !left.is_empty() {
            let (_, full) = built(&s, &mut found, &mut ctx.watch())?;
            let open: Vec<&Scenario> = left.iter().map(|(_, sc, _)| *sc).collect();
            let whole = played(&s, &full, &open, Fidelity::Fast, &RunOptions::default(), &mut found, &mut ctx.watch()).runs;
            found.extend(findings(d, &whole));
            for (i, sc, words) in &left {
                let why = format!("`{}` leaves what the small form has been tried with, {words}", sc.name);
                found.push(Diag::note("S045", why).help("it was played in full instead, and what is said of it is what the full run says"));
                // Without it nothing may be said of the scenario.
                match whole.iter().find(|r| r.scenario == sc.name) {
                    Some(r) => runs[*i] = r.clone(),
                    None => runs[*i].scenario.clear(),
                }
            }
            runs.retain(|r| !r.scenario.is_empty());
        }
        let mut text = String::new();
        for r in &runs {
            let form = if left.iter().any(|(_, sc, _)| sc.name == r.scenario) { "in full" } else { "small" };
            let verdict = if r.passed { "passed" } else { "FAILED" };
            let pace = r.seconds / r.host_seconds.max(1e-9);
            let _ = writeln!(text, "{:12} {verdict}   {form}, {pace:.1} times real time", r.scenario);
            for c in &r.checks {
                let _ = writeln!(text, "  {}  {}  {}", if c.passed { "ok  " } else { "FAIL" }, c.text, c.measured);
            }
        }
        let all: Vec<_> = runs
            .iter()
            .map(|r| {
                let left = left.iter().find(|(_, sc, _)| sc.name == r.scenario).map(|l| &l.2);
                json!({ "scenario": r.scenario, "passed": r.passed, "checks": r.checks, "left": left })
            })
            .collect();
        Ok(Outcome { text, result: json!({ "scenarios": all }), ..s.outcome(found) })
    }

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
        if self.play {
            let names: Vec<String> = scenarios.iter().map(|sc| sc.name.clone()).collect();
            return Small::play(s, &small, &names, ctx);
        }
        let form = small.hash.clone();
        let (_, full) = built(&s, &mut found, &mut ctx.watch())?;
        let o = RunOptions { waves: Vec::new(), frames_every: Some(small::LOOK), readings: true, within: Vec::new() };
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
        let fine = if doubtful.is_empty() { Vec::new() } else { play(&full, &doubtful, final_word(d)) };
        let mut text = String::new();
        let mut all = Vec::new();
        let mut right = BTreeSet::new();
        for sc in &scenarios {
            let (Some(a), Some(b)) = (of(&whole, sc), of(&small, sc)) else { continue };
            let fine = of(&fine, sc);
            let mut apart = small::apart(d, &a, &b, fine.as_ref());
            // Both full runs are right. Where a threshold lies between them, either may be what the small form does.
            if let Some(f) = fine.filter(|_| !apart.wrong.is_empty()) {
                let other = small::apart(d, &f, &b, Some(&a));
                apart = if other.wrong.is_empty() { other } else { apart };
            }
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
            if apart.wrong.is_empty() {
                right.insert(sc.name.clone());
            }
            all.push(json!({ "apart": apart, "pace": pace(&b), "pace_in_full": pace(&a) }));
        }
        let (same, differs): (Vec<&Scenario>, Vec<&Scenario>) = scenarios.iter().partition(|sc| right.contains(&sc.name));
        let right: Vec<SimReport> = same.iter().filter_map(|sc| of(&small, sc)).collect();
        let names = |all: &[&Scenario]| all.iter().map(|sc| sc.name.clone()).collect();
        let form = Form { image: form, same: names(&same), differs: names(&differs), range: Range::of(d, &right) }.with_those_before(&s);
        form.write(&s)?;
        if let (true, Some(range)) = (form.differs.is_empty(), &form.range) {
            text += &range.words();
        }
        Ok(Outcome { text, result: json!({ "scenarios": all, "form": form }), ..s.outcome(found) })
    }
}
