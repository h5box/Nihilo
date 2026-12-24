//! Impedance of a pair of tracks above ground, from the field in its cross section.
//!
//! Between the tracks runs a line on which nothing has a voltage while they swing against
//! each other, so half of the section is enough. A grid that is fine at the edges of the
//! copper is laid over it, the potential solved on it, and the energy of the field gives the
//! capacitance; once more without any insulator gives the inductance. Losses and what
//! frequency does to the current inside the copper are left out.

use nihilo_ir::math::Exact as _;
/// Half of the section; lengths in any unit, all in the same one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// Width of each track.
    pub width: f64,
    /// Between the two tracks.
    pub gap: f64,
    /// Thickness of the tracks, which may be nothing.
    pub thick: f64,
    /// Insulator between the tracks and the ground below, and its permittivity.
    pub height: f64,
    pub er: f64,
    /// Ground of the same thickness beside the pair, as far away.
    pub beside: Option<f64>,
    /// Lacquer over everything, its thickness and permittivity.
    pub mask: Option<(f64, f64)>,
    /// Ground above as well: how far it lies above the lower side of the tracks, and the
    /// permittivity of what is beside the tracks and above them. A line inside a board.
    pub lid: Option<(f64, f64)>,
}

/// Speed of light times the permittivity of nothing gives this wave impedance.
const ETA0: f64 = 376.730_313_668;
/// Cells grow by this factor away from an edge.
const GROWTH: f64 = 1.5;
/// The smallest cell, against the smallest length of the section.
const FINEST: f64 = 0.125;
/// Where the field is given up, in heights and widths of the section.
const FAR: f64 = 8.0;

impl Section {
    /// Ohms between the two tracks when they swing against each other.
    pub fn differential_ohms(&self) -> f64 {
        // At the edges of the copper the field has no bound, and what a grid misses there
        // goes with the size of its cells: from two grids follows what one without any size
        // would say.
        let energy = |filled| 2.0 * self.energy(filled, 2) - self.energy(filled, 1);
        // For a volt on one half: C = 2 W, Z = 1 / (c sqrt(C C0)), and twice that for both.
        ETA0 / f64::sqrt(energy(true) * energy(false))
    }

    /// Energy of the field of one half per length, in units of the permittivity of nothing,
    /// with every cell of the grid divided into so many each way.
    fn energy(&self, filled: bool, parts: usize) -> f64 {
        let s = self;
        let size = s.height + s.width + s.gap;
        let side = s.beside.unwrap_or(0.0);
        let track = (s.gap / 2.0, s.gap / 2.0 + s.width);
        let (mask, mask_er) = s.mask.unwrap_or((0.0, 1.0));
        let fine = [s.width, s.gap, s.height, s.thick, side, mask].into_iter().filter(|v| *v > 0.0).fold(f64::MAX, f64::min) * FINEST;
        let wall = track.1 + side;
        let top = s.lid.map_or(s.thick + mask + FAR * size, |(up, _)| up);
        let x = lines(&[0.0, track.0, track.1, wall, wall + FAR * size], fine, parts);
        let y = lines(&[-s.height, 0.0, s.thick, s.thick + mask, top], fine, parts);
        let (nx, ny) = (x.len(), y.len());

        let fixed = |i: usize, j: usize| -> Option<f64> {
            let copper = y[j] >= 0.0 && y[j] <= s.thick;
            if i == 0 || i == nx - 1 || j == 0 || j == ny - 1 {
                Some(0.0)
            } else if copper && x[i] >= track.0 && x[i] <= track.1 {
                Some(1.0)
            } else {
                (copper && s.beside.is_some() && x[i] >= wall).then_some(0.0)
            }
        };
        let er = |i: usize, j: usize| -> f64 {
            let (cx, cy) = ((x[i] + x[i + 1]) / 2.0, (y[j] + y[j + 1]) / 2.0);
            // Lacquer lies on the copper and, as thick, on the bare board.
            let copper = (cx > track.0 && cx < track.1) || (s.beside.is_some() && cx > wall);
            let near = |a: f64| (cx - a).abs() < mask;
            let coated = copper || near(track.0) || near(track.1) || (s.beside.is_some() && near(wall));
            match filled {
                false => 1.0,
                true if cy < 0.0 => s.er,
                true if s.lid.is_some() => s.lid.map_or(1.0, |(_, er)| er),
                true if cy < if coated { s.thick + mask } else { mask } => mask_er,
                true => 1.0,
            }
        };
        // What couples a point with the next to the right and with the next above.
        let at = |i: usize, j: usize| j * nx + i;
        let (mut right, mut up) = (vec![0.0; nx * ny], vec![0.0; nx * ny]);
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let (w, h, er) = (x[i + 1] - x[i], y[j + 1] - y[j], er(i, j));
                for row in [j, j + 1] {
                    right[at(i, row)] += er * h / (2.0 * w);
                }
                for column in [i, i + 1] {
                    up[at(column, j)] += er * w / (2.0 * h);
                }
            }
        }
        let held: Vec<Option<f64>> = (0..nx * ny).map(|n| fixed(n % nx, n / nx)).collect();
        let v = solve(nx, &right, &up, &held);
        let across = |c: &[f64], step: usize| -> f64 { (0..v.len() - step).map(|n| c[n] * (v[n + step] - v[n]).powi_(2)).sum() };
        (across(&right, 1) + across(&up, nx)) / 2.0
    }
}

