//! Variants, what is known about them, and what to expect of the others.

use super::front::{Rated, front, turned};
use super::model::{Model, Point};
use super::score::{Verdict, beyond, is_static};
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
    /// Runs variants with their parts at these ends of the tolerance.
    fn stretch(&mut self, picks: &[(Pick, Ends)]) -> Result<Vec<Verdict>, Diags>;
    /// By what factors other pieces of the parts that do not vary may lower and raise a
    /// number, as far as is known.
    fn others(&self, _: Number) -> (f64, f64) {
        (1.0, 1.0)
    }
}

/// A number that has to lie somewhere: of a line of the `evolve` block, or the least or
/// the most that was seen where a scenario promises something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Line(usize),
    Least(usize),
    Most(usize),
}

/// For each variable -1 or 1, the low or the high end of its tolerance.
pub type Ends = Vec<i8>;

/// Lawful variants and what is known about them.
pub struct Table {
    pub goals: Vec<Goal>,
    pledges: Vec<Range>,
    pub rows: Vec<Row>,
    /// Variants the source allows, or as many as a number can count.
    pub size: usize,
    /// Variants that were looked at and break a law.
    pub ruled_out: usize,
    /// Tolerance of each variable in the coordinates of the points.
    reach: Vec<f64>,
    /// Where numbers have to lie when nothing varies, for the others to hold as well.
    narrow: Vec<(Number, Range)>,
    known: BTreeSet<Pick>,
}

pub struct Row {
    pub pick: Pick,
    pub point: Point,
    /// Scores that need no simulation.
    pub laws: Vec<Option<f64>>,
    pub changes: usize,
    pub verdict: Option<Verdict>,
    /// Ends of the tolerance it was run at.
    pub ends: BTreeSet<Ends>,
    /// How far the scores of the goals that rank moved there.
    pub blur: Vec<f64>,
    /// How it failed after it had seemed to hold.
    pub failed: Option<Verdict>,
}

/// What to expect of variants nobody has tried.
pub struct Models {
    /// By line of the `evolve` block.
    pub lines: BTreeMap<usize, Model>,
    /// Limits and promises that were missed before, each with the model of its number.
    limits: Vec<(Range, Model)>,
}

