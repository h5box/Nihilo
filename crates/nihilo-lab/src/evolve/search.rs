//! Which variants to simulate when there is no time for all of them.

use super::front::{Rated, hypervolume, turned};
use super::score::Verdict;
use super::table::{Ends, Field, Models, Table};
use super::variant::Pick;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diags, Goal, Sense};

/// As many variants are looked at one by one, for the price of a compilation each.
const LISTED: usize = 3000;
/// Share of the volume of the front that is worth a simulation.
const WORTHWHILE: f64 = 1e-3;
/// Volumes reach this far where the worst score lies at 1. Close to it, the ends of a
/// front would hardly count, and would be looked for last.
const REFERENCE: f64 = 1.4;
/// Models err more than they think. Before the search ends, so many times more.
const DOUBT: f64 = 3.0;
/// Simulated at a time. Not the number of processors: what is tried must not depend
/// on it.
const BATCH: usize = 8;

/// Looks for the best variants of a field, among all of them if the budget allows.
pub struct Search {
    pub t: Table,
    sizes: Vec<usize>,
    budget: usize,
    random: Random,
    now: Option<Pick>,
    /// There is time for all.
    all: bool,
    /// Laws alone rank variants: the first that holds saves the others.
    ordered: bool,
    /// Nothing better is expected of those that nobody tried.
    pub settled: bool,
}

impl Search {
    pub fn new(goals: &[Goal], f: &mut dyn Field, budget: usize, seed: u64) -> Result<Search, Diags> {
        let (mut t, sizes, now, mut random) = (Table::new(goals, f), f.sizes(), f.now(), Random(seed));
        let first = first_look(&t, &sizes, budget, now.clone(), &mut random);
        t.look_at(f, first)?;
        let all = t.complete() && t.rows.len() <= budget;
        let ordered = all && t.rows.iter().all(|r| t.lawful(r).is_some());
        Ok(Search { t, sizes, budget, random, now, all, ordered, settled: false })
    }

    /// Finds the best that hold at all ends of their tolerance, best first. Who fails
    /// there leaves its place to others.
    pub fn best(&mut self, f: &mut dyn Field) -> Result<Vec<usize>, Diags> {
        loop {
            self.go(f)?;
            let models = self.t.models();
            loop {
                let t = &self.t;
                let front = t.best(&models);
                let ends = |&i: &usize| t.corners(&models, &t.rows[i].point).into_iter().map(move |e| (i, e));
                let new: Vec<(usize, Ends)> = front.iter().flat_map(ends).filter(|(i, e)| !t.rows[*i].ends.contains(e)).collect();
                if new.is_empty() {
                    return Ok(front);
                }
                if !self.t.stretch(f, new)? {
                    break;
                }
            }
        }
    }

    /// Goes on until the budget is spent or nothing better is to be expected.
    fn go(&mut self, f: &mut dyn Field) -> Result<(), Diags> {
        loop {
            let models = self.t.models();
            // Whatever is judged by the best so far has to know that they hold.
            if self.ordered || !self.all {
                stress(&mut self.t, &models, f)?;
            }
            let spent = self.t.tried() >= self.budget && !self.t.untried().is_empty();
            if spent || self.t.hopeless().is_some() {
                self.settled = false;
                return Ok(());
            }
            let batch = self.next(&models, f)?;
            if batch.is_empty() {
                self.settled = true;
                return Ok(());
            }
            self.t.measure(f, &batch)?;
        }
    }

    fn next(&mut self, models: &Models, f: &mut dyn Field) -> Result<Vec<usize>, Diags> {
        if self.ordered || self.all && self.t.tried() > 0 {
            return Ok(in_order(&self.t));
        }
        if self.t.tried() == 0 {
            return Ok(spread_out(&self.t, self.now.take(), (self.sizes.len() + 2).min(self.budget), &mut self.random));
        }
        if !self.t.complete() {
            let around = neighbours(&self.t, models, &self.sizes);
            self.t.look_at(f, around)?;
        }
        // Few at a time when there are few: each batch learns from those before.
        let size = (self.budget / 16).clamp(1, BATCH).min(self.budget - self.t.tried());
        Ok(promising(&self.t, models, size, &mut self.random))
    }
}

