//! Which variants to simulate when there is no time for all of them.

use super::front::{Rated, front, hypervolume, turned};
use super::model::{Model, Point, below};
use super::score::{Verdict, is_static};
use super::variant::Pick;
use nihilo_ir::{Diag, Diags, Goal, Range, Sense};
use std::collections::{BTreeMap, BTreeSet};

/// Where variants come from and what is found out about them. Results must not
/// depend on how picks are grouped.
pub trait Field {
    /// Choices of each variable.
    fn sizes(&self) -> Vec<usize>;
    /// Logarithm of a value.
    fn log(&self, var: usize, choice: usize) -> f64;
    /// Share by which a real part may differ from a value.
    fn tolerance(&self, var: usize) -> f64;
    fn now(&self) -> Option<Pick>;
    /// Where numbers have to lie that scenarios promise.
    fn pledges(&self) -> Vec<Range>;
    fn changes(&self, pick: &[usize]) -> usize;
    /// Scores that need no simulation, `None` for the others; or nothing at all when
    /// a law rules the variant out.
    fn laws(&mut self, picks: &[Pick]) -> Result<Vec<Option<Vec<Option<f64>>>>, Diags>;
    fn measure(&mut self, picks: &[Pick]) -> Result<Vec<Verdict>, Diags>;
}

/// Lawful variants and what is known about them.
pub struct Table {
    pub goals: Vec<Goal>,
    pledges: Vec<Range>,
    pub rows: Vec<Row>,
    /// Variants the source allows, or as many as a number can count.
    pub size: usize,
    /// Variants that were looked at and break a law.
    pub ruled_out: usize,
    /// Nothing better is expected of those that nobody tried.
    pub settled: bool,
    /// Tolerance of each variable in the coordinates of the points.
    reach: Vec<f64>,
    known: BTreeSet<Pick>,
}

pub struct Row {
    pub pick: Pick,
    pub point: Point,
    /// Scores that need no simulation.
    pub laws: Vec<Option<f64>>,
    pub changes: usize,
    pub verdict: Option<Verdict>,
    /// How far the scores of the goals that rank move with the tolerance, once it
    /// was measured.
    pub blur: Option<Vec<f64>>,
}

/// What to expect of variants nobody has tried.
pub struct Models {
    /// By line of the `evolve` block.
    pub lines: BTreeMap<usize, Model>,
    /// Promise, the end of its range that was missed before, and the number.
    pledges: Vec<(usize, Range, Model)>,
}

/// As many variants are looked at one by one, for the price of a compilation each.
const LISTED: usize = 3000;
/// So many are simulated for each variable before the search may end by itself.
const FEWEST: usize = 6;
/// Share of the volume of the front that is worth a simulation.
const WORTHWHILE: f64 = 1e-3;
/// Simulated at a time. Not the number of processors: what is tried must not depend
/// on it.
const BATCH: usize = 8;

impl Table {
    pub fn new(goals: &[Goal], f: &dyn Field) -> Table {
        let sizes = f.sizes();
        let size = sizes.iter().try_fold(1usize, |n, s| n.checked_mul(*s)).unwrap_or(usize::MAX);
        let reach = (0..sizes.len()).map(|v| f.tolerance(v) / width(f, v)).collect();
        Table {
            goals: goals.to_vec(),
            pledges: f.pledges(),
            rows: Vec::new(),
            size,
            ruled_out: 0,
            settled: false,
            reach,
            known: BTreeSet::new(),
        }
    }

    /// Puts lawful ones among these picks on the table.
    pub fn look_at(&mut self, f: &mut dyn Field, picks: Vec<Pick>) -> Result<(), Diags> {
        let new: Vec<Pick> = picks.into_iter().filter(|p| self.known.insert(p.clone())).collect();
        for (pick, laws) in new.iter().zip(f.laws(&new)?) {
            let Some(laws) = laws else {
                self.ruled_out += 1;
                continue;
            };
            let point = pick.iter().enumerate().map(|(v, &k)| (f.log(v, k) - f.log(v, 0)) / width(f, v)).collect();
            self.rows.push(Row { pick: pick.clone(), point, laws, changes: f.changes(pick), verdict: None, blur: None });
        }
        Ok(())
    }

    pub fn measure(&mut self, f: &mut dyn Field, rows: &[usize]) -> Result<(), Diags> {
        let picks: Vec<Pick> = rows.iter().map(|&i| self.rows[i].pick.clone()).collect();
        for (&i, verdict) in rows.iter().zip(f.measure(&picks)?) {
            self.rows[i].verdict = Some(verdict);
        }
        Ok(())
    }