/// So many are simulated for each variable before anything is concluded from them.
const FEWEST: usize = 6;
/// Smaller differences are the simulator's own.
const NOISE: f64 = 5e-4;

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
            reach,
            narrow: Vec::new(),
            known: BTreeSet::new(),
        }
    }

    /// Whether every variant was looked at, if not simulated.
    pub fn complete(&self) -> bool {
        self.known.len() == self.size
    }

    /// Puts lawful ones among these picks on the table.
    pub fn look_at(&mut self, f: &mut dyn Field, picks: Vec<Pick>) -> Result<(), Diags> {
        let new: Vec<Pick> = picks.into_iter().filter(|p| self.known.insert(p.clone())).collect();
        for (pick, laws) in new.iter().zip(f.laws(&new)?) {
            let Some(laws) = laws else {
                self.ruled_out += 1;
                continue;
            };
            let logs: Vec<f64> = pick.iter().enumerate().map(|(v, &k)| f.log(v, k)).collect();
            let (point, changes) = (self.point(f, &logs), f.changes(pick));
            self.rows.push(Row {
                pick: pick.clone(),
                point,
                laws,
                changes,
                verdict: None,
                ends: BTreeSet::new(),
                blur: Vec::new(),
                failed: None,
            });
        }
        Ok(())
    }

    /// The coordinates of values, which need not be among the choices.
    pub fn point(&self, f: &dyn Field, logs: &[f64]) -> Point {
        logs.iter().enumerate().map(|(v, log)| (log - f.log(v, 0)) / width(f, v)).collect()
    }

    pub fn measure(&mut self, f: &mut dyn Field, rows: &[usize]) -> Result<(), Diags> {
        let picks: Vec<Pick> = rows.iter().map(|&i| self.rows[i].pick.clone()).collect();
        for (&i, verdict) in rows.iter().zip(f.measure(&picks)?) {
            self.rows[i].verdict = Some(verdict);
        }
        Ok(())
    }

    /// Runs variants at ends of the tolerance. Those that fail there are out. False if
    /// there are any.
    pub fn stretch(&mut self, f: &mut dyn Field, jobs: Vec<(usize, Ends)>) -> Result<bool, Diags> {
        let picks: Vec<(Pick, Ends)> = jobs.iter().map(|(i, ends)| (self.rows[*i].pick.clone(), ends.clone())).collect();
        let mut all = true;
        for ((i, ends), v) in jobs.into_iter().zip(f.stretch(&picks)?) {
            let shifts = self.shifts(&self.rows[i], &v);
            let row = &mut self.rows[i];
            row.ends.insert(ends);
            row.blur = if row.blur.is_empty() { shifts } else { row.blur.iter().zip(shifts).map(|(a, b)| a.max(b)).collect() };
            if !v.holds() {
                row.refute(&v);
                all = false;
            }
        }
        self.narrow = numbers(&self.goals, &self.pledges).into_iter().map(|(n, r)| (n, narrowed(&r, f.others(n)))).collect();
        Ok(all)
    }

    /// How far the scores of the goals that rank lie from those of the row itself.
    fn shifts(&self, r: &Row, there: &Verdict) -> Vec<f64> {
        let shift = |g: usize| match r.verdict.as_ref().and_then(|v| v.scores[g]).zip(there.scores[g]) {
            Some((a, b)) if !is_static(&self.goals[g].metric) => (a - b).abs() + NOISE * a.abs(),
            _ => 0.0,
        };
        self.ranking().into_iter().map(shift).collect()
    }

    pub fn tried(&self) -> usize {
        self.rows.iter().filter(|r| r.verdict.is_some()).count()
    }

    pub fn untried(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|&i| self.rows[i].verdict.is_none()).collect()
    }

    /// Lines of the `evolve` block that rank variants.
    pub fn ranking(&self) -> Vec<usize> {
        let ranks = |g: &Goal| !matches!(g.sense, Sense::Within(_));
        (0..self.goals.len()).filter(|&g| ranks(&self.goals[g])).collect()
    }

    fn narrow(&self, number: Number, r: &Range) -> Range {
        self.narrow.iter().find(|(n, _)| *n == number).map_or(*r, |(_, r)| *r)
    }

    /// Models of everything that had to be measured.
    pub fn models(&self) -> Models {
        let mut limits = Vec::new();
        for (i, r) in self.pledges.iter().enumerate() {
            let seen = |v: &Verdict| v.pledged[i];
            let (least, most) = (self.narrow(Number::Least(i), r).min, self.narrow(Number::Most(i), r).max);
            // One that was never missed says nothing about where it would be.
            let all: Vec<(f64, f64)> = self.rows.iter().filter_map(|row| seen(row.verdict.as_ref()?)).collect();
            if all.iter().any(|s| s.0 < least) {
                limits.extend(self.model(|v| Some(squeezed(r, seen(v)?.0))).map(|m| (Range::new(least, f64::INFINITY), m)));
            }
            if all.iter().any(|s| s.1 > most) {
                limits.extend(self.model(|v| Some(squeezed(r, seen(v)?.1))).map(|m| (Range::new(f64::NEG_INFINITY, most), m)));
            }
        }
        let mut lines = BTreeMap::new();
        for (g, goal) in self.goals.iter().enumerate().filter(|(_, g)| !is_static(&g.metric)) {
            match &goal.sense {
                Sense::Within(r) => {
                    limits.extend(self.model(|v| Some(squeezed(r, v.scores[g]?))).map(|m| (self.narrow(Number::Line(g), r), m)))
                }
                _ => lines.extend(self.model(|v| v.scores[g]).map(|m| (g, m))),
            }
        }
        Models { lines, limits }
    }

    /// From one number of every verdict that has it.
    fn model(&self, number: impl Fn(&Verdict) -> Option<f64>) -> Option<Model> {
        let seen = |r: &Row| Some((r.point.clone(), number(r.verdict.as_ref()?).filter(|v| v.is_finite())?));
        let (points, values): (Vec<_>, Vec<_>) = self.rows.iter().filter_map(seen).unzip();
        Model::fit(&points, &values)
    }

    /// How a metric moves when a variable goes from the low to the high end of its
    /// tolerance, halved, in the scale of the model.
    fn slopes(&self, m: &Model, point: &[f64]) -> Vec<f64> {
        let at = |v: usize, sign: f64| {
            let mut x = point.to_vec();
            x[v] += sign * self.reach[v];
            m.mean(&x)
        };
        (0..point.len()).map(|v| 0.5 * (at(v, 1.0) - at(v, -1.0))).collect()
    }

    /// How far a metric moves at most within the tolerance.
    pub fn shift(&self, m: &Model, point: &[f64]) -> f64 {
        self.slopes(m, point).iter().map(|s| s.abs()).sum()
    }

    /// Ends of the tolerance worth a run, the one where most is to be feared first.
    pub fn corners(&self, models: &Models, point: &[f64]) -> Vec<Ends> {
        let numbers = models.lines.values().chain(models.limits.iter().map(|(_, m)| m));
        let slopes = numbers.map(|m| (m, self.slopes(m, point))).filter(|(m, s)| s.iter().any(|x| m.matters(*x)));
        let mut all = ends(&slopes.map(|(_, s)| s).collect::<Vec<_>>(), point.len());
        let fear = |e: &Ends| {
            let there: Vec<f64> = point.iter().zip(e).zip(&self.reach).map(|((x, e), reach)| x + f64::from(*e) * reach).collect();
            models.limits.iter().map(|(r, m)| beyond(r, m.back(m.mean(&there)))).fold(f64::NEG_INFINITY, f64::max)
        };
        let mut fears: Vec<(f64, Ends)> = all.drain(..).map(|e| (fear(&e), e)).collect();
        fears.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        fears.into_iter().map(|(_, e)| e).collect()
    }

    /// Whether so many, far from each other, are enough to conclude from them to the
    /// others.
    pub fn telling(&self, tried: usize) -> bool {
        tried >= FEWEST * (1 + self.reach.len()) && tried >= self.rows.len() / 8
    }

    /// A rating that breaks whatever the values are: all variants that got so far have
    /// the same number at the same place.
    pub fn hopeless(&self) -> Option<&Diag> {
        let verdicts: Vec<&Verdict> = self.rows.iter().filter_map(|r| r.verdict.as_ref()).collect();
        let same = |a: &Diag, b: &Diag| {
            let values = a.data["value"].as_f64().zip(b.data["value"].as_f64());
            a.code == b.code && a.subject == b.subject && values.is_some_and(|(a, b)| (a - b).abs() <= 1e-3 * b.abs())
        };
        let common = |f: &&Diag| {
            let (with, without): (Vec<&Verdict>, Vec<&Verdict>) = verdicts.iter().partition(|v| v.findings.iter().any(|g| same(f, g)));
            self.telling(with.len()) && without.iter().all(|v| v.cut)
        };
        verdicts.iter().find(|v| !v.findings.is_empty())?.findings.iter().find(common)
    }

    /// The rating of a variant if all goals can be known without a simulation.
    pub fn lawful(&self, r: &Row) -> Option<Rated> {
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

    /// What ranks a variant, by the search or by what a better run says. `None` when
    /// something is unknown.
    pub fn rated(&self, models: &Models, row: usize, verdict: &Verdict) -> Option<Rated> {
        let r = &self.rows[row];
        let (mut scores, mut blur) = (Vec::new(), Vec::new());
        for g in self.ranking() {
            let score = r.laws[g].or(verdict.scores[g]).filter(|s| s.is_finite())?;
            let shift = models.lines.get(&g).map_or(0.0, |m| {
                let (y, shift) = (m.natural(score), self.shift(m, &r.point));
                0.5 * (m.back(y + shift) - m.back(y - shift)).abs() + NOISE * score.abs()
            });
            scores.push(turned(&self.goals[g].sense, score));
            blur.push(shift);
        }
        Some(Rated { scores, blur: if r.ends.is_empty() { blur } else { r.blur.clone() }, changes: r.changes })
    }

    /// The front of those that hold, as far as is known.
    pub fn best(&self, models: &Models) -> Vec<usize> {
        let rated = |i: usize| self.rated(models, i, self.rows[i].verdict.as_ref().filter(|v| v.holds())?);
        let (rows, ratings): (Vec<usize>, Vec<Rated>) = (0..self.rows.len()).filter_map(|i| Some((i, rated(i)?))).unzip();
        front(&ratings).into_iter().map(|k| rows[k]).collect()
    }
}

