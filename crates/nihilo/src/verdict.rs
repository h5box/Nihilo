//! What was asked of a board, what it answered, and what nobody has judged. It goes into the package of the board, and a machine takes it over from
//! there for every unit that is such a board: sixty equal boards are judged once.

use crate::deploy::verified;
use crate::fab::Results;
use crate::package::DIR;
use crate::whole::adopted;
use crate::{Context, Done, Outcome, report};
use nihilo_ir::machine::{Machine, UnitId};
use nihilo_ir::*;
use nihilo_lang::{CompiledMachine, Project, Used};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// In the package of a board.
pub const FILE: &str = "report/verdict.json";

/// What `fab` has found out about a board when it was alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardVerdict {
    /// Those that passed: all of them, or there is no package.
    pub scenarios: Vec<String>,
    pub promises: usize,
    /// How many it has survived.
    pub attacks: usize,
    /// How many of its parts were broken one by one, and how; `None` if it says nothing about its safety.
    pub faults: Option<String>,
    /// Share of the mistakes of assembly that the test of a finished board finds; `None` while there is no test.
    pub found_by_test: Option<f64>,
    pub open: Vec<Open>,
}

/// Something that nobody has judged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Open {
    /// Attacks, faults, parts or nets, by their names; empty if it is about all of the board.
    pub what: Vec<String>,
    pub why: String,
}

/// What may stand around a name in the name of an attack or in a sentence.
const AROUND: [char; 7] = ['(', ')', ',', ';', ':', '`', '='];

/// Less heat than this warms no part by a degree, W.
const WARMS: f64 = 1e-3;

/// What a remark with such a code says was not judged. Of attacks and broken parts the reports themselves tell more.
const NOT_JUDGED: [&str; 8] = ["P013", "P014", "P015", "P017", "R008", "R026", "R027", "S052"];

impl BoardVerdict {
    pub fn of(d: &Design, r: &Results, found: &Diags) -> BoardVerdict {
        let mut open: Vec<Open> = Vec::new();
        let mut add = |what: &str, why: String| match open.iter_mut().find(|o| o.why == why && !o.what.is_empty()) {
            Some(known) => known.what.push(what.into()),
            None => open.push(Open { what: vec![what.into()], why }),
        };
        for a in r.attacks.attacks.iter().filter(|a| a.verdict == Verdict::Unknown) {
            let why = a.findings.first().map_or("no scenario would notice what it does", |f| &f.message);
            add(&a.name, why.into());
        }
        for p in r.physics.warmest().iter().flat_map(|t| &t.parts).filter(|p| p.limit_c.is_none() && p.watts > WARMS) {
            add(&d.parts[p.part].path, "its package names no temperature that it bears, so nobody has judged how warm it gets".into());
        }
        let about = |x: &Diag| Open { what: x.subject.first().cloned().into_iter().collect(), why: x.message.clone() };
        let mut said: Vec<Open> = found.0.iter().filter(|x| NOT_JUDGED.contains(&x.code.as_str())).map(about).collect();
        said.dedup();
        open.append(&mut said);
        match &r.faults {
            Some(f) => open.extend(f.open().into_iter().map(|why| Open { what: Vec::new(), why })),
            None => open.push(Open {
                what: Vec::new(),
                why: "what happens when one of its parts breaks: the source has no `safety`, which says what has to hold then".into(),
            }),
        }
        let missed = r.test.as_ref().map(|t| report::unfound(d, &t.coverage)).unwrap_or_default();
        open.extend(missed.into_iter().map(|why| Open { what: Vec::new(), why: format!("the test does not find: {why}") }));
        if r.test.is_none() {
            open.push(Open { what: Vec::new(), why: "how a finished board is tested: that was not worked out yet".into() });
        }
        BoardVerdict {
            scenarios: r.runs.iter().map(|r| r.scenario.clone()).collect(),
            promises: r.runs.iter().map(|r| r.checks.len()).sum(),
            attacks: r.attacks.attacks.iter().filter(|a| a.survived()).count(),
            faults: r.faults.as_ref().map(|f| f.summary().lines().nth(1).unwrap_or_default().trim().to_string()),
            found_by_test: r.test.as_ref().map(|t| t.coverage.share()),
            open,
        }
    }
}

