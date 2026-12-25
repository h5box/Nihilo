//! A guess at what a run would measure, from the runs there are: a Gaussian process
//! over the logarithms of the part values. Laws of circuits are mostly products of
//! powers, which are straight lines there, so the process has a linear trend.

use nihilo_ir::Range;
use nihilo_ir::math::Exact as _;

/// Points in the unit cube, one coordinate for each variable.
pub type Point = Vec<f64>;

pub struct Model {
    points: Vec<Point>,
    kernel: Kernel,
    /// Lower triangle, row by row.
    root: Vec<Vec<f64>>,
    /// Inverse of the covariance times the measurements.
    weights: Vec<f64>,
    /// Of the measurements: they are centred on 0 and scaled to 1.
    mean: f64,
    scale: f64,
    /// Variance that the kernel is multiplied with.
    variance: f64,
    logarithmic: bool,
}

#[derive(Clone, Debug)]
struct Kernel {
    /// How far one has to go along each coordinate for something new.
    lengths: Vec<f64>,
}

/// Weight of the linear trend against what bends around it.
const TREND: f64 = 4.0;
/// Runs are repeatable, but edges are found on a grid of time steps.
const NUGGET: f64 = 1e-6;
/// No longer ones: a part that made no difference in a few runs may make one where
/// nobody has looked.
const LENGTHS: [f64; 4] = [0.15, 0.35, 0.8, 2.0];
/// More would not make a better guess, only a slower one.
const MOST: usize = 160;

impl Kernel {
    fn of(&self, a: &[f64], b: &[f64]) -> f64 {
        let r2: f64 = a.iter().zip(b).zip(&self.lengths).map(|((x, y), l)| ((x - y) / l).powi_(2)).sum();
        let r = (5.0 * r2).sqrt();
        let trend: f64 = a.iter().zip(b).map(|(x, y)| (x - 0.5) * (y - 0.5)).sum();
        (1.0 + r + r * r / 3.0) * (-r).exp_() + TREND * trend + TREND
    }
}

impl Model {
    /// `None` without measurements.
    pub fn fit(points: &[Point], values: &[f64]) -> Option<Model> {
        // Of too many, some from everywhere.
        let some: Vec<usize> = (0..points.len().min(MOST)).map(|i| i * points.len() / points.len().min(MOST)).collect();
        let points: Vec<Point> = some.iter().map(|&i| points[i].clone()).collect();
        let values: Vec<f64> = some.iter().map(|&i| values[i]).collect();
        let logarithmic = values.iter().all(|v| *v > 0.0);
        let ys: Vec<f64> = values.iter().map(|v| if logarithmic { v.ln_() } else { *v }).collect();
        let n = ys.len() as f64;
        let mean = ys.iter().sum::<f64>() / n;
        let scale = (ys.iter().map(|y| (y - mean).powi_(2)).sum::<f64>() / n).sqrt();
        let scale = if scale > 1e-12 * mean.abs().max(1e-300) { scale } else { 1.0 };
        let ys: Vec<f64> = ys.iter().map(|y| (y - mean) / scale).collect();

        let mut kernel = Kernel { lengths: vec![2.0; points.first()?.len()] };
        let mut best = Solved::of(&points, &ys, &kernel);
        // Two rounds, one coordinate at a time, find lengths that explain the
        // measurements.
        for _ in 0..2 {
            for k in 0..kernel.lengths.len() {
                for l in LENGTHS {
                    let mut lengths = kernel.lengths.clone();
                    lengths[k] = l;
                    let other = Kernel { lengths };
                    let solved = Solved::of(&points, &ys, &other);
                    if solved.likelihood > best.likelihood + 1e-9 {
                        (kernel, best) = (other, solved);
                    }
                }
            }
        }
        let Solved { root, weights, variance, .. } = best;
        Some(Model { points, kernel, root, weights, mean, scale, variance, logarithmic })
    }

