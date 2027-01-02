//! `nihilo redteam`

use crate::check::checked_machine;
use crate::sim::{stand, told_from_here};
use crate::stages::{attacked, built, left_behind, share, sound, torn_left_out, write_all};
use crate::{Context, Done, Outcome, picture, verdict};
use nihilo_ir::machine::Machine;
use nihilo_ir::*;
use nihilo_lab::kept::order::{self, Order};
use nihilo_lab::{FIRST, Listed, RedteamOptions, assault, attacks_on, kind};
use nihilo_lang::{CompiledMachine, Found, MachineProject};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Attacks named one by one where many went wrong; the rest is counted.
const NAMED: usize = 6;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Redteam {
    /// Attacks or kinds of attacks to run, by the names an earlier run printed; everything when nothing is named.
    /// `first` stands for those that are cheap and often deadly and are always made first: a spark into each
    /// contact, wires that slip to the contact beside, a supply the wrong way round.
    /// Up to three attacks show waves, which are in build/redteam as tables.
    /// In a machine `tip1/esd` is the sparks into the board of the unit `tip1`, and `tip1` everything that is done to it
    #[serde(default)]
    attacks: Vec<String>,
    /// Chooses the random moments and values; the same seed gives the same attacks
    #[arg(long, default_value_t = 1)]
    #[serde(default = "one")]
    seed: u64,
    /// Names the attacks on this device or machine, kind by kind, and makes none
    #[arg(long)]
    #[serde(default)]
    list: bool,
}

fn one() -> u64 {
    1
}

impl Redteam {
    pub fn run(&self, ctx: &mut Context) -> Done {
        if let Found::Machine(m) = Found::load(&ctx.dir)? {
            return self.machine(&m, ctx);
        }
        let s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        if self.list {
            return Ok(match nihilo_lab::attacks(&s.project, &s.design, self.seed, &mut ctx.watch()) {
                Ok(all) => Outcome { text: catalog("device", &all), result: json!({ "attacks": all }), ..s.outcome(Diags::default()) },
                Err(diags) => Outcome { refused: true, ..s.outcome(diags) },
            });
        }
        let options = RedteamOptions { seed: self.seed, only: self.attacks.clone() };
        let image = built(&s, &mut Diags::default(), &mut ctx.watch()).map(|made| made.1);
        let report = match image.and_then(|image| attacked(&s, &image, &options, &mut ctx.watch())) {
            Ok(r) => r,
            Err(diags) => return Ok(Outcome { refused: true, ..s.outcome(diags) }),
        };
        let files: Vec<(String, Vec<u8>)> = report.attacks.iter().flat_map(|a| tables(&s.design, a)).collect();
        if !files.is_empty() {
            write_all(&s.project.build_dir(), "redteam", &files)?;
        }
        let mut text = text(&report, !self.attacks.is_empty());
        for a in &report.attacks {
            waves(&s.design, a, &mut text);
        }
        text += &left_behind(&s.project);
        let (result, mut found) = (digest(&s.design, &report), findings(&report));
        found.extend(not_there(&report, "device"));
        found.0.extend(torn_left_out(&s.design));
        Ok(Outcome { text, result, ..s.outcome(found) })
    }

