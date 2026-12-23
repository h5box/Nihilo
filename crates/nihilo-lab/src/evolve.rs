//! Searches the variants the source allows for those that no other beats.
//!
//! Laws come first, because they cost next to nothing. What they allow is run with
//! `Fast` until it is lost or done. The best are run again with their parts at the
//! ends of their tolerance, and then with `Exact`; who fails there leaves its place
//! to the next.

mod bench;
mod cache;
mod front;
mod model;
mod score;
mod search;
mod source;
#[cfg(test)]
mod tests;
mod variant;

use crate::Watch;
use bench::{Bench, Job};
use front::{Rated, front};
use nihilo_ir::*;
use nihilo_lang::Project;
pub use score::metric_unit;
use score::{Verdict, is_static, name, unmeasurable};
use search::{Field, Table, best, search};
use serde_json::json;
use std::collections::BTreeMap;
use std::time::Instant;
use variant::{Pick, Space, spread, tolerance};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvolveOptions {
    pub seed: u64,
    /// How many variants to simulate at most.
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
    let mut shop = Shop { space, bench, w, known: BTreeMap::new(), forbidden: BTreeMap::new(), said: Instant::now() };
    let now = shop.now_as_it_is()?;
    let mut table = search(&d.search.goals, &mut shop, o.budget, o.seed)?;
    let front = shop.confirm(&mut table)?;
    if front.is_empty() {
        return Err(shop.nothing_holds(&table)?.into());
    }
    let baseline = shop.baseline(&table, now)?;
    let unseen = table.size - table.ruled_out - table.tried() - table.beaten(&front.iter().map(|(row, _)| *row).collect::<Vec<_>>());
    let candidate = |(row, v): &(usize, Verdict)| {
        let choices = shop.space.values(&table.rows[*row].pick);
        Candidate { choices, scores: numbers(v), feasible: true }
    };
    let front: Vec<Candidate> = front.iter().map(candidate).collect();
    let evaluated = shop.known.len();
    let goals = d.search.goals.iter().map(|g| name(d, &g.metric)).collect();
    let report = EvolveReport { goals, baseline, front, evaluated, host_seconds: start.elapsed().as_secs_f64() };
    Ok(Evolution { report, space: table.size, unlawful: table.ruled_out, unseen, settled: table.settled })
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
    /// When there was news.
    said: Instant,
}

impl Field for Shop<'_, '_, '_> {
    fn sizes(&self) -> Vec<usize> {
        self.space.sizes()
    }
    fn log(&self, var: usize, choice: usize) -> f64 {
        self.space.vars()[var].choices[choice].value.value.max(f64::MIN_POSITIVE).ln()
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
        let done = self.w.each(picks, scores, |n, _| (n % 500 == 0).then(|| format!("laws of {n} of {total} variants checked")))?;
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
        if self.said.elapsed().as_secs_f64() > 1.0 {
            self.said = Instant::now();
            let hold = self.known.values().filter(|v| v.holds()).count();
            self.w.say(format!("{} variants simulated, {hold} of them keep limits and promises", self.known.len()));
        }
        Ok(picks.iter().map(|p| self.known[p].clone()).collect())
    }
}

/// Runs this many of those that failed to their end, to say how close they came.
const CLOSEST: usize = 6;
/// Limits closer than this, as a share, are looked at with `Exact`.
const CLOSE: f64 = 0.01;

