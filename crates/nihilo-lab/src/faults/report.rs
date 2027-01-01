//! What is said about the faults of a device.

use super::play::Seen;
use super::told::Told;
use super::{Crew, FaultsOptions, Known, ROUNDS, left_out};
use crate::kept::Kept;
use nihilo_ir::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// What becomes of a device, the worst first.
/// What is smaller counts as nothing where it is printed, in the unit of the promise.
const SMALLEST: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// A promise is broken.
    Dangerous,
    /// Nobody can say.
    Undecided,
    /// Safe, but nobody was told, and then a second fault is dangerous.
    Untold,
    /// Somebody was told, and safe.
    Noticed,
    Harmless,
    /// Nothing moved in any story.
    Unseen,
    /// Not played.
    LeftOut,
}

impl Verdict {
    pub fn words(self) -> &'static str {
        match self {
            Verdict::Dangerous => "dangerous",
            Verdict::Undecided => "not decided",
            Verdict::Untold => "safe, but nobody was told",
            Verdict::Noticed => "noticed, and safe",
            Verdict::Harmless => "harmless",
            Verdict::Unseen => "no story shows it",
            Verdict::LeftOut => "left out",
        }
    }
}

/// One circuit that a fault makes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// The first name in the alphabet, then those that come to the same.
    pub name: String,
    pub same: Vec<String>,
    pub part: String,
    pub element: Option<String>,
    pub mode: String,
    pub share: Option<f64>,
    pub source: String,
    pub verdict: Verdict,
    /// As written, with its `when`.
    pub promise: Option<String>,
    /// Of `any`: the part that is too warm.
    pub at_part: Option<String>,
    pub seen: Option<f64>,
    pub limit: Option<f64>,
    pub unit: Option<Unit>,
    pub story: String,
    /// Seconds of the story.
    pub fault_at: f64,
    /// `just before `set estop.out 0``
    pub moment: String,
    pub broken_at: Option<f64>,
    pub told: Option<Told>,
    /// Only when it was started again.
    pub told_later: bool,
    /// What broke because of it, one after the other.
    pub then: Vec<String>,
    /// Why: `u.PC2: driven current of 90mA, the limit is 25mA`
    pub because: Option<String>,
    /// The second fault, or the accident, with which it is dangerous.
    pub partner: Option<String>,
    /// The net that differs most from the sound device: its name, there and here.
    pub net: Option<(String, f64, f64)>,
    /// Why it is not decided or left out.
    pub why: Option<String>,
    pub excluded: Option<String>,
    pub runs: usize,
    /// The switches of its image alone break a promise of the sound device.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_switches: bool,
    /// Faults after it or beside it whose circuit is too slow to be played, or breaks a promise by its switches alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub too_slow: Vec<String>,
    #[serde(skip)]
    pub origin: Option<Span>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FaultsReport {
    pub device: String,
    /// Single faults, the parts that have them, and the circuits which these make.
    pub faults: usize,
    pub parts: usize,
    pub circuits: usize,
    pub stories: usize,
    pub promises: usize,
    /// Stories with several devices, which are not played.
    pub passed_over: Vec<String>,
    /// The moments, the first of which every circuit was played at.
    pub moments: Vec<String>,
    pub rounds: usize,
    pub rows: Vec<Row>,
    pub runs: usize,
    pub simulated: f64,
    #[serde(skip)]
    pub diags: Diags,
}

pub fn unit(p: &Promise) -> Unit {
    match p.what {
        Promised::Volts { .. } => Unit::Volt,
        Promised::Amps { .. } => Unit::Ampere,
        Promised::Frequency { .. } => Unit::Hertz,
        Promised::Temperature { .. } | Promised::AnyTemperature => Unit::Celsius,
    }
}