impl Open {
    /// In one line of Markdown. `name` says what a thing is called where that is read.
    pub fn line(&self, name: impl Fn(&str) -> String) -> String {
        const NAMED: usize = 12;
        let all: Vec<String> = self.what.iter().take(NAMED).map(|w| format!("`{}`", name(w))).collect();
        let more = self.what.len() - all.len();
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        if all.is_empty() { self.why.clone() } else { format!("{}{more}: {}", all.join(", "), self.why) }
    }
}

/// What nobody has judged, as a section of a report in Markdown.
pub fn section(v: &BoardVerdict) -> String {
    let mut s = "\n## What nobody has judged\n\n".to_string();
    if v.open.is_empty() {
        s += "Nothing of what Nihilo looks at. What it does not look at at all stands in docs/LIMITS.md.\n";
    }
    for o in &v.open {
        let _ = writeln!(s, "- {}", o.line(str::to_string));
    }
    s
}

/// Diodes that carry the pulses of a converter of which the runs have only the mean: what flows in them was counted in the converter.
pub fn by_mean(d: &Design, runs: &[SimReport]) -> Diags {
    let mut out = Diags::default();
    if runs.iter().all(|r| r.fidelity == Fidelity::Exact) {
        return out;
    }
    for (chip, p) in d.parts.iter().enumerate() {
        let def = d.def(chip);
        if !p.elements.iter().any(|e| e.kind == ElementKind::Bridge) {
            continue;
        }
        for need in &def.needs {
            // Without a second pin it is the diode of a step-up converter, every pulse of which is computed.
            let Need::Diode { anode, cathode: Some(cathode), .. } = need else { continue };
            let (Some(from), Some(to)) = (p.pins[*anode], p.pins[*cathode]) else { continue };
            let carries = |part: &usize| {
                let p = &d.parts[*part];
                let net = |n: &Node| if let Node::Pin(pin) = n { p.pins[*pin] } else { None };
                let between = |e: &Element| (net(&e.nodes[0]), net(&e.nodes[1])) == (Some(from), Some(to));
                *part != chip && p.elements.iter().any(|e| e.kind == ElementKind::Diode && between(e))
            };
            for path in (0..d.parts.len()).filter(carries).map(|part| &d.parts[part].path) {
                let text = format!(
                    "{path} carries the pulses of {}, of which these runs have only the mean: its current was counted in {}, and how hot it gets was not judged",
                    p.path, p.path
                );
                let help = "`nihilo sim --exact --json` computes every pulse and tells how many watts the diode takes; give it copper and room meanwhile";
                out.push(Diag::warning("P017", text).about(path).about(&p.path).help(help));
            }
        }
    }
    out
}

/// The boards of one device in a machine, and what their package says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Boards {
    /// The directory of the device in the project of the machine.
    pub device: String,
    /// By their names in the machine.
    pub units: Vec<String>,
    /// Of the package that the verdict was taken from: of its source, of the packages of its parts and of all files. Without one there is no verdict.
    pub package: Option<String>,
    pub verdict: Option<BoardVerdict>,
    /// Why there is none.
    pub why: Option<String>,
}

/// The verdict that the package of a device holds, if that belongs to its source, and the sum of the package.
pub fn taken(project: &Project) -> Result<(String, BoardVerdict), String> {
    let (manifest, wrong) = verified(project).map_err(|e| first(&e))?;
    if wrong.has_errors() {
        return Err(first(&wrong));
    }
    let bytes = std::fs::read(project.build_dir().join(DIR).join(FILE)).map_err(|_| "its package is of an earlier Nihilo".to_string())?;
    let v = serde_json::from_slice(&bytes).map_err(|e| format!("{FILE} of its package cannot be read: {e}"))?;
    Ok((manifest.seal, v))
}