    /// Value and standard deviation at a point, in the scale of [`Model::natural`].
    pub fn at(&self, x: &[f64]) -> (f64, f64) {
        let k: Vec<f64> = self.points.iter().map(|p| self.kernel.of(p, x)).collect();
        let mean: f64 = k.iter().zip(&self.weights).map(|(a, b)| a * b).sum();
        let solved = forward(&self.root, &k);
        let rest = self.kernel.of(x, x) - solved.iter().map(|v| v * v).sum::<f64>();
        (self.mean + self.scale * mean, self.scale * (self.variance * rest.max(0.0)).sqrt())
    }

    /// Only the value, which is quicker.
    pub fn mean(&self, x: &[f64]) -> f64 {
        let sum: f64 = self.points.iter().zip(&self.weights).map(|(p, w)| self.kernel.of(p, x) * w).sum();
        self.mean + self.scale * sum
    }

    /// Chance that the value stays within a limit when it may shift so far to either
    /// side, in the scale of [`Model::natural`], and the standard deviation is `doubt`
    /// times what the model thinks.
    pub fn within(&self, limit: &Range, x: &[f64], shift: f64, doubt: f64) -> f64 {
        let (y, sd) = self.at(x);
        let room = |y: f64| below(y / (doubt * sd).max(1e-9));
        room(self.natural(limit.max) - y - shift) * room(y - shift - self.natural(limit.min))
    }

    /// Whether a change of the value, in the scale of [`Model::natural`], is more than
    /// the last digits of a run.
    pub fn matters(&self, shift: f64) -> bool {
        shift.abs() > 1e-4 * if self.logarithmic { 1.0 } else { self.mean.abs().max(self.scale) }
    }

    /// The scale in which the model thinks: logarithms, when no measurement was 0 or
    /// less.
    pub fn natural(&self, value: f64) -> f64 {
        match self.logarithmic {
            true if value <= 0.0 => f64::NEG_INFINITY,
            true => value.ln_(),
            false => value,
        }
    }

    pub fn back(&self, natural: f64) -> f64 {
        if self.logarithmic { natural.exp_() } else { natural }
    }
}

struct Solved {
    root: Vec<Vec<f64>>,
    weights: Vec<f64>,
    variance: f64,
    likelihood: f64,
}

impl Solved {
    fn of(points: &[Point], ys: &[f64], kernel: &Kernel) -> Solved {
        let n = ys.len();
        let mut root: Vec<Vec<f64>> = Vec::with_capacity(n);
        let mut logs = 0.0;
        for i in 0..n {
            let mut row: Vec<f64> = (0..=i).map(|j| kernel.of(&points[i], &points[j])).collect();
            row[i] += NUGGET;
            for j in 0..i {
                let sum: f64 = row[..j].iter().zip(&root[j]).map(|(a, b)| a * b).sum();
                row[j] = (row[j] - sum) / root[j][j];
            }
            let square: f64 = row[..i].iter().map(|a| a * a).sum();
            row[i] = (row[i] - square).max(NUGGET * 0.1).sqrt();
            logs += row[i].ln_();
            root.push(row);
        }
        let half = forward(&root, ys);
        let variance = (half.iter().map(|v| v * v).sum::<f64>() / n as f64).max(1e-9);
        let likelihood = -0.5 * n as f64 * variance.ln_() - logs;
        Solved { weights: backward(&root, half), root, variance, likelihood }
    }
}

/// Solves `root * x = b`.
fn forward(root: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let mut x: Vec<f64> = Vec::with_capacity(b.len());
    for (row, b) in root.iter().zip(b) {
        let sum: f64 = row.iter().zip(&x).map(|(a, x)| a * x).sum();
        x.push((b - sum) / row[x.len()]);
    }
    x
}

/// Solves `transposed root * x = b`.
fn backward(root: &[Vec<f64>], mut b: Vec<f64>) -> Vec<f64> {
    for i in (0..b.len()).rev() {
        b[i] /= root[i][i];
        let (before, x) = b.split_at_mut(i);
        for (b, a) in before.iter_mut().zip(&root[i]) {
            *b -= a * x[0];
        }
    }
    b
}