impl Crew<'_> {
    pub(super) fn report(&self, o: &FaultsOptions, known: &BTreeMap<usize, Known>, excluded: &BTreeMap<usize, &Exclusion>) -> FaultsReport {
        let mut rows: Vec<Row> = known.iter().map(|(case, k)| self.row(*case, k, excluded)).collect();
        rows.sort_by(|a, b| a.verdict.cmp(&b.verdict).then(a.name.cmp(&b.name)));
        let parts = (0..self.d.parts.len()).filter(|i| self.faults.iter().any(|f| f.part == *i)).count();
        let mut out = FaultsReport {
            device: self.d.name.clone(),
            faults: self.faults.len(),
            parts,
            circuits: self.cases.len(),
            stories: self.stories.len(),
            promises: self.player.lines.len(),
            passed_over: self.d.scenarios.iter().filter(|s| s.nodes > 1).map(|s| s.name.clone()).collect(),
            moments: self.moments.iter().map(|m| self.moment(m)).collect(),
            rounds: o.rounds,
            rows,
            runs: known.values().map(|k| k.count).sum(),
            simulated: known.values().map(|k| k.simulated).sum(),
            diags: Diags::default(),
        };
        out.diags = out.found(self.player.safety);
        out
    }

    fn moment(&self, m: &super::Moment) -> String {
        format!("at {} of `{}`, {}", format_si(m.at, Unit::Second), self.stories[m.story].sc.name, m.why)
    }

    fn row(&self, case: usize, k: &Known, excluded: &BTreeMap<usize, &Exclusion>) -> Row {
        let c = &self.cases[case];
        let f = &self.faults[c.faults[0]];
        let broken = k.runs.iter().find(|r| r.2.breach.is_some());
        // Put in before the start, it is there at the next one.
        let starts = |r: &&(usize, Vec<String>, Seen)| self.moments[r.0].at == 0.0;
        let told_in = |later: bool| k.runs.iter().filter(|r| r.2.told.is_some()).find(|r| starts(r) == later);
        let told = told_in(false).or_else(|| told_in(true));
        let open = k.runs.iter().find(|r| r.2.open.is_some() || r.2.failed.is_some());
        let second = k.second.as_ref();
        let verdict = if broken.is_some() {
            Verdict::Dangerous
        } else if k.runs.is_empty() || left_out(k) {
            Verdict::LeftOut
        } else if second.is_some_and(|(by, _)| by == "the next start") {
            Verdict::Dangerous
        } else if k.undecided() {
            Verdict::Undecided
        } else if second.is_some() {
            Verdict::Untold
        } else if k.told() {
            Verdict::Noticed
        } else if k.runs.iter().any(|r| r.2.moved.is_some()) {
            Verdict::Harmless
        } else {
            Verdict::Unseen
        };
        let main = broken.or(open).or(told).or(k.runs.iter().find(|r| r.2.moved.is_some())).or(k.runs.first());
        let empty = Seen::default();
        let shown = second.filter(|_| broken.is_none()).map(|s| &s.1).or(main.map(|r| &r.2)).unwrap_or(&empty);
        let breach = shown.breach.as_ref().or(shown.open.as_ref());
        let line = breach.map(|b| &self.player.lines[b.line]);
        let promise = line.map(|l| match l.demand {
            Some(i) => format!("{} after `{}`", l.promise.text, self.player.safety.demands[i].text),
            None => l.promise.text.clone(),
        });
        let moment = main.map(|r| &self.moments[r.0]);
        let moved = main.and_then(|r| r.2.moved.as_ref());
        let here = main.and_then(|r| r.2.told.clone());
        // The words about a run that broke a promise are about that run only.
        let told_here = if broken.is_some() { here } else { told.and_then(|r| r.2.told.clone()) };
        Row {
            name: f.name.clone(),
            same: c.faults[1..].iter().map(|f| self.faults[*f].name.clone()).collect(),
            part: self.d.parts[f.part].path.clone(),
            element: f.element.clone(),
            mode: f.mode.clone(),
            share: f.share,
            source: f.source.clone(),
            verdict,
            promise,
            at_part: breach.and_then(|b| b.part).map(|p| self.d.parts[p].path.clone()),
            seen: breach.map(|b| b.seen),
            limit: breach.map(|b| b.limit),
            unit: line.map(|l| unit(l.promise)),
            story: moment.map_or(String::new(), |m| self.stories[m.story].sc.name.clone()),
            fault_at: moment.map_or(0.0, |m| m.at),
            moment: moment.map_or(String::new(), |m| m.why.clone()),
            broken_at: breach.map(|b| b.at),
            told_later: told_here.as_ref().map_or(k.later.is_some(), |_| told.is_some_and(|r| starts(&r)) && broken.is_none()),
            told: told_here.or(k.later.clone()),
            because: main.filter(|r| !r.1.is_empty()).and_then(|m| {
                let first = k.runs.iter().find(|r| r.0 == m.0 && r.2.way == m.2.way && r.1.is_empty() && r.2.overload.is_some())?;
                Some(first.2.overload.as_ref()?.text.clone())
            }),
            then: main.map_or(Vec::new(), |r| r.1.clone()),
            partner: second.map(|s| s.0.clone()),
            net: moved.map(|m| (self.d.nets[m.net].name.clone(), m.sound, m.seen)),
            why: main.and_then(|r| r.2.failed.as_ref()).map(|e| e.message.clone()),
            by_switches: main.and_then(|r| r.2.failed.as_ref()).is_some_and(|e| e.code == "H002"),
            excluded: c.faults.iter().find_map(|f| excluded.get(f)).map(|x| x.reason.clone()),
            runs: k.count,
            too_slow: k.slow.iter().cloned().collect(),
            origin: self.d.parts[f.part].origin.clone(),
        }
    }
}

