//! Good boards: what they read at each step.

use super::bench::{Bench, Reading, Stand};
use super::draft::Candidate;
use super::limits::{self, passes};
use super::spread::{self, Factor, Spread};
use crate::Watch;
use nihilo_ir::*;

/// Extreme boards on which an operator tries everything, at least.
const FEW: usize = 4;

/// All steps on a good board whose values `at` picks, 0..1 between their edges.
pub fn run(good: &Stand, factors: &[Factor], steps: &[TestAction], at: impl Fn(usize) -> f64) -> Result<Vec<Reading>, Diag> {
    let rests = |s: &&TestAction| matches!(s, TestAction::MeasureOhms { .. } | TestAction::MeasureFarads { .. });
    let (still, room) = spread::board(&good.design, factors, true, &at);
    let mut b = Bench::new(good, &still, room)?;
    let mut readings: Vec<Reading> = steps.iter().take_while(rests).map(|s| b.step(s)).collect();
    let (board, room) = spread::board(&good.design, factors, false, &at);
    let mut b = Bench::new(good, &board, room)?;
    readings.extend(steps.iter().skip(readings.len()).map(|s| b.step(s)));
    Ok(readings)
}

/// What good boards read at each candidate, one spread for each number. Steps that
/// a good board may fail go.
pub fn ranges(
    good: &Stand,
    factors: &[Factor],
    all: &mut Vec<Candidate>,
    notes: &mut Vec<Diag>,
    w: &mut Watch,
) -> Result<Vec<Vec<Spread>>, Diags> {
    let runs: Vec<usize> = (0..spread::runs(factors.len())).collect();
    let steps: Vec<TestAction> = all.iter().map(|c| c.step.action.clone()).collect();
    let quick = quick(all);
    let one = |board: &usize| {
        let edge = |f: usize| if spread::at_high_edge(*board, f) { 1.0 } else { 0.0 };
        run(good, factors, if spread::one_of_few(*board, runs.len()) { &steps } else { &steps[..quick] }, edge)
    };
    let readings = w.each(&runs, one, |n, _| (n % 16 == 0).then(|| format!("test plan: {n} of {} good boards", runs.len())))?;
    let readings: Vec<Vec<Reading>> = readings.into_iter().collect::<Result<_, _>>()?;
    let mut ranges = Vec::new();
    let mut kept = Vec::new();
    for (i, c) in all.iter().enumerate() {
        // What comes after a step that goes, goes too.
        if c.after.is_some_and(|before| !kept.contains(&before)) {
            continue;
        }
        let readings: Vec<&Reading> = readings.iter().filter_map(|r| r.get(i)).collect();
        let mut leave_out =
            |why: String| notes.push(Diag::note("Q005", format!("good boards differ too much for `{}`: {why}", c.step.name)));
        let numbers = match numbers(&c.step.action, &readings) {
            Ok(numbers) => numbers,
            Err(r) => {
                leave_out(format!("one reads {}", r.show(&c.step.action)));
                continue;
            }
        };
        let factors = if i < quick { factors.len() } else { 0 };
        let one = |k: usize| limits::spread(&c.step.action, &numbers.iter().map(|x| x[k]).collect::<Vec<_>>(), factors);
        let spreads: Vec<Spread> = (0..numbers[0].len()).map(|k| limits::asleep(&good.design, &c.step.action, one(k))).collect();
        if c.signs.iter().zip(&spreads).any(|((_, sign), s)| !sign.holds(s.low, s.high)) {
            leave_out("not all of them look like that".into());
            continue;
        }
        ranges.push(spreads);
        kept.push(i);
    }
    *all = only(all, &kept);
    Ok(ranges)
}

/// The first step that somebody has to do something for. From there on the
/// simulator takes longest and learns least.
pub fn quick(all: &[Candidate]) -> usize {
    all.iter().position(|c| !c.acts.is_empty()).unwrap_or(all.len())
}

/// The numbers that each board reads at a step, or the reading of one that has
/// none or others.
fn numbers<'r>(action: &TestAction, readings: &[&'r Reading]) -> Result<Vec<Vec<f64>>, &'r Reading> {
    let mut all: Vec<Vec<f64>> = Vec::new();
    for r in readings {
        match limits::numbers(r).filter(|n| passes(action, r) && all.first().is_none_or(|first| first.len() == n.len())) {
            Some(n) => all.push(n),
            None => return Err(r),
        }
    }
    Ok(all)
}

/// These candidates, each still after the one it follows.
fn only(all: &[Candidate], kept: &[usize]) -> Vec<Candidate> {
    let place = |before: usize| kept.iter().position(|k| *k == before);
    kept.iter().map(|i| Candidate { after: all[*i].after.and_then(place), ..all[*i].clone() }).collect()
}

/// Runs the chosen steps, one after the other as in the plan, on the good boards
/// that read most and least at one of them, and adds what they read to `ranges`.
/// People do their part of it on the first few, and on all that say the most and the
/// least: what the firmware measures it says again when somebody has done something.
pub fn extremes(
    good: &Stand,
    factors: &[Factor],
    all: &[Candidate],
    chosen: &[usize],
    ranges: &mut [Vec<Spread>],
    w: &mut Watch,
) -> Result<(), Diags> {
    let mut boards: Vec<Vec<bool>> = Vec::new();
    let mut add = |step: &usize| {
        for top in ranges[*step].iter().map(|r| &r.top).filter(|top| !top.is_empty()) {
            let bottom = top.iter().map(|edge| !edge).collect();
            for board in [top.clone(), bottom] {
                if !boards.contains(&board) {
                    boards.push(board);
                }
            }
        }
        boards.len()
    };
    let (says, shows): (Vec<usize>, Vec<usize>) = chosen.iter().partition(|s| all[**s].line.is_some());
    let whole = says.iter().map(&mut add).max().unwrap_or(0).max(FEW);
    shows.iter().for_each(|s| {
        add(s);
    });
    let actions: Vec<TestAction> = chosen.iter().map(|s| all[*s].step.action.clone()).collect();
    let quick = chosen.iter().filter(|s| **s < quick(all)).count();
    let jobs: Vec<usize> = (0..boards.len()).collect();
    let one = |board: &usize| {
        let edge = |f: usize| if boards[*board][f] { 1.0 } else { 0.0 };
        run(good, factors, if *board < whole { &actions } else { &actions[..quick] }, edge)
    };
    let news = |n: usize, _: &_| n.is_multiple_of(8).then(|| format!("test plan: {n} of {} extreme boards", boards.len()));
    for readings in w.each(&jobs, one, news)? {
        for (step, r) in chosen.iter().zip(readings?) {
            for (range, v) in ranges[*step].iter_mut().zip(limits::numbers(&r).unwrap_or_default()) {
                range.include(v);
            }
        }
    }
    Ok(())
}
