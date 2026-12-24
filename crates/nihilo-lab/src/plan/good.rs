//! Good boards: what they read at each step.

use super::bad::resolution;
use super::bench::{Bench, Reading, Room, Stand};
use super::draft::Candidate;
use super::limits::{self, passes};
use super::spread::{self, Factor, Spread};
use super::station;
use crate::Watch;
use nihilo_ir::*;

/// Extreme boards on which an operator tries everything, at least.
const FEW: usize = 4;

/// All steps on a good board whose values `at` picks, 0..1 between their edges.
pub fn run(good: &Stand, factors: &[Factor], steps: &[TestAction], at: impl Fn(usize) -> f64) -> Result<Vec<Reading>, Diag> {
    Ok(tried(good, factors, steps, at)?.0)
}

/// The same, and the [pace](Bench::pace) of the board.
fn tried(good: &Stand, factors: &[Factor], steps: &[TestAction], at: impl Fn(usize) -> f64) -> Result<(Vec<Reading>, f64), Diag> {
    let rests = |s: &&TestAction| matches!(s, TestAction::MeasureOhms { .. } | TestAction::MeasureFarads { .. });
    let (still, room) = spread::board(&good.design, factors, true, &at);
    let mut b = Bench::new(good, &still, room)?;
    let mut readings: Vec<Reading> = steps.iter().take_while(rests).map(|s| b.step(s)).collect();
    let (board, room) = spread::board(&good.design, factors, false, &at);
    let mut b = Bench::new(good, &board, room)?;
    readings.extend(steps.iter().skip(readings.len()).map(|s| b.step(s)));
    let pace = b.pace()?;
    Ok((readings, pace))
}

/// What a board with nominal values reads for somebody who takes his time: at each step
/// the readings of all moments at which he may come to it. Instruments are read all the
/// time after the last step that every plan has, and what else is left as much later as
/// the steps before take him. And the [pace](Bench::pace) of the board.
fn unhurried(good: &Stand, all: &[Candidate]) -> Result<(Vec<Vec<Reading>>, f64), Diag> {
    let action = |i: usize| &all[i].step.action;
    let meter = |i: &usize| matches!(action(*i), TestAction::MeasureVolts { .. } | TestAction::MeasureSupplyAmps { .. });
    let still = |i: &usize| matches!(action(*i), TestAction::MeasureOhms { .. } | TestAction::MeasureFarads { .. });
    let mut b = Bench::new(good, &good.design, Room::USUAL)?;
    let mut read = vec![Vec::new(); all.len()];
    let steps: Vec<usize> = (0..all.len()).filter(|i| !still(i)).collect();
    for part in steps.chunk_by(|_, next| !all[*next].needed) {
        let (first, others) = part.split_at(usize::from(all[part[0]].needed));
        for i in first {
            read[*i].push(b.step(action(*i)));
        }
        let (meters, others): (Vec<usize>, Vec<usize>) = others.iter().partition(|i| meter(i));
        let shown = b.watch(&meters.iter().map(|i| action(*i)).collect::<Vec<_>>(), station::MOMENTS)?;
        for (i, shown) in meters.into_iter().zip(shown) {
            read[i] = shown;
        }
        for i in others {
            read[i].push(b.step(action(i)));
            b.idle(all[i].seconds);
        }
    }
    Ok((read, b.pace()?))
}