impl FaultsReport {
    /// Kept with the places of its rows in the source, which nobody prints.
    pub(super) fn keep(&self, store: &Kept, name: &str) {
        store.put(name, &(self, self.rows.iter().map(|r| &r.origin).collect::<Vec<_>>()));
    }

    /// One that was kept, with all that it finds.
    pub(super) fn kept(store: &Kept, name: &str, safety: &Safety) -> Option<FaultsReport> {
        let (mut r, origins): (FaultsReport, Vec<Option<Span>>) = store.get(name)?;
        r.rows.iter_mut().zip(origins).for_each(|(row, origin)| row.origin = origin);
        r.diags = r.found(safety);
        Some(r)
    }

    fn found(&self, safety: &Safety) -> Diags {
        let r = self;
        let mut out = Diags::default();
        let after_start = safety.second_fault_after_start;
        for row in r.rows.iter().filter(|r| r.excluded.is_none()) {
            let said = |text: String| Diag::warning("H008", text).at_opt(row.origin.as_ref());
            match row.verdict {
                Verdict::Dangerous => {
                    out.push(Diag { severity: Severity::Error, code: "H003".into(), ..said(row.danger()) }.help(row.circumstances()))
                }
                Verdict::Untold => {
                    let by = row.partner.as_deref().unwrap_or("");
                    let text = format!("nobody is told of `{}`, and then {by} is dangerous: {}", row.names(), row.numbers());
                    let (severity, code) = if after_start { (Severity::Error, "H011") } else { (Severity::Warning, "H004") };
                    out.push(
                        Diag { severity, code: code.into(), ..said(text) }.help("let the device try this part at each start and say so"),
                    );
                }
                Verdict::Undecided => {
                    let why = match (&row.why, row.broken_at) {
                        (Some(why), _) => why.clone(),
                        (None, Some(at)) => format!("{} and on its way after {}", row.numbers(), format_si(at, Unit::Second)),
                        (None, None) => String::new(),
                    };
                    let d = said(format!("not decided: `{}`: {why}", row.names()));
                    out.push(if row.by_switches {
                        // Nobody knows what else is hidden there, so this is not passed over.
                        Diag { severity: Severity::Error, ..d }.help(BY_SWITCHES)
                    } else {
                        d.help("a story that begins nearer to where it ends")
                    });
                }
                _ => {}
            }
        }
        for x in &safety.exclude {
            let needs = |r: &&Row| r.excluded.as_deref() == Some(&x.reason) && r.verdict < Verdict::Noticed;
            let mine = r.rows.iter().filter(|r| r.excluded.as_deref() == Some(&x.reason)).count();
            if mine > 0 && r.rounds >= ROUNDS && !r.rows.iter().any(|r| needs(&r)) {
                let text = format!("`exclude {}` is not needed: harmless", x.fault);
                out.push(Diag::note("H006", text).at_opt(x.origin.as_ref()).help("take it out"));
            }
        }
        let names = |v: Verdict| -> Vec<&str> { r.rows.iter().filter(|r| r.verdict == v).map(|r| r.name.as_str()).collect() };
        let unseen = names(Verdict::Unseen);
        if !unseen.is_empty() {
            let text = format!("no story shows what these faults do: {}", super::list::some(&unseen));
            out.push(Diag::note("H009", text).help("write a scenario that needs the part"));
        }
        let mut left: Vec<String> = Vec::new();
        let not_played: Vec<&str> =
            r.rows.iter().filter(|r| r.verdict == Verdict::LeftOut && r.why.is_some()).map(|r| r.name.as_str()).collect();
        if !not_played.is_empty() {
            left.push(format!("{}, which cannot be played yet", super::list::some(&not_played)));
        }
        if !r.passed_over.is_empty() {
            left.push(format!("scenarios with several devices: {}", r.passed_over.join(", ")));
        }
        let slow: std::collections::BTreeSet<&str> = r.rows.iter().flat_map(|r| &r.too_slow).map(String::as_str).collect();
        if !slow.is_empty() {
            let slow: Vec<&str> = slow.into_iter().collect();
            let with: Vec<&str> = r.rows.iter().filter(|r| !r.too_slow.is_empty()).map(|r| r.name.as_str()).collect();
            left.push(format!("{} after or beside {}: {NOT_WITH_BOTH}", super::list::some(&slow), super::list::some(&with)));
        }
        left.extend(r.left_by_rounds());
        if !left.is_empty() {
            let d = Diag::warning("H010", format!("left out: {}", left.join("; ")));
            out.push(if r.rounds < ROUNDS { d.help("without `--rounds` everything is played") } else { d });
        }
        out
    }
}