impl Models {
    /// Chance that all limits hold at both ends of the tolerance, if the models err so
    /// many times more than they think.
    pub fn chance(&self, t: &Table, point: &[f64], doubt: f64) -> f64 {
        let chances = self.limits.iter().map(|(r, m)| m.within(r, point, t.shift(m, point), doubt));
        // Never 0, so that one can still tell who is closer.
        chances.product::<f64>().max(1e-300)
    }
}

impl Row {
    /// Takes a variant out of the search that seemed to hold and does not.
    pub fn refute(&mut self, why: &Verdict) {
        if let Some(v) = &mut self.verdict {
            v.broken = why.broken.clone();
            v.findings = why.findings.clone();
        }
        self.failed = Some(why.clone());
    }
}

/// A number a hundredfold beyond its limit says no more than that, and might as well be
/// 0, of which there is no logarithm.
fn squeezed(r: &Range, v: f64) -> f64 {
    let low = if r.min > 0.0 { r.min / 100.0 } else { f64::NEG_INFINITY };
    let high = if r.max > 0.0 { r.max * 100.0 } else { f64::INFINITY };
    v.max(low).min(high)
}

/// Where numbers have to lie that need a simulation.
pub fn numbers(goals: &[Goal], pledges: &[Range]) -> Vec<(Number, Range)> {
    let line = |(g, goal): (usize, &Goal)| match goal.sense {
        Sense::Within(r) if !is_static(&goal.metric) => Some((Number::Line(g), r)),
        _ => None,
    };
    let promised = |(i, r): (usize, &Range)| [(Number::Least(i), *r), (Number::Most(i), *r)];
    goals.iter().enumerate().filter_map(line).chain(pledges.iter().enumerate().flat_map(promised)).collect()
}