/// Runs those that seem best at the end of the tolerance where most is to be feared,
/// until the best are those that passed.
fn stress(t: &mut Table, models: &Models, f: &mut dyn Field) -> Result<(), Diags> {
    loop {
        let new = t.best(models).into_iter().filter(|&i| t.rows[i].ends.is_empty());
        let worst = |i: usize| Some((i, t.corners(models, &t.rows[i].point).into_iter().next()?));
        let jobs: Vec<(usize, Ends)> = new.filter_map(worst).collect();
        if jobs.is_empty() || t.stretch(f, jobs)? {
            return Ok(());
        }
    }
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

/// Variants far from each other, what the source says now among them, and both ends of
/// each variable as long as there are enough: models know nothing of what lies beyond the
/// outermost.
fn spread_out(t: &Table, now: Option<Pick>, count: usize, random: &mut Random) -> Vec<usize> {
    let mut chosen: Vec<usize> = Vec::new();
    chosen.extend(now.and_then(|now| t.rows.iter().position(|r| r.pick == now)));
    let rows = t.rows.len();
    let ends: Vec<(f64, f64)> = (0..t.rows.first().map_or(0, |r| r.point.len()))
        .map(|v| t.rows.iter().map(|r| r.point[v]).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x))))
        .collect();
    let news = |i: usize, chosen: &[usize]| {
        let is_new = |v: usize, end: f64| t.rows[i].point[v] == end && !chosen.iter().any(|&c| t.rows[c].point[v] == end);
        ends.iter().enumerate().map(|(v, (low, high))| usize::from(is_new(v, *low)) + usize::from(is_new(v, *high))).sum::<usize>()
    };
    while chosen.len() < count.min(rows) {
        // Every other one from the middle of the space: at its rim limits break first.
        let tries = if chosen.len() % 2 == 1 { 400 } else { 4 };
        let some: Vec<usize> = (0..tries).map(|_| random.below(rows)).filter(|i| !chosen.contains(i)).collect();
        let free = |i: &usize| chosen.iter().map(|&c| distance(&t.rows[*i].point, &t.rows[c].point)).fold(f64::INFINITY, f64::min);
        let worth = |i: usize| (if tries > 4 { news(i, &chosen) } else { 0 }, free(&i), i);
        let far = some.into_iter().map(worth).max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(b.2.cmp(&a.2)));
        chosen.extend(far.map(|(.., i)| i).or_else(|| (0..rows).find(|i| !chosen.contains(i))));
    }
    chosen
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi_(2)).sum()
}

/// The best ones with another value in one place. Any other: the next one is often no
/// better than tolerances blur, and the one after it is.
fn neighbours(t: &Table, models: &Models, sizes: &[usize]) -> Vec<Pick> {
    let mut out = Vec::new();
    for i in t.best(models) {
        for (v, n) in sizes.iter().enumerate() {
            out.extend((0..*n).filter(|k| *k != t.rows[i].pick[v]).map(|k| {
                let mut pick = t.rows[i].pick.clone();
                pick[v] = k;
                pick
            }));
        }
    }
    out
}

/// A variant nobody has tried, seen through the models.
struct Guess {
    row: usize,
    /// That it keeps limits and promises.
    chance: f64,
    /// The same if the models err more than they think.
    remote: f64,
    /// For each goal that ranks: value and standard deviation in the scale of its
    /// model.
    goals: Vec<(f64, f64)>,
}

/// What the models make of the variants nobody has tried.
struct Outlook<'a> {
    t: &'a Table,
    models: &'a Models,
    /// Lines that rank.
    ranking: Vec<usize>,
    guesses: Vec<Guess>,
    /// For each goal the best and the worst turned score of those that hold or may.
    spans: Vec<(f64, f64)>,
}