fn first(all: &Diags) -> String {
    all.0.iter().find(|d| d.is_error()).or(all.0.first()).map_or_else(String::new, |d| d.message.clone())
}

impl Boards {
    /// Of every device that the machine is made of, in the order of its designs.
    pub fn all(c: &CompiledMachine, m: &Machine) -> Vec<Boards> {
        let one = |(design, used): (usize, &Used)| {
            let units = m.units.iter().filter(|u| u.design == design).map(|u| u.name.clone()).collect();
            let (package, verdict, why) = match taken(&used.project) {
                Ok((package, v)) => (Some(package), Some(v), None),
                Err(why) => (None, None, Some(why)),
            };
            Boards { device: used.place.clone(), units, package, verdict, why }
        };
        c.devices.iter().enumerate().map(one).collect()
    }

    /// `tip1`, or `tip1 to tip60, 60 in all`.
    pub fn called(&self) -> String {
        match &self.units[..] {
            [] => "no unit".into(),
            [one] => format!("`{one}`"),
            [one, two] => format!("`{one}` and `{two}`"),
            [one, .., last] => format!("`{one}` to `{last}`, {} in all", self.units.len()),
        }
    }

    /// One line for a terminal.
    pub fn line(&self) -> String {
        let who = match &self.units[..] {
            [one] if *one == self.device => one.clone(),
            _ => format!("{} ({})", self.device, self.called().replace('`', "")),
        };
        match (&self.verdict, &self.why) {
            (Some(v), _) => {
                let counted = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
                let mut told = vec![
                    format!("{} passed", counted(v.scenarios.len(), "scenario")),
                    format!("{} survived", counted(v.attacks, "attack")),
                ];
                told.extend(v.faults.as_ref().map(|f| format!("broken parts: {}", f.split_whitespace().collect::<Vec<_>>().join(" "))));
                told.extend(v.found_by_test.map(|share| format!("its test finds {:.0} %", 100.0 * share)));
                if !v.open.is_empty() {
                    told.push(format!("{} that nobody has judged", counted(v.open.len(), "thing")));
                }
                format!("{who}: judged alone, {}", told.join(", "))
            }
            (None, why) => format!("{who}: NOT JUDGED, {}", why.as_deref().unwrap_or("nobody has asked")),
        }
    }
}

/// For the page of a device: what its package says, or nothing without one that belongs to this source.
pub fn of_device(project: &Project) -> Value {
    taken(project).map_or(Value::Null, |(_, v)| own(&v))
}

/// The same of a verdict that is known already.
pub fn own(v: &BoardVerdict) -> Value {
    json!([{ "device": "", "units": [], "verdict": v }])
}

/// For the page of a machine, in the names of the first unit that is such a board. Nothing if no board has a package.
pub fn of_machine(m: &Machine, all: &[Boards]) -> Value {
    if all.iter().all(|b| b.verdict.is_none()) {
        return Value::Null;
    }
    let one = |b: &Boards| {
        let (first, d) = b.units.first().and_then(|u| Some((u, &m.designs[m.units.iter().find(|x| x.name == *u)?.design])))?;
        let mut verdict = b.verdict.clone();
        for o in verdict.iter_mut().flat_map(|v| &mut v.open) {
            o.what.iter_mut().for_each(|name| *name = in_unit(d, first, name));
            // In a sentence the names stand between two of these.
            o.why = o
                .why
                .split('`')
                .enumerate()
                .map(|(i, s)| if i % 2 == 1 { in_unit(d, first, s) } else { s.into() })
                .collect::<Vec<_>>()
                .join("`");
        }
        Some(json!({ "device": b.device, "units": b.units, "verdict": verdict }))
    };
    all.iter().filter_map(one).collect()
}