impl Shop<'_, '_, '_> {
    fn designs(&mut self, picks: &[Pick]) -> Result<Vec<Design>, Diags> {
        let space = &self.space;
        self.w.each(picks, |pick| space.design(pick), |_, _| None)?.into_iter().collect()
    }

    fn run(&mut self, designs: &[Design], fidelity: Fidelity, short: bool) -> Result<Vec<Verdict>, Diags> {
        self.bench.prepare(&designs.iter().collect::<Vec<_>>(), self.w)?;
        let jobs: Vec<Job> = designs.iter().map(|design| Job { design, fidelity, short }).collect();
        self.bench.run(&jobs, self.w)
    }

    /// The device of the source, run to the end whatever happens.
    fn now_as_it_is(&mut self) -> Result<Verdict, Diags> {
        self.w.say("running the device as it is");
        let now = self.run(&[self.space.d.clone()], Fidelity::Fast, false)?.remove(0);
        if let Some(pick) = self.space.now() {
            self.known.insert(pick, now.clone());
        }
        Ok(now)
    }

    /// Runs the best at the ends of their tolerance and with `Exact`, until the
    /// front consists of variants that passed. Returns their rows, best first.
    fn confirm(&mut self, t: &mut Table) -> Result<Vec<(usize, Verdict)>, Diags> {
        let mut exact: BTreeMap<usize, Verdict> = BTreeMap::new();
        loop {
            let models = t.models();
            let front = best(t, &models);
            let loose: Vec<usize> = front.iter().copied().filter(|&i| t.rows[i].blur.is_none()).collect();
            if !loose.is_empty() {
                self.w.say(format!("{} of the best run at the ends of their tolerance", loose.len()));
                self.stretch(t, &loose)?;
                continue;
            }
            let new: Vec<usize> = front.iter().copied().filter(|i| !exact.contains_key(i)).collect();
            if new.is_empty() {
                let rated = |i: &usize| t.rerated(*i, &exact[i]);
                let all: Vec<(usize, Rated)> = front.iter().filter_map(|i| Some((*i, rated(i)?))).collect();
                let ratings: Vec<Rated> = all.iter().map(|(_, r)| r.clone()).collect();
                let best = self::front(&ratings).into_iter().map(|k| all[k].0);
                return Ok(best.map(|i| (i, exact[&i].clone())).collect());
            }
            self.w.say(format!("{} of the best run with `Exact`", new.len()));
            let picks: Vec<Pick> = new.iter().map(|&i| t.rows[i].pick.clone()).collect();
            let designs = self.designs(&picks)?;
            for (i, v) in new.into_iter().zip(self.run(&designs, Fidelity::Exact, false)?) {
                if !v.holds() {
                    t.rows[i].refute(&v);
                }
                exact.insert(i, v);
            }
        }
    }

    /// Runs variants with their parts at the ends of their tolerance.
    fn stretch(&mut self, t: &mut Table, rows: &[usize]) -> Result<(), Diags> {
        let models = t.models();
        let picks: Vec<Pick> = rows.iter().map(|&i| t.rows[i].pick.clone()).collect();
        let designs = self.designs(&picks)?;
        let mut corners = Vec::new();
        for (&i, d) in rows.iter().zip(&designs) {
            corners.extend(ends(&t.slopes_at(&models, &t.rows[i].point), d.search.vars.len()).into_iter().map(|e| (i, spread(d, &e))));
        }
        let (of, designs): (Vec<usize>, Vec<Design>) = corners.into_iter().unzip();
        let mut verdicts = self.run(&designs, Fidelity::Fast, true)?;
        let close: Vec<usize> = (0..of.len()).filter(|&k| verdicts[k].holds() && near(&t.goals, &verdicts[k])).collect();
        let again: Vec<Design> = close.iter().map(|&k| designs[k].clone()).collect();
        for (k, v) in close.into_iter().zip(self.run(&again, Fidelity::Exact, false)?) {
            verdicts[k] = v;
        }
        for (i, v) in of.into_iter().zip(verdicts) {
            t.rows[i].stretched(&t.goals, &v);
        }
        Ok(())
    }

    /// What the source says now, with `Exact` like all that is reported.
    fn baseline(&mut self, t: &Table, now: Verdict) -> Result<Candidate, Diags> {
        self.w.say("the device as it is, with `Exact`");
        let d = self.space.d.clone();
        let exact = self.run(&[d.clone()], Fidelity::Exact, false)?.remove(0);
        let mut feasible = now.holds() && exact.holds() && nihilo_check::check(&d).count(Severity::Error) == 0;
        if feasible {
            let models = t.models();
            let logs: Vec<f64> = d.search.vars.iter().map(|v| d.parts[v.part].value.map_or(0.0, |q| q.value.ln())).collect();
            let point = t.point(self, &logs);
            let corners: Vec<Design> = ends(&t.slopes_at(&models, &point), d.search.vars.len()).iter().map(|e| spread(&d, e)).collect();
            feasible = self.run(&corners, Fidelity::Fast, true)?.iter().all(Verdict::holds);
        }
        let choices = d.search.vars.iter().filter_map(|v| Some((d.parts[v.part].path.clone(), d.parts[v.part].value?))).collect();
        Ok(Candidate { choices, scores: numbers(&exact), feasible })
    }

    /// Why there is no front.
    fn nothing_holds(&mut self, t: &Table) -> Result<Diag, Diags> {
        let d = self.space.d;
        let laws: Vec<_> =
            self.forbidden.values().map(|(n, law)| json!({ "count": n, "code": law.code, "message": law.message })).collect();
        if t.rows.is_empty() {
            let Some((n, law)) = self.forbidden.values().max_by_key(|(n, _)| *n) else {
                return Ok(Diag::error("E081", "there is no variant to look at"));
            };
            let text = format!("no variant is allowed: {n} of {} break {}, {}", t.size, law.code, law.message);
            return Ok(Diag { code: "E081".into(), message: text, data: json!({ "laws": laws }), ..law.clone() });
        }
        if let Some(why) = t.hopeless() {
            let text = format!("no variant changes that {}: {}", why.code, why.message);
            let help =
                format!("{} variants far from each other have it in common; repair it first, or vary the part it depends on", t.tried());
            return Ok(Diag { code: "E081".into(), message: text, help: Some(help), ..why.clone() });
        }
        let verdicts: Vec<&Verdict> = t.rows.iter().filter_map(|r| r.verdict.as_ref()).collect();
        for (line, g) in d.search.goals.iter().enumerate().filter(|(_, g)| !is_static(&g.metric)) {
            // Only runs that came to their end say that there was nothing to see.
            let whole = |v: &&&Verdict| v.holds() || v.broken.contains(&(line, f64::INFINITY));
            if verdicts.iter().all(|v| v.scores[line].is_none()) && verdicts.iter().filter(whole).count() > 0 {
                return Ok(never_seen(d, &g.metric));
            }
        }
        let (row, v) = self.closest(t)?;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for v in verdicts {
            let limits = v.broken.iter().map(|(line, _)| name(d, &d.search.goals[*line].metric));
            for what in limits.chain(v.findings.iter().map(|f| format!("{} {}", f.code, f.subject.join(" ")).trim_end().to_string())) {
                *counts.entry(what).or_default() += 1;
            }
        }
        let misses: Vec<(String, serde_json::Value)> = v.broken.iter().map(|(line, _)| miss(d, *line, v.scores[*line])).collect();
        let closest: serde_json::Map<_, _> =
            self.space.values(&t.rows[row].pick).into_iter().map(|(p, v)| (p, v.to_string().into())).collect();
        let mut why: Vec<String> = misses.iter().map(|(text, _)| text.clone()).collect();
        why.extend(v.findings.iter().map(|f| format!("{}: {}", f.code, f.message)));
        let ends = if t.rows[row].blur.is_some() { " at the ends of its tolerance" } else { "" };
        let text = format!(
            "no variant keeps every limit and promise; the closest is {}{ends}: {}",
            self.space.show(&t.rows[row].pick),
            why.join("; ")
        );
        let seen: Vec<String> = counts.iter().map(|(what, n)| format!("{n} break {what}")).collect();
        let help = format!("of {} variants simulated {}; vary another part, or let go of a limit", t.tried(), seen.join(", "));
        let misses: Vec<_> = misses.into_iter().map(|(_, data)| data).collect();
        let origin = d.search.vars.first().and_then(|v| v.origin.as_ref());
        Ok(Diag::error("E081", text)
            .at_opt(origin)
            .help(help)
            .data(json!({ "closest": closest, "misses": misses, "broken": counts, "laws": laws })))
    }

    /// The variant that comes closest to what is asked for, and how it ends when it
    /// is not stopped at the first limit it breaks.
    fn closest(&mut self, t: &Table) -> Result<(usize, Verdict), Diags> {
        let distance = |v: &Verdict| (v.findings.len(), v.broken.iter().map(|(_, excess)| *excess).fold(0.0, f64::max));
        let sort = |a: (usize, f64), b: (usize, f64)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
        let mut rows: Vec<(usize, &Verdict)> = (0..t.rows.len()).filter_map(|i| Some((i, t.rows[i].verdict.as_ref()?))).collect();
        rows.sort_by(|(_, a), (_, b)| sort(distance(a), distance(b)));
        // Those that hold with exact values only have been to their end.
        if let Some((i, v)) = rows.first().filter(|(i, _)| t.rows[*i].blur.is_some()) {
            return Ok((*i, (*v).clone()));
        }
        let rows: Vec<usize> = rows.into_iter().map(|(i, _)| i).take(CLOSEST).collect();
        let picks: Vec<Pick> = rows.iter().map(|&i| t.rows[i].pick.clone()).collect();
        let designs = self.designs(&picks)?;
        let verdicts = rows.into_iter().zip(self.run(&designs, Fidelity::Fast, false)?);
        Ok(verdicts.min_by(|(_, a), (_, b)| sort(distance(a), distance(b))).expect("something was tried"))
    }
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
fn near(goals: &[Goal], v: &Verdict) -> bool {
    goals.iter().zip(&v.scores).any(|(g, s)| match (&g.sense, s) {
        (Sense::Within(r), Some(s)) => [r.min, r.max].iter().any(|end| (s - end).abs() < CLOSE * end.abs()),
        _ => false,
    })
}

