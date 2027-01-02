//! Searches the variants the source allows for those that no other beats.
//!
//! Laws come first, because they cost next to nothing. What they allow is run with
//! `Fast` until it is lost or done. The best are run again with their parts at the
//! ends of their tolerance, and then with `Exact`; who fails there leaves its place
//! to others.

use nihilo_ir::math::Exact as _;
mod bench;
mod cache;
mod front;
mod model;
mod pieces;
mod score;
mod search;
mod source;
mod table;
mod variant;

use crate::plan::spread::{Factor, at_high_edge, pieces, runs};
use crate::{News, Watch};
use bench::{Bench, Job};
use front::{Rated, front};
use nihilo_ir::*;
use nihilo_lang::Project;
use pieces::{Screen, at_ends};
pub use score::metric_unit;
use score::{Verdict, beyond, is_static, name, unmeasurable};
use search::Search;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;
use table::{Ends, Field, Number, Table, numbers as ranges};
use variant::{Pick, Space, spread, tolerance};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvolveOptions {
    pub seed: u64,
    /// How many variants to simulate at most. The best are run again, at the ends of
    /// their tolerance and with `Exact`; that does not count.
    pub budget: usize,
}

impl Default for EvolveOptions {
    fn default() -> Self {
        EvolveOptions { seed: 1, budget: 200 }
    }
}

/// A search and how much of the space it saw.
#[derive(Clone, Debug, PartialEq)]
pub struct Evolution {
    pub report: EvolveReport,
    /// Variants the source allows.
    pub space: usize,
    /// Of these, as many break a law and were not simulated.
    pub unlawful: usize,
    /// As many nobody looked at.
    pub unseen: usize,
    /// Nothing better is expected of those. Otherwise the budget ended the search.
    pub settled: bool,
    /// What the device breaks as it is, when the baseline is not feasible.
    pub faults: Vec<String>,
}

pub fn evolve(p: &Project, d: &Design, o: &EvolveOptions, w: &mut Watch) -> Result<EvolveReport, Diags> {
    explore(p, d, o, w).map(|e| e.report)
}

/// [`evolve`], with an account of what was left out.
pub fn explore(p: &Project, d: &Design, o: &EvolveOptions, w: &mut Watch) -> Result<Evolution, Diags> {
    let start = Instant::now();
    answerable(d, o)?;
    let space = Space::new(p, d)?;
    let bench = Bench::new(p, d, w)?;
    let mut shop = Shop {
        space,
        bench,
        w,
        known: BTreeMap::new(),
        forbidden: BTreeMap::new(),
        screen: None,
        sound: BTreeMap::new(),
        said: Instant::now(),
    };
    let now = shop.now_as_it_is()?;
    let mut search = Search::new(&d.search.goals, &mut shop, o.budget, o.seed)?;
    let front = loop {
        let rows = search.best(&mut shop)?;
        if let Some(front) = shop.confirm(&mut search.t, &rows)? {
            break front;
        }
    };
    let table = search.t;
    if front.is_empty() {
        return Err(shop.nothing_holds(&table)?.into());
    }
    let (baseline, faults) = shop.baseline(&table, now)?;
    let unseen = table.size - table.ruled_out - table.tried() - table.beaten(&front.iter().map(|(row, _)| *row).collect::<Vec<_>>());
    let candidate = |(row, v): &(usize, Verdict)| {
        let choices = shop.space.values(&table.rows[*row].pick);
        Candidate { choices, scores: numbers(v), feasible: true }
    };
    let front: Vec<Candidate> = front.iter().map(candidate).collect();
    let evaluated = shop.known.len();
    let goals = d.search.goals.iter().map(|g| name(d, &g.metric)).collect();
    let report = EvolveReport { goals, baseline, front, evaluated, host_seconds: start.elapsed().as_secs_f64() };
    Ok(Evolution { report, space: table.size, unlawful: table.ruled_out, unseen, settled: search.settled, faults })
}