/// Lines through all the corners, close to each other at a corner and wider away from it.
fn lines(corners: &[f64], fine: f64, parts: usize) -> Vec<f64> {
    let mut out = vec![corners[0]];
    for c in corners.windows(2) {
        let length = c[1] - c[0];
        if length <= 0.0 {
            continue;
        }
        let mut steps = Vec::new();
        let (mut step, mut sum) = (fine, 0.0);
        while sum < length / 2.0 {
            steps.push(step);
            sum += step;
            step *= GROWTH;
        }
        // From both ends to the middle, stretched to fit.
        let scale = length / (2.0 * sum);
        let mut at = c[0];
        for step in steps.iter().chain(steps.iter().rev()) {
            out.extend((1..=parts).map(|k| at + step * scale * k as f64 / parts as f64));
            at += step * scale;
        }
        *out.last_mut().expect("there is a step") = c[1];
    }
    out
}

/// The potential of every point: that of the held ones, and for the others such that no
/// charge is left on them. Conjugate gradients, with a factorisation
/// that keeps to the pattern of the matrix as preconditioner.
fn solve(nx: usize, right: &[f64], up: &[f64], held: &[Option<f64>]) -> Vec<f64> {
    // The error of the energy is the square of this.
    const SMALL: f64 = 1e-6;
    let n = held.len();
    let mut diagonal = vec![0.0; n];
    for k in 0..n {
        diagonal[k] += right[k] + up[k];
        if k + 1 < n {
            diagonal[k + 1] += right[k];
        }
        if k + nx < n {
            diagonal[k + nx] += up[k];
        }
    }
    let charge = |v: &[f64], out: &mut [f64]| {
        for k in 0..n {
            if held[k].is_some() {
                out[k] = 0.0;
                continue;
            }
            // Held points are the whole rim, so all four neighbours are there.
            let around = right[k] * v[k + 1] + right[k - 1] * v[k - 1] + up[k] * v[k + nx] + up[k - nx] * v[k - nx];
            out[k] = diagonal[k] * v[k] - around;
        }
    };
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mut v: Vec<f64> = held.iter().map(|h| h.unwrap_or(0.0)).collect();
    let mut left = vec![0.0; n];
    charge(&v, &mut left);
    left.iter_mut().for_each(|q| *q = -*q);
    // What couples two free points; held ones have moved to the other side.
    let link = |c: &[f64], a: usize, b: usize| if held[a].is_none() && held[b].is_none() { c[a] } else { 0.0 };
    let mut pivot = vec![1.0; n];
    for k in (nx..n).filter(|k| held[*k].is_none()) {
        let (l, d) = (link(right, k - 1, k), link(up, k - nx, k));
        pivot[k] = diagonal[k] - l * l / pivot[k - 1] - d * d / pivot[k - nx];
    }
    let smooth = |q: &[f64], z: &mut [f64]| {
        for k in 0..n {
            z[k] = match held[k] {
                Some(_) => 0.0,
                None => (q[k] + link(right, k - 1, k) * z[k - 1] + link(up, k - nx, k) * z[k - nx]) / pivot[k],
            };
        }
        for k in (0..n).rev().filter(|k| held[*k].is_none()) {
            z[k] += (link(right, k, k + 1) * z[k + 1] + link(up, k, k + nx) * z[k + nx]) / pivot[k];
        }
    };
    let mut z = vec![0.0; n];
    smooth(&left, &mut z);
    let mut way = z.clone();
    let mut size = dot(&left, &z);
    let first = size;
    let mut pushed = vec![0.0; n];
    for _ in 0..n {
        if size <= first * SMALL * SMALL {
            break;
        }
        charge(&way, &mut pushed);
        let far = size / dot(&way, &pushed);
        for k in 0..n {
            v[k] += far * way[k];
            left[k] -= far * pushed[k];
        }
        smooth(&left, &mut z);
        let next = dot(&left, &z);
        let keep = next / size;
        size = next;
        way.iter_mut().zip(&z).for_each(|(w, z)| *w = z + keep * *w);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const BARE: Section = Section { width: 1.0, gap: 1.0, thick: 0.0, height: 1.0, er: 1.0, beside: None, mask: None, lid: None };

    fn close(is: f64, wanted: f64, part: f64) {
        assert!((is / wanted - 1.0).abs() < part, "{is} instead of {wanted}");
    }

    /// Hammerstad and Jensen, "Accurate models for microstrip computer-aided design",
    /// 1980: 0.2 % from the exact numbers. Tracks far apart do not know of each other.
    #[test]
    fn single_tracks_of_a_formula() {
        for (u, er) in [(0.5, 4.4), (1.0, 4.4), (2.0, 4.4), (1.9, 9.8), (3.0, 2.2)] {
            let f = 6.0 + (2.0 * PI - 6.0) * f64::exp_(-(30.666f64 / u).powf_(0.7528));
            let alone = ETA0 / (2.0 * PI) * (f / u + (1.0 + 4.0 / (u * u)).sqrt()).ln_();
            let (u2, u4) = (u * u, u.powi_(4));
            let a = 1.0 + ((u4 + u2 / 2704.0) / (u4 + 0.432)).ln_() / 49.0 + (1.0 + (u / 18.1).powi_(3)).ln_() / 18.7;
            let b = 0.564 * ((er - 0.9) / (er + 3.0f64)).powf_(0.053);
            let felt = (er + 1.0) / 2.0 + (er - 1.0) / 2.0 * (1.0 + 10.0 / u).powf_(-a * b);
            let s = Section { width: u, gap: 30.0, er, ..BARE };
            close(s.differential_ohms() / 2.0, alone / felt.sqrt(), 0.01);
        }
    }

    /// Cohn, "Shielded coupled-strip transmission line", 1955: exact for strips without a
    /// thickness halfway between two grounds.
    #[test]
    fn pairs_of_an_exact_solution() {
        /// Ratio of the elliptic integrals of k' and k by the arithmetic-geometric mean.
        fn ratio(k: f64) -> f64 {
            let mean = |mut a: f64, mut b: f64| {
                while (a - b).abs() > 1e-14 * a {
                    (a, b) = ((a + b) / 2.0, (a * b).sqrt());
                }
                a
            };
            // K(k) = pi / 2 / mean(1, k')
            mean(1.0, (1.0 - k * k).sqrt()) / mean(1.0, k)
        }
        for (width, gap, er) in [(0.7, 0.2, 4.4), (0.5, 0.5, 4.1), (1.5, 0.3, 1.0)] {
            let (a, b) = (PI * width / 4.0, PI * (width + gap) / 4.0);
            let k = a.tanh_() / b.tanh_();
            let odd = 30.0 * PI / f64::sqrt(er) * ratio(k);
            let s = Section { width, gap, er, lid: Some((1.0, er)), ..BARE };
            close(s.differential_ohms(), 2.0 * odd, 0.01);
        }
    }

    /// Whatever brings more field into the insulator or more ground close lowers it.
    #[test]
    fn everything_near_lowers_it() {
        let pair = Section { width: 0.2, gap: 0.15, thick: 0.035, height: 0.21, er: 4.4, ..BARE };
        let ohms = pair.differential_ohms();
        for more in [
            Section { width: 0.25, ..pair },
            Section { gap: 0.1, ..pair },
            Section { height: 0.1, ..pair },
            Section { thick: 0.07, ..pair },
            Section { beside: Some(0.2), ..pair },
            Section { mask: Some((0.02, 3.8)), ..pair },
        ] {
            let less = more.differential_ohms();
            assert!(less < 0.995 * ohms && less > 0.5 * ohms, "{more:?}: {less} against {ohms}");
        }
    }
}
