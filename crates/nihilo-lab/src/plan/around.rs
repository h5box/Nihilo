//! What boards say, compared with what somebody measures beside the jig: a sensor that is
//! 10 K off says nothing that no room could be.

use super::bench::{Reading, Stand};
use super::good;
use super::limits;
use super::spread::{Factor, Spread};
use nihilo_ir::*;

/// Boards with nominal values are tried at so many values of each thing around them, from
/// one end to the other. A straight line through two would not tell whether it is one.
const PLACES: usize = 5;

/// A number that follows what is around the board.
#[derive(Clone, Debug)]
pub struct Near {
    /// By how much it grows with each of the things around.
    slopes: Vec<f64>,
    /// What good boards say where everything around is as usual.
    pub spread: Spread,
}

/// Everything around the board, and what drives it in a simulation.
pub struct Surroundings<'a> {
    pub all: Vec<Around>,
    /// Everything that differs from one good board to another.
    pub factors: &'a [Factor],
    /// Index of the factor of each of `all`.
    own: Vec<usize>,
}

impl<'a> Surroundings<'a> {
    pub fn new(all: Vec<Around>, factors: &'a [Factor]) -> Surroundings<'a> {
        let with_factor = all.into_iter().filter_map(|a| Some((factors.iter().position(|f| f.is_around(&a))?, a)));
        let (own, all) = with_factor.unzip();
        Surroundings { all, factors, own }
    }

    /// Where on its way from one end to the other each of them is, for every board to try:
    /// all but one as usual.
    pub fn places(&self) -> Vec<Vec<f64>> {
        let usual: Vec<f64> = self.all.iter().map(|a| (a.usual - a.range.min) / (a.range.max - a.range.min)).collect();
        let of = |a: usize| {
            let usual = usual.clone();
            (0..PLACES).map(move |k| {
                let mut place = usual.clone();
                place[a] = k as f64 / (PLACES - 1) as f64;
                place
            })
        };
        (0..self.all.len()).flat_map(of).collect()
    }

    /// All steps on a board with nominal values in such a place, and what else there is to know about it.
    pub fn run(&self, good: &Stand, steps: &[TestAction], place: &[f64]) -> Result<(Vec<Reading>, good::Aside), Diag> {
        let own: Vec<Factor> = self.own.iter().map(|f| self.factors[*f].clone()).collect();
        good::tried(good, &own, steps, |f| place[f])
    }

    /// The values where a board has its factors at these edges.
    pub fn values(&self, high: impl Fn(usize) -> bool) -> Vec<f64> {
        self.own.iter().map(|f| self.factors[*f].value(if high(*f) { 1.0 } else { 0.0 })).collect()
    }

    /// How a number follows them, if knowing them says anything about it. `placed` is what
    /// it was in each of [`Surroundings::places`], `boards` what it was on boards of all
    /// kinds, each with the values around it, and `spread` tells how far those lie apart.
    pub fn near(&self, placed: &[f64], boards: &[(f64, Vec<f64>)], digit: f64, spread: impl Fn(&[f64]) -> Spread) -> Option<Near> {
        let ways: Vec<(f64, f64)> = placed.chunks(PLACES).zip(&self.all).map(|(way, a)| line(way, a)).collect();
        let slopes: Vec<f64> = ways.iter().map(|(slope, _)| *slope).collect();
        let still = |slopes: &[f64]| {
            let there: Vec<f64> = boards.iter().map(|(v, around)| v - self.shift(slopes, around)).collect();
            spread(&there)
        };
        let own = still(&slopes);
        let matters = |a: usize| slopes[a].abs() * (self.all[a].range.max - self.all[a].range.min) > (own.high - own.low) + 2.0 * digit;
        let kept: Vec<f64> = (0..slopes.len()).map(|a| if matters(a) { slopes[a] } else { 0.0 }).collect();
        if kept.iter().all(|s| *s == 0.0) {
            return None;
        }
        let mut spread = still(&kept);
        // Between the ends it may leave the line.
        let bent = ways.iter().zip(&kept).filter(|(_, slope)| **slope != 0.0).map(|((_, bent), _)| *bent).sum::<f64>();
        (spread.low, spread.high) = (spread.low - bent, spread.high + bent);
        Some(Near { slopes: kept, spread })
    }

    fn shift(&self, slopes: &[f64], values: &[f64]) -> f64 {
        slopes.iter().zip(&self.all).zip(values).map(|((slope, a), v)| slope * (v - a.usual)).sum()
    }

    /// What a board says would be with everything around as usual.
    pub fn as_usual(&self, near: &Near, v: f64, values: &[f64]) -> f64 {
        v - self.shift(&near.slopes, values)
    }

    /// Limits of a number on a board with everything around as usual, `range`, and room for
    /// how far off somebody may be who measures that.
    pub fn compared(&self, near: &Near, range: Range, step: usize, number: usize) -> Compared {
        let off: f64 = near.slopes.iter().zip(&self.all).map(|(slope, a)| slope.abs() * a.ask.within).sum();
        Compared { step, number, range: Range::new(range.min - off, range.max + off), slopes: near.slopes.clone() }
    }
}

/// Slope of the straight line through what was read from one end to the other, and how far
/// it is from it at most.
fn line(read: &[f64], a: &Around) -> (f64, f64) {
    let n = read.len() as f64;
    let at = |k: usize| a.range.min + (a.range.max - a.range.min) * k as f64 / (n - 1.0);
    let (x, y) = ((a.range.min + a.range.max) / 2.0, read.iter().sum::<f64>() / n);
    let (up, across) = read.iter().enumerate().fold((0.0, 0.0), |(up, across), (k, v)| {
        let dx = at(k) - x;
        (up + dx * (v - y), across + dx * dx)
    });
    let slope = up / across;
    (slope, read.iter().enumerate().map(|(k, v)| (v - y - slope * (at(k) - x)).abs()).fold(0.0, f64::max))
}

/// The plan with only that around it which a number is compared with.
pub fn used(all: Vec<Around>, mut compared: Vec<Compared>) -> (Vec<Around>, Vec<Compared>) {
    let is_used: Vec<bool> = (0..all.len()).map(|a| compared.iter().any(|c| c.slopes[a] != 0.0)).collect();
    for c in &mut compared {
        let mut keep = is_used.iter();
        c.slopes.retain(|_| *keep.next().unwrap_or(&false));
    }
    let mut keep = is_used.iter();
    let around = all.into_iter().filter(|_| *keep.next().unwrap_or(&false)).collect();
    (around, compared)
}

/// Whether what a board says at a step agrees with what is around it.
pub fn agrees(plan: &TestPlan, step: usize, r: &Reading, values: &[f64]) -> bool {
    let read = limits::numbers(r).unwrap_or_default();
    let mut own = plan.compared.iter().filter(|c| c.step == step);
    own.all(|c| read.get(c.number).is_some_and(|v| c.with(&plan.around, values).contains(*v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::spread;

    fn warmth(usual: f64) -> Around {
        let ask = Ask { what: String::new(), what_zh: String::new(), within: 2.0 };
        Around { name: "temperature".into(), unit: Unit::Celsius, usual, range: Range::new(15.0, 35.0), ask }
    }

    /// A number in other units, on boards that are up to 1 off and at both ends of the room.
    fn follow(says: impl Fn(f64) -> f64) -> (Surroundings<'static>, Option<Near>) {
        let s = Surroundings { all: vec![warmth(25.0)], factors: &[], own: vec![0] };
        let placed: Vec<f64> = s.places().iter().map(|p| says(15.0 + 20.0 * p[0])).collect();
        let boards: Vec<(f64, Vec<f64>)> = (0..4)
            .map(|run| {
                let celsius = if spread::at_high_edge(run, 0) { 35.0 } else { 15.0 };
                (says(celsius) + if spread::at_high_edge(run, 1) { 1.0 } else { -1.0 }, vec![celsius])
            })
            .collect();
        let near = s.near(&placed, &boards, 0.1, |v| spread::worst(v, 2));
        (s, near)
    }

    #[test]
    fn numbers_that_follow_the_room() {
        // Whatever it is counted in.
        let (s, near) = follow(|c| 32.0 + 1.8 * c);
        let near = near.unwrap();
        assert!((near.slopes[0] - 1.8).abs() < 1e-9, "{near:?}");
        assert!((near.spread.low - 76.0).abs() < 1e-9 && (near.spread.high - 78.0).abs() < 1e-9, "{near:?}");
        let c = s.compared(&near, Range::new(near.spread.low, near.spread.high), 0, 0);
        // A thermometer that is 2 K off is 3.6 of them.
        let there = c.with(&s.all, &[15.0]);
        assert!((there.min - (32.0 + 27.0 - 4.6)).abs() < 1e-9 && (there.max - (32.0 + 27.0 + 4.6)).abs() < 1e-9, "{there:?}");
        // It hardly moves, or not at all.
        assert!(follow(|c| 3.3 + 0.01 * c).1.is_none() && follow(|_| 3.3).1.is_none());
    }

    /// The line is not to blame a good board where the number leaves it.
    #[test]
    fn a_number_on_a_curve() {
        let says = |c: f64| 0.05 * c * c;
        let (s, near) = follow(says);
        let near = near.unwrap();
        let c = s.compared(&near, Range::new(near.spread.low, near.spread.high), 0, 0);
        for celsius in 15..=35 {
            let celsius = f64::from(celsius);
            for off in [-1.0, 1.0] {
                let there = c.with(&s.all, &[celsius]);
                assert!(there.contains(says(celsius) + off), "{celsius}: {there:?}");
            }
        }
    }

    #[test]
    fn only_what_is_used_is_asked() {
        let c = |slopes: &[f64]| Compared { step: 0, number: 0, range: Range::new(0.0, 1.0), slopes: slopes.to_vec() };
        let mut others = [warmth(20.0), warmth(21.0), warmth(22.0)];
        others.iter_mut().zip(["a", "b", "c"]).for_each(|(a, name)| a.name = name.into());
        let (around, compared) = used(others.to_vec(), vec![c(&[0.0, 0.0, 2.0]), c(&[1.0, 0.0, 0.0])]);
        assert_eq!(around.iter().map(|a| &a.name[..]).collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!(compared.iter().map(|c| c.slopes.clone()).collect::<Vec<_>>(), [[0.0, 2.0], [1.0, 0.0]]);
        assert!(used(others.to_vec(), Vec::new()).0.is_empty());
    }
}