/// Refuses what no search can answer.
fn answerable(d: &Design, o: &EvolveOptions) -> Result<(), Diags> {
    let mut wrong = Diags::default();
    if d.search.vars.is_empty() {
        wrong
            .push(Diag::error("E080", "the source does not say what may vary").help("write `evolve { vary PART in [..]; minimize cost }`"));
    }
    if o.budget == 0 {
        wrong.push(Diag::error("E084", "a budget of 0 simulates nothing"));
    }
    if d.scenarios.is_empty() {
        let text = "without a scenario nothing shows that a variant still works";
        wrong.push(Diag::error("E083", text).help("write a `scenario` with what the device must do"));
    }
    for g in &d.search.goals {
        if let Some(why) = unmeasurable(d, &g.metric) {
            let line = name(d, &g.metric);
            wrong.push(Diag::error("E082", format!("`{line}` cannot be measured: {why}")).about(line));
        }
    }
    if wrong.0.is_empty() { Ok(()) } else { Err(wrong) }
}

/// Everything variants need to become verdicts.
struct Shop<'a, 'w, 'c> {
    space: Space<'a>,
    bench: Bench,
    w: &'w mut Watch<'c>,
    /// What was simulated.
    known: BTreeMap<Pick, Verdict>,
    /// How many variants each law forbids, with an example.
    forbidden: BTreeMap<String, (usize, Diag)>,
    /// What the pieces of all parts do to the numbers, once somebody has asked.
    screen: Option<Screen>,
    /// How variants fail with some of them, if they do.
    sound: BTreeMap<Pick, Option<Verdict>>,
    /// When there was news.
    said: Instant,
}

impl Field for Shop<'_, '_, '_> {
    fn sizes(&self) -> Vec<usize> {
        self.space.sizes()
    }
    fn log(&self, var: usize, choice: usize) -> f64 {
        self.space.vars()[var].choices[choice].value.value.max(f64::MIN_POSITIVE).ln_()
    }
    fn tolerance(&self, var: usize) -> f64 {
        tolerance(self.space.d, self.space.vars()[var].part)
    }
    fn now(&self) -> Option<Pick> {
        self.space.now()
    }
    fn pledges(&self) -> Vec<Range> {
        score::pledges(self.space.d)
    }
    fn changes(&self, pick: &[usize]) -> usize {
        self.space.changes(pick)
    }

    fn laws(&mut self, picks: &[Pick]) -> Result<Vec<Option<Vec<Option<f64>>>>, Diags> {
        let space = &self.space;
        let scores = |pick: &Pick| {
            let d = space.design(pick)?;
            let scores: Vec<Option<f64>> = d.search.goals.iter().map(|g| score::known(&d, &g.metric)).collect();
            let holds = |(g, s): (&Goal, &Option<f64>)| match (&g.sense, s) {
                (Sense::Within(r), Some(v)) => r.contains(*v),
                (_, s) => s.is_some() || !is_static(&g.metric),
            };
            match d.search.goals.iter().zip(&scores).position(|x| !holds(x)) {
                None => Ok(scores),
                Some(line) => Err(Diags::from(over(&d, line, scores[line]))),
            }
        };
        let total = picks.len();
        let done =
            self.w.each(picks, scores, |n, _| (n % 500 == 0).then(|| News::Far(format!("laws of {n} of {total} variants checked"))))?;
        let mut out = Vec::new();
        for r in done {
            if let Err(why) = &r
                && let Some(first) = why.0.iter().find(|d| d.is_error())
            {
                self.forbidden.entry(first.code.clone() + &first.subject.concat()).or_insert((0, first.clone())).0 += 1;
            }
            out.push(r.ok());
        }
        Ok(out)
    }

    fn measure(&mut self, picks: &[Pick]) -> Result<Vec<Verdict>, Diags> {
        let new: Vec<Pick> = picks.iter().filter(|p| !self.known.contains_key(*p)).cloned().collect();
        let designs = self.designs(&new)?;
        let verdicts = self.run(&designs, Fidelity::Fast, true)?;
        self.known.extend(new.into_iter().zip(verdicts));
        let hold = self.known.values().filter(|v| v.holds()).count();
        self.now_and_then(format!("{} variants simulated, {hold} of them keep limits and promises", self.known.len()));
        Ok(picks.iter().map(|p| self.known[p].clone()).collect())
    }

    fn stretch(&mut self, picks: &[(Pick, Ends)]) -> Result<Vec<Verdict>, Diags> {
        self.now_and_then(format!("the best at the ends of their tolerance: {} runs", picks.len()));
        let designs = self.designs(&picks.iter().map(|(pick, _)| pick.clone()).collect::<Vec<_>>())?;
        let designs: Vec<Design> = designs.iter().zip(picks).map(|(d, (_, ends))| spread(d, ends)).collect();
        let mut verdicts = self.at_the_ends(&designs)?;
        let hold: Vec<usize> = (0..picks.len()).filter(|&k| verdicts[k].holds()).collect();
        let fails = self.with_any_pieces(&hold.iter().map(|&k| picks[k].0.clone()).collect::<Vec<_>>())?;
        for (k, v) in hold.into_iter().zip(fails) {
            verdicts[k] = v.unwrap_or_else(|| verdicts[k].clone());
        }
        Ok(verdicts)
    }

    fn others(&self, number: Number) -> (f64, f64) {
        self.screen.as_ref().map_or((1.0, 1.0), |s| s.others(number))
    }
}