const BY_SWITCHES: &str = "a promise that a contact of some milliohms breaks needs more room; if it has that, the fault is one of Nihilo";
const NOT_WITH_BOTH: &str = "with both the simulation is too slow, since each pulse of a converter has to be played, or its switches alone break \
                             a promise";

impl Row {
    /// `gripper.SIGNAL to VSERVO`, then `both.Y to V3V3`
    fn names(&self) -> String {
        std::iter::once(&self.name).chain(&self.then).cloned().collect::<Vec<_>>().join("`, then `")
    }

    /// `VSERVO 11.3 V, promised is ..4V within 100ms`
    fn numbers(&self) -> String {
        let (Some(seen), Some(unit), Some(promise)) = (self.seen, self.unit, &self.promise) else { return String::new() };
        let part = self.at_part.as_ref().map_or(String::new(), |p| format!("{p} "));
        // Whoever reads this has no use for the last digits of a solver.
        let seen = if seen.abs() < SMALLEST { 0.0 } else { seen };
        format!("{part}{}, promised is {promise}", format_si(seen, unit))
    }

    fn danger(&self) -> String {
        let at_start = if self.partner.is_some() { " at the next start" } else { "" };
        format!("`{}` is dangerous{at_start}: {}", self.names(), self.numbers())
    }