    /// Cables, joints and stops of a machine; its devices have attacks of their own.
    fn machine(&self, project: &MachineProject, ctx: &mut Context) -> Done {
        let (c, mut diags) = checked_machine(project, false, ctx.progress)?;
        diags.0.retain(|x| x.severity > Severity::Note);
        let mut out = Outcome { diags, sources: c.sources.clone(), ..Outcome::default() };
        // A stop that does not cut is no reason not to press it.
        let unsound = out.diags.0.iter().any(|x| x.is_error() && x.code != "J020");
        let Some(m) = c.machine.as_ref().filter(|_| !unsound) else {
            out.text = "nothing is built from a machine with errors\n".into();
            return Ok(out);
        };
        let board = |names: &[String], ctx: &mut Context| Redteam { attacks: names.to_vec(), ..self.clone() }.run(ctx);
        if m.scenarios.is_empty() && m.stops.is_empty() {
            if !self.attacks.is_empty() && self.attacks.iter().all(|name| verdict::of_unit(m, name).is_some()) {
                let asked = verdict::asked(m, &self.attacks).unwrap_or_default();
                out.result = json!({ "boards": verdict::each_board(&c, m, &asked, ctx, &mut out, board)? });
                return Ok(out);
            }
            let help = "write a `scenario` in which it moves; `nihilo explain language`, Machines, shows how";
            return Err(Diag::error("E040", "the machine has no scenario and no stop, so there is nothing to attack").help(help).into());
        }
        let options = RedteamOptions { seed: self.seed, only: self.attacks.clone() };
        let stand = match stand(&project.root, &c, m, ctx) {
            Ok(stand) => stand,
            Err(wrong) => {
                out.diags.extend(wrong);
                return Ok(out);
            }
        };
        out.diags.extend(stand.notes.clone());
        // What is no attack on the machine, and names a unit, is one on the board of that.
        let all = match self.attacks.is_empty() && !self.list {
            true => Ok(Vec::new()),
            false => attacks_on(&stand, &mut ctx.watch()),
        };
        let own = |name: &&String| all.iter().flatten().any(|a| a.name == **name || a.kind == **name);
        let (mine, rest): (Vec<String>, Vec<String>) =
            self.attacks.iter().cloned().partition(|name| own(&name) || verdict::of_unit(m, name).is_none());
        let options = RedteamOptions { only: mine, ..options };
        if self.list {
            match all {
                Ok(all) => {
                    out.text = catalog("machine", &all);
                    out.result = json!({ "attacks": all });
                    let asked = verdict::asked(m, &[]).unwrap_or_default();
                    let boards = verdict::each_board(&c, m, &asked, ctx, &mut out, board)?;
                    out.result["boards"] = json!(boards);
                }
                Err(wrong) => {
                    out.diags.extend(wrong);
                    out.refused = true;
                }
            }
            return Ok(out);
        }
        if !rest.is_empty() {
            let asked = verdict::asked(m, &rest).map_err(|name| verdict::no_unit(m, &name, "esd"))?;
            out.result = json!({ "boards": verdict::each_board(&c, m, &asked, ctx, &mut out, board)? });
            if options.only.is_empty() {
                return Ok(out);
            }
        }
        let order = Order::of(&project.root.join("build"), &["attacks", &stand.whole.design.name]);
        let made = assault(&stand, &options, &mut ctx.watch());
        made.iter().flat_map(|r| &r.attacks).for_each(|a| order::judged(&a.name, !a.survived(), share(&a.findings)));
        drop(order);
        match made {
            Ok(report) => {
                let asked = out.result["boards"].take();
                out.text += &text(&report, !self.attacks.is_empty());
                out.result = digest(&stand.whole.design, &report);
                if self.attacks.is_empty() {
                    let boards = verdict::Boards::all(&c, m);
                    out.text += "what was judged of each board alone, and counts here:\n";
                    boards.iter().for_each(|b| out.text.extend(["  ", &b.line(), "\n"]));
                    out.result["boards"] = json!(boards);
                } else if !asked.is_null() {
                    out.result["boards"] = asked;
                }
                out.diags.extend(not_there(&report, "machine"));
                let mut found = findings(&report);
                for x in &mut found.0 {
                    told_from_here(&c, m, &stand.whole.design, x);
                }
                out.diags.extend(found);
            }
            Err(wrong) => {
                out.diags.extend(wrong);
                out.refused = true;
            }
        }
        Ok(out)
    }
}

/// Presses every stop of a machine while the firmware of all controllers has gone mad, and what each net of a stop had then.
pub fn stops(root: &Path, c: &CompiledMachine, m: &Machine, ctx: &mut Context) -> Result<(Vec<String>, Diags), Diags> {
    let stand = stand(root, c, m, ctx)?;
    let options = RedteamOptions { only: vec!["mad".into()], ..RedteamOptions::default() };
    let report = assault(&stand, &options, &mut ctx.watch())?;
    let told = report.attacks.iter().flat_map(|a| a.findings.iter().map(|f| f.message.clone())).collect();
    let mut found = findings(&report);
    found.0.retain(|x| x.severity > Severity::Note);
    found.0.iter_mut().for_each(|x| told_from_here(c, m, &stand.whole.design, x));
    Ok((told, found))
}

/// Whoever asks for a kind of attack wants to know what it does here. That there is none of it is no good news.
fn not_there(r: &RedteamReport, on: &str) -> Diags {
    let one = |kind: &String| {
        let what = match kind.as_str() {
            FIRST => {
                "it stands for a spark into a contact, a wire that slips to the contact beside and a supply the wrong way round, and a board whose wires are soldered has no contact; "
            }
            _ => "",
        };
        Diag::error("R030", format!("there is no attack of the kind `{kind}` on this {on}: none was made, and nothing is proved"))
            .help(format!("{what}`nihilo redteam --list` names those that there are"))
    };
    Diags(r.nothing_of.iter().map(one).collect())
}