/// Runs this many of those that failed to their end, to say how close they came.
const CLOSEST: usize = 6;
/// Limits closer than this, as a share, are looked at with `Exact`.
const CLOSE: f64 = 0.01;

impl Shop<'_, '_, '_> {
    /// Not more than a line in a second.
    fn now_and_then(&mut self, text: String) {
        if self.said.elapsed().as_secs_f64() > 1.0 {
            self.said = Instant::now();
            self.w.say(text);
        }
    }

    fn designs(&mut self, picks: &[Pick]) -> Result<Vec<Design>, Diags> {
        let space = &self.space;
        self.w.each(picks, |pick| space.design(pick), |_, _| None)?.into_iter().collect()
    }

    /// The fidelity of the final word. Other values and parts leave the bridges and their coils where they are.
    fn fine(&self) -> Fidelity {
        nihilo_native::final_word(self.space.d)
    }

    fn run(&mut self, designs: &[Design], fidelity: Fidelity, short: bool) -> Result<Vec<Verdict>, Diags> {
        self.bench.prepare(&designs.iter().collect::<Vec<_>>(), self.w)?;
        let jobs: Vec<Job> = designs.iter().map(|design| Job { design, fidelity, short }).collect();
        self.bench.run(&jobs, self.w)
    }

    /// Runs devices whose parts are at the ends of their tolerance, with `Exact` where it
    /// is close.
    fn at_the_ends(&mut self, designs: &[Design]) -> Result<Vec<Verdict>, Diags> {
        let mut verdicts = self.run(designs, Fidelity::Fast, true)?;
        let (goals, pledges) = (&self.space.d.search.goals, score::pledges(self.space.d));
        let close: Vec<usize> = (0..designs.len()).filter(|&k| verdicts[k].holds() && near(goals, &pledges, &verdicts[k])).collect();
        let again: Vec<Design> = close.iter().map(|&k| designs[k].clone()).collect();
        for (k, v) in close.into_iter().zip(self.run(&again, self.fine(), false)?) {
            verdicts[k] = v;
        }
        Ok(verdicts)
    }

    /// [`Shop::any_pieces`] for variants that were simulated, each once.
    fn with_any_pieces(&mut self, picks: &[Pick]) -> Result<Vec<Option<Verdict>>, Diags> {
        let new: BTreeSet<Pick> = picks.iter().filter(|p| !self.sound.contains_key(*p)).cloned().collect();
        let new: Vec<Pick> = new.into_iter().collect();
        let designs = self.designs(&new)?;
        let there: Vec<Verdict> = new.iter().map(|p| self.known[p].clone()).collect();
        let fails = self.any_pieces(&designs, &there)?;
        self.sound.extend(new.into_iter().zip(fails));
        Ok(picks.iter().map(|p| self.sound[p].clone()).collect())
    }

    /// Whether these devices, of which `there` says what they do with exact values, hold
    /// with whatever pieces a factory may get of all their parts, not only of those that
    /// vary: how one of each fails, if it does. On one device every value is tried at both
    /// ends; that tells for each number which pieces together move it most, and all
    /// devices are run with those.
    fn any_pieces(&mut self, designs: &[Design], there: &[Verdict]) -> Result<Vec<Option<Verdict>>, Diags> {
        let mut fails: Vec<Option<Verdict>> = vec![None; designs.len()];
        let vars = self.space.vars();
        let varies = |f: &Factor| vars.iter().any(|v| f.part() == Some(v.part));
        let (mut boards, mut owners) = (Vec::new(), Vec::new());
        for (k, d) in designs.iter().enumerate() {
            let factors = pieces(d);
            if factors.iter().all(varies) {
                continue;
            }
            if !self.screen.as_ref().is_some_and(|s| s.fits(&factors)) {
                self.w.say(format!("trying {} values of all parts at both ends of their tolerance", factors.len()));
                let all: Vec<Design> = (0..runs(factors.len())).map(|run| at_ends(d, &factors, |f| at_high_edge(run, f))).collect();
                let verdicts = self.run(&all, Fidelity::Fast, false)?;
                fails[k] = verdicts.iter().find(|v| !v.holds()).cloned();
                self.screen = Some(Screen::new(
                    ranges(&self.space.d.search.goals, &score::pledges(self.space.d)),
                    factors.clone(),
                    varies,
                    &verdicts,
                ));
            }
            for edges in self.screen.iter().flat_map(|s| s.worst(&there[k])) {
                boards.push(at_ends(d, &factors, |f| edges[f]));
                owners.push(k);
            }
        }
        for (k, v) in owners.into_iter().zip(self.at_the_ends(&boards)?).filter(|(_, v)| !v.holds()) {
            fails[k].get_or_insert(v);
        }
        Ok(fails)
    }

    /// The device of the source, run to the end whatever happens.
    fn now_as_it_is(&mut self) -> Result<Verdict, Diags> {
        self.w.say("running the device as it is");
        let now = self.run(std::slice::from_ref(self.space.d), Fidelity::Fast, false)?.remove(0);
        self.bench.pace = Some(now.pace);
        if let Some(pick) = self.space.now() {
            self.known.insert(pick, now.clone());
        }
        Ok(now)
    }

    /// Runs the best with `Exact`, and with other pieces of all parts. Their rows, best first, or nothing when one of them
    /// failed.
    fn confirm(&mut self, t: &mut Table, best: &[usize]) -> Result<Option<Vec<(usize, Verdict)>>, Diags> {
        if best.is_empty() {
            return Ok(Some(Vec::new()));
        }
        self.w.say(format!("running the best {} with `{:?}`", best.len(), self.fine()));
        let picks: Vec<Pick> = best.iter().map(|&i| t.rows[i].pick.clone()).collect();
        let designs = self.designs(&picks)?;
        let verdicts = self.run(&designs, self.fine(), false)?;
        for (&i, v) in best.iter().zip(&verdicts).filter(|(_, v)| !v.holds()) {
            t.rows[i].refute(v);
        }
        if !verdicts.iter().all(Verdict::holds) {
            return Ok(None);
        }
        let mut all = true;
        for (&i, v) in best.iter().zip(self.with_any_pieces(&picks)?) {
            if let Some(v) = v {
                t.rows[i].refute(&v);
                all = false;
            }
        }
        if !all {
            return Ok(None);
        }
        // Once more by the better numbers.
        let models = t.models();
        let rated = best.iter().zip(verdicts).filter_map(|(&i, v)| Some((t.rated(&models, i, &v)?, (i, v))));
        let (ratings, all): (Vec<Rated>, Vec<(usize, Verdict)>) = rated.unzip();
        Ok(Some(front(&ratings).into_iter().map(|k| all[k].clone()).collect()))
    }

    /// What the source says now, with `Exact` like all that is reported, and what is
    /// wrong with it.
    fn baseline(&mut self, t: &Table, now: Verdict) -> Result<(Candidate, Vec<String>), Diags> {
        self.w.say(format!("running the device as it is with `{:?}`", self.fine()));
        let d = self.space.d.clone();
        let exact = self.run(std::slice::from_ref(&d), self.fine(), false)?.remove(0);
        let laws = nihilo_check::check(&d).0.into_iter().filter(Diag::is_error);
        let mut faults: Vec<String> = laws.map(|f| format!("{}: {}", f.code, f.message)).collect();
        faults.extend(wrong(&d, if exact.holds() { &now } else { &exact }));
        if faults.is_empty() {
            let models = t.models();
            let logs: Vec<f64> = d.search.vars.iter().map(|v| d.parts[v.part].value.map_or(0.0, |q| q.value.ln_())).collect();
            let point = t.point(self, &logs);
            let corners: Vec<Design> = t.corners(&models, &point).iter().map(|e| spread(&d, e)).collect();
            let verdicts = self.at_the_ends(&corners)?;
            let lost = match verdicts.into_iter().find(|v| !v.holds()) {
                Some(v) => Some(v),
                None => self.any_pieces(std::slice::from_ref(&d), std::slice::from_ref(&exact))?.remove(0),
            };
            faults.extend(lost.iter().flat_map(|v| wrong(&d, v)).map(|text| text + ", at the ends of its tolerance"));
        }
        let choices = d.search.vars.iter().filter_map(|v| Some((d.parts[v.part].path.clone(), d.parts[v.part].value?))).collect();
        Ok((Candidate { choices, scores: numbers(&exact), feasible: faults.is_empty() }, faults))
    }

    /// Why there is no front.
    fn nothing_holds(&mut self, t: &Table) -> Result<Diag, Diags> {
        let d = self.space.d;
        if t.rows.is_empty() {
            return Ok(self.nothing_allowed(t.size));
        }
        if let Some(why) = t.hopeless() {
            let text = format!("no variant changes that {}: {}", why.code, why.message);
            let help = format!("all of {} variants that got so far have it in common; repair it, or vary what it depends on", t.tried());
            return Ok(Diag { code: "E081".into(), message: text, help: Some(help), ..why.clone() });
        }
        let verdicts: Vec<&Verdict> = t.rows.iter().filter_map(|r| r.verdict.as_ref()).collect();
        // Only runs that came to their end say that there was nothing to see.
        let unseen = |line: usize| verdicts.iter().all(|v| v.scores[line].is_none()) && verdicts.iter().any(|v| !v.cut);
        let mut goals = d.search.goals.iter().enumerate().filter(|(_, g)| !is_static(&g.metric));
        if let Some((_, g)) = goals.find(|(line, _)| unseen(*line)) {
            return Ok(never_seen(d, &g.metric));
        }
        let counts = stopped_by(d, &verdicts);
        let seen: Vec<String> = counts.iter().map(|(what, n)| format!("{n} break {what}")).collect();
        let help = format!("of {} variants simulated {}; vary another part, or let go of a limit", t.tried(), seen.join(", "));
        let (row, v) = self.closest(t)?;
        let ends = if !t.rows[row].ends.is_empty() { " at the ends of its tolerance" } else { "" };
        let text = format!(
            "no variant keeps every limit and promise; the closest is {}{ends}: {}",
            self.space.show(&t.rows[row].pick),
            wrong(d, &v).join("; ")
        );
        let misses: Vec<serde_json::Value> = v.broken.iter().map(|(line, _)| miss(d, *line, v.scores[*line]).1).collect();
        let values = self.space.values(&t.rows[row].pick).into_iter().map(|(p, v)| (p, v.to_string().into()));
        let closest: serde_json::Map<_, _> = values.collect();
        let origin = d.search.vars.first().and_then(|v| v.origin.as_ref());
        Ok(Diag::error("E081", text)
            .at_opt(origin)
            .help(help)
            .data(json!({ "closest": closest, "misses": misses, "broken": counts, "laws": self.laws_broken() })))
    }

    fn laws_broken(&self) -> Vec<serde_json::Value> {
        let laws = self.forbidden.values();
        laws.map(|(n, law)| json!({ "count": n, "code": law.code, "message": law.message })).collect()
    }

    fn nothing_allowed(&self, size: usize) -> Diag {
        let Some((n, law)) = self.forbidden.values().max_by_key(|(n, _)| *n) else {
            return Diag::error("E081", "there is no variant to look at");
        };
        let text = format!("no variant is allowed: {n} of {size} break {}, {}", law.code, law.message);
        Diag { code: "E081".into(), message: text, data: json!({ "laws": self.laws_broken() }), ..law.clone() }
    }

    /// The variant that comes closest to what is asked for, and how it ends when it
    /// is not stopped at the first limit it breaks.
    fn closest(&mut self, t: &Table) -> Result<(usize, Verdict), Diags> {
        let sort = |(i, a): &(usize, &Verdict), (j, b): &(usize, &Verdict)| {
            let far = |v: &Verdict| v.broken.iter().map(|(_, beyond)| *beyond).fold(0.0, f64::max);
            let faults = a.findings.len().cmp(&b.findings.len()).then(far(a).total_cmp(&far(b)));
            faults.then(t.rows[*i].changes.cmp(&t.rows[*j].changes))
        };
        let mut rows: Vec<(usize, &Verdict)> = (0..t.rows.len()).filter_map(|i| Some((i, t.rows[i].verdict.as_ref()?))).collect();
        rows.sort_by(sort);
        // Those that hold with exact values only have been to their end.
        if let Some((i, v)) = rows.first().filter(|(i, _)| !t.rows[*i].ends.is_empty()) {
            return Ok((*i, t.rows[*i].failed.as_ref().unwrap_or(v).clone()));
        }
        let rows: Vec<usize> = rows.into_iter().map(|(i, _)| i).take(CLOSEST).collect();
        let picks: Vec<Pick> = rows.iter().map(|&i| t.rows[i].pick.clone()).collect();
        let designs = self.designs(&picks)?;
        let verdicts = self.run(&designs, Fidelity::Fast, false)?;
        let (row, v) = rows.into_iter().zip(&verdicts).min_by(sort).expect("something was tried");
        Ok((row, v.clone()))
    }
}

