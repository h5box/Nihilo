//! Good boards: what they read at each step.

use super::bench::{Bench, Reading, Stand};
use super::draft::Candidate;
use super::limits::{self, passes};
use super::spread::{self, Factor, Spread};
use crate::Watch;
use nihilo_ir::*;

/// Good boards on which an operator tries everything. Eyes and ears need no exact
/// limits, so a few of all kinds will do.
const FEW: usize = 8;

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
    // One more than a power of two meets both edges of every factor.
    let whole = |run: usize| run.is_multiple_of((runs.len() / FEW).max(1) + 1);
    let one = |board: &usize| {
        let edge = |f: usize| if spread::at_high_edge(*board, f) { 1.0 } else { 0.0 };
        run(good, factors, if whole(*board) { &steps } else { &steps[..quick] }, edge)
    };
    let readings = w.each(&runs, one, |n, _| (n % 16 == 0).then(|| format!("test plan: {n} of {} good boards", runs.len())))?;
    let readings: Vec<Vec<Reading>> = readings.into_iter().collect::<Result<_, _>>()?;
    let mut ranges = Vec::new();
    let mut kept = Vec::new();
    for (i, c) in all.iter().enumerate() {
        let readings: Vec<&Reading> = readings.iter().filter_map(|r| r.get(i)).collect();
        match numbers(&c.step.action, &readings) {
            Ok(numbers) => {
                let factors = if i < quick { factors.len() } else { 0 };
                let one = |k: usize| limits::spread(&c.step.action, &numbers.iter().map(|x| x[k]).collect::<Vec<_>>(), factors);
                ranges.push((0..numbers[0].len()).map(|k| limits::asleep(&good.design, &c.step.action, one(k))).collect());
                kept.push(i);
            }
            Err(r) => {
                let text = format!("good boards differ too much for `{}`: one reads {}", c.step.name, r.show(&c.step.action));
                notes.push(Diag::note("Q005", text));
            }
        }
    }
    keep(all, &kept);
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

/// Keeps these candidates; what comes after one that goes, goes too.
fn keep(all: &mut Vec<Candidate>, kept: &[usize]) {
    let old = std::mem::take(all);
    let mut places: Vec<Option<usize>> = vec![None; old.len()];
    for i in kept {
        let mut c = old[*i].clone();
        if let Some(before) = c.after {
            let Some(place) = places[before] else { continue };
            c.after = Some(place);
        }
        places[*i] = Some(all.len());
        all.push(c);
    }
}

/// Runs the chosen steps, one after the other as in the plan, on the good boards
/// that read most and least at one of them, and adds what they read to `ranges`.
/// People do their part of it on the first few.
pub fn extremes(
    good: &Stand,
    factors: &[Factor],
    all: &[Candidate],
    chosen: &[usize],
    ranges: &mut [Vec<Spread>],
    w: &mut Watch,
) -> Result<(), Diags> {
    let mut boards: Vec<Vec<bool>> = Vec::new();
    for top in chosen.iter().flat_map(|s| &ranges[*s]).map(|r| &r.top).filter(|top| !top.is_empty()) {
        let bottom = top.iter().map(|edge| !edge).collect();
        for board in [top.clone(), bottom] {
            if !boards.contains(&board) {
                boards.push(board);
            }
        }
    }
    let actions: Vec<TestAction> = chosen.iter().map(|s| all[*s].step.action.clone()).collect();
    let quick = chosen.iter().filter(|s| **s < quick(all)).count();
    let jobs: Vec<usize> = (0..boards.len()).collect();
    let one = |board: &usize| {
        let edge = |f: usize| if boards[*board][f] { 1.0 } else { 0.0 };
        run(good, factors, if *board < FEW / 2 { &actions } else { &actions[..quick] }, edge)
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