/// The names of all attacks under their kinds.
fn catalog(on: &str, all: &[Listed]) -> String {
    let count = |n: usize| if n == 1 { "1 attack".to_string() } else { format!("{n} attacks") };
    let first = all.iter().filter(|a| a.first).count();
    let mut out = format!("{} on this {on}", count(all.len()));
    if first > 0 {
        let _ = write!(out, "; `{FIRST}` stands for {first} of them, marked with *");
    }
    out.push('\n');
    // Those on a machine come scenario by scenario.
    let mut kinds: Vec<&str> = Vec::new();
    for a in all {
        if !kinds.contains(&&a.kind[..]) {
            kinds.push(&a.kind);
        }
    }
    for kind in kinds {
        let of_kind: Vec<&Listed> = all.iter().filter(|a| a.kind == kind).collect();
        let _ = writeln!(out, "{kind} ({})", of_kind.len());
        for a in of_kind {
            let why = a.impossible.as_ref().map_or(String::new(), |why| format!(" (cannot be made: {why})"));
            let _ = writeln!(out, "  {} {}{why}", if a.first { '*' } else { ' ' }, a.name);
        }
    }
    out
}

/// What the attacks found, every cause once. Whatever is worse than its kind
/// tolerates is an error.
pub fn findings(r: &RedteamReport) -> Diags {
    let mut causes: Vec<Cause> = Vec::new();
    for a in &r.attacks {
        let failed = a.verdict > a.tolerated;
        let severity = if failed { Severity::Error } else { Severity::Warning };
        let mut own = a.findings.clone();
        if failed && !own.iter().any(Diag::is_error) {
            let text = format!("{}, and at most {} is acceptable", word(a.verdict), word(a.tolerated));
            own.push(Diag::error("R001", text).help(format!("`{}` repeats it", a.reproduce)));
        }
        for mut f in own {
            f.severity = f.severity.min(severity);
            let key = key(a, &f);
            match causes.iter_mut().find(|c| c.key == key) {
                Some(c) => c.add(a, f),
                None => causes.push(Cause { key, worst: f, attack: a.name.clone(), attacks: vec![a.name.clone()], subjects: Vec::new() }),
            }
        }
    }
    Diags(causes.into_iter().map(Cause::told).collect())
}

/// The same thing broken for the same reason, by one or many attacks.
struct Cause {
    key: String,
    /// The finding that says it most clearly, and the attack it is from.
    worst: Diag,
    attack: String,
    /// All that show it, and what else it does harm to.
    attacks: Vec<String>,
    subjects: Vec<String>,
}

/// Findings that would be the same whatever the attack.
const ABOUT_THE_DEVICE: [&str; 13] =
    ["R008", "R009", "R012", "R013", "R018", "R022", "R023", "R024", "R025", "R026", "R027", "R029", "R031"];

/// Two findings with the same key are one explanation: the same place of the device
/// has to be changed.
fn key(a: &AttackResult, f: &Diag) -> String {
    let cause = f.data["cause"].as_str().unwrap_or(&a.category);
    let same = match f.code.as_str() {
        "R002" => cause.to_string(),
        "R003" => format!("{cause} {}", harm(f)),
        "R004" | "R005" => format!("{} {cause} {} {}", a.category, f.data["missed"], symptoms(f)),
        "R006" => f.subject.join(" "),
        // A part may have several things to say.
        "R010" => format!("{} {}", f.subject.join(" "), without_numbers(&f.message)),
        "R001" => a.category.clone(),
        // The same clamps help all of them.
        "R020" => String::new(),
        _ => without_numbers(&f.message),
    };
    format!("{} {same}", f.code)
}

fn symptoms(f: &Diag) -> String {
    let all = f.data["symptoms"].as_array().into_iter().flatten();
    all.filter_map(Value::as_str).map(without_numbers).collect::<Vec<_>>().join(", ")
}

/// Times, sizes and volts differ from attack to attack.
fn without_numbers(text: &str) -> String {
    let is_number = |w: &str| {
        let unit = w.trim_start_matches(|c: char| c.is_ascii_digit() || "+-.".contains(c));
        w.parse::<f64>().is_ok() || (unit.len() < w.len() && !unit.contains(|c: char| c.is_ascii_digit()))
    };
    text.split(' ').filter(|w| !is_number(w)).collect::<Vec<_>>().join(" ")
}

/// Heat, average and peak of a current are one load: what helps against one helps
/// against all.
fn harm(f: &Diag) -> &str {
    match f.data["what"].as_str() {
        Some(what @ ("voltage" | "current through the protection")) => what,
        _ => "load",
    }
}

/// How far beyond a limit something is.
fn excess(f: &Diag) -> f64 {
    let of = |value: &str, limit: &str| Some((f.data[value].as_f64()?, f.data[limit].as_f64()?));
    match of("value", "limit").or_else(|| of("ram", "total")) {
        Some((value, limit)) if limit != 0.0 => (value / limit).abs(),
        _ => 0.0,
    }
}