/// The boards of a machine as a section of its `order.md`.
pub fn boards(m: &Machine, all: &[Boards]) -> String {
    let mut s = "\n## The boards\n\n\
                 Each was judged alone, once for all units that are such a board, and the machine takes that over from its package: what only the whole can\n\
                 do wrong was judged with the whole. A package belongs to one source, so a changed board is judged again and no other.\n\n"
        .to_string();
    for b in all {
        let _ = writeln!(s, "- {}", b.line());
    }
    let open = || all.iter().filter_map(|b| b.verdict.as_ref().filter(|v| !v.open.is_empty()).map(|v| (b, v)));
    if open().next().is_some() {
        s += "\nWhat nobody has judged of them:\n\n";
    }
    for (b, v) in open() {
        let Some((first, d)) = b.units.first().and_then(|u| Some((u, &m.designs[m.units.iter().find(|x| x.name == *u)?.design]))) else {
            continue;
        };
        let same = match b.units.len() {
            1 => String::new(),
            n => format!(", and the same on the other {}", if n == 2 { "one".into() } else { (n - 1).to_string() }),
        };
        let _ = writeln!(s, "- on `{first}`{same}:");
        for o in &v.open {
            let _ = writeln!(s, "  - {}", o.line(|name| in_unit(d, first, name)));
        }
    }
    s
}

/// What something on a board is called in the machine: `esd +8kV on plug.P1` of the unit `tip1` is `esd +8kV on tip1/plug.P1`.
pub fn in_unit(d: &Design, unit: &str, name: &str) -> String {
    let known = |word: &str| {
        let mut word = word;
        loop {
            if d.part_by_path(word).is_some() || d.net_by_name(word).is_some() {
                return true;
            }
            match word.rsplit_once('.') {
                Some((before, _)) => word = before,
                None => return false,
            }
        }
    };
    let one = |word: &str| {
        let bare = word.trim_matches(AROUND);
        if !bare.is_empty() && known(bare) { word.replacen(bare, &format!("{unit}/{bare}"), 1) } else { word.to_string() }
    };
    name.split(' ').map(one).collect::<Vec<_>>().join(" ")
}

/// What is asked of the boards of a machine with these names: for each device that is asked the names there, none for all that it has. Everything of
/// every device if there are no names. The inner `Err` is a name that is about no unit.
pub fn asked(m: &Machine, names: &[String]) -> Result<BTreeMap<usize, Vec<String>>, String> {
    if names.is_empty() {
        return Ok((0..m.designs.len()).map(|design| (design, Vec::new())).collect());
    }
    let mut out: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut whole = BTreeSet::new();
    for name in names {
        let (unit, own) = of_unit(m, name).ok_or_else(|| name.clone())?;
        let design = m.units[unit].design;
        let all = out.entry(design).or_default();
        if own.is_empty() {
            whole.insert(design);
        } else if !all.contains(&own) {
            all.push(own);
        }
    }
    whole.iter().for_each(|design| drop(out.insert(*design, Vec::new())));
    Ok(out)
}