    fn circumstances(&self) -> String {
        let told = match &self.told {
            Some(t) => format!("{} {} after {}", t.by, t.what, format_si(t.after, Unit::Second)),
            None => "nobody was told".into(),
        };
        let because = self.because.as_ref().map_or(String::new(), |b| format!("; {b}"));
        format!(
            "put in at {} of `{}`, {}{because}; {told}. A second way to switch off helps, `accidents` if the world outside is at fault in this story, or \
             `exclude` with a reason",
            format_si(self.fault_at, Unit::Second),
            self.story,
            self.moment
        )
    }
}

impl FaultsReport {
    pub fn count(&self, v: Verdict) -> usize {
        self.rows.iter().filter(|r| r.verdict == v && r.excluded.is_none()).count()
    }

    fn left_by_rounds(&self) -> Option<String> {
        let what = ["the first moment", "all other moments", "the next start and second faults", "what is excluded"];
        (self.rounds < ROUNDS).then(|| what[self.rounds..].join(", "))
    }

    /// The sentences around the diagnostics on a terminal.
    pub fn summary(&self) -> String {
        let mut out = format!(
            "{} of {} make {}. {}, {}; the sound device keeps {}.\n",
            many(self.faults, "single fault"),
            many(self.parts, "part"),
            many(self.circuits, "different circuit"),
            many(self.stories, "story"),
            many(self.promises, "promise"),
            if self.promises == 1 { "it" } else { "them" }
        );
        let all = [
            Verdict::Dangerous,
            Verdict::Undecided,
            Verdict::Untold,
            Verdict::Noticed,
            Verdict::Harmless,
            Verdict::Unseen,
            Verdict::LeftOut,
        ];
        let counts: Vec<String> =
            all.iter().map(|v| (self.count(*v), v.words())).filter(|(n, _)| *n > 0).map(|(n, w)| format!("{n} {w}")).collect();
        let excluded = self.rows.iter().filter(|r| r.excluded.is_some()).count();
        let _ = write!(out, "{}", counts.join("   "));
        if excluded > 0 {
            let _ = write!(out, "   {excluded} excluded");
        }
        let _ = writeln!(out, "   {}", many(self.runs, "run"));
        out
    }

    /// All that was not played, one line each.
    fn left_out(&self) -> Vec<String> {
        let mine = || self.rows.iter().filter(|r| r.excluded.is_none());
        let why = |r: &Row| r.why.as_ref().map_or(format!("`{}`", r.name), |w| format!("`{}`: {w}", r.name));
        let mut left: Vec<String> = mine().filter(|r| r.verdict == Verdict::LeftOut).map(why).collect();
        left.extend(mine().filter(|r| !r.too_slow.is_empty()).map(|r| {
            let second = r.too_slow.join("`, `");
            format!("`{second}` after or beside `{}`: {NOT_WITH_BOTH}", r.name)
        }));
        left.extend(self.passed_over.iter().map(|s| format!("scenario `{s}`: it has several devices")));
        left.extend(self.left_by_rounds());
        left
    }

    /// Everything about which nobody can say what it does, for whoever is about to order: what was not played, and what came to no verdict.
    pub fn open(&self) -> Vec<String> {
        let undecided = self.rows.iter().filter(|r| r.excluded.is_none() && r.verdict == Verdict::Undecided);
        let mut all: Vec<String> = undecided
            .map(|r| format!("`{}`: {}", r.names(), r.why.clone().unwrap_or_else(|| format!("{}, and on its way", r.numbers()))))
            .collect();
        all.extend(self.left_out());
        all
    }