impl Cause {
    fn add(&mut self, a: &AttackResult, f: Diag) {
        if !self.attacks.contains(&a.name) {
            self.attacks.push(a.name.clone());
        }
        self.subjects.extend(f.subject.iter().filter(|s| !self.subjects.contains(s)).cloned().collect::<Vec<_>>());
        if (f.severity, excess(&f)) > (self.worst.severity, excess(&self.worst)) {
            let before = std::mem::replace(&mut self.worst, f);
            self.subjects.extend(before.subject.into_iter().filter(|s| !self.subjects.contains(s)).collect::<Vec<_>>());
            self.attack = a.name.clone();
        }
    }

    fn told(self) -> Diag {
        let mut f = self.worst;
        if ABOUT_THE_DEVICE.contains(&f.code.as_str()) {
            return f;
        }
        let others: Vec<String> = self.attacks.iter().filter(|a| **a != self.attack).cloned().collect();
        let harmed: Vec<String> = self.subjects.into_iter().filter(|s| !f.subject.contains(s)).collect();
        f.message = format!("{}: {}", self.attack, f.message);
        if !harmed.is_empty() {
            let _ = write!(f.message, "; the same goes for {}", listed(&harmed, 4));
        }
        if !others.is_empty() {
            // Of those that nobody has judged each is to be done again.
            let most = if f.code == "R007" { others.len() } else { 2 };
            let _ = write!(f.message, " (also {})", listed(&others, most));
        }
        f.subject.extend(harmed);
        if let Value::Object(data) = &mut f.data {
            data.insert("attacks".into(), json!(self.attacks));
        }
        f
    }
}

/// The first few, and how many more there are.
fn listed(names: &[String], most: usize) -> String {
    let more = names.len().saturating_sub(most);
    let first = names[..names.len() - more].iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    if more == 0 { first } else { format!("{first} and {more} more") }
}

pub fn word(v: Verdict) -> &'static str {
    match v {
        Verdict::Unharmed => "unharmed",
        Verdict::Recovered => "recovered",
        Verdict::Unknown => "not judged",
        Verdict::Shifted => "beside its limits",
        Verdict::Stuck => "stuck",
        Verdict::Damaged => "damaged",
    }
}

/// Which scenario tells whether the device survived, and why not another one: a line each.
pub fn judged(r: &RedteamReport) -> String {
    let Some(by) = &r.judged_by else { return String::new() };
    let mut out = format!("judged by scenario `{by}`, {} s long, unless a finding names another\n", r.judged_seconds);
    for x in &r.at_work {
        let _ = writeln!(
            out,
            "  and some once more in `{}`, while {} takes {}",
            x.scenario,
            x.part,
            format_si(two_digits(x.watts), Unit::Watt)
        );
    }
    let elsewhere = |a: &&AttackResult| r.at_work.iter().all(|x| !a.name.contains(&format!(" while {} takes ", x.part)));
    let mut others: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for a in r.attacks.iter().filter(elsewhere) {
        if let Some(name) = a.judged_by.as_deref().filter(|name| *name != by) {
            others.entry(name).or_default().push(&a.name);
        }
    }
    for (name, attacks) in others {
        let rest = if attacks.len() > 1 { format!(" and {} more", attacks.len() - 1) } else { String::new() };
        let _ = writeln!(out, "  but by `{name}`, which looks at what they do: `{}`{rest}", attacks[0]);
    }
    let wide: Vec<&AttackResult> = r.attacks.iter().filter(|a| !a.also_in.is_empty()).collect();
    if let Some(a) = wide.iter().max_by_key(|a| a.also_in.len()) {
        let rest = if wide.len() > 1 { format!(" and {} more", wide.len() - 1) } else { String::new() };
        let _ = writeln!(out, "  and `{}`{rest} from the first moment of {} as well", a.name, listed(&a.also_in, 4));
    }
    for p in &r.passed_over {
        let _ = if p.kept_by_the_dead.is_empty() {
            writeln!(out, "  not by `{}`: a dead device, or one whose firmware stands still, passes it as well", p.scenario)
        } else {
            writeln!(out, "  not by `{}`, which promises more: a dead device keeps {} as well", p.scenario, listed(&p.kept_by_the_dead, 3))
        };
    }
    if !r.after_power_up.is_empty() {
        let _ = writeln!(
            out,
            "  but at work not by {}: that is kept from power-up on only, and judges the attacks that begin there",
            listed(&r.after_power_up, 3)
        );
    }
    out
}

fn two_digits(v: f64) -> f64 {
    format!("{v:.1e}").parse().unwrap_or(v)
}