/// Which ends of the tolerance to try: for each number that counts the combination
/// that moves it most, to either side. `slopes` say how each part moves it.
fn ends(slopes: &[Vec<f64>], vars: usize) -> Vec<Vec<i8>> {
    if vars <= 2 {
        let all = (0..1usize << vars).map(|bits| (0..vars).map(|v| if bits >> v & 1 == 1 { 1 } else { -1 }).collect());
        return all.collect();
    }
    let mut out: Vec<Vec<i8>> = Vec::new();
    // 0 where it does not matter.
    let mut add = |signs: Vec<i8>| {
        let fits = |o: &&mut Vec<i8>| o.iter().zip(&signs).all(|(a, b)| a * b >= 0);
        match out.iter_mut().find(fits) {
            Some(o) => o.iter_mut().zip(&signs).for_each(|(a, b)| *a = if *b == 0 { *a } else { *b }),
            None => out.push(signs),
        }
    };
    for s in slopes {
        let most = s.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let sign = |x: &f64| if x.abs() < 0.03 * most || most == 0.0 { 0 } else { x.signum() as i8 };
        let signs: Vec<i8> = s.iter().map(sign).collect();
        add(signs.iter().map(|s| -s).collect());
        add(signs);
    }
    // Every part at both of its ends, whatever the slopes say.
    for v in 0..vars {
        for end in [-1, 1] {
            add((0..vars).map(|k| if k == v { end } else { 0 }).collect());
        }
    }
    for (n, o) in out.iter_mut().enumerate() {
        o.iter_mut().filter(|e| **e == 0).for_each(|e| *e = if n % 2 == 0 { -1 } else { 1 });
    }
    out
}

/// A limit that needs no simulation to be seen broken.
fn over(d: &Design, line: usize, score: Option<f64>) -> Diag {
    let (text, data) = miss(d, line, score);
    Diag::error("E081", text).about(name(d, &d.search.goals[line].metric)).data(data)
}
