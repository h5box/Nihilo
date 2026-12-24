//! Inductance of a loop of flat copper at frequencies at which the current picks the way of the
//! least magnetic energy: some megahertz and up, where resistance no longer matters.
//!
//! Copper is cut into cells as for the voltages. Every way between two cells is a tape that
//! carries a current; tapes that run side by side share the flux that Neumann's integral says,
//! in closed form. Of all currents that go round the loop once and add up to zero in every
//! cell the one with the least energy is it; the circles that this induces in copper which is not
//! part of the loop are among them. docs/PHYSICS.md, "The hot loop".

use crate::sheet::{Lattice, Sheet};
use nihilo_geom::Point;
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;
use std::collections::VecDeque;

/// Henries per metre, over 4 pi.
const MU0_4PI: f64 = 1e-7;
/// Tapes farther apart than this many cells act on each other like points.
const FAR: f64 = 6.0;

/// Copper at one height. Polygons do not overlap.
pub struct Plate {
    pub z_mm: f64,
    pub copper: Vec<Polygon>,
}

/// Upright copper between two plates, as good as a tube of this radius.
pub struct Post {
    pub at: Point,
    pub radius_mm: f64,
    pub plates: [usize; 2],
    /// The current that counts goes through these, upwards in all of them or downwards.
    pub counts: bool,
}

/// A way for current between two nodes.
struct Branch {
    from: usize,
    to: usize,
    run: Run,
    counts: bool,
}

#[derive(Clone, Copy)]
enum Run {
    /// Along x or y: middle, width; as long as a cell. Millimetres.
    Flat { upward: bool, at: (f64, f64, f64), width: f64 },
    /// Middle, height, radius.
    Upright { at: (f64, f64, f64), height: f64, radius: f64 },
}

/// Henries for the current through the counted posts together. None if none can go round.
pub fn loop_of(plates: &[Plate], posts: &[Post], lattice: &Lattice) -> Option<f64> {
    let sheets: Vec<Sheet> = plates.iter().map(|p| Sheet::cut(&p.copper, lattice)).collect();
    let mut first = vec![0];
    sheets.iter().for_each(|s| first.push(first.last().expect("there is one") + s.pieces.len()));
    let mut branches = Vec::new();
    for ((plate, sheet), first) in plates.iter().zip(&sheets).zip(&first) {
        for j in &sheet.joints {
            let (a, b) = (lattice.centre(sheet.pieces[j.from].cell), lattice.centre(sheet.pieces[j.to].cell));
            let at = if j.upward { (j.middle, (a.1 + b.1) / 2.0, plate.z_mm) } else { ((a.0 + b.0) / 2.0, j.middle, plate.z_mm) };
            // What is too narrow to matter only spoils the numbers.
            if j.open > 1e-3 * lattice.cell {
                let run = Run::Flat { upward: j.upward, at, width: j.open };
                branches.push(Branch { from: first + j.from, to: first + j.to, run, counts: false });
            }
        }
    }
    for p in posts {
        let ends = p.plates.map(|i| Some(first[i] + sheets[i].piece_at(p.at)?));
        let [Some(from), Some(to)] = ends else { continue };
        let [a, b] = p.plates.map(|i| plates[i].z_mm);
        let at = (p.at.0, p.at.1, (a + b) / 2.0);
        // Upwards counts as positive for all of them.
        let (from, to) = if b >= a { (from, to) } else { (to, from) };
        let run = Run::Upright { at, height: (b - a).abs(), radius: p.radius_mm };
        branches.push(Branch { from, to, run, counts: p.counts });
    }
    let rings = rings(&branches, first[sheets.len()]);
    // How often each ring goes through the counted posts.
    let through: Vec<f64> = rings.iter().map(|r| r.iter().filter(|(b, _)| branches[*b].counts).map(|(_, way)| way).sum()).collect();
    if through.iter().all(|t| *t == 0.0) {
        return None;
    }
    let flux = Flux::new(&branches, lattice.cell);
    let shared = energy(&branches, &rings, &flux);
    let answer = cholesky(shared, &through)?;
    let sum: f64 = answer.iter().zip(&through).map(|(a, t)| a * t).sum();
    Some(1.0 / sum)
}