/// How many variants each limit, promise and rating stopped.
fn stopped_by(d: &Design, verdicts: &[&Verdict]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for v in verdicts {
        let limits = v.broken.iter().map(|(line, _)| name(d, &d.search.goals[*line].metric));
        // A promise in the words of the source, a rating by its place.
        let finding = |f: &Diag| match f.message.split_once("; seen: ") {
            Some((promise, _)) => promise.to_string(),
            None => format!("{} {}", f.code, f.subject.join(" ")).trim_end().to_string(),
        };
        for what in limits.chain(v.findings.iter().map(finding)) {
            *counts.entry(what).or_default() += 1;
        }
    }
    counts
}

/// A line of the `evolve` block nobody could judge.
fn never_seen(d: &Design, m: &Metric) -> Diag {
    let what = name(d, m);
    let help = match m {
        Metric::RiseTime { .. } => "write a scenario in which the net goes from low to high while its input watches",
        Metric::Ripple { .. } => "write a scenario that leaves the supply alone",
        _ => "write a scenario in which it happens",
    };
    Diag::error("E082", format!("`{what}` was never seen: nothing in the scenarios makes it happen")).about(what).help(help)
}

/// `ripple V3V3` is 112mV, `require` allows ..100mV; for people and for programs.
fn miss(d: &Design, line: usize, score: Option<f64>) -> (String, serde_json::Value) {
    let Goal { metric, sense } = &d.search.goals[line];
    let (what, u) = (name(d, metric), metric_unit(metric));
    let Sense::Within(limit) = sense else { return (what.clone(), json!({ "goal": what })) };
    let is = score.map_or("was not seen".into(), |v| format!("is {}", shown(v, limit, u)));
    let text = format!("`{what}` {is}, `require` allows {}", limit.show(u));
    (text, json!({ "limit": what, "value": score, "allowed": limit }))
}

