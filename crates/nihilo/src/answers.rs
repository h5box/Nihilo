//! What no program can know about a device, and its designer has said: how seldom something happens, and which faults
//! cannot happen at all. Other results rest on it, so it is told together with its reasons.

use nihilo_ir::{Design, Unit, format_si};
use serde_json::{Value, json};
use std::fmt::Write as _;

/// Each with what follows from it and the reason that the source gives.
fn all(d: &Design) -> Vec<(String, &'static str, &str)> {
    let seldom = |s: &'_ nihilo_ir::Scenario| {
        let every = format_si(s.seldom.as_ref()?.every, Unit::Second);
        Some(format!("`{}` happens once in {every} at most", s.name))
    };
    let mut out: Vec<_> = (d.scenarios.iter())
        .filter_map(|s| Some((seldom(s)?, "its heat is spread over that time", s.seldom.as_ref()?.reason.as_str())))
        .collect();
    let faults = d.safety.iter().flat_map(|s| &s.exclude);
    out.extend(
        faults
            .map(|x| (format!("the fault `{}` cannot happen", x.fault), "`nihilo faults` does not hold it against the device", &*x.reason)),
    );
    out
}

pub fn numbers(d: &Design) -> Value {
    all(d).iter().map(|(what, so, why)| json!({ "says": what, "therefore": so, "reason": why })).collect()
}

/// Lines below the summary of `check`.
pub fn lines(d: &Design) -> String {
    let all = all(d);
    let mut s = String::new();
    if !all.is_empty() {
        s.push_str("\nthe designer answers for this, nothing here has checked it:\n");
    }
    for (what, _, why) in all {
        let _ = writeln!(s, "  {what}: {why}");
    }
    s
}

/// A section of the report; nothing if the designer has said nothing of the kind.
pub fn section(d: &Design) -> String {
    let all = all(d);
    if all.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "\n## What the designer answers for\n\nNo program can know this. The source says it, and the results above rest on it.\n\n\
         | what | therefore | reason |\n|---|---|---|\n",
    );
    for (what, so, why) in all {
        // A bar would begin another cell.
        let _ = writeln!(s, "| {} | {so} | {} |", what.replace('|', "\\|"), why.replace('|', "\\|"));
    }
    s
}