    pub fn tried(&self) -> usize {
        self.rows.iter().filter(|r| r.verdict.is_some()).count()
    }

    fn untried(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.rows[i].verdict.is_none()).collect()
    }

    /// Lines of the `evolve` block that rank variants.
    pub fn ranking(&self) -> Vec<usize> {
        let ranks = |g: &Goal| !matches!(g.sense, Sense::Within(_));
        (0..self.goals.len()).filter(|&g| ranks(&self.goals[g])).collect()
    }

    /// Models of everything that had to be measured.
    pub fn models(&self) -> Models {
        let simulated = (0..self.goals.len()).filter(|&g| !is_static(&self.goals[g].metric));
        let lines = simulated.filter_map(|g| Some((g, self.model(|v| v.scores[g])?))).collect();
        let pledge = |(i, r): (usize, &Range)| {
            let seen = || self.rows.iter().filter_map(|row| row.verdict.as_ref()?.pledged[i]);
            // One that was never missed says nothing about where it would be.
            let (low, high) = (seen().any(|s| s.0 < r.min), seen().any(|s| s.1 > r.max));
            let low = low.then(|| self.model(|v| Some(v.pledged[i]?.0))).flatten().map(|m| (i, Range::new(r.min, f64::INFINITY), m));
            let high = high.then(|| self.model(|v| Some(v.pledged[i]?.1))).flatten().map(|m| (i, Range::new(f64::NEG_INFINITY, r.max), m));
            [low, high].into_iter().flatten()
        };
        Models { lines, pledges: self.pledges.iter().enumerate().flat_map(pledge).collect() }
    }

    /// From one number of every verdict that has it.
    fn model(&self, number: impl Fn(&Verdict) -> Option<f64>) -> Option<Model> {
        let seen = |r: &Row| Some((r.point.clone(), number(r.verdict.as_ref()?).filter(|v| v.is_finite())?));
        let (points, values): (Vec<_>, Vec<_>) = self.rows.iter().filter_map(seen).unzip();
        Model::fit(&points, &values)
    }

    /// How a metric moves when a variable goes from the low to the high end of its
    /// tolerance, halved, in the scale of the model.
    pub fn slopes(&self, m: &Model, point: &[f64]) -> Vec<f64> {
        let at = |v: usize, sign: f64| {
            let mut x = point.to_vec();
            x[v] += sign * self.reach[v];
            m.mean(&x)
        };
        (0..point.len()).map(|v| 0.5 * (at(v, 1.0) - at(v, -1.0))).collect()
    }

    /// Slopes at a variant of every number that moves at all.
    pub fn slopes_at(&self, models: &Models, point: &[f64]) -> Vec<Vec<f64>> {
        let all = models.lines.values().chain(models.pledges.iter().map(|(.., m)| m));
        let slopes = all.map(|m| (m, self.slopes(m, point)));
        slopes.filter(|(m, s)| s.iter().any(|x| m.matters(*x))).map(|(_, s)| s).collect()
    }

    /// Whether so many were tried, far from each other, that one may conclude from them
    /// to the others.
    fn telling(&self) -> bool {
        self.tried() >= FEWEST * (1 + self.reach.len()) && self.tried() >= self.rows.len() / 8
    }

    /// A rating that breaks whatever the values are: the same part of the device has the
    /// same number in all variants tried.
    pub fn hopeless(&self) -> Option<&Diag> {
        let mut findings = self.rows.iter().filter_map(|r| Some(&r.verdict.as_ref()?.findings));
        let same = |a: &Diag, b: &Diag| {
            let values = a.data["value"].as_f64().zip(b.data["value"].as_f64());
            a.code == b.code && a.subject == b.subject && values.is_some_and(|(a, b)| (a - b).abs() <= 1e-3 * b.abs())
        };
        let first = findings.next().filter(|_| self.telling())?;
        let others: Vec<&Vec<Diag>> = findings.collect();
        first.iter().find(|f| others.iter().all(|all| all.iter().any(|g| same(f, g))))
    }

    /// The rating of a variant if all goals can be known without a simulation.
    fn lawful(&self, r: &Row) -> Option<Rated> {
        let score = |g: usize| Some(turned(&self.goals[g].sense, r.laws[g]?));
        let scores: Vec<f64> = self.ranking().into_iter().map(score).collect::<Option<_>>()?;
        Some(Rated { blur: vec![0.0; scores.len()], scores, changes: r.changes })
    }

    /// How many of those nobody tried one of these beats or matches, as can be told
    /// without a simulation.
    pub fn beaten(&self, by: &[usize]) -> usize {
        let front: Vec<Rated> = by.iter().filter_map(|&i| self.lawful(&self.rows[i])).collect();
        let lost = |i: &usize| self.lawful(&self.rows[*i]).is_some_and(|r| front.iter().any(|f| f.beats(&r) || f.ties(&r)));
        self.untried().iter().filter(|i| lost(i)).count()
    }

    /// The coordinates of values, which need not be among the choices.
    pub fn point(&self, f: &dyn Field, logs: &[f64]) -> Vec<f64> {
        logs.iter().enumerate().map(|(v, log)| (log - f.log(v, 0)) / width(f, v)).collect()
    }

    /// A variant of the front by what `Exact` says.
    pub fn rerated(&self, row: usize, exact: &Verdict) -> Option<Rated> {
        let r = &self.rows[row];
        let score = |g: usize| Some(turned(&self.goals[g].sense, r.laws[g].or(exact.scores[g])?));
        let scores: Option<Vec<f64>> = self.ranking().into_iter().map(score).collect();
        Some(Rated { scores: scores?, blur: r.blur.clone()?, changes: r.changes })
    }

    /// What ranks a variant that keeps its promises. `None` when something is unknown.
    pub fn rated(&self, models: &Models, row: usize) -> Option<Rated> {
        let r = &self.rows[row];
        let verdict = r.verdict.as_ref()?;
        let (mut scores, mut blur) = (Vec::new(), Vec::new());
        for g in self.ranking() {
            let score = r.laws[g].or(verdict.scores[g]).filter(|s| s.is_finite())?;
            let shift = models.lines.get(&g).map_or(0.0, |m| {
                let sum: f64 = self.slopes(m, &r.point).iter().map(|s| s.abs()).sum();
                let y = m.natural(score);
                0.5 * (m.back(y + sum) - m.back(y - sum)).abs() + NOISE * score.abs()
            });
            scores.push(turned(&self.goals[g].sense, score));
            blur.push(shift);
        }
        Some(Rated { scores, blur: r.blur.clone().unwrap_or(blur), changes: r.changes })
    }
}