/// Does something with the project of each of these devices, and says what came of it under the names of the units.
pub fn each_board(
    c: &CompiledMachine,
    m: &Machine,
    asked: &BTreeMap<usize, Vec<String>>,
    ctx: &mut Context,
    out: &mut Outcome,
    mut ask: impl FnMut(&[String], &mut Context) -> Done,
) -> Result<Vec<Value>, Diags> {
    let mut all = Vec::new();
    for (&design, names) in asked {
        if ctx.cancelled() {
            break;
        }
        let (used, d) = (&c.devices[design], &m.designs[design]);
        let units: Vec<&str> = m.units.iter().filter(|u| u.design == design).map(|u| u.name.as_str()).collect();
        let Some(first) = units.first() else { continue };
        let mut progress = |line: &str| (ctx.progress)(&format!("{}: {line}", used.place));
        let mut inner = Context { dir: used.project.root.clone(), progress: &mut progress, cancel: ctx.cancel.clone() };
        let mut made = ask(names, &mut inner).unwrap_or_else(|diags| Outcome { refused: true, diags, ..Outcome::default() });
        for x in &mut made.diags.0 {
            x.subject.iter_mut().for_each(|s| *s = in_unit(d, first, s));
        }
        (out.failed, out.refused) = (out.failed || made.failed, out.refused || made.refused);
        let mut result = std::mem::take(&mut made.result);
        in_machine(d, first, &mut result);
        let text = adopted(used, made, out).replace("build/", &format!("{}/build/", used.place));
        let same = if units.len() > 1 {
            format!(", and the same for the other {} that are `{}`", units.len() - 1, used.place)
        } else {
            String::new()
        };
        let _ = writeln!(out.text, "{first}{same}:");
        for line in text.lines() {
            let _ = writeln!(out.text, "  {}", in_unit(d, first, line));
        }
        all.push(json!({ "device": used.place, "units": units, "result": result }));
    }
    Ok(all)
}

/// The names in a result as the machine calls them.
fn in_machine(d: &Design, unit: &str, result: &mut Value) {
    const NAMES: [&str; 6] = ["name", "part", "same", "same_as", "partner", "reproduce"];
    let called = |v: &mut Value| {
        if let Value::String(s) = v {
            *s = in_unit(d, unit, s);
        }
    };
    match result {
        Value::Array(all) => all.iter_mut().for_each(|v| in_machine(d, unit, v)),
        Value::Object(all) => {
            for (key, v) in all {
                match v {
                    Value::Array(names) if NAMES.contains(&key.as_str()) => names.iter_mut().for_each(called),
                    Value::String(_) if NAMES.contains(&key.as_str()) => called(v),
                    _ => in_machine(d, unit, v),
                }
            }
        }
        _ => {}
    }
}

/// A name that is about none of its units.
pub fn no_unit(m: &Machine, name: &str, example: &str) -> Diag {
    let units: Vec<&str> = m.units.iter().take(8).map(|u| u.name.as_str()).collect();
    let more = if m.units.len() > units.len() { ", .." } else { "" };
    let unit = units.first().copied().unwrap_or("unit");
    Diag::error("E040", format!("`{name}` is about no board of this machine")).help(format!(
        "write the unit before the part, `{unit}/{example}`, or `{unit}` for all of it; there are {}{more}",
        units.join(", ")
    ))
}

