//! `nihilo compare`

mod real;

use crate::stages::{Played, built, by_name, played, sound};
use crate::{Context, Done, Outcome};
use nihilo_ir::*;
use nihilo_native::{RunOptions, findings};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Beside `nihilo.toml`, what may differ.
const TOLERANCES: &str = "tolerances.txt";

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compare {
    /// What the real device wrote to its terminal, in a file. Lines with a name and numbers count, `edge 157` or `4 of lw and add: 12017`; the first `cycles` for the first that the simulated device says, the second for the second. Or a record that `nihilo dev --device` has written, `build/dev/real/1.jsonl`: a simulated board is told the same, and each of its numbers is compared at the same time
    record: PathBuf,
    /// Scenarios in which the simulated device says the same; all of them when none is named
    #[serde(default)]
    scenarios: Vec<String>,
    /// What may differ, one line for each name: `cached_* 1%`, `edge 10` or `start ignore`; later lines count more. Without this option `tolerances.txt` beside `nihilo.toml`, if there is one
    #[arg(long, short, value_name = "FILE")]
    #[serde(default)]
    tolerances: Option<PathBuf>,
    /// Show the lines that agree, too
    #[arg(long, short)]
    #[serde(default)]
    all: bool,
}

/// Lines of a terminal with a name and numbers, in their order.
#[derive(Debug, Default, PartialEq)]
struct Said {
    values: Vec<(String, f64)>,
    /// Lines that are something else and not empty.
    others: usize,
}

impl Said {
    fn read(text: &str) -> Said {
        let mut said = Said::default();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match Said::line(line) {
                Some((name, values)) => said.values.extend(values.into_iter().map(|v| (name.clone(), v))),
                None => said.others += 1,
            }
        }
        said
    }

    /// `edge 157 160` or, for a name of several words, `4 of lw and add: 12017`. A chip that starts says things like
    /// `clock div:1`: without a space that is no value.
    fn line(line: &str) -> Option<(String, Vec<f64>)> {
        let starts = |name: &str| name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        let (name, values) = match line.rsplit_once(": ") {
            Some((name, values)) => (name.split_whitespace().collect::<Vec<_>>().join(" "), values),
            None => line.trim().split_once(char::is_whitespace).filter(|(name, _)| starts(name)).map(|(n, v)| (n.to_string(), v))?,
        };
        let values: Option<Vec<f64>> = values.split_whitespace().map(|w| w.parse().ok().filter(|v: &f64| v.is_finite())).collect();
        values.filter(|v| !v.is_empty() && !name.is_empty()).map(|v| (name, v))
    }

    /// What was said under each name, in order.
    fn by_name(&self) -> BTreeMap<&str, Vec<f64>> {
        let mut all: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        self.values.iter().for_each(|(name, v)| all.entry(name).or_default().push(*v));
        all
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum May {
    /// Of what the real device says.
    Share(f64),
    By(f64),
    Ignore,
}

impl May {
    fn read(word: &str) -> Option<May> {
        let number = |w: &str| w.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
        match word.strip_suffix('%') {
            Some(share) => number(share).map(|v| May::Share(v / 100.0)),
            None if word == "ignore" => Some(May::Ignore),
            None => number(word).map(May::By),
        }
    }

    /// Behind a line that does not agree.
    fn words(self) -> String {
        match self {
            May::Share(s) => format!("  may differ by {} %", 100.0 * s),
            May::By(0.0) => "  may not differ".into(),
            May::By(by) => format!("  may differ by {by}"),
            May::Ignore => String::new(),
        }
    }

    fn allows(self, simulated: f64, real: f64) -> bool {
        // As far as numbers with a point can say it.
        let within = |by: f64| (simulated - real).abs() <= by * (1.0 + 1e-9);
        match self {
            May::Share(share) => within(share * real.abs()),
            May::By(by) => within(by),
            May::Ignore => true,
        }
    }
}

struct Rule {
    name: String,
    may: May,
    line: usize,
}

/// `*` stands for anything.
fn fits(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((start, rest)) => name.strip_prefix(start).is_some_and(|name| {
            let ends = name.char_indices().map(|(i, _)| i).chain([name.len()]);
            ends.into_iter().any(|i| fits(rest, &name[i..]))
        }),
    }
}

/// Names are all that the device and the simulation have said; a rule for none of them is a mistake.
fn rules(file: &str, text: &str, names: &BTreeSet<&str>) -> (Vec<Rule>, Diags) {
    let mut found = Diags::default();
    let mut all = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let words: Vec<&str> = line.split('#').next().unwrap_or_default().split_whitespace().collect();
        let rule = match words[..] {
            [] => continue,
            [ref name @ .., may] => May::read(may).filter(|_| !name.is_empty()).map(|may| Rule { name: name.join(" "), may, line: i + 1 }),
        };
        let Some(rule) = rule else {
            let help = "a line is a name and what it may differ by: `cached_* 1%`, `edge 10` or `start ignore`, and a reason behind `#`";
            found.push(Diag::error("T014", format!("{file}, line {}: `{}` says nothing about a tolerance", i + 1, line.trim())).help(help));
            continue;
        };
        if !names.iter().any(|n| fits(&rule.name, n)) {
            let what = format!("{file}, line {}: neither the record nor the simulation says anything called `{}`", i + 1, rule.name);
            found.push(Diag::warning("T014", what));
        }
        all.push(rule);
    }
    (all, found)
}

