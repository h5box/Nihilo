//! Rods that close chains of links: which angles go together, and what the rods bear while the machine stands still.

use crate::model::*;
use crate::space::*;
use nihilo_ir::{Diag, Unit, format_si};

/// A rod that nothing brought to its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    pub rod: usize,
    /// How much farther apart its ends are than it is long, m; negative: nearer.
    pub by: f64,
}

/// Closer than this a rod has its length, m.
const CLOSED: f64 = 1e-9;
/// rad or m that one round may turn a joint, so that it does not jump to another way of closing the chain.
const STRIDE: f64 = 0.2;
const ROUNDS: usize = 200;

impl Rod {
    /// How much longer than it is, m, and how fast each joint draws it out.
    pub fn drawn(&self, b: &Bodies, poses: &[Pose]) -> (f64, Vec<f64>) {
        let ends: [V3; 2] = std::array::from_fn(|e| self.link[e].map_or(self.at[e], |l| poses[l].apply(self.at[e])));
        let out = sub(ends[1], ends[0]);
        let length = norm(out);
        let along = if length > 0.0 { scale(out, 1.0 / length) } else { [0.0; 3] };
        let mut way = vec![0.0; b.links.len()];
        for (e, side) in [(0, -1.0), (1, 1.0)] {
            let mut next = self.link[e];
            while let Some(i) = next {
                if let Some(a) = b.links[i].joint.axis() {
                    let axis = poses[i].turn.apply(a.along);
                    let hinge = matches!(b.links[i].joint, Joint::Hinge(_));
                    let speed = if hinge { cross(axis, sub(ends[e], poses[i].at)) } else { axis };
                    way[i] += side * dot(along, speed);
                }
                next = b.links[i].parent;
            }
        }
        (length - self.length, way)
    }
}

impl Bodies {
    /// J048: `what` does not let the rods have their length.
    pub fn stuck(&self, apart: &[Apart], what: &str) -> Diag {
        let each = apart.iter().map(|a| {
            let word = if a.by > 0.0 { "short" } else { "long" };
            format!("`{}` is {} too {word}", self.rods[a.rod].name, format_si(a.by.abs(), Unit::Metre))
        });
        let names = apart.iter().map(|a| self.rods[a.rod].name.as_str()).collect::<Vec<_>>();
        let help = "give other angles to the joints that have a `pose`, or let those without one follow; else a wider `range`, or other places for the ends of the rod";
        let text = format!("{what} lets every rod have its length: {}", each.collect::<Vec<_>>().join(", "));
        names.into_iter().fold(Diag::error("J048", text).help(help), Diag::about)
    }

    /// Lets the joints follow that nobody holds, one `held` for each link, until each rod has its length. First those without a motor, and only if they
    /// cannot the others, too; no joint leaves its range. What no joint has to do with stays where it is.
    pub fn close(&self, angles: &mut [f64], held: &[bool]) -> Result<(), Vec<Apart>> {
        if self.rods.is_empty() {
            return Ok(());
        }
        let free = |motors: bool| -> Vec<usize> {
            self.axes().filter(|(i, a)| !held[*i] && (motors || a.motor.is_none())).map(|(i, _)| i).collect()
        };
        let mut first = angles.to_vec();
        if self.closed(&mut first, &free(false)).is_ok() {
            angles.copy_from_slice(&first);
            return Ok(());
        }
        self.closed(angles, &free(true))
    }

    /// Gauss and Newton's method, each round the shortest way.
    fn closed(&self, angles: &mut [f64], free: &[usize]) -> Result<(), Vec<Apart>> {
        let mut left = Vec::new();
        for _ in 0..ROUNDS {
            let poses = self.poses(angles);
            let (apart, ways): (Vec<f64>, Vec<Vec<f64>>) = self.rods.iter().map(|r| r.drawn(self, &poses)).unzip();
            left = (apart.iter().enumerate()).filter(|(_, by)| by.abs() > CLOSED).map(|(rod, &by)| Apart { rod, by }).collect();
            if left.is_empty() {
                return Ok(());
            }
            // A joint at its end that would have to go on stays there, and the others try without it.
            let mut moving = free.to_vec();
            let step = loop {
                let ways: Vec<Vec<f64>> = ways.iter().map(|w| moving.iter().map(|&i| w[i]).collect()).collect();
                let step = shortest(&ways, &apart);
                let past = |(k, &i): (usize, &usize)| {
                    let (low, high) = self.links[i].joint.axis()?.range?;
                    (step[k] > 0.0 && angles[i] >= high || step[k] < 0.0 && angles[i] <= low).then_some(k)
                };
                match moving.iter().enumerate().find_map(past) {
                    Some(k) => _ = moving.remove(k),
                    None => break step,
                }
            };
            let most = step.iter().fold(0f64, |m, s| m.max(s.abs()));
            if most < 1e-14 {
                break;
            }
            for (&i, s) in moving.iter().zip(&step) {
                angles[i] += s * (STRIDE / most).min(1.0);
                if let Some((low, high)) = self.links[i].joint.axis().and_then(|a| a.range) {
                    angles[i] = angles[i].clamp(low, high);
                }
            }
        }
        Err(left)
    }

    /// What pulls at each rod, N, less than 0 if it pushes, while the machine stands still and joints without a motor hold nothing themselves. `weight` is what
    /// each joint would hold without rods.
    pub fn borne(&self, poses: &[Pose], weight: &[f64]) -> Vec<f64> {
        let loose: Vec<usize> = self.axes().filter(|(_, a)| a.motor.is_none()).map(|(i, _)| i).collect();
        let ways: Vec<Vec<f64>> = self.rods.iter().map(|r| r.drawn(self, poses).1).collect();
        // For each loose joint: the sum of way times pull is what it cannot hold. The least pulls that do it.
        let across: Vec<Vec<f64>> = loose.iter().map(|&i| ways.iter().map(|w| w[i]).collect()).collect();
        shortest(&across, &loose.iter().map(|&i| weight[i]).collect::<Vec<_>>())
    }
}

/// The shortest x with A x = -b, or that comes closest, for a few rows: x = -A' (A A' + e)^-1 b.
fn shortest(a: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let (rows, count) = (a.len(), a.first().map_or(0, Vec::len));
    let mut out = vec![0.0; count];
    let mut m: Vec<Vec<f64>> = (0..rows).map(|i| (0..rows).map(|j| a[i].iter().zip(&a[j]).map(|(x, y)| x * y).sum()).collect()).collect();
    let most = (0..rows).map(|i| m[i][i]).fold(0.0, f64::max);
    if most == 0.0 {
        return out;
    }
    // Rows that say the same twice get half each.
    (0..rows).for_each(|i| m[i][i] += 1e-12 * most);
    // Cholesky: m = l l'.
    for i in 0..rows {
        for j in 0..=i {
            let sum = m[i][j] - (0..j).map(|k| m[i][k] * m[j][k]).sum::<f64>();
            m[i][j] = if i == j { sum.max(1e-30 * most).sqrt() } else { sum / m[j][j] };
        }
    }
    let mut x = b.to_vec();
    for i in 0..rows {
        x[i] = (x[i] - (0..i).map(|k| m[i][k] * x[k]).sum::<f64>()) / m[i][i];
    }
    for i in (0..rows).rev() {
        x[i] = (x[i] - (i + 1..rows).map(|k| m[k][i] * x[k]).sum::<f64>()) / m[i][i];
    }
    for (row, x) in a.iter().zip(&x) {
        out.iter_mut().zip(row).for_each(|(o, r)| *o -= r * x);
    }
    out
}