/// Independent closed ways through the branches: each branch with the direction it is taken in.
fn rings(branches: &[Branch], nodes: usize) -> Vec<Vec<(usize, f64)>> {
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); nodes];
    for (i, b) in branches.iter().enumerate() {
        around[b.from].push(i);
        around[b.to].push(i);
    }
    // The way to each node from the root of its tree: branch, node before, depth.
    let mut before: Vec<Option<(usize, usize)>> = vec![None; nodes];
    let mut depth = vec![usize::MAX; nodes];
    let mut in_tree = vec![false; branches.len()];
    for root in 0..nodes {
        if depth[root] != usize::MAX {
            continue;
        }
        depth[root] = 0;
        let mut next = VecDeque::from([root]);
        while let Some(n) = next.pop_front() {
            for &i in &around[n] {
                let other = branches[i].from + branches[i].to - n;
                if depth[other] == usize::MAX {
                    (depth[other], before[other], in_tree[i]) = (depth[n] + 1, Some((i, n)), true);
                    next.push_back(other);
                }
            }
        }
    }
    let ring = |i: usize| {
        let b = &branches[i];
        let mut ring = vec![(i, 1.0)];
        // Back from its end to its beginning by way of the tree.
        let (mut x, mut y) = (b.to, b.from);
        while x != y {
            let climb = |n: usize| before[n].expect("both hang on the same tree");
            if depth[x] >= depth[y] {
                let (i, n) = climb(x);
                ring.push((i, if branches[i].from == x { 1.0 } else { -1.0 }));
                x = n;
            } else {
                let (i, n) = climb(y);
                ring.push((i, if branches[i].to == y { 1.0 } else { -1.0 }));
                y = n;
            }
        }
        ring
    };
    (0..branches.len()).filter(|i| !in_tree[*i] && branches[*i].from != branches[*i].to).map(ring).collect()
}

/// Flux that a current in one branch sends through another. Those of whole cells repeat.
struct Flux<'a> {
    branches: &'a [Branch],
    cell: f64,
}