/// One value of the record beside the one of the simulation.
struct Pair<'a> {
    name: &'a str,
    /// Which of several of that name, from 1, if there are several.
    number: Option<usize>,
    simulated: Option<f64>,
    real: f64,
    may: Option<&'a Rule>,
}

impl Pair<'_> {
    fn agrees(&self) -> bool {
        let may = self.may.map_or(May::By(0.0), |r| r.may);
        may == May::Ignore || self.simulated.is_some_and(|s| may.allows(s, self.real))
    }
    fn called(&self) -> String {
        self.number.map_or(self.name.into(), |n| format!("{} ({n})", self.name))
    }
    fn json(&self) -> Value {
        json!({ "name": self.name, "number": self.number, "simulated": self.simulated, "real": self.real, "agrees": self.agrees(), "rule": self.may.map(|r| r.line) })
    }
}

/// In the order of the record.
fn pairs<'a>(record: &'a Said, simulated: &Said, rules: &'a [Rule]) -> Vec<Pair<'a>> {
    let (theirs, ours) = (record.by_name(), simulated.by_name());
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let pair = |(name, real): &'a (String, f64)| {
        let nth = seen.entry(name).or_insert(0);
        *nth += 1;
        Pair {
            name,
            number: (theirs[name.as_str()].len() > 1).then_some(*nth),
            simulated: ours.get(name.as_str()).and_then(|all| all.get(*nth - 1)).copied(),
            real: *real,
            may: rules.iter().rev().find(|r| fits(&r.name, name)),
        }
    };
    record.values.iter().map(pair).collect()
}

fn table(pairs: &[&Pair]) -> String {
    let width = pairs.iter().map(|p| p.called().chars().count()).max().unwrap_or(0).max(4);
    let mut out = format!("{:width$}  {:>14}  {:>14}  {:>9}\n", "name", "simulated", "real", "off by");
    for p in pairs {
        let simulated = p.simulated.map_or("-".into(), |v| v.to_string());
        let off = match p.simulated {
            None => "not said".into(),
            Some(s) if p.real != 0.0 => format!("{:+.1} %", 100.0 * (s - p.real) / p.real.abs()),
            Some(s) => format!("{:+}", s - p.real),
        };
        let may = if p.agrees() { String::new() } else { p.may.map_or(May::By(0.0), |r| r.may).words() };
        let _ = writeln!(out, "{:width$}  {simulated:>14}  {:>14}  {off:>9}{may}", p.called(), p.real);
    }
    out
}