impl Row {
    /// Takes a variant out of the search that seemed to hold and does not.
    pub fn refute(&mut self, why: &Verdict) {
        if let Some(v) = &mut self.verdict {
            v.broken = why.broken.clone();
            v.findings = why.findings.clone();
        }
    }

    /// Takes in a run at an end of the tolerance.
    pub fn stretched(&mut self, goals: &[Goal], v: &Verdict) {
        if !v.holds() {
            self.refute(v);
        }
        let nominal = self.verdict.iter().flat_map(|v| &v.scores);
        let lines = goals.iter().zip(nominal.zip(&v.scores)).filter(|(g, _)| !matches!(g.sense, Sense::Within(_)));
        let shift = |(g, (a, b)): (&Goal, (&Option<f64>, &Option<f64>))| match a.zip(*b) {
            Some((a, b)) if !is_static(&g.metric) => (a - b).abs() + NOISE * a.abs(),
            _ => 0.0,
        };
        let shifts: Vec<f64> = lines.map(shift).collect();
        match &mut self.blur {
            Some(blur) => blur.iter_mut().zip(shifts).for_each(|(b, s)| *b = b.max(s)),
            None => self.blur = Some(shifts),
        }
    }
}

/// Smaller differences are the simulator's own.
pub const NOISE: f64 = 5e-4;

/// Logarithm from the first to the last value of a variable.
fn width(f: &dyn Field, var: usize) -> f64 {
    let last = f.sizes()[var] - 1;
    let logs = (0..=last).map(|k| f.log(var, k));
    let (low, high) = logs.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    if high > low { high - low } else { 1.0 }
}