    /// `faults.md`
    pub fn page(&self) -> String {
        let mut out = format!("# What happens when one part of {} breaks\n\n{}\n", self.device, self.summary());
        out.push_str(
            "| Fault | Put in | What was seen | Told | Net that differs most | Share | Verdict |\n|---|---|---|---|---|---|---|\n",
        );
        let cell = |s: &str| s.replace('|', "\\|").replace('\n', " ");
        for r in self.rows.iter().filter(|r| !matches!(r.verdict, Verdict::Unseen | Verdict::LeftOut) && r.excluded.is_none()) {
            let name = match r.same.as_slice() {
                [] => format!("`{}`", r.names()),
                same => format!("`{}`, the same as `{}`", r.names(), same.join("`, `")),
            };
            let put = format!("{} of `{}`, {}", format_si(r.fault_at, Unit::Second), r.story, r.moment);
            let seen = match (&r.partner, r.seen) {
                (Some(by), _) => format!("nothing. Then {by}: {}", r.numbers()),
                (None, Some(_)) if r.because.is_some() => format!("{}. {}", r.because.as_deref().unwrap_or(""), r.numbers()),
                (None, Some(_)) => format!("{}, from {} on", r.numbers(), format_si(r.broken_at.unwrap_or(0.0), Unit::Second)),
                _ => r.why.clone().unwrap_or_else(|| "every promise holds".into()),
            };
            let told = r.told.as_ref().map_or("nobody".into(), |t| {
                let later = if r.told_later { " at the next start" } else { "" };
                format!("{} {}{later}, {} after it", t.by, t.what, format_si(t.after, Unit::Second))
            });
            let net = r
                .net
                .as_ref()
                .map_or(String::new(), |(n, a, b)| format!("{n}: {} instead of {}", format_si(*b, Unit::Volt), format_si(*a, Unit::Volt)));
            let share = r.share.map_or(String::new(), |s| format!("{:.0} %, {}", s * 100.0, r.source));
            let strong = if r.verdict == Verdict::Dangerous { "**dangerous**" } else { r.verdict.words() };
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {strong} |",
                cell(&name),
                cell(&put),
                cell(&seen),
                cell(&told),
                cell(&net),
                cell(&share)
            );
        }
        let list = |out: &mut String, title: &str, items: Vec<String>| {
            if !items.is_empty() {
                let _ = writeln!(out, "\n## {title}\n");
                items.iter().for_each(|i| {
                    let _ = writeln!(out, "- {i}");
                });
            }
        };
        let excluded = |r: &Row| {
            let would = match r.verdict {
                Verdict::Dangerous | Verdict::Untold | Verdict::Undecided => format!("would be {}: {}", r.verdict.words(), r.numbers()),
                Verdict::LeftOut => "not played".into(),
                v => format!("would be {}", v.words()),
            };
            Some(format!("`{}`: {would}. The reason in the source: {}", r.name, r.excluded.as_ref()?))
        };
        list(&mut out, "Excluded", self.rows.iter().filter_map(excluded).collect());
        let named = |v: Verdict| self.rows.iter().filter(move |r| r.verdict == v && r.excluded.is_none());
        list(&mut out, "No story shows what these do", named(Verdict::Unseen).map(|r| format!("`{}`", r.name)).collect());
        list(&mut out, "Left out", self.left_out());
        list(&mut out, "The moments, at the first of which each fault was put in", self.moments.clone());
        let _ = write!(out, "\n{CLOSING}\n");
        out
    }
}

fn many(n: usize, what: &str) -> String {
    match (n, what.strip_suffix('y')) {
        (1, _) => format!("1 {what}"),
        (_, Some(stem)) => format!("{n} {stem}ies"),
        _ => format!("{n} {what}s"),
    }
}

/// What must not be taken for more than it is.
const CLOSING: &str = "Each fault of this list was put into a simulation, one at a time, and judged by the promises in the source. This is \
no certificate, and no standard is fulfilled by it: no performance level, no SIL, no class of software. It knows no failure rates, no common \
cause such as heat, water or a bad batch, no error in the firmware except that it hangs, no fault that the list lacks and none that no story \
shows. It is as right as the models of its parts.";