fn read(path: PathBuf) -> Result<String, Diags> {
    let bytes = std::fs::read(&path).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", path.display())))?;
    // What a real chip says while it starts may be anything.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

impl Compare {
    /// The file that says what may differ, and what is in it. No name: there is none.
    fn tolerated(&self, ctx: &Context, root: &Path) -> Result<(String, String), Diags> {
        let own = root.join(TOLERANCES);
        Ok(match &self.tolerances {
            Some(path) => (path.display().to_string(), read(ctx.dir.join(path))?),
            None if own.exists() => (TOLERANCES.to_string(), read(own)?),
            None => (String::new(), String::new()),
        })
    }

    pub fn run(&self, ctx: &mut Context) -> Done {
        let record = read(ctx.dir.join(&self.record))?;
        if let Some(lines) = crate::dev::record::read(&record) {
            let root = crate::dev::root(&ctx.dir)?;
            let (file, text) = self.tolerated(ctx, &root)?;
            return real::Real { lines: &lines?, scenarios: &self.scenarios, file: &file, tolerances: &text, all: self.all }.run(ctx);
        }
        let record = Said::read(&record);
        if record.values.is_empty() {
            let help = "it has to hold what the device wrote to its terminal, with lines like `loop_cycles 1042`";
            return Err(Diag::error("T014", format!("{} has no line with a name and a value", self.record.display())).help(help).into());
        }
        let mut s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let (file, text) = self.tolerated(ctx, &s.project.root)?;
        let stories: Vec<&Scenario> = s.design.stories().collect();
        let there: Vec<&str> = stories.iter().map(|s| s.name.as_str()).collect();
        let chosen = if self.scenarios.is_empty() { (0..there.len()).collect() } else { by_name("scenario", &self.scenarios, &there)? };
        if chosen.is_empty() {
            let help = "write a `scenario` in which it is asked for what the record holds";
            return Err(Diag::error("E040", "the device has no scenario, so it says nothing").help(help).into());
        }
        let mut found = Diags::default();
        let image = match built(&s, &mut found, &mut ctx.watch()) {
            Ok((_, image)) => image,
            Err(diags) => return Ok(s.outcome(diags)),
        };
        let scenarios: Vec<&Scenario> = chosen.iter().map(|&i| stories[i]).collect();
        let options = RunOptions::default();
        let Played { runs, .. } = played(&s, &image, &scenarios, Fidelity::Fast, &options, &mut found, &mut ctx.watch());
        if ctx.cancelled() {
            return Err(Diag::error("T011", "interrupted").into());
        }
        found.extend(findings(&s.design, &runs));
        let terminals = runs.iter().flat_map(|r| &r.nodes).flat_map(|n| n.consoles.values());
        let mut simulated = Said::default();
        for said in terminals.map(|text| Said::read(text)) {
            simulated.values.extend(said.values);
            simulated.others += said.others;
        }

        let names: BTreeSet<&str> = record.values.iter().chain(&simulated.values).map(|(name, _)| name.as_str()).collect();
        let (rules, said) = rules(&file, &text, &names);
        if said.has_errors() {
            return Err(said);
        }
        found.extend(said);
        let all = pairs(&record, &simulated, &rules);
        let differ = all.iter().filter(|p| !p.agrees()).count();
        let shown: Vec<&Pair> = all.iter().filter(|p| self.all || !p.agrees()).collect();
        let mut text = if shown.is_empty() { String::new() } else { table(&shown) + "\n" };
        let ignored = all.iter().filter(|p| p.may.is_some_and(|r| r.may == May::Ignore)).count();
        let _ = writeln!(
            text,
            "{} values of the record: {} agree, {differ} differ, {ignored} ignored",
            all.len(),
            all.len() - differ - ignored
        );
        if file.is_empty() {
            let _ = writeln!(text, "nothing may differ, since there is no {TOLERANCES}");
        }
        let (theirs, ours) = (record.by_name(), simulated.by_name());
        let more: Vec<&str> = ours.iter().filter(|(n, v)| theirs.get(*n).map_or(0, Vec::len) < v.len()).map(|(n, _)| *n).collect();
        if !more.is_empty() {
            let _ = writeln!(text, "the simulated device says more often: {}", more.join(", "));
        }
        if record.others > 0 {
            let _ = writeln!(text, "{} other lines of the record were not read", record.others);
        }
        let result = json!({
            "values": all.iter().map(Pair::json).collect::<Vec<_>>(),
            "differ": differ,
            "ignored": ignored,
            "only_simulated": more,
            "lines_not_read": record.others,
        });
        s.answered(&runs, false);
        Ok(Outcome { text, result, failed: differ > 0, ..s.outcome(found) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_with_a_name_and_a_number() {
        let text = "boot:3\r\n\r\nedge 157\r\nedge 160\r\n right 40\r\n\tcycles -3.5\r\nthree words 5\nboth 5 6\nalone\nname x\nnan nan\nrst:0x15 (POWERON)\n7 8\nram: 4 of  lw: 19005 7\n5: 6\n: 7\nmode:DIO, clock div:1\nload: x\n";
        let wanted = [
            ("edge", 157.0),
            ("edge", 160.0),
            ("right", 40.0),
            ("cycles", -3.5),
            ("both", 5.0),
            ("both", 6.0),
            ("ram: 4 of lw", 19005.0),
            ("ram: 4 of lw", 7.0),
            ("5", 6.0),
        ];
        assert_eq!(Said::read(text), Said { values: wanted.map(|(n, v)| (n.to_string(), v)).into(), others: 10 });
    }

    #[test]
    fn names_of_several_words() {
        let names = BTreeSet::from(["4 of lw", "4 nop"]);
        let (rules, said) = rules("t", "4 of  lw 1% # a reason\n4* 2\n", &names);
        let read: Vec<(&str, May)> = rules.iter().map(|r| (r.name.as_str(), r.may)).collect();
        assert!(said.0.is_empty() && read == [("4 of lw", May::Share(0.01)), ("4*", May::By(2.0))], "{read:?}");
        assert!(super::rules("t", "4 of lw\n", &names).1.has_errors() && super::rules("t", "3\n", &names).1.has_errors());
    }

    #[test]
    fn what_may_differ() {
        for (pattern, name, fine) in [
            ("a", "a", true),
            ("a", "ab", false),
            ("*", "", true),
            ("a*", "ab", true),
            ("*b", "abab", true),
            ("a*b*c", "aXbYbZc", true),
            ("a*b*c", "aXc", false),
            ("*é", "éaé", true),
        ] {
            assert_eq!(fits(pattern, name), fine, "{pattern} {name}");
        }
        let share = May::read("3%").unwrap();
        assert!(share.allows(97.0, 100.0) && share.allows(103.0, 100.0) && !share.allows(96.9, 100.0) && !share.allows(0.1, 0.0));
        assert!(share.allows(-97.0, -100.0) && May::read("0").unwrap().allows(0.0, 0.0));
        assert!(May::read("2").unwrap().allows(-1.0, 1.0) && !May::read("2").unwrap().allows(-1.1, 1.0));
        for wrong in ["-1", "%", "nan", "inf%", "x"] {
            assert_eq!(May::read(wrong), None, "{wrong}");
        }
    }
}
