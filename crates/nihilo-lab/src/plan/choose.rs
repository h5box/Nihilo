//! Which steps are worth the operator's time.

use super::draft::Candidate;
use nihilo_ir::PartId;

/// What a test of one board may cost, in seconds, putting it in and taking it
/// out included.
pub const BUDGET: f64 = 70.0;

/// More than that a test may cost only for steps that find at least so many faults a second which no
/// other one finds: two for a reading of the meter.
const WORTH: f64 = 0.5;
/// And no more than this, in seconds.
pub const LONGEST: f64 = 180.0;

/// Steps of a plan, and what became of the rest.
#[derive(Debug, Default, PartialEq)]
pub struct Choice {
    /// Numbers of the candidates, ascending.
    pub steps: Vec<usize>,
    /// Left out for want of time, with the number of faults only they find.
    pub dropped: Vec<(usize, usize)>,
}

/// `finds[step]` has a bit for every fault that the step finds. The fewest
/// seconds that find everything there is to find, as far as a greedy search
/// gets, no more than `budget` unless they are [`WORTH`] it, and never more than `longest`.
/// Every button is pressed once whatever that finds and takes: solder is not all that may be wrong
/// with it, and no list of mistakes has a spring that broke.
pub fn choose(all: &[Candidate], finds: &[Vec<bool>], budget: f64, longest: f64) -> Choice {
    let faults = finds.first().map_or(0, Vec::len);
    let mut chosen: Vec<bool> = all.iter().map(|c| c.needed).collect();
    let total = |chosen: &[bool]| (0..all.len()).filter(|s| chosen[*s]).map(|s| all[s].seconds).sum::<f64>();
    let gain = |chosen: &[bool], extra: &[usize]| {
        let known = |f: usize| (0..all.len()).any(|s| chosen[s] && finds[s][f]);
        (0..faults).filter(|f| extra.iter().any(|s| finds[*s][*f]) && !known(*f)).count()
    };
    // Takes what is worth its time, as long as there is time, and tells whether it took any.
    let take = |chosen: &mut [bool], budget: f64, longest: f64| {
        let before = total(chosen);
        loop {
            let now = total(chosen);
            let offers = (0..all.len()).filter(|s| !chosen[*s] && all[*s].reached).map(|s| {
                let extra = with_what_it_needs(all, s, chosen);
                let cost: f64 = extra.iter().map(|s| all[*s].seconds).sum();
                (gain(chosen, &extra), cost, extra)
            });
            let worth = |offer: &(usize, f64, Vec<usize>)| offer.0 as f64 / offer.1.max(0.1);
            // The first of equals.
            let fits = |o: &(usize, f64, Vec<usize>)| now + o.1 <= budget || (now + o.1 <= longest && worth(o) >= WORTH);
            let best = offers.filter(|o| o.0 > 0 && fits(o)).fold(None, |best: Option<(usize, f64, Vec<usize>)>, o| match best {
                Some(b) if worth(&b) >= worth(&o) => Some(b),
                _ => Some(o),
            });
            let Some((_, _, extra)) = best else { return total(chosen) > before };
            extra.iter().for_each(|s| chosen[*s] = true);
        }
    };
    take(&mut chosen, f64::INFINITY, f64::INFINITY);
    let mut buttons: Vec<PartId> = all.iter().filter(|c| c.reached).flat_map(|c| c.buttons.iter().copied()).collect();
    buttons.sort_unstable();
    buttons.dedup();
    for button in buttons {
        let presses = |s: &usize| all[*s].reached && all[*s].buttons.contains(&button);
        if (0..all.len()).filter(presses).any(|s| chosen[s]) {
            continue;
        }
        let seconds = |s: usize| with_what_it_needs(all, s, &chosen).iter().map(|s| all[*s].seconds).sum::<f64>();
        // The first of equals.
        let least = (0..all.len()).filter(presses).min_by(|a, b| seconds(*a).total_cmp(&seconds(*b)));
        let extra = with_what_it_needs(all, least.expect("one presses it"), &chosen);
        extra.iter().for_each(|s| chosen[*s] = true);
    }
    prune(all, finds, &mut chosen);
    let mut dropped = Vec::new();
    while total(&chosen) > budget {
        let Some((step, _)) = free(all, &chosen)
            .map(|s| (s, only_by(finds, &chosen, s)))
            .min_by(|a, b| (a.1 as f64 * all[b.0].seconds).total_cmp(&(b.1 as f64 * all[a.0].seconds)))
        else {
            break;
        };
        if total(&chosen) <= longest && only_by(finds, &chosen, step) as f64 >= WORTH * all[step].seconds {
            break;
        }
        chosen[step] = false;
        dropped.push(step);
        prune(all, finds, &mut chosen);
    }
    // What had to go may leave enough time for something shorter that finds a part of the same.
    while take(&mut chosen, budget, longest) {
        prune(all, finds, &mut chosen);
    }
    let missed = |s: usize| gain(&chosen, &with_what_it_needs(all, s, &chosen));
    let dropped = dropped.into_iter().map(|s| (s, missed(s))).filter(|(s, only)| !chosen[*s] && *only > 0).collect();
    Choice { steps: (0..all.len()).filter(|s| chosen[*s]).collect(), dropped }
}