impl<'a> Outlook<'a> {
    fn new(t: &'a Table, models: &'a Models) -> Outlook<'a> {
        let mut o = Outlook { t, models, spans: Vec::new(), ranking: t.ranking(), guesses: Vec::new() };
        o.guesses = t.untried().into_iter().map(|i| o.guess(i)).collect();
        let holding = t.rows.iter().enumerate().filter_map(|(i, r)| Some((i, r.verdict.as_ref().filter(|v| v.holds())?)));
        let mut seen: Vec<Vec<f64>> = holding.filter_map(|(i, v)| Some(t.rated(models, i, v)?.scores)).collect();
        // Of the others what they may reach, which after one run is a lot.
        let likely = o.guesses.iter().filter(|g| g.chance > 0.2);
        seen.extend(likely.flat_map(|g| [-1.0, 1.0].map(|bold| o.hope(g, bold))));
        let ends = |g: usize| {
            let all = seen.iter().map(|s| s[g]).filter(|x| x.is_finite());
            let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
            if high > low { (low, high) } else { (low, low + low.abs().max(1e-12)) }
        };
        o.spans = (0..o.ranking.len()).map(ends).collect();
        o
    }

    fn guess(&self, row: usize) -> Guess {
        let r = &self.t.rows[row];
        let goal = |line: &usize| {
            let known = r.laws[*line].map(|v| (v, 0.0));
            // Without a model nothing has been measured yet.
            known.or_else(|| Some(self.models.lines.get(line)?.at(&r.point))).unwrap_or((0.0, 1.0))
        };
        let goals = self.ranking.iter().map(goal).collect();
        let [chance, remote] = [1.0, DOUBT].map(|doubt| self.models.chance(self.t, &r.point, doubt) * self.promises(&r.point));
        Guess { row, chance, remote, goals }
    }

    /// Turned scores if the variant is some standard deviations better than expected.
    fn hope(&self, g: &Guess, bold: f64) -> Vec<f64> {
        let score = |(line, &(y, sd)): (&usize, &(f64, f64))| {
            let sense = &self.t.goals[*line].sense;
            let y = if *sense == Sense::Maximize { y + bold * sd } else { y - bold * sd };
            turned(sense, self.models.lines.get(line).map_or(y, |m| m.back(y)))
        };
        self.ranking.iter().zip(&g.goals).map(score).collect()
    }

    /// 0 for the best score there is and 1 for the worst.
    fn unit(&self, scores: &[f64]) -> Vec<f64> {
        self.spans.iter().zip(scores).map(|((low, high), s)| (s - low) / (high - low)).collect()
    }

    /// Chance that promises without a number are kept, from variants nearby. Of those
    /// that were stopped by something else nobody knows.
    fn promises(&self, point: &[f64]) -> f64 {
        let (mut kept, mut all) = (0.5, 0.6);
        for r in &self.t.rows {
            let Some(v) = r.verdict.as_ref().filter(|v| v.holds() || v.dark) else { continue };
            let weight = (-distance(&r.point, point) * 12.0).exp_();
            all += weight;
            kept += if v.holds() { weight } else { 0.0 };
        }
        kept / all
    }

    /// What a variant that holds adds to the volume of a front if it is so many standard
    /// deviations better than expected. Without a front they are all the same.
    fn gain(&self, front: &[Vec<f64>], g: &Guess, bold: f64) -> f64 {
        if front.is_empty() || self.ranking.is_empty() {
            return 1.0;
        }
        let reference = vec![REFERENCE; self.ranking.len()];
        let better = [front, &[self.unit(&self.hope(g, bold))]].concat();
        hypervolume(&better, &reference) - hypervolume(front, &reference)
    }
}

/// The next batch: variants likely to hold and to be better than the front. None
/// when nothing is to be expected of any.
fn promising(t: &Table, models: &Models, size: usize, random: &mut Random) -> Vec<usize> {
    let o = Outlook::new(t, models);
    let best = t.best(models).into_iter().filter_map(|i| t.rated(models, i, t.rows[i].verdict.as_ref()?));
    let mut front: Vec<Vec<f64>> = best.map(|r| o.unit(&r.scores)).collect();
    let mut chosen: Vec<usize> = Vec::new();
    let hope = |g: &Guess| g.remote * o.gain(&front, g, DOUBT) > WORTHWHILE;
    if t.telling(t.tried()) && !front.is_empty() && !o.guesses.iter().any(hope) {
        return chosen;
    }
    for n in 0..size {
        let bold = [1.0, 0.3, 2.0, 0.6][n % 4];
        let first = |f: &dyn Fn(&Guess) -> f64| {
            let open = o.guesses.iter().filter(|g| !chosen.contains(&g.row)).map(|g| (f(g), g));
            open.filter(|(w, _)| *w > 0.0).max_by(|(a, x), (b, y)| a.total_cmp(b).then(y.row.cmp(&x.row))).map(|(_, g)| g)
        };
        // Two that are alike teach little more than one.
        let apart = |g: &Guess| {
            let near = |i: &usize| (-12.0 * distance(&t.rows[*i].point, &t.rows[g.row].point)).exp_();
            chosen.iter().map(|i| 1.0 - near(i)).product::<f64>()
        };
        // Now and then where the models know least: they expect no jumps.
        let curious = || first(&|g| g.goals.iter().map(|(_, sd)| sd).sum::<f64>() * g.chance.max(0.02) * apart(g));
        let greedy = || first(&|g| g.chance * o.gain(&front, g, bold) * apart(g));
        let next = if random.below(6) == 0 { curious().or_else(greedy) } else { greedy().or_else(curious) };
        let Some(g) = next else { break };
        chosen.push(g.row);
        if g.chance > 0.5 {
            front.push(o.unit(&o.hope(g, 0.0)));
        }
    }
    chosen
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting_through_a_space() {
        let all: Vec<Pick> = (0..6).map(|i| nth(&[2, 3], i)).collect();
        assert_eq!(all, [[0, 0], [0, 1], [0, 2], [1, 0], [1, 1], [1, 2]]);
    }
}