/// Repeatable random numbers: splitmix64.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Finds out about the variants of a field, about all of them if the budget allows.
pub fn search(goals: &[Goal], f: &mut dyn Field, budget: usize, seed: u64) -> Result<Table, Diags> {
    let mut t = Table::new(goals, f);
    let mut random = Random(seed);
    let sizes = f.sizes();
    let first = first_look(&t, &sizes, budget, f.now(), &mut random);
    t.look_at(f, first)?;
    let all = t.rows.len() <= budget && t.known.len() == t.size;
    // When laws alone rank variants, the first that holds saves the others.
    let ordered = all && t.rows.iter().all(|r| t.lawful(r).is_some());
    let start = (2 * sizes.len() + 4).min(budget.div_ceil(2));
    let mut batch = if ordered { in_order(&t) } else { spread_out(&t, f.now(), start, &mut random) };
    while !batch.is_empty() {
        t.measure(f, &batch)?;
        let spent = t.tried() >= budget && !t.untried().is_empty();
        if spent || t.hopeless().is_some() {
            return Ok(t);
        }
        batch = if all {
            in_order(&t)
        } else {
            let around = neighbours(&t, &sizes);
            t.look_at(f, around)?;
            promising(&t, (budget / 8).clamp(1, BATCH).min(budget - t.tried()), &mut random)
        };
    }
    t.settled = true;
    Ok(t)
}

/// All variants of a small space, a sample of a large one.
fn first_look(t: &Table, sizes: &[usize], budget: usize, now: Option<Pick>, random: &mut Random) -> Vec<Pick> {
    let some = LISTED.max(2 * budget);
    if t.size <= some {
        return (0..t.size).map(|i| nth(sizes, i)).collect();
    }
    let sample = (0..some).map(|_| sizes.iter().map(|n| random.below(*n)).collect());
    now.into_iter().chain(sample).collect()
}

/// Counts through all variants, the last variable fastest.
pub fn nth(sizes: &[usize], mut i: usize) -> Pick {
    let mut pick = vec![0; sizes.len()];
    for (k, n) in pick.iter_mut().zip(sizes).rev() {
        (*k, i) = (i % n, i / n);
    }
    pick
}

/// The next batch when all are to be tried. What a variant that holds beats already
/// without simulation is not worth one.
fn in_order(t: &Table) -> Vec<usize> {
    let holding = t.rows.iter().filter(|r| r.verdict.as_ref().is_some_and(Verdict::holds));
    let holding: Vec<Rated> = holding.filter_map(|r| t.lawful(r)).collect();
    let mut left: Vec<(usize, Option<Rated>)> = t.untried().into_iter().map(|i| (i, t.lawful(&t.rows[i]))).collect();
    left.retain(|(_, r)| r.as_ref().is_none_or(|r| !holding.iter().any(|h| h.beats(r) || h.ties(r) && h.changes <= r.changes)));
    left.sort_by(|(i, a), (j, b)| {
        let ranks = a.as_ref().zip(b.as_ref()).map(|(a, b)| a.scores.partial_cmp(&b.scores).unwrap_or(std::cmp::Ordering::Equal));
        ranks.unwrap_or(std::cmp::Ordering::Equal).then(t.rows[*i].changes.cmp(&t.rows[*j].changes)).then(i.cmp(j))
    });
    // Without an order nothing is to be learned from the first ones.
    let size = if left.iter().any(|(_, r)| r.is_none()) { 8 * BATCH } else { BATCH };
    left.into_iter().map(|(i, _)| i).take(size).collect()
}