/// Chooses when not every step has been tried on every board: `known` says what each of the first steps finds on those boards
/// where it was, and `stopped` which boards went no further than what found them. The others take longer and are tried on boards
/// that the choice so far lets through. They may push a quick step out of the plan, and what only that one found is tried with
/// them next, until nothing gets through untried. A step that is there for boards that were stopped has to show first that no
/// later one finds them for nothing. `boards` has the faults of each board; `try_all` tries every step on the marked ones and
/// tells what is known then.
pub fn in_rounds<E>(
    all: &[Candidate],
    mut known: Vec<Vec<bool>>,
    (budget, longest): (f64, f64),
    boards: &[Vec<usize>],
    mut stopped: Vec<bool>,
    mut try_all: impl FnMut(&[bool]) -> Result<Vec<Vec<bool>>, E>,
) -> Result<Choice, E> {
    let mut tried: Vec<bool> = stopped.iter().map(|stopped| known.len() == all.len() && !stopped).collect();
    loop {
        let some = &all[..known.len()];
        let choice = choose(some, &known, budget, longest);
        let escapes = |fault: &usize| choice.steps.iter().all(|s| !known[*s][*fault]);
        let mut next: Vec<bool> = boards.iter().zip(&tried).map(|(faults, tried)| !tried && faults.iter().any(escapes)).collect();
        let chosen: Vec<bool> = (0..some.len()).map(|s| choice.steps.contains(&s)).collect();
        let seconds: f64 = choice.steps.iter().map(|s| some[*s].seconds).sum();
        for step in free(some, &chosen) {
            // So many of its own keep it in the plan.
            let mut wanted = if seconds > budget { (WORTH * some[step].seconds).ceil().max(1.0) as usize } else { 1 };
            let own = |fault: &usize| known[step][*fault] && !choice.steps.iter().any(|s| *s != step && known[*s][*fault]);
            let counts = |board: usize| boards[board].iter().filter(|fault| own(fault)).count();
            let sure: usize = (0..boards.len()).filter(|b| !stopped[*b]).map(counts).sum();
            wanted = wanted.saturating_sub(sure);
            for board in (0..boards.len()).filter(|b| stopped[*b]) {
                let count = counts(board);
                if wanted > 0 && count > 0 {
                    next[board] = true;
                    wanted = wanted.saturating_sub(count);
                }
            }
        }
        if !next.contains(&true) {
            return Ok(choice);
        }
        known = try_all(&next)?;
        for (board, _) in next.iter().enumerate().filter(|(_, next)| **next) {
            (tried[board], stopped[board]) = (true, false);
        }
    }
}

/// A step and those it cannot do without, as far as they are not chosen.
fn with_what_it_needs(all: &[Candidate], step: usize, chosen: &[bool]) -> Vec<usize> {
    let mut extra = vec![step];
    let mut at = step;
    while let Some(before) = all[at].after {
        if !chosen[before] {
            extra.push(before);
        }
        at = before;
    }
    extra
}

/// Chosen steps that could go: nothing needs them, and no button stays without one.
fn free<'a>(all: &'a [Candidate], chosen: &'a [bool]) -> impl Iterator<Item = usize> + 'a {
    let leant_on = move |s: usize| (0..all.len()).any(|t| chosen[t] && all[t].after == Some(s));
    let pressed_again = move |b: &PartId, s: usize| (0..all.len()).any(|t| t != s && chosen[t] && all[t].buttons.contains(b));
    let spare = move |s: usize| all[s].buttons.iter().all(|b| pressed_again(b, s));
    (0..all.len()).filter(move |s| chosen[*s] && !all[*s].needed && !leant_on(*s) && spare(*s))
}