/// The unit that a name is about, and what that is called on its board, which is empty for all of it: the reverse of [`in_unit`].
pub fn of_unit(m: &Machine, name: &str) -> Option<(UnitId, String)> {
    let start = |word: &str| word.len() - word.trim_start_matches(AROUND).len();
    let own = |word: &str, unit: &str| {
        let (before, word) = word.split_at(start(word));
        Some(format!("{before}{}", word.strip_prefix(unit)?.strip_prefix('/')?))
    };
    let about = |u: &str| name == u || name.split(' ').any(|word| own(word, u).is_some());
    let (id, unit) = m.units.iter().enumerate().filter(|(_, u)| about(&u.name)).max_by_key(|(_, u)| u.name.len())?;
    let words = name.split(' ').map(|word| own(word, &unit.name).unwrap_or_else(|| word.to_string()));
    Some((id, if name == unit.name { String::new() } else { words.collect::<Vec<_>>().join(" ").trim().to_string() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Found, Project, compile, compile_machine};

    fn example(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name)
    }

    #[test]
    fn names_in_a_machine() {
        let Ok(Found::Machine(project)) = Found::load(&example("lever")) else { panic!("no machine") };
        let c = compile_machine(&project);
        let m = c.machine.unwrap();
        let tip = m.units.iter().position(|u| u.name == "tip").unwrap();
        let d = m.design(tip);
        for (own, there) in [
            ("esd +8kV on plug.P1", "esd +8kV on tip/plug.P1"),
            ("miswire plug.P2 to V5 (5V) for 1s", "miswire tip/plug.P2 to tip/V5 (5V) for 1s"),
            ("ldo.VIN to ldo.VOUT", "tip/ldo.VIN to tip/ldo.VOUT"),
            ("`held` short", "`tip/held` short"),
            ("supply slow", "supply slow"),
            ("held, ldo.VIN (r1)", "tip/held, tip/ldo.VIN (tip/r1)"),
        ] {
            assert_eq!(in_unit(d, "tip", own), there);
            let found = of_unit(&m, there);
            assert_eq!(found, (own != there).then(|| (tip, own.to_string())), "{there}");
        }
        assert_eq!(of_unit(&m, "tip"), Some((tip, String::new())));
        assert_eq!(of_unit(&m, "tip/esd"), Some((tip, "esd".into())));
        assert_eq!((of_unit(&m, "tipsy/esd"), of_unit(&m, "esd")), (None, None));

        let names = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (hub, design) = (m.units[1 - tip].design, m.units[tip].design);
        assert_eq!(asked(&m, &[]).unwrap(), [(hub, vec![]), (design, vec![])].into());
        assert_eq!(asked(&m, &names(&["tip/held", "tip/ldo", "tip/held"])).unwrap(), [(design, names(&["held", "ldo"]))].into());
        // All of it is more than one of its parts, whichever comes first.
        assert_eq!(asked(&m, &names(&["tip/held", "tip"])).unwrap(), [(design, vec![])].into());
        assert_eq!(asked(&m, &names(&["tip/held", "held"])), Err("held".into()));
    }

    #[test]
    fn the_diode_of_a_converter() {
        let d = compile(&Project::load(&example("brain")).unwrap()).design.unwrap();
        let run = |fidelity| SimReport {
            scenario: "works".into(),
            fidelity,
            passed: true,
            seconds: 1.0,
            host_seconds: 1.0,
            checks: Vec::new(),
            nodes: Vec::new(),
        };
        let found = by_mean(&d, &[run(Fidelity::Fine)]);
        let told: Vec<(&str, &[String])> = found.0.iter().map(|x| (x.code.as_str(), &x.subject[..])).collect();
        assert_eq!(told, [("P017", &["catch".to_string(), "buck".to_string()][..])]);
        assert!(by_mean(&d, &[run(Fidelity::Exact)]).0.is_empty());
    }

    #[test]
    fn what_is_read_of_boards() {
        let why = "no scenario would notice".to_string();
        let v = BoardVerdict {
            scenarios: vec!["touched".into()],
            promises: 1,
            attacks: 30,
            faults: None,
            found_by_test: Some(0.874),
            open: vec![Open { what: vec!["esd +8kV on plug.P1".into()], why }, Open { what: Vec::new(), why: "how it smells".into() }],
        };
        let units = |n: usize| (1..=n).map(|i| format!("tip{i}")).collect::<Vec<_>>();
        let b = |n, verdict, why| Boards { device: "tip".into(), units: units(n), package: None, verdict, why };
        assert_eq!(
            b(60, Some(v.clone()), None).line(),
            "tip (tip1 to tip60, 60 in all): judged alone, 1 scenario passed, 30 attacks survived, its test finds 87 %, 2 things that nobody has judged"
        );
        assert_eq!(
            b(1, None, Some("there is no package in build/fab".into())).line(),
            "tip (tip1): NOT JUDGED, there is no package in build/fab"
        );
        assert_eq!(section(&v), "\n## What nobody has judged\n\n- `esd +8kV on plug.P1`: no scenario would notice\n- how it smells\n");
        let many = Open { what: (0..14).map(|i| i.to_string()).collect(), why: "x".into() };
        assert!(many.line(str::to_string).ends_with("`11` and 2 more: x"));
    }
}