/// What is left of a range for a number that something may lower and raise by factors.
fn narrowed(r: &Range, (low, high): (f64, f64)) -> Range {
    let end = |x: f64, by: f64| if x > 0.0 { x / by } else { x };
    Range { min: end(r.min, low), max: end(r.max, high) }
}

/// Logarithm from the first to the last value of a variable.
fn width(f: &dyn Field, var: usize) -> f64 {
    let last = f.sizes()[var] - 1;
    let logs = (0..=last).map(|k| f.log(var, k));
    let (low, high) = logs.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    if high > low { high - low } else { 1.0 }
}

/// Which ends of the tolerance to try: for each number that counts the combination
/// that moves it most, to either side. `slopes` say how each part moves it.
fn ends(slopes: &[Vec<f64>], vars: usize) -> Vec<Ends> {
    if vars <= 2 {
        let all = (0..1usize << vars).map(|bits| (0..vars).map(|v| if bits >> v & 1 == 1 { 1 } else { -1 }).collect());
        return all.collect();
    }
    let mut out: Vec<Ends> = Vec::new();
    // 0 where it does not matter.
    let mut add = |signs: Ends| {
        let fits = |o: &&mut Ends| o.iter().zip(&signs).all(|(a, b)| a * b >= 0);
        match out.iter_mut().find(fits) {
            Some(o) => o.iter_mut().zip(&signs).for_each(|(a, b)| *a = if *b == 0 { *a } else { *b }),
            None => out.push(signs),
        }
    };
    for s in slopes {
        let most = s.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let sign = |x: &f64| if x.abs() < 0.03 * most || most == 0.0 { 0 } else { x.signum() as i8 };
        let signs: Ends = s.iter().map(sign).collect();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every combination of two, and of more the worst ones: each number at its lowest
    /// and highest, each part at both of its ends.
    #[test]
    fn ends_of_the_tolerance() {
        let mut two = ends(&[], 2);
        two.sort();
        assert_eq!(two, [[-1, -1], [-1, 1], [1, -1], [1, 1]]);
        let slopes = [vec![1.0, -2.0, 0.001, 0.0], vec![0.0, 0.5, 0.5, 0.0]];
        let four = ends(&slopes, 4);
        let sum = |e: &Ends, s: &Vec<f64>| -> f64 { e.iter().zip(s).map(|(e, s)| f64::from(*e) * s).sum() };
        for s in &slopes {
            let most: f64 = s.iter().map(|x| x.abs()).sum();
            for side in [-1.0, 1.0] {
                assert!(four.iter().any(|e| sum(e, s) * side >= most - 0.01), "{four:?}");
            }
        }
        for v in 0..4 {
            assert!([-1, 1].iter().all(|end| four.iter().any(|e| e[v] == *end)), "{four:?}");
        }
        assert!(four.len() < 8 && four.iter().flatten().all(|e| e.abs() == 1), "{four:?}");
    }

    #[test]
    fn far_from_a_limit_is_far_from_a_limit() {
        let r = Range::new(4.9, 5.1);
        assert_eq!([5.0, 1.0, 0.0, 1e4].map(|v| squeezed(&r, v)), [5.0, 1.0, 0.049, 5.1 * 100.0]);
        assert_eq!(squeezed(&Range::new(f64::NEG_INFINITY, 0.1), -3.0), -3.0);
        assert_eq!(squeezed(&Range::new(-1.0, 0.0), 100.0), 100.0);
    }
}