/// Faults that no other chosen step finds.
fn only_by(finds: &[Vec<bool>], chosen: &[bool], step: usize) -> usize {
    let others = |f: usize| (0..finds.len()).any(|s| s != step && chosen[s] && finds[s][f]);
    (0..finds[step].len()).filter(|f| finds[step][*f] && !others(*f)).count()
}

/// Takes out what the others find as well, the dearest first.
fn prune(all: &[Candidate], finds: &[Vec<bool>], chosen: &mut [bool]) {
    loop {
        let idle = free(all, chosen).filter(|s| only_by(finds, chosen, *s) == 0);
        let Some(step) = idle.fold(None, |best: Option<usize>, s| match best {
            Some(b) if all[b].seconds >= all[s].seconds => Some(b),
            _ => Some(s),
        }) else {
            return;
        };
        chosen[step] = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::TestAction;

    fn step(seconds: f64, needed: bool, after: Option<usize>) -> Candidate {
        Candidate {
            needed,
            after,
            ..Candidate::new(String::new(), TestAction::Send { text: String::new(), after_seconds: 0.0, then: Vec::new() }, seconds)
        }
    }

    fn bits(s: &str) -> Vec<bool> {
        s.chars().map(|c| c == '1').collect()
    }

    #[test]
    fn cheap_steps_that_find_something() {
        let all =
            [step(5.0, true, None), step(4.0, false, None), step(4.0, false, None), step(1.0, false, None), step(4.0, false, Some(3))];
        let finds = ["100000", "011100", "001000", "000000", "000010"].map(bits);
        // The third finds nothing new, the fifth needs the fourth, the last fault escapes.
        assert_eq!(choose(&all, &finds, 60.0, 60.0).steps, [0, 1, 3, 4]);
        // Without time for all of it the poorest goes, with what only it needs.
        let tight = choose(&all, &finds, 10.0, 10.0);
        assert_eq!((tight.steps, tight.dropped), (vec![0, 1], vec![(4, 1)]));
    }

    /// The second finds two faults in 4 s and does not fit. What it leaves is enough for the
    /// third, which finds one of them, and which nobody wanted as long as the second was there.
    #[test]
    fn time_that_is_left_goes_to_something_shorter() {
        let all = [step(5.0, true, None), step(4.0, false, None), step(2.5, false, None), step(4.0, false, None)];
        let finds = ["100000", "011000", "010000", "000111"].map(bits);
        let choice = choose(&all, &finds, 12.0, 12.0);
        assert_eq!((choice.steps, choice.dropped), (vec![0, 2, 3], vec![(1, 1)]));
        // With another half second less there is no time for it either.
        let choice = choose(&all, &finds, 11.0, 11.0);
        assert_eq!((choice.steps, choice.dropped), (vec![0, 3], vec![(1, 2)]));
    }

    /// Beyond the usual time only what finds much for it stays, and nothing beyond the longest.
    #[test]
    fn more_time_for_what_is_worth_it() {
        let all = [step(5.0, true, None), step(4.0, false, None), step(4.0, false, None), step(4.0, false, None)];
        let finds = ["10000000", "01110000", "00001110", "00000001"].map(bits);
        assert_eq!(choose(&all, &finds, 5.0, 13.0).steps, [0, 1, 2]);
        assert_eq!(choose(&all, &finds, 5.0, 60.0).steps, [0, 1, 2]);
        assert_eq!(choose(&all, &finds, 5.0, 12.0).steps, [0, 2]);
        assert_eq!(choose(&all, &finds, 17.0, 17.0).steps, [0, 1, 2, 3]);
        // What the jig cannot do is in no plan.
        let mut all = all;
        all[1].reached = false;
        assert_eq!(choose(&all, &finds, 60.0, 60.0).steps, [0, 2, 3]);
    }

    /// Each keeps the cheaper of its steps, though they find nothing and there is no time, or the only one.
    #[test]
    fn every_button_is_pressed_once() {
        let mut all = [step(5.0, true, None), step(9.0, false, None), step(4.0, false, None), step(4.0, false, Some(0))];
        (all[1].buttons, all[2].buttons, all[3].buttons) = (vec![7], vec![7], vec![8]);
        let finds = ["1000", "0000", "0000", "0000"].map(bits);
        assert_eq!(choose(&all, &finds, 6.0, 6.0).steps, [0, 2, 3]);
        // What finds something with the same button does for it as well.
        let better = ["1000", "0110", "0000", "0000"].map(bits);
        assert_eq!(choose(&all, &better, 60.0, 60.0).steps, [0, 1, 3]);
        // The jig cannot do what would be needed for one.
        all[3].reached = false;
        assert_eq!(choose(&all, &finds, 6.0, 6.0).steps, [0, 2]);
    }

    #[test]
    fn what_only_a_dropped_step_found_is_tried_again() {
        // The second step takes the time of the first; the third finds the same in less.
        let all = [step(20.0, false, None), step(40.0, false, None), step(5.0, false, None)];
        let finds = ["1000", "0111", "1000"].map(bits);
        let boards = [vec![0], vec![1], vec![2, 3]];
        let mut tried = [false; 3];
        let mut rounds = Vec::new();
        let try_all = |next: &[bool]| {
            rounds.push(next.to_vec());
            tried.iter_mut().zip(next).for_each(|(tried, next)| *tried |= next);
            let there = |fault: usize| boards.iter().zip(&tried).any(|(faults, tried)| *tried && faults.contains(&fault));
            Ok::<_, ()>((0..3).map(|s| (0..4).map(|f| finds[s][f] && (s == 0 || there(f))).collect()).collect())
        };
        let choice = in_rounds(&all, vec![finds[0].clone()], (50.0, 50.0), &boards, vec![false; 3], try_all).unwrap();
        assert_eq!((choice.steps, choice.dropped), (vec![1, 2], vec![]));
        assert_eq!(rounds, [[false, true, true], [true, false, false]]);
        // Steps that have all been tried are not tried again.
        let never = |_: &[bool]| Err("tried twice");
        assert_eq!(in_rounds(&all, finds.to_vec(), (50.0, 50.0), &boards, vec![false; 3], never).unwrap().steps, [1, 2]);
    }

    /// The first board went no further than the step that found it, which is not worth its time in the end.
    #[test]
    fn who_was_stopped_early_is_tried_once_nothing_chosen_finds_it() {
        let all = [step(20.0, false, None), step(40.0, false, None), step(5.0, false, None)];
        let whole = ["1000", "0111", "1000"].map(bits).to_vec();
        let known = ["1000", "0111", "0000"].map(bits).to_vec();
        let boards = [vec![0], vec![1], vec![2, 3]];
        let mut rounds = Vec::new();
        let try_all = |next: &[bool]| {
            rounds.push(next.to_vec());
            Ok::<_, ()>(whole.clone())
        };
        let choice = in_rounds(&all, known, (50.0, 50.0), &boards, vec![true, false, false], try_all).unwrap();
        assert_eq!((choice.steps, rounds), (vec![1, 2], vec![vec![true, false, false]]));
    }

    /// Two readings of a meter, and what the device says once it runs, which costs nothing and finds what one of them does.
    #[test]
    fn nobody_measures_what_shows_by_itself() {
        let all = [step(4.0, false, None), step(4.0, false, None), step(1.0, true, None)];
        let whole = ["1100", "0010", "1101"].map(bits).to_vec();
        let known = ["1100", "0010", "0001"].map(bits).to_vec();
        let boards = [vec![0], vec![1], vec![2], vec![3]];
        let mut told = known.clone();
        let mut rounds = Vec::new();
        let try_all = |next: &[bool]| {
            rounds.push(next.to_vec());
            next.iter().enumerate().filter(|(_, next)| **next).for_each(|(f, _)| (0..3).for_each(|s| told[s][f] = whole[s][f]));
            Ok::<_, ()>(told.clone())
        };
        let choice = in_rounds(&all, known, (50.0, 50.0), &boards, vec![true, true, true, false], try_all).unwrap();
        // One board for each step is enough as long as there is time for it.
        assert_eq!((choice.steps, rounds), (vec![1, 2], vec![vec![true, false, true, false], vec![false, true, false, false]]));
    }
}