/// What good boards read at each candidate, one spread for each number, and the
/// [pace](Bench::pace) of the busiest. Steps that a good board may fail go.
pub fn ranges(
    good: &Stand,
    factors: &[Factor],
    all: &mut Vec<Candidate>,
    notes: &mut Vec<Diag>,
    w: &mut Watch,
) -> Result<(Vec<Vec<Spread>>, f64), Diags> {
    let runs = spread::runs(factors.len());
    let steps: Vec<TestAction> = all.iter().map(|c| c.step.action.clone()).collect();
    let quick = quick(all);
    // The slow one takes longest, so it starts first.
    let boards: Vec<Option<usize>> = std::iter::once(None).chain((0..runs).map(Some)).collect();
    let one = |board: &Option<usize>| {
        let Some(board) = *board else { return unhurried(good, all) };
        let edge = |f: usize| if spread::at_high_edge(board, f) { 1.0 } else { 0.0 };
        let (readings, pace) = tried(good, factors, if spread::one_of_few(board, runs) { &steps } else { &steps[..quick] }, edge)?;
        Ok((readings.into_iter().map(|r| vec![r]).collect(), pace))
    };
    let done = w.each(&boards, one, |n, _| (n % 16 == 0).then(|| format!("test plan: {n} of {runs} good boards")))?;
    let (done, paces): (Vec<_>, Vec<f64>) = done.into_iter().collect::<Result<Vec<_>, Diag>>()?.into_iter().unzip();
    let pace = paces.into_iter().fold(0.0, f64::max);
    let mut done = done.into_iter();
    let slow = done.next().unwrap_or_default();
    let readings: Vec<Vec<Reading>> = done.map(|board| board.into_iter().flatten().collect()).collect();
    let mut ranges = Vec::new();
    let mut kept = Vec::new();
    for (i, c) in all.iter().enumerate() {
        // What comes after a step that goes, goes too.
        if c.after.is_some_and(|before| !kept.contains(&before)) {
            continue;
        }
        let action = &c.step.action;
        let (tried, readings): (Vec<usize>, Vec<&Reading>) =
            readings.iter().enumerate().filter_map(|(run, r)| Some((run, r.get(i)?))).unzip();
        let mut leave_out =
            |why: String| notes.push(Diag::note("Q005", format!("good boards differ too much for `{}`: {why}", c.step.name)));
        let blamed = |fails: &dyn Fn(usize) -> bool| {
            let boards: Vec<(usize, bool)> = tried.iter().enumerate().map(|(k, run)| (*run, fails(k))).collect();
            spread::culprit(&good.design, factors, &boards)
        };
        let numbers = match numbers(action, &readings) {
            Ok(numbers) => numbers,
            Err(r) => {
                let who = blamed(&|k| !passes(action, readings[k]));
                leave_out(match who {
                    Some(who) => format!("those with {who} read {}", r.show(action)),
                    None => format!("one reads {}", r.show(action)),
                });
                continue;
            }
        };
        let count = numbers[0].len();
        let mut later = Vec::new();
        for r in &slow[i] {
            later.push(limits::numbers(r).filter(|n| passes(action, r) && n.len() == count).ok_or(r));
        }
        let later: Vec<Vec<f64>> = match later.into_iter().collect() {
            Ok(later) => later,
            Err(r) => {
                leave_out(format!("for an operator who takes his time, one reads {}", r.show(action)));
                continue;
            }
        };
        let column = |k: usize, rows: &[Vec<f64>]| rows.iter().map(|x| x[k]).collect::<Vec<_>>();
        let factors = if i < quick { factors.len() } else { 0 };
        let digits = resolution(c);
        let one = |k: usize| {
            let now = limits::asleep(&good.design, action, limits::spread(action, &column(k, &numbers), factors));
            limits::at_any_moment(action, now, &column(k, &later), digits.get(k).copied().unwrap_or(0.0))
        };
        let spreads: Vec<Spread> = (0..count).map(one).collect();
        if c.signs.iter().zip(&spreads).any(|((_, sign), s)| !sign.holds(s.low, s.high)) {
            let who = blamed(&|k| c.signs.iter().zip(&numbers[k]).any(|((_, sign), v)| !sign.holds(*v, *v)));
            leave_out(match who {
                Some(who) => format!("those with {who} do not look like that"),
                None => "not all of them look like that".into(),
            });
            continue;
        }
        ranges.push(spreads);
        kept.push(i);
    }
    *all = only(all, &kept);
    Ok((ranges, pace))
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
/// Steps that one of them fails go, and those that need them.
pub fn extremes(
    good: &Stand,
    factors: &[Factor],
    all: &[Candidate],
    chosen: &mut Vec<usize>,
    ranges: &mut [Vec<Spread>],
    notes: &mut Vec<Diag>,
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
    let mut failed: Vec<(usize, Reading)> = Vec::new();
    for readings in w.each(&jobs, one, news)? {
        for ((step, action), r) in chosen.iter().zip(&actions).zip(readings?) {
            match limits::numbers(&r).filter(|n| passes(action, &r) && n.len() == ranges[*step].len()) {
                Some(numbers) => ranges[*step].iter_mut().zip(numbers).for_each(|(range, v)| range.include(v)),
                None if failed.iter().any(|(known, _)| known == step) => {}
                None => failed.push((*step, r)),
            }
        }
    }
    let mut kept: Vec<usize> = Vec::new();
    for (step, action) in chosen.iter().zip(&actions) {
        if let Some((_, r)) = failed.iter().find(|(failed, _)| failed == step) {
            let name = &all[*step].step.name;
            let why = format!("good boards differ too much for `{name}`: one with all tolerances to one side reads {}", r.show(action));
            notes.push(Diag::note("Q005", why));
        } else if all[*step].after.is_none_or(|before| kept.contains(&before)) {
            kept.push(*step);
        }
    }
    *chosen = kept;
    Ok(())
}