/// One line per kind of attack; one per attack where something is wrong, or when
/// single ones were asked for.
pub fn text(r: &RedteamReport, all: bool) -> String {
    let mut out = judged(r);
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
        let verdicts = [Verdict::Unharmed, Verdict::Recovered, Verdict::Unknown, Verdict::Shifted, Verdict::Stuck, Verdict::Damaged];
        let seen: Vec<String> = verdicts.iter().filter(|v| count(**v) > 0).map(|v| format!("{} {}", count(*v), word(*v))).collect();
        let sign = if bad > 0 {
            "FAIL"
        } else if count(Verdict::Unknown) > 0 {
            "open"
        } else {
            "ok  "
        };
        let attacks = if of.len() == 1 { "attack: " } else { "attacks:" };
        let _ = writeln!(out, "{sign}  {kind:width$}  {:4} {attacks} {}", of.len(), seen.join(", "));
        let shown: Vec<_> = of.iter().filter(|a| all || a.verdict > a.tolerated).collect();
        let most = if all { shown.len() } else { NAMED };
        for a in shown.iter().take(most) {
            let at = format_si(two_digits(a.at), Unit::Second);
            let _ = writeln!(out, "        {}: {}, {at} after the start   {}", a.name, word(a.verdict), a.reproduce);
            if all {
                a.words.iter().filter_map(said).for_each(|line| out += &format!("            {line}\n"));
            }
        }
        if shown.len() > most {
            let _ = writeln!(out, "        and {} more   nihilo redteam {kind}", shown.len() - most);
        }
        if !all {
            out += &news(&of);
        }
    }
    for kind in &r.nothing_of {
        let _ = writeln!(out, "none  {kind}: there is no such attack here, so nothing is proved");
    }
    let attacks = if r.attacks.len() == 1 { "attack" } else { "attacks" };
    let _ = writeln!(out, "{} {attacks}, {:.0} s simulated in {:.0} s", r.attacks.len(), r.seconds, r.host_seconds);
    out
}

/// What one terminal or display got during an attack.
fn said(w: &Words) -> Option<String> {
    let new = w.new.iter().take(NAMED).map(|l| format!("`{}`", short(l))).collect::<Vec<_>>().join(", ");
    let more = w.new.len().saturating_sub(NAMED);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    match (w.new.is_empty(), w.last.is_empty()) {
        (true, true) => None,
        (true, false) => Some(format!("{} ends on `{}`", w.by, short(&w.last))),
        // Whatever came new came last as well, or there would be a last line.
        (false, _) => Some(format!("{} said {new}{more}, never heard undisturbed, and ends on `{}`", w.by, short(&w.last))),
    }
}

/// What a device said in attacks of one kind and says in none of its scenarios when nobody disturbs it: that has no judge but who reads it.
fn news(of: &[&AttackResult]) -> String {
    let mut all: Vec<(&str, String, &str, &str, usize)> = Vec::new();
    for a in of {
        for (w, line) in a.words.iter().flat_map(|w| w.new.iter().map(move |l| (w, l))) {
            let kind = kind(line);
            match all.iter_mut().find(|(by, k, ..)| *by == w.by && *k == kind) {
                Some((.., count)) => *count += 1,
                None => all.push((&w.by, kind, line, &a.name, 1)),
            }
        }
    }
    let mut out = String::new();
    for (by, _, line, first, count) in all.iter().take(NAMED) {
        let _ = writeln!(out, "        {by} said `{}` in {count} of {}, never heard undisturbed: `{first}`", short(line), of.len());
    }
    if all.len() > NAMED {
        let _ = writeln!(out, "        and {} other lines", all.len() - NAMED);
    }
    out
}

/// A line may be as long as the run.
fn short(line: &str) -> String {
    match line.char_indices().nth(60) {
        Some((end, _)) => format!("{}..", &line[..end]),
        None => line.to_string(),
    }
}

/// A file or directory name that shells and people can handle.
fn slug(name: &str) -> String {
    let words = name.split(|c: char| !(c.is_alphanumeric() || "+-.".contains(c)));
    words.filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_")
}

fn file(d: &Design, a: &AttackResult, w: &Wave) -> String {
    format!("{}/{}.csv", slug(&a.name), d.nets[w.net].name)
}

fn tables(d: &Design, a: &AttackResult) -> Vec<(String, Vec<u8>)> {
    let table = |w: &Wave| {
        let rows = w.points.iter().map(|(t, v)| format!("{t:.12},{v:.5}\n"));
        std::iter::once("seconds,volts\n".to_string()).chain(rows).collect::<String>().into_bytes()
    };
    a.waves.iter().map(|w| (file(d, a, w), table(w))).collect()
}