impl<'a> Flux<'a> {
    fn new(branches: &'a [Branch], cell: f64) -> Flux<'a> {
        Flux { branches, cell }
    }

    /// One row of the matrix, henries.
    fn row(&self, i: usize) -> Vec<f64> {
        self.branches.iter().map(|b| self.shared(&self.branches[i].run, &b.run)).collect()
    }

    fn shared(&self, a: &Run, b: &Run) -> f64 {
        match (a, b) {
            (Run::Flat { upward: u, at: p, width: v }, Run::Flat { upward: w, at: q, width }) if u == w => {
                let (mut across, mut along, up) = (q.0 - p.0, q.1 - p.1, q.2 - p.2);
                if !u {
                    (across, along) = (along, across);
                }
                let away = (across * across + along * along + up * up).sqrt();
                if away > FAR * self.cell {
                    MU0_4PI * self.cell * self.cell / away * 1e-3
                } else {
                    tapes(self.cell, *v, *width, across, along, up)
                }
            }
            (Run::Upright { at: p, height: g, radius: r }, Run::Upright { at: q, height: h, radius: s }) => {
                // A tube acts on itself as if its current ran at the distance of its radius.
                let apart = (q.0 - p.0).hypot_(q.1 - p.1).max(r.max(*s));
                filaments(*g, *h, apart, q.2 - p.2)
            }
            _ => 0.0,
        }
    }
}

/// Two parallel wires of lengths `g` and `h`, millimetres, `apart` from each other and their
/// middles `along` shifted: Neumann's integral.
fn filaments(g: f64, h: f64, apart: f64, along: f64) -> f64 {
    let f = |z: f64| z * (z / apart).asinh_() - z.hypot_(apart);
    let (p, m) = ((g + h) / 2.0, (g - h) / 2.0);
    MU0_4PI * (f(along + p) + f(along - p) - f(along + m) - f(along - m)) * 1e-3
}

/// Two parallel tapes, both `long`, `v` and `w` wide, their middles so far apart across them,
/// along them and upwards; millimetres. C. Hoer, C. Love, "Exact inductance equations for
/// rectangular conductors", J. Research NBS 69C, 1965, for conductors without thickness.
fn tapes(long: f64, v: f64, w: f64, across: f64, along: f64, up: f64) -> f64 {
    let p = up.abs();
    let f = |x: f64, z: f64| {
        let r = (x * x + p * p + z * z).sqrt();
        // ln(z + r) of a negative z loses its digits; `asinh` differs from it by what the
        // alternating sum takes away.
        let log = |a: f64, b: f64| if b > 0.0 { (a / b).asinh_() } else { 0.0 };
        let mut sum = (x * x - p * p) / 2.0 * z * log(z, x.hypot_(p)) + (z * z - p * p) / 2.0 * x * log(x, z.hypot_(p));
        sum -= (x * x - 2.0 * p * p + z * z) * r / 6.0;
        if p > 0.0 {
            sum -= x * p * z * (x * z / (p * r)).atan_();
        }
        sum
    };
    // Distances between the edges, with the signs that they have in the integral.
    let ends = |a: f64, b: f64, off: f64| {
        let (sum, difference) = ((a + b) / 2.0, (a - b) / 2.0);
        [(off + sum, 1.0), (off - sum, 1.0), (off + difference, -1.0), (off - difference, -1.0)]
    };
    let mut sum = 0.0;
    for (x, sx) in ends(v, w, across) {
        for (z, sz) in ends(long, long, along) {
            sum += sx * sz * f(x, z);
        }
    }
    MU0_4PI * sum / (v * w) * 1e-3
}

/// Twice the magnetic energy of unit currents in every pair of rings, the lower half row by row.
fn energy(branches: &[Branch], rings: &[Vec<(usize, f64)>], flux: &Flux) -> Vec<Vec<f64>> {
    // Rings that use a branch, so that each row of the flux is needed but once.
    let mut users: Vec<Vec<(usize, f64)>> = vec![Vec::new(); branches.len()];
    for (r, ring) in rings.iter().enumerate() {
        ring.iter().for_each(|(b, way)| users[*b].push((r, *way)));
    }
    let mut out: Vec<Vec<f64>> = (0..rings.len()).map(|i| vec![0.0; i + 1]).collect();
    for (b, users) in users.iter().enumerate().filter(|(_, u)| !u.is_empty()) {
        let row = flux.row(b);
        let taken: Vec<f64> = rings.iter().map(|ring| ring.iter().map(|(b, way)| way * row[*b]).sum()).collect();
        for (r, way) in users {
            for (o, t) in out[*r].iter_mut().zip(&taken) {
                *o += way * t;
            }
        }
    }
    out
}

/// Solves `m x = b`; `m` is symmetric, given by its lower half. None where it is not positive.
fn cholesky(mut m: Vec<Vec<f64>>, b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut x = b.to_vec();
    for i in 0..n {
        let (above, rest) = m.split_at_mut(i);
        let row = &mut rest[0];
        for j in 0..i {
            let dot: f64 = row[..j].iter().zip(&above[j][..j]).map(|(a, b)| a * b).sum();
            row[j] = (row[j] - dot) / above[j][j];
        }
        let left = row[i] - row[..i].iter().map(|a| a * a).sum::<f64>();
        if left <= 0.0 {
            return None;
        }
        row[i] = left.sqrt();
        x[i] = (x[i] - row[..i].iter().zip(&x[..i]).map(|(a, b)| a * b).sum::<f64>()) / row[i];
    }
    for i in (0..n).rev() {
        x[i] /= m[i][i];
        let (head, tail) = x.split_at_mut(i);
        head.iter_mut().zip(&m[i]).for_each(|(h, a)| *h -= a * tail[0]);
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::rectangle;
    use nihilo_geom::Rect;
    use std::f64::consts::PI;

    const MU0: f64 = 4.0 * PI * MU0_4PI;

    /// The closed form against the mean over many wires.
    #[test]
    fn closed_form() {
        for (v, w, across, along, up) in [(1.0, 1.0, 0.0, 0.0, 0.2), (1.0, 0.3, 1.2, 1.0, 0.0), (0.7, 1.0, 0.4, -2.0, 1.6)] {
            const MANY: usize = 200;
            let mut sum = 0.0;
            for i in 0..MANY {
                for k in 0..MANY {
                    let place = |i: usize, w: f64| ((i as f64 + 0.5) / MANY as f64 - 0.5) * w;
                    let x: f64 = across + place(i, w) - place(k, v);
                    sum += filaments(1.0, 1.0, x.hypot_(up), along);
                }
            }
            let (ours, exact) = (tapes(1.0, v, w, across, along, up), sum / (MANY * MANY) as f64);
            assert!((ours / exact - 1.0).abs() < 1e-3, "{ours:e} {exact:e}");
        }
        // A thin tape by itself: mu0 l / 2 pi (ln(2 l / w) + 1/2 + w / 3 l), Ruehli 1972.
        let (l, w) = (10.0f64, 0.1f64);
        let exact = 2.0 * MU0_4PI * l * 1e-3 * ((2.0 * l / w).ln_() + 0.5 + w / (3.0 * l));
        assert!((tapes(l, w, w, 0.0, 0.0, 0.0) / exact - 1.0).abs() < 1e-3);
    }

    /// A strip above a plane, joined with it at one end and fed at the other. The plane reaches
    /// `far` beyond it.
    fn above_plane(long: f64, width: f64, high: f64, far: f64, cell: f64) -> f64 {
        let plates = [
            Plate { z_mm: 0.0, copper: vec![rectangle(0.0, 0.0, long + 2.0 * far, width + 2.0 * far)] },
            Plate { z_mm: high, copper: vec![rectangle(far, far, long, width)] },
        ];
        let lattice = Lattice::over(Rect { min: (0.0, 0.0), max: (long + 2.0 * far, width + 2.0 * far) }, cell);
        let across = (width / cell).round() as usize;
        let posts: Vec<Post> = (0..across)
            .flat_map(|i| [(far + cell / 2.0, true), (far + long - cell / 2.0, false)].map(|(x, counts)| (i, x, counts)))
            .map(|(i, x, counts)| Post { at: (x, far + (i as f64 + 0.5) * cell), radius_mm: cell / 4.0, plates: [0, 1], counts })
            .collect();
        loop_of(&plates, &posts, &lattice).unwrap()
    }

    /// Per length, from the difference of two lengths: H. A. Wheeler's and E. Hammerstad's
    /// microstrip without laminate, `L = mu0 Z / 377 ohms`, good to 0.2 %.
    #[test]
    fn strip_above_a_plane() {
        for (width, high, cell) in [(3.0, 1.5f64, 0.5), (3.0, 0.2, 0.5), (1.0, 1.0, 0.25)] {
            let far = 4.0 * high.max(0.75);
            let ours = (above_plane(12.0, width, high, far, cell) - above_plane(8.0, width, high, far, cell)) / 4e-3;
            let u = width / high;
            let f = 6.0 + (2.0 * PI - 6.0) * (-(30.666 / u).powf_(0.7528)).exp_();
            let exact = MU0 / (2.0 * PI) * (f / u + (1.0 + 4.0 / (u * u)).sqrt()).ln_();
            println!(
                "{width} mm at {high} mm: {:.3} nH/mm instead of {:.3}, {:+.1} %",
                ours * 1e6,
                exact * 1e6,
                100.0 * (ours / exact - 1.0)
            );
            assert!((0.0..0.05).contains(&(ours / exact - 1.0)));
        }
    }

    /// A square of strip in one plane, open at one place: a loop of wire of a quarter of the width
    /// as radius, F. W. Grover, "Inductance Calculations", 1946.
    #[test]
    fn square_loop() {
        for (side, width, cell) in [(20.0, 1.0, 0.5), (10.0, 1.0, 0.5), (10.0, 1.0, 0.25)] {
            let outer = side + width;
            // Closed by a bridge a hair above the gap.
            let (left, right) = (outer / 2.0 - cell, outer / 2.0 + cell);
            let frame = nihilo_geom::subtract(
                &[rectangle(0.0, 0.0, outer, outer)],
                &[rectangle(width, width, side - width, side - width), rectangle(left, -1.0, 2.0 * cell, width + 1.5)],
            );
            let plates =
                [Plate { z_mm: 0.0, copper: frame }, Plate { z_mm: 0.01, copper: vec![rectangle(left - cell, 0.0, 4.0 * cell, width)] }];
            let lattice = Lattice::over(Rect { min: (0.0, 0.0), max: (outer, outer) }, cell);
            let across = (width / cell).round() as usize;
            let posts: Vec<Post> = (0..across)
                .flat_map(|i| {
                    let y = (i as f64 + 0.5) * cell;
                    [(left - cell / 2.0, true), (right + cell / 2.0, false)].map(|(x, counts)| Post {
                        at: (x, y),
                        radius_mm: cell / 4.0,
                        plates: [0, 1],
                        counts,
                    })
                })
                .collect();
            let l = loop_of(&plates, &posts, &lattice).unwrap();
            let (a, r) = (side, width / 4.0);
            let exact = 8.0 * MU0_4PI * a * 1e-3 * ((a / r).ln_() - 0.774);
            println!("{side} mm, {cell}: {:.2} nH instead of {:.2}", l * 1e9, exact * 1e9);
            assert!((0.0..0.035).contains(&(l / exact - 1.0)));
        }
    }
}