/// All that a variant breaks, in words.
fn wrong(d: &Design, v: &Verdict) -> Vec<String> {
    let limits = v.broken.iter().map(|(line, _)| miss(d, *line, v.scores[*line]).0);
    limits.chain(v.findings.iter().map(|f| format!("{}: {}", f.code, f.message))).collect()
}

/// Four digits, unless they would hide that a value lies beyond a limit.
fn shown(v: f64, limit: &Range, u: Unit) -> String {
    let short = format_si(v, u);
    let read = Quantity::parse(&short).map_or(f64::NAN, |q| q.value);
    if limit.contains(read) == limit.contains(v) { short } else { format!("{v}{}", u.symbol()) }
}

/// JSON has no way to write what was not measured but `null`, which is what becomes
/// of this.
fn numbers(v: &Verdict) -> Vec<f64> {
    v.scores.iter().map(|s| s.unwrap_or(f64::NAN)).collect()
}

/// Whether a limit holds by so little that `Fast` cannot be trusted with it.
fn near(goals: &[Goal], pledges: &[Range], v: &Verdict) -> bool {
    let limit = goals.iter().zip(&v.scores).any(|(g, s)| match (&g.sense, s) {
        (Sense::Within(r), Some(s)) => beyond(r, *s) > -CLOSE,
        _ => false,
    });
    let promise = |(r, seen): (&Range, &Option<(f64, f64)>)| seen.is_some_and(|(low, high)| beyond(r, low).max(beyond(r, high)) > -CLOSE);
    limit || pledges.iter().zip(&v.pledged).any(promise)
}

/// A limit that needs no simulation to be seen broken.
fn over(d: &Design, line: usize, score: Option<f64>) -> Diag {
    let (text, data) = miss(d, line, score);
    Diag::error("E081", text).about(name(d, &d.search.goals[line].metric)).data(data)
}

#[cfg(test)]
mod tests;