/// Variants far from each other, what the source says now among them.
fn spread_out(t: &Table, now: Option<Pick>, count: usize, random: &mut Random) -> Vec<usize> {
    let mut chosen: Vec<usize> = Vec::new();
    chosen.extend(now.and_then(|now| t.rows.iter().position(|r| r.pick == now)));
    let rows = t.rows.len();
    while chosen.len() < count.min(rows) {
        // Every other one from the middle of the space: at its rim limits break first.
        let tries = if chosen.len() % 2 == 1 { 400 } else { 4 };
        let some: Vec<usize> = (0..tries).map(|_| random.below(rows)).filter(|i| !chosen.contains(i)).collect();
        let free = |i: &usize| chosen.iter().map(|&c| distance(&t.rows[*i].point, &t.rows[c].point)).fold(f64::INFINITY, f64::min);
        let far = some.into_iter().map(|i| (free(&i), i)).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        chosen.extend(far.map(|(_, i)| i).or_else(|| (0..rows).find(|i| !chosen.contains(i))));
    }
    chosen
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

/// One step of one variable away from the best ones.
fn neighbours(t: &Table, sizes: &[usize]) -> Vec<Pick> {
    let models = t.models();
    let mut out = Vec::new();
    for i in best(t, &models) {
        for (v, n) in sizes.iter().enumerate() {
            let k = t.rows[i].pick[v];
            for other in [k.checked_sub(1), Some(k + 1).filter(|k| k < n)].into_iter().flatten() {
                let mut pick = t.rows[i].pick.clone();
                pick[v] = other;
                out.push(pick);
            }
        }
    }
    out
}

/// The front of those that hold, as far as is known.
pub fn best(t: &Table, models: &Models) -> Vec<usize> {
    let holding = |i: &usize| t.rows[*i].verdict.as_ref().is_some_and(Verdict::holds) && steady(t, models, *i);
    let rated: Vec<(usize, Rated)> = (0..t.rows.len()).filter(holding).filter_map(|i| Some((i, t.rated(models, i)?))).collect();
    let ratings: Vec<Rated> = rated.iter().map(|(_, r)| r.clone()).collect();
    front(&ratings).into_iter().map(|k| rated[k].0).collect()
}

/// Whether limits and promises should hold at the ends of the tolerance as well.
pub fn steady(t: &Table, models: &Models, row: usize) -> bool {
    let r = &t.rows[row];
    let verdict = r.verdict.as_ref().expect("it was tried");
    let holds = |m: &Model, limit: &Range, value: f64| {
        let shift: f64 = t.slopes(m, &r.point).iter().map(|s| s.abs()).sum();
        // The guess is rough: runs decide what is close.
        let y = m.natural(value);
        limit.contains(m.back(y + 0.8 * shift)) && limit.contains(m.back(y - 0.8 * shift))
    };
    let lines = models.lines.iter().all(|(g, m)| match (&t.goals[*g].sense, verdict.scores[*g]) {
        (Sense::Within(limit), Some(value)) => holds(m, limit, value),
        _ => true,
    });
    lines
        && models.pledges.iter().all(|(i, limit, m)| {
            let value = verdict.pledged[*i].map(|(low, high)| if limit.max == f64::INFINITY { low } else { high });
            value.is_none_or(|v| holds(m, limit, v))
        })
}

/// A variant nobody has tried, seen through the models.
struct Guess {
    row: usize,
    /// That it keeps limits and promises.
    chance: f64,
    /// For each goal that ranks: value and standard deviation in the scale of its
    /// model.
    goals: Vec<(f64, f64)>,
    /// How little the models know there.
    doubt: f64,
}

/// What the models make of the variants nobody has tried.
struct Outlook<'a> {
    t: &'a Table,
    models: &'a Models,
    /// Lines that rank.
    ranking: Vec<usize>,
    guesses: Vec<Guess>,
    /// Turned scores of the best of each goal, and of the worst that hold.
    low: Vec<f64>,
    high: Vec<f64>,
}

