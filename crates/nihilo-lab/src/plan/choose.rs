//! Which steps are worth the operator's time.

use super::draft::Candidate;

/// What a test of one board may cost, in seconds, putting it in and taking it
/// out included.
pub const BUDGET: f64 = 55.0;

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
/// gets, and no more than `budget`.
pub fn choose(all: &[Candidate], finds: &[Vec<bool>], budget: f64) -> Choice {
    let faults = finds.first().map_or(0, Vec::len);
    let mut chosen: Vec<bool> = all.iter().map(|c| c.needed).collect();
    let gain = |chosen: &[bool], extra: &[usize]| {
        let known = |f: usize| (0..all.len()).any(|s| chosen[s] && finds[s][f]);
        (0..faults).filter(|f| extra.iter().any(|s| finds[*s][*f]) && !known(*f)).count()
    };
    loop {
        let offers = (0..all.len()).filter(|s| !chosen[*s]).map(|s| {
            let extra = with_what_it_needs(all, s, &chosen);
            let cost: f64 = extra.iter().map(|s| all[*s].seconds).sum();
            (gain(&chosen, &extra), cost, extra)
        });
        let worth = |offer: &(usize, f64, Vec<usize>)| offer.0 as f64 / offer.1.max(0.1);
        // The first of equals.
        let best = offers.filter(|o| o.0 > 0).fold(None, |best: Option<(usize, f64, Vec<usize>)>, o| match best {
            Some(b) if worth(&b) >= worth(&o) => Some(b),
            _ => Some(o),
        });
        let Some((_, _, extra)) = best else { break };
        extra.iter().for_each(|s| chosen[*s] = true);
    }
    prune(all, finds, &mut chosen);
    let mut choice = Choice::default();
    let total = |chosen: &[bool]| (0..all.len()).filter(|s| chosen[*s]).map(|s| all[s].seconds).sum::<f64>();
    while total(&chosen) > budget {
        let Some((step, only)) = free(all, &chosen)
            .map(|s| (s, only_by(finds, &chosen, s)))
            .min_by(|a, b| (a.1 as f64 * all[b.0].seconds).total_cmp(&(b.1 as f64 * all[a.0].seconds)))
        else {
            break;
        };
        chosen[step] = false;
        choice.dropped.push((step, only));
        prune(all, finds, &mut chosen);
    }
    choice.steps = (0..all.len()).filter(|s| chosen[*s]).collect();
    choice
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

/// Chosen steps that could go: nothing needs them.
fn free<'a>(all: &'a [Candidate], chosen: &'a [bool]) -> impl Iterator<Item = usize> + 'a {
    let leant_on = move |s: usize| (0..all.len()).any(|t| chosen[t] && all[t].after == Some(s));
    (0..all.len()).filter(move |s| chosen[*s] && !all[*s].needed && !leant_on(*s))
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
    use nihilo_ir::{TestAction, TestStep};

    fn step(seconds: f64, needed: bool, after: Option<usize>) -> Candidate {
        Candidate {
            step: TestStep { name: String::new(), action: TestAction::Send { text: String::new() } },
            seconds,
            needed,
            after,
            acts: Vec::new(),
            signs: Vec::new(),
            line: None,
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
        assert_eq!(choose(&all, &finds, 60.0).steps, [0, 1, 3, 4]);
        // Without time for all of it the poorest goes, with what only it needs.
        let tight = choose(&all, &finds, 10.0);
        assert_eq!((tight.steps, tight.dropped), (vec![0, 1], vec![(4, 1)]));
    }
}