/// Waves as `sim` shows them; time 0 is when the attack begins.
fn waves(d: &Design, a: &AttackResult, out: &mut String) {
    let Some(end) = a.waves.iter().filter_map(|w| Some(w.points.last()?.0)).max_by(f64::total_cmp) else { return };
    let short = |v: f64, unit| format_si(format!("{v:.3e}").parse().unwrap_or(v), unit);
    // Below a millivolt is what the solver leaves.
    let level = |v: f64| short((v * 1e3).round() / 1e3 + 0.0, Unit::Volt);
    let _ = writeln!(out, "{}, the first {}", a.name, short(end, Unit::Second));
    let width = a.waves.iter().map(|w| d.nets[w.net].name.chars().count()).max().unwrap_or(0);
    for w in &a.waves {
        let Some((line, low, high)) = picture::sketch(w, 60) else { continue };
        let name = &d.nets[w.net].name;
        // Drawn from its lowest to its highest point, noise would look like an event.
        if high - low < 0.01 {
            let _ = writeln!(out, "  {name:width$}  stays at {}", level(high));
        } else {
            let _ = writeln!(out, "  {name:width$}  {line}  {}..{}  build/redteam/{}", level(low), level(high), file(d, a, w));
        }
    }
}

/// The report with names and files in place of numbers and points.
fn digest(d: &Design, r: &RedteamReport) -> Value {
    let attack = |a: &AttackResult| {
        let waves: Vec<Value> =
            a.waves.iter().map(|w| json!({ "net": d.nets[w.net].name, "file": format!("build/redteam/{}", file(d, a, w)) })).collect();
        json!({
            "name": a.name, "category": a.category, "verdict": a.verdict, "tolerated": a.tolerated,
            "also_in": a.also_in, "words": a.words, "findings": a.findings, "at": a.at, "reproduce": a.reproduce, "waves": waves,
        })
    };
    json!({ "attacks": r.attacks.iter().map(attack).collect::<Vec<_>>(), "seconds": r.seconds, "host_seconds": r.host_seconds, "judged_by": r.judged_by, "judged_seconds": r.judged_seconds, "passed_over": r.passed_over, "after_power_up": r.after_power_up })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attack(name: &str, verdict: Verdict, tolerated: Verdict, findings: Vec<Diag>) -> AttackResult {
        AttackResult {
            name: name.into(),
            category: name.split(' ').next().unwrap().into(),
            verdict,
            tolerated,
            judged_by: None,
            also_in: Vec::new(),
            words: Vec::new(),
            findings,
            at: 0.012,
            reproduce: format!("nihilo redteam '{name}'"),
            waves: Vec::new(),
        }
    }

    fn report(attacks: Vec<AttackResult>) -> RedteamReport {
        RedteamReport {
            attacks,
            seconds: 9.0,
            host_seconds: 2.0,
            judged_by: Some("boot".into()),
            judged_seconds: 2.5,
            passed_over: Vec::new(),
            after_power_up: Vec::new(),
            at_work: Vec::new(),
            nothing_of: Vec::new(),
        }
    }

    #[test]
    fn who_judges_comes_first() {
        let over = |scenario: &str, dead: &[&str]| PassedOver {
            scenario: scenario.into(),
            kept_by_the_dead: dead.iter().map(|s| s.to_string()).collect(),
        };
        let r = RedteamReport { passed_over: vec![over("night", &["volts q.G ..1V"]), over("idle", &[])], ..report(vec![]) };
        let seen =
            |name: &str| AttackResult { judged_by: Some("drives".into()), ..attack(name, Verdict::Unharmed, Verdict::Unharmed, vec![]) };
        let of_disc = RedteamReport { attacks: vec![seen("stimulus disc.slot at 0.4"), seen("stimulus disc.slot at 0.6")], ..r.clone() };
        assert!(judged(&of_disc).contains("\n  but by `drives`, which looks at what they do: `stimulus disc.slot at 0.4` and 1 more\n"));
        let text = text(&r, false);
        let lines: Vec<&str> = text.lines().take(3).collect();
        assert_eq!(
            lines,
            [
                "judged by scenario `boot`, 2.5 s long, unless a finding names another",
                "  not by `night`, which promises more: a dead device keeps `volts q.G ..1V` as well",
                "  not by `idle`: a dead device, or one whose firmware stands still, passes it as well",
            ]
        );
        let greets = RedteamReport { after_power_up: vec!["expect term \"hello\" by 1s".into()], ..r.clone() };
        assert!(judged(&greets).contains("\n  but at work not by `expect term \"hello\" by 1s`: that is kept from power-up on only"));
        assert_eq!(judged(&RedteamReport { judged_by: None, ..r }), "");
    }

    fn load(contact: &str, pin: &str, value: f64) -> Diag {
        let data = json!({ "cause": contact, "what": "peak current", "value": value, "limit": 1.0 });
        Diag::error("R002", format!("{pin}: {value} A through the protection")).about(pin).data(data)
    }

    #[test]
    fn what_is_tolerated_is_no_error() {
        let r = report(vec![
            attack("esd -4kV on link.P2", Verdict::Recovered, Verdict::Recovered, vec![load("link.P2", "mcu.PA1", 0.9)]),
            attack("power-loss at 12ms", Verdict::Stuck, Verdict::Recovered, vec![]),
            attack("power-loss at 14ms", Verdict::Unharmed, Verdict::Recovered, vec![]),
        ]);
        let found = findings(&r);
        let seen: Vec<_> = found.0.iter().map(|f| (f.code.as_str(), f.severity)).collect();
        assert_eq!(seen, [("R002", Severity::Warning), ("R001", Severity::Error)]);
        let text = text(&r, false);
        assert!(text.contains("FAIL  power-loss     2 attacks: 1 unharmed, 1 stuck\n"), "{text}");
        assert!(text.contains("power-loss at 12ms: stuck, 12ms after the start   nihilo redteam 'power-loss at 12ms'"), "{text}");
        assert!(!text.contains("at 14ms"), "{text}");
    }

    /// Nobody judges that a window says MAGNET while somebody holds it, but its designer has to hear of it.
    #[test]
    fn what_nobody_has_judged_is_told() {
        let words =
            |new: &[&str], last: &str| Words { by: "wall".into(), new: new.iter().map(|s| s.to_string()).collect(), last: last.into() };
        let of =
            |name: &str, words: Words| AttackResult { words: vec![words], ..attack(name, Verdict::Unharmed, Verdict::Recovered, vec![]) };
        let mut r = report(vec![
            of("block hinge in opens_when_hot", words(&["MAGNET 3"], "OPEN")),
            of("block hinge in shuts", words(&["MAGNET 14"], "MAGNET 14")),
            of("block hinge in rain", words(&[], "SHUT")),
        ]);
        let seen = text(&r, false);
        assert!(seen.contains("wall said `MAGNET 3` in 2 of 3, never heard undisturbed: `block hinge in opens_when_hot`\n"), "{seen}");
        assert!(!seen.contains("SHUT"), "{seen}");
        r.attacks.remove(1);
        let seen = text(&r, true);
        assert!(seen.contains("            wall said `MAGNET 3`, never heard undisturbed, and ends on `OPEN`\n"), "{seen}");
        assert!(seen.contains("            wall ends on `SHUT`\n"), "{seen}");
        assert_eq!(short(&"é".repeat(61)), "é".repeat(60) + "..");
    }

    #[test]
    fn one_cause_is_told_once() {
        let of = |name: &str, all: Vec<Diag>| attack(name, Verdict::Damaged, Verdict::Recovered, all);
        let r = report(vec![
            of("esd +4kV on link.P2", vec![load("link.P2", "mcu.PA1", 2.0)]),
            of("esd +8kV on link.P2", vec![load("link.P2", "mcu.PA1", 4.0), load("link.P2", "env.SDA", 3.0)]),
            of("esd -4kV on link.P2", vec![load("link.P2", "mcu.PA1", 1.9)]),
            of("esd -8kV on link.P2", vec![load("link.P2", "mcu.PA1", 3.9)]),
            of("esd +4kV on link.P3", vec![load("link.P3", "mcu.PA2", 9.0)]),
        ]);
        let found = findings(&r);
        let texts: Vec<_> = found.0.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            texts,
            [
                "esd +8kV on link.P2: mcu.PA1: 4 A through the protection; the same goes for `env.SDA` \
                 (also `esd +4kV on link.P2`, `esd -4kV on link.P2` and 1 more)",
                "esd +4kV on link.P3: mcu.PA2: 9 A through the protection",
            ]
        );
        assert_eq!(found.0[0].subject, ["mcu.PA1", "env.SDA"]);
        assert_eq!(found.0[0].data["attacks"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn heat_and_current_are_one_load() {
        let over = |what: &str, value: f64| {
            let data = json!({ "cause": "link.P4", "what": what, "value": value, "limit": 1.0 });
            Diag::error("R003", format!("ldo: {what}")).about("ldo").data(data)
        };
        let all = vec![over("average current", 2.0), over("chip temperature on the hottest day", 3.0), over("voltage", 1.5)];
        let found = findings(&report(vec![attack("miswire link.P4", Verdict::Damaged, Verdict::Recovered, all)]));
        let texts: Vec<_> = found.0.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(texts, ["miswire link.P4: ldo: chip temperature on the hottest day", "miswire link.P4: ldo: voltage"]);
    }

    /// Every attack fills the stack to another height, and gives up at another time.
    #[test]
    fn sizes_and_times_are_no_causes() {
        let deep = |ram: u64| {
            let text = format!("the stack runs into the data: {} bytes of stack and 1800 of data in 2048 bytes of RAM", ram - 1800);
            Diag::error("R011", text).data(json!({ "stack": ram - 1800, "ram": ram, "total": 2048 }))
        };
        let lost = |net: &str, at: &str| {
            Diag::error("R007", format!("could not be simulated: the circuit around {net} has no solution after {at} s: its equations"))
        };
        let of = |name: &str, all: Vec<Diag>| attack(name, Verdict::Stuck, Verdict::Recovered, all);
        let found = findings(&report(vec![
            of("serial a", vec![deep(2100), lost("OUT1", "0.0123")]),
            of("serial b", vec![deep(2300), lost("OUT1", "1.5e-05")]),
            of("serial c", vec![deep(2200), lost("OUT2", "0.0123")]),
            of("serial d", vec![lost("OUT1", "0.0123")]),
            of("serial e", vec![lost("OUT1", "0.0123")]),
        ]));
        let texts: Vec<_> = found.0.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            texts,
            [
                "serial b: the stack runs into the data: 500 bytes of stack and 1800 of data in 2048 bytes of RAM (also `serial a`, `serial c`)",
                "serial a: could not be simulated: the circuit around OUT1 has no solution after 0.0123 s: its equations (also `serial b`, `serial d`, `serial e`)",
                "serial c: could not be simulated: the circuit around OUT2 has no solution after 0.0123 s: its equations",
            ]
        );
    }

    /// One controller, and what it says of its pin hides nothing that it says of its clock.
    #[test]
    fn two_faults_of_one_part_are_two() {
        let says = |text: &str| Diag::warning("R010", format!("mcu: {text}")).about("mcu");
        let of = |name: &str, all: Vec<Diag>| attack(name, Verdict::Recovered, Verdict::Recovered, all);
        let boot = || says("BOOT0 is high at the end of a reset");
        let found = findings(&report(vec![
            of("supply a", vec![boot()]),
            of("tolerance low", vec![boot(), says("the clock of USB is -0.76 % off, but 0.25 % are the most")]),
            of("tolerance high", vec![says("the clock of USB is 0.7 % off, but 0.25 % are the most")]),
        ]));
        let texts: Vec<_> = found.0.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert!(texts[0].contains("BOOT0 is high") && texts[0].contains("also `tolerance low`"), "{texts:?}");
        assert!(texts[1].contains("the clock of USB") && texts[1].contains("also `tolerance high`"), "{texts:?}");
    }

    #[test]
    fn the_same_symptoms_are_one_cause() {
        let stuck = |volts: &str, line: &str| {
            let symptoms = [format!("V3V3 is at {volts} instead of 3.3V"), format!("{line} stays low")];
            Diag::error("R004", "stuck").data(json!({ "cause": "host", "missed": ["volts V3V3"], "symptoms": symptoms }))
        };
        let of = |name: &str, f: Diag| attack(name, Verdict::Stuck, Verdict::Recovered, vec![f]);
        let r =
            report(vec![of("supply a", stuck("2.1V", "SDA")), of("supply b", stuck("2.15V", "SDA")), of("supply c", stuck("2.1V", "SCL"))]);
        let texts: Vec<_> = findings(&r).0.into_iter().map(|f| f.message).collect();
        assert_eq!(texts, ["supply a: stuck (also `supply b`)", "supply c: stuck"]);
        assert_eq!(without_numbers("net 3V3 at -2.5e-05 V, 12ms after 4"), "net 3V3 at V, after");
    }

    #[test]
    fn what_nobody_could_judge_has_not_passed() {
        let r = report(vec![attack("bus noise", Verdict::Unknown, Verdict::Recovered, vec![Diag::error("R007", "no solution")])]);
        let text = text(&r, false);
        assert!(!r.passed() && text.lines().nth(1) == Some("FAIL  bus     1 attack:  1 not judged"), "{text}");
    }

    #[test]
    fn what_is_wrong_with_the_device_is_told_without_an_attack() {
        let of = |name: &str| attack(name, Verdict::Unharmed, Verdict::Recovered, vec![Diag::warning("R012", "`work` breaks promises")]);
        let found = findings(&report(vec![of("bus noise"), of("operator sw hammered")]));
        assert_eq!(found.0.iter().map(|f| f.message.as_str()).collect::<Vec<_>>(), ["`work` breaks promises"]);
    }

    #[test]
    fn many_failures_are_counted() {
        let r = report((0..9).map(|i| attack(&format!("esd {i}"), Verdict::Damaged, Verdict::Recovered, vec![])).collect());
        let short = text(&r, false);
        assert!(
            short.contains("esd 5: damaged") && !short.contains("esd 6") && short.contains("and 3 more   nihilo redteam esd"),
            "{short}"
        );
        assert!(text(&r, true).contains("esd 8: damaged"));
    }

    #[test]
    fn names_of_files() {
        assert_eq!(slug("esd +8kV on link.P2 at rest"), "esd_+8kV_on_link.P2_at_rest");
        assert_eq!(slug("serial term `a/b` cut after 1"), "serial_term_a_b_cut_after_1");
    }
}