impl<'a> Outlook<'a> {
    fn new(t: &'a Table, models: &'a Models) -> Outlook<'a> {
        let ranking = t.ranking();
        let mut o = Outlook { t, models, low: Vec::new(), high: Vec::new(), ranking, guesses: Vec::new() };
        o.guesses = t.untried().into_iter().map(|i| o.guess(i)).collect();
        let holding = |i: &usize| t.rows[*i].verdict.as_ref().is_some_and(Verdict::holds);
        let mut seen: Vec<Vec<f64>> = (0..t.rows.len()).filter(holding).filter_map(|i| Some(t.rated(models, i)?.scores)).collect();
        seen.extend(o.guesses.iter().filter(|g| g.chance > 0.2).map(|g| o.hope(g, 0.0)));
        for g in 0..o.ranking.len() {
            let all = seen.iter().map(|s| s[g]).filter(|s| s.is_finite());
            let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
            o.low.push(low);
            o.high.push(if high > low { high } else { low + low.abs().max(1e-12) });
        }
        o
    }

    /// Turned scores if the variant is some standard deviations better than expected.
    fn hope(&self, g: &Guess, bold: f64) -> Vec<f64> {
        let score = |(&line, &(y, sd)): (&usize, &(f64, f64))| {
            let sense = &self.t.goals[line].sense;
            let y = if *sense == Sense::Maximize { y + bold * sd } else { y - bold * sd };
            turned(sense, self.models.lines.get(&line).map_or(y, |m| m.back(y)))
        };
        self.ranking.iter().zip(&g.goals).map(score).collect()
    }

    /// 0 for the best score there is and 1 for the worst.
    fn unit(&self, scores: &[f64]) -> Vec<f64> {
        scores.iter().zip(self.low.iter().zip(&self.high)).map(|(x, (low, high))| (x - low) / (high - low)).collect()
    }

    fn guess(&self, row: usize) -> Guess {
        let r = &self.t.rows[row];
        let mut chance = self.promises(&r.point);
        let mut doubt = 0.0;
        let mut goals = Vec::new();
        for (line, goal) in self.t.goals.iter().enumerate() {
            let known = r.laws[line].map(|v| (v, 0.0));
            // Without a model nothing has been measured yet.
            let (y, sd) = known.or_else(|| Some(self.models.lines.get(&line)?.at(&r.point))).unwrap_or((0.0, 1.0));
            doubt += sd;
            match (&goal.sense, self.models.lines.get(&line)) {
                (Sense::Within(limit), Some(m)) => chance *= self.within(m, limit, &r.point, (y, sd)),
                // A law has seen to it, or nobody knows.
                (Sense::Within(_), None) => {}
                _ => goals.push((y, sd)),
            }
        }
        for (_, limit, m) in &self.models.pledges {
            chance *= self.within(m, limit, &r.point, m.at(&r.point));
        }
        Guess { row, chance, goals, doubt }
    }

    /// Chance that a number stays within a limit, at both ends of the tolerance.
    fn within(&self, m: &Model, limit: &Range, point: &[f64], (y, sd): (f64, f64)) -> f64 {
        let shift: f64 = self.t.slopes(m, point).iter().map(|s| s.abs()).sum();
        let sd = sd.max(1e-9);
        let under = |max: f64| if max == f64::INFINITY { 1.0 } else { below((m.natural(max) - y - shift) / sd) };
        let over = |min: f64| if min == f64::NEG_INFINITY { 1.0 } else { below((y - shift - m.natural(min)) / sd) };
        under(limit.max) * over(limit.min)
    }

    /// Chance that promises without a number are kept, from variants nearby. Of those
    /// that were stopped by something else nobody knows.
    fn promises(&self, point: &[f64]) -> f64 {
        let (mut kept, mut all) = (0.5, 0.6);
        for r in &self.t.rows {
            let Some(v) = r.verdict.as_ref().filter(|v| v.holds() || v.dark) else { continue };
            let weight = (-distance(&r.point, point) * 12.0).exp();
            all += weight;
            kept += if v.holds() { weight } else { 0.0 };
        }
        kept / all
    }
}

/// The next batch: variants likely to hold and to be better than the front. None
/// when nothing is to be expected of any.
fn promising(t: &Table, size: usize, random: &mut Random) -> Vec<usize> {
    let models = t.models();
    let o = Outlook::new(t, &models);
    let mut chosen: Vec<usize> = Vec::new();
    let mut front: Vec<Vec<f64>> = best(t, &models).into_iter().filter_map(|i| Some(o.unit(&t.rated(&models, i)?.scores))).collect();
    let reference = vec![1.1; o.ranking.len()];
    // What a variant adds to the front if it is that many standard deviations better
    // than expected.
    let gain = |front: &[Vec<f64>], g: &Guess, bold: f64| {
        if front.is_empty() || o.ranking.is_empty() {
            return g.chance;
        }
        let better = [front, &[o.unit(&o.hope(g, bold))]].concat();
        g.chance * (hypervolume(&better, &reference) - hypervolume(front, &reference))
    };
    // Models are too sure of themselves at first, and never expect a jump.
    if t.telling() && !front.is_empty() && !o.guesses.iter().any(|g| gain(&front, g, 3.0) > WORTHWHILE) {
        return chosen;
    }
    for n in 0..size {
        let bold = [1.0, 0.3, 2.0, 0.6][n % 4];
        let worth = |g: &Guess| gain(&front, g, bold);
        let first = |f: &dyn Fn(&Guess) -> f64| {
            let open = o.guesses.iter().filter(|g| !chosen.contains(&g.row)).map(|g| (f(g), g));
            open.filter(|(w, _)| *w > 1e-6).max_by(|(a, x), (b, y)| a.total_cmp(b).then(y.row.cmp(&x.row))).map(|(_, g)| g)
        };
        // Now and then where the models know least: they expect no jumps.
        let curious = |g: &Guess| g.doubt * g.chance.max(0.02);
        let next = if random.below(6) == 0 { first(&curious) } else { first(&worth) };
        let Some(g) = next.or_else(|| first(&curious)) else { break };
        chosen.push(g.row);
        if g.chance > 0.5 {
            front.push(o.unit(&o.hope(g, 0.0)));
        }
    }
    chosen
}
