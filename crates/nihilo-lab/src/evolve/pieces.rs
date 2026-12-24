//! What the pieces of all parts do to the numbers of a device.

use super::score::{Verdict, beyond};
use super::table::Number;
use crate::plan::spread::{Factor, Spread, at_high_edge, board, worst};
use nihilo_ir::{Design, Range};

/// Numbers that may come closer to a limit than this, as a share of it, are worth a run:
/// another variant need not move them as much as the one that was tried.
const MARGIN: f64 = 0.2;
/// Smaller moves are the simulator's own.
const NOISE: f64 = 1e-3;

/// Every value of every part at both ends of its tolerance, on one device.
pub struct Screen {
    factors: Vec<Factor>,
    moves: Vec<Move>,
    /// Every number was there in every run.
    whole: bool,
}

struct Move {
    number: Number,
    range: Range,
    spread: Spread,
    /// By what factors the parts that do not vary may lower and raise it.
    others: (f64, f64),
}

impl Screen {
    /// From one verdict for each run of the plan's matrix. `varies` says which values a
    /// variant changes.
    pub fn new(numbers: Vec<(Number, Range)>, factors: Vec<Factor>, varies: impl Fn(&Factor) -> bool, runs: &[Verdict]) -> Screen {
        let (mut moves, mut whole) = (Vec::new(), true);
        for (number, range) in numbers {
            let column: Option<Vec<f64>> = runs.iter().map(|v| read(v, number).filter(|x| x.is_finite())).collect();
            let Some(column) = column else {
                whole = false;
                continue;
            };
            let spread = worst(&column, factors.len());
            if spread.high - spread.low <= NOISE * spread.high.abs().max(spread.low.abs()) {
                continue;
            }
            let mean = column.iter().sum::<f64>() / column.len() as f64;
            let effect = |f: usize| {
                let signed = column.iter().enumerate().map(|(run, x)| if at_high_edge(run, f) { *x } else { -*x });
                (signed.sum::<f64>() / column.len() as f64).abs()
            };
            let reach: f64 = (0..factors.len()).filter(|f| !varies(&factors[*f])).map(effect).sum();
            let others = if mean > reach { (1.0 - reach / mean, 1.0 + reach / mean) } else { (1.0, 1.0) };
            moves.push(Move { number, range, spread, others });
        }
        Screen { factors, moves, whole }
    }

    /// Whether it tells something about a device with these.
    pub fn fits(&self, factors: &[Factor]) -> bool {
        self.whole && self.factors.len() == factors.len() && self.factors.iter().zip(factors).all(|(a, b)| a.is_like(b))
    }

    pub fn others(&self, number: Number) -> (f64, f64) {
        self.moves.iter().find(|m| m.number == number).map_or((1.0, 1.0), |m| m.others)
    }

    /// Edges of all values that bring a number of this device closest to its limits, if
    /// that may be too close.
    pub fn worst(&self, there: &Verdict) -> Vec<Vec<bool>> {
        let mut out: Vec<Vec<bool>> = Vec::new();
        for Move { number, range, spread: s, .. } in &self.moves {
            let Some(x) = read(there, *number) else { continue };
            let middle = 0.5 * (s.low + s.high);
            let share = if middle == 0.0 { 1.0 } else { (x / middle).abs() };
            let reach = 0.5 * (s.high - s.low) * share;
            for (v, up) in [(x + reach, true), (x - reach, false)] {
                let edges: Vec<bool> = s.top.iter().map(|high| *high == up).collect();
                if beyond(range, v) > -MARGIN && !out.contains(&edges) {
                    out.push(edges);
                }
            }
        }
        out
    }
}

/// The device with each value at one edge or the other.
pub fn at_ends(d: &Design, factors: &[Factor], high: impl Fn(usize) -> bool) -> Design {
    board(d, factors, false, |f| if high(f) { 1.0 } else { 0.0 }).0
}

fn read(v: &Verdict, number: Number) -> Option<f64> {
    match number {
        Number::Line(g) => v.scores[g],
        Number::Least(i) => v.pledged[i].map(|(least, _)| least),
        Number::Most(i) => v.pledged[i].map(|(_, most)| most),
    }
}