/// Probability that a normal variable is below `x`. Good to 1e-7.
pub fn below(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.2316419 * x.abs());
    let poly = t * (0.319381530 + t * (-0.356563782 + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
    let tail = (-0.5 * x * x).exp_() / (2.0 * std::f64::consts::PI).sqrt() * poly;
    if x >= 0.0 { 1.0 - tail } else { tail }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(n: usize) -> Vec<Point> {
        (0..n * n).map(|i| vec![(i % n) as f64 / (n - 1) as f64, (i / n) as f64 / (n - 1) as f64]).collect()
    }

    /// A law of powers, as circuits have them, from a few measurements.
    #[test]
    fn learns_powers() {
        let law = |x: &[f64]| (3.0 * x[0] - 2.0 * x[1] - 5.0).exp_();
        let points: Vec<Point> = grid(9).into_iter().step_by(11).collect();
        let values: Vec<f64> = points.iter().map(|p| law(p)).collect();
        let m = Model::fit(&points, &values).unwrap();
        for x in grid(9) {
            let (y, sd) = m.at(&x);
            assert!((m.back(y) / law(&x) - 1.0).abs() < 0.05, "{x:?}: {} against {}", m.back(y), law(&x));
            assert!((y - law(&x).ln_()).abs() < 3.0 * sd + 1e-3, "{x:?}: {y} within {sd} of {}", law(&x).ln_());
        }
    }

    /// Certain where it has been, doubtful elsewhere, and right within its doubts.
    #[test]
    fn knows_what_it_does_not_know() {
        let law = |x: &[f64]| 2.0 + (4.0 * x[0]).sin_() * (3.0 * x[1]).cos_();
        let points: Vec<Point> = grid(12).into_iter().step_by(5).collect();
        let values: Vec<f64> = points.iter().map(|p| law(p)).collect();
        let m = Model::fit(&points, &values).unwrap();
        for (p, v) in points.iter().zip(&values) {
            let (y, sd) = m.at(p);
            assert!((m.back(y) - v).abs() < 1e-2 && sd < 0.01, "{p:?} {y} {v} {sd}");
        }
        let wrong = grid(12).iter().filter(|x| (m.at(x).0 - law(x).ln_()).abs() > 3.0 * m.at(x).1 + 1e-3).count();
        assert!(wrong <= 3, "{wrong} of 144 lie beyond three standard deviations");
        assert!(m.at(&[0.5, 0.5]).1 < m.at(&[3.0, 3.0]).1);
    }

    /// Five runs in which the second part did not matter, all of them with small values
    /// of it, say little about large ones.
    #[test]
    fn a_few_runs_prove_nothing() {
        let points: Vec<Point> = [[0.1, 0.0], [0.3, 0.3], [0.5, 0.0], [0.7, 0.3], [0.9, 0.0]].map(Vec::from).to_vec();
        let values: Vec<f64> = points.iter().map(|p| (3.0 * p[0]).exp_()).collect();
        let m = Model::fit(&points, &values).unwrap();
        let sd = |x: &[f64]| m.at(x).1;
        assert!(sd(&[0.4, 1.0]) > 0.1, "{} so far away", sd(&[0.4, 1.0]));
        assert!(sd(&[0.4, 0.15]) < 0.2 * sd(&[0.4, 1.0]), "{} in the middle of them", sd(&[0.4, 0.15]));
    }

    #[test]
    fn odd_measurements() {
        assert!(Model::fit(&[], &[]).is_none());
        let same = Model::fit(&[vec![0.0], vec![1.0]], &[5.0, 5.0]).unwrap();
        assert!((same.back(same.at(&[0.5]).0) - 5.0).abs() < 1e-3);
        let one = Model::fit(&[vec![0.3]], &[-2.0]).unwrap();
        assert!((one.at(&[0.3]).0 + 2.0).abs() < 1e-3);
        assert_eq!(one.natural(-1.0), -1.0);
    }

    #[test]
    fn normal_distribution() {
        for (x, p) in [(0.0, 0.5), (1.0, 0.8413447), (-1.959964, 0.025), (3.0, 0.9986501)] {
            assert!((below(x) - p).abs() < 1e-6, "{x}");
        }
    }
}
