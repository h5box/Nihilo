//! How a solid gives way under forces: linear elasticity on a regular grid that the surface cuts.
//!
//! Cells are bricks with 20 nodes. What of a cell lies in the solid is integrated along
//! straight lines from surface to surface, so nothing has to be meshed and no form is too
//! awkward (the finite cell method: Parvizian, Düster, Rank, Computational Mechanics 41, 2007).

use crate::rays::Rays;
use nihilo_ir::math::Exact as _;
use std::collections::BTreeMap;

pub(crate) type V = [f64; 3];

/// What is empty is that much softer, so that corners of cells that hardly touch the solid
/// have a place to go to.
const EMPTY: f64 = 1e-4;
/// Lines through a cell, along each of the two directions across them.
const LINES: usize = 8;
const GAUSS2: [f64; 2] = [0.211_324_865_405_187_1, 0.788_675_134_594_812_9];
const GAUSS3: [(f64, f64); 3] = [(0.112_701_665_379_258_3, 5.0 / 18.0), (0.5, 8.0 / 18.0), (0.887_298_334_620_741_7, 5.0 / 18.0)];
/// Of each node in a cell, in half steps.
const NODES: [[usize; 3]; 20] = [
    [0, 0, 0],
    [2, 0, 0],
    [2, 2, 0],
    [0, 2, 0],
    [0, 0, 2],
    [2, 0, 2],
    [2, 2, 2],
    [0, 2, 2],
    [1, 0, 0],
    [2, 1, 0],
    [1, 2, 0],
    [0, 1, 0],
    [1, 0, 2],
    [2, 1, 2],
    [1, 2, 2],
    [0, 1, 2],
    [0, 0, 1],
    [2, 0, 1],
    [2, 2, 1],
    [0, 2, 1],
];
const N: usize = 60;
/// Columns of cells are cut in so many parts at a time.
const PARTS: usize = 8;
/// What holds a face is so many times as stiff as the cell behind it.
const GRIP: f64 = 30.0;
/// Stresses are smoothed over what lies so many cells away or nearer.
const NEAR: f64 = 1.6;
/// Cells of the coarse grid are so many cells long.
const COARSE: usize = 3;
/// Cells that hold less than this are solved for themselves in every step.
const THIN: f64 = 0.5;
type Matrix = Vec<f64>;

/// MPa and Poisson's ratio.
#[derive(Clone, Copy)]
pub(crate) struct Elastic {
    pub modulus: f64,
    pub poisson: f64,
}

/// A place on the surface with what it stands for in square millimetres.
#[derive(Clone, Copy)]
pub(crate) struct Patch {
    pub at: V,
    pub area: f64,
    /// Newtons per square millimetre where it is pulled, millimetres where it is held.
    pub pull: V,
}

struct Cell {
    index: [usize; 3],
    nodes: [u32; 20],
    /// How much of it is solid.
    filled: f64,
    /// Which of the eight points where strains are known best lie in the solid.
    inside: u8,
    /// Its own stiffness; none where it is that of a full cell.
    own: Option<Matrix>,
}

pub(crate) struct Grid {
    pub low: V,
    pub high: V,
    pub step: V,
    cells: Vec<Cell>,
    by_index: BTreeMap<[usize; 3], usize>,
    nodes: usize,
    full: Matrix,
    elastic: Elastic,
    /// Of what the lines found, to be held against the exact one.
    #[cfg(test)]
    pub volume: f64,
}

/// Displacements in millimetres.
pub(crate) struct Bent<'a> {
    pub grid: &'a Grid,
    pub at: Vec<V>,
    /// Stress of each cell at its eight best points.
    stress: Vec<[[f64; 6]; 8]>,
}

/// Value and slopes of the 20 shapes, with coordinates from 0 to 1 in the cell.
fn shapes(p: V) -> ([f64; 20], [V; 20]) {
    let x = p.map(|v| 2.0 * v - 1.0);
    let (mut n, mut d) = ([0.0; 20], [[0.0; 3]; 20]);
    for (i, node) in NODES.iter().enumerate() {
        let c = node.map(|k| k as f64 - 1.0);
        let f = [0, 1, 2].map(|a| 1.0 + c[a] * x[a]);
        if let Some(m) = c.iter().position(|v| *v == 0.0) {
            let (a, b) = ((m + 1) % 3, (m + 2) % 3);
            let q = 1.0 - x[m] * x[m];
            n[i] = q * f[a] * f[b] / 4.0;
            d[i][m] = -x[m] * f[a] * f[b];
            d[i][a] = q * c[a] * f[b] / 2.0;
            d[i][b] = q * f[a] * c[b] / 2.0;
        } else {
            let s = c[0] * x[0] + c[1] * x[1] + c[2] * x[2] - 2.0;
            n[i] = f[0] * f[1] * f[2] * s / 8.0;
            for a in 0..3 {
                let (b, e) = ((a + 1) % 3, (a + 2) % 3);
                d[i][a] = c[a] * f[b] * f[e] * (s + f[a]) / 4.0;
            }
        }
    }
    (n, d)
}

impl Elastic {
    fn lame(self) -> (f64, f64) {
        let (e, v) = (self.modulus, self.poisson);
        (e * v / ((1.0 + v) * (1.0 - 2.0 * v)), e / (2.0 * (1.0 + v)))
    }
}

/// Adds the stiffness of a point that stands for `weight` cubic millimetres.
fn stiffen(k: &mut Matrix, p: V, step: V, weight: f64, elastic: Elastic) {
    let (_, d) = shapes(p);
    let g = d.map(|v| [v[0] / step[0], v[1] / step[1], v[2] / step[2]]);
    let (l, m) = elastic.lame();
    let (l, m) = (l * weight, m * weight);
    for i in 0..20 {
        for j in 0..=i {
            let dot = m * (g[i][0] * g[j][0] + g[i][1] * g[j][1] + g[i][2] * g[j][2]);
            for a in 0..3 {
                for b in 0..3 {
                    let same = if a == b { dot } else { 0.0 };
                    k[(3 * i + a) * N + 3 * j + b] += l * g[i][a] * g[j][b] + m * g[i][b] * g[j][a] + same;
                }
            }
        }
    }
}

/// Only the lower half was summed up.
fn mirror(k: &mut Matrix) {
    for i in 0..20 {
        for j in 0..i {
            for a in 0..3 {
                for b in 0..3 {
                    k[(3 * j + b) * N + 3 * i + a] = k[(3 * i + a) * N + 3 * j + b];
                }
            }
        }
    }
}

impl Grid {
    /// What of the solid lies between two corners, in cells of about this size.
    pub fn new(rays: &Rays, low: V, high: V, wanted: f64, elastic: Elastic) -> Grid {
        let count = [0, 1, 2].map(|i| ((high[i] - low[i]) / wanted).ceil().max(1.0) as usize);
        let step = [0, 1, 2].map(|i| (high[i] - low[i]) / count[i] as f64);
        // Where lines along z are inside: for each column of cells, for each line.
        let cross = |i: usize, axis: usize, column: usize| low[axis] + step[axis] * (column as f64 + across(i));
        let columns: Vec<[usize; 2]> = (0..count[0]).flat_map(|x| (0..count[1]).map(move |y| [x, y])).collect();
        let one_column = |[x, y]: [usize; 2]| {
            let lines: Vec<Vec<[f64; 2]>> =
                (0..LINES * LINES).map(|l| rays.inside([cross(l / LINES, 0, x), cross(l % LINES, 1, y), 0.0], 2)).collect();
            let best: Vec<Vec<[f64; 2]>> = (0..4)
                .map(|l| {
                    let at = |axis: usize, column: usize, i: usize| low[axis] + step[axis] * (column as f64 + GAUSS2[i]);
                    rays.inside([at(0, x, l % 2), at(1, y, l / 2), 0.0], 2)
                })
                .collect();
            let mut out = Vec::new();
            for z in 0..count[2] {
                let bottom = low[2] + step[2] * z as f64;
                let cut = |s: &[f64; 2]| [((s[0] - bottom) / step[2]).max(0.0), ((s[1] - bottom) / step[2]).min(1.0)];
                let parts: Vec<(usize, [f64; 2])> = lines
                    .iter()
                    .enumerate()
                    .flat_map(|(l, all)| all.iter().map(move |s| (l, cut(s))))
                    .filter(|(_, s)| s[1] > s[0])
                    .collect();
                let filled = parts.iter().map(|(_, s)| s[1] - s[0]).sum::<f64>() / (LINES * LINES) as f64;
                if filled <= 1e-6 {
                    continue;
                }
                let own = (filled < 1.0 - 1e-9).then(|| {
                    let mut k = vec![0.0; N * N];
                    let line = step[0] * step[1] * step[2] / (LINES * LINES) as f64;
                    for (l, s) in &parts {
                        for (g, w) in GAUSS3 {
                            let p = [across(l / LINES), across(l % LINES), s[0] + (s[1] - s[0]) * g];
                            stiffen(&mut k, p, step, line * (s[1] - s[0]) * w, elastic);
                        }
                    }
                    k
                });
                let known = |k: &usize| {
                    let at = bottom + step[2] * GAUSS2[k / 4];
                    best[k % 4].iter().any(|s| s[0] <= at && at <= s[1])
                };
                let inside = (0..8).filter(known).fold(0u8, |all, k| all | 1 << k);
                out.push(([x, y, z], filled, inside, own));
            }
            out
        };
        let found: Vec<_> = std::thread::scope(|s| {
            let part = columns.len().div_ceil(PARTS);
            let one = &one_column;
            let all: Vec<_> = columns.chunks(part).map(|c| s.spawn(move || c.iter().flat_map(|c| one(*c)).collect::<Vec<_>>())).collect();
            all.into_iter().flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });

        let mut full = vec![0.0; N * N];
        for (x, u) in GAUSS3 {
            for (y, v) in GAUSS3 {
                for (z, w) in GAUSS3 {
                    stiffen(&mut full, [x, y, z], step, step[0] * step[1] * step[2] * u * v * w, elastic);
                }
            }
        }
        mirror(&mut full);
        let mut numbers: BTreeMap<[usize; 3], u32> = BTreeMap::new();
        let mut cells = Vec::with_capacity(found.len());
        #[cfg(test)]
        let mut solid = 0.0;
        for (index, filled, inside, own) in found {
            let nodes = NODES.map(|n| {
                let next = numbers.len() as u32;
                *numbers.entry([0, 1, 2].map(|a| 2 * index[a] + n[a])).or_insert(next)
            });
            #[cfg(test)]
            {
                solid += filled;
            }
            let own = own.map(|mut k| {
                mirror(&mut k);
                k.iter_mut().zip(&full).for_each(|(k, f)| *k += EMPTY * f);
                k
            });
            cells.push(Cell { index, nodes, filled, inside, own });
        }
        let by_index = cells.iter().enumerate().map(|(i, c)| (c.index, i)).collect();
        Grid {
            low,
            high,
            step,
            cells,
            by_index,
            nodes: numbers.len(),
            full,
            elastic,
            #[cfg(test)]
            volume: solid * step[0] * step[1] * step[2],
        }
    }

    /// The cell in which a point of the surface lies, or the one beside it that holds more of the
    /// solid, and where in it.
    fn find(&self, p: V, least: f64) -> Option<(&Cell, V)> {
        let q = [0, 1, 2].map(|i| (p[i] - self.low[i]) / self.step[i]);
        let base = q.map(|v| v.floor() as i64);
        let near = (0..27).filter_map(|k| {
            let index = [base[0] + k % 3 - 1, base[1] + k / 3 % 3 - 1, base[2] + k / 9 - 1];
            let index = index.map(|v| usize::try_from(v).ok());
            let cell = &self.cells[*self.by_index.get(&[index[0]?, index[1]?, index[2]?])?];
            let at = [0, 1, 2].map(|i| q[i] - cell.index[i] as f64);
            let out = at.iter().map(|v| (-v).max(v - 1.0).max(0.0)).fold(0.0, f64::max);
            Some((cell, at, out))
        });
        // The nearest that holds enough.
        near.filter(|(c, _, _)| c.filled >= least).min_by(|a, b| a.2.total_cmp(&b.2)).map(|(c, at, _)| (c, at))
    }

    fn times(&self, held: &[(usize, Matrix)], v: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        let mut held = held.iter().peekable();
        for (i, c) in self.cells.iter().enumerate() {
            let mut mine = [0.0; N];
            for (n, node) in c.nodes.iter().enumerate() {
                mine[3 * n..3 * n + 3].copy_from_slice(&v[3 * *node as usize..3 * *node as usize + 3]);
            }
            let mut push = [0.0; N];
            let extra = held.next_if(|h| h.0 == i).map(|h| &h.1);
            for k in std::iter::once(c.own.as_ref().unwrap_or(&self.full)).chain(extra) {
                // Row by row is column by column, since it is symmetric, and this way round it is fast.
                for (row, m) in k.as_chunks::<N>().0.iter().zip(&mine) {
                    push.iter_mut().zip(row).for_each(|(p, a)| *p += a * m);
                }
            }
            for (n, node) in c.nodes.iter().enumerate() {
                (0..3).for_each(|a| out[3 * *node as usize + a] += push[3 * n + a]);
            }
        }
    }
}

impl Grid {
    pub fn least(&self) -> f64 {
        self.step.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// Points of the solid in the sides of the box, except those where the solid ends anyway.
    pub fn cut_sides(&self, rays: &Rays, low: V, high: V) -> Vec<(V, f64)> {
        let mut out = Vec::new();
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let count = |a: usize| ((self.high[a] - self.low[a]) / self.step[a]).round() as usize * 2;
            for (side, end) in [(self.low[axis], low[axis]), (self.high[axis], high[axis])] {
                if (side - end).abs() < 1e-9 {
                    continue;
                }
                for i in 0..count(u) {
                    let mut p = [side; 3];
                    p[u] = self.low[u] + self.step[u] * (i as f64 + 0.5) / 2.0;
                    let inside = rays.inside(p, v);
                    for j in 0..count(v) {
                        p[v] = self.low[v] + self.step[v] * (j as f64 + 0.5) / 2.0;
                        if inside.iter().any(|s| s[0] <= p[v] && p[v] <= s[1]) {
                            out.push((p, self.step[u] * self.step[v] / 4.0));
                        }
                    }
                }
            }
        }
        out
    }

    /// How it bends when it is held at some patches and pulled at others, but for so small a part of the
    /// energy. `None` if the numbers do
    /// not settle, as they cannot when nothing holds it.
    pub fn bend(&self, held: &[Patch], pulled: &[Patch], left: f64) -> Option<Bent<'_>> {
        let cell_of = |p: &Patch| self.find(p.at, 1e-3).map(|(c, at)| (self.by_index[&c.index], at));
        // At the rim of a box a point may lie where no cell holds anything of the solid.
        for all in [held, pulled] {
            let area = |of: &mut dyn Iterator<Item = &Patch>| of.map(|p| p.area).sum::<f64>();
            if area(&mut all.iter().filter(|p| cell_of(p).is_none())) > 0.01 * area(&mut all.iter()) {
                return None;
            }
        }
        let mut force = vec![0.0; 3 * self.nodes];
        let mut grips: BTreeMap<usize, Matrix> = BTreeMap::new();
        let least = self.least();
        for p in held {
            let Some((cell, at)) = cell_of(p) else { continue };
            let (n, _) = shapes(at);
            let k = grips.entry(cell).or_insert_with(|| vec![0.0; N * N]);
            let stiff = GRIP * self.elastic.modulus / least * p.area;
            for i in 0..20 {
                for a in 0..3 {
                    force[3 * self.cells[cell].nodes[i] as usize + a] += stiff * n[i] * p.pull[a];
                    (0..20).for_each(|j| k[(3 * i + a) * N + 3 * j + a] += stiff * n[i] * n[j]);
                }
            }
        }
        let grips: Vec<(usize, Matrix)> = grips.into_iter().collect();
        for p in pulled {
            let Some((cell, at)) = cell_of(p) else { continue };
            let (n, _) = shapes(at);
            for (n, node) in n.iter().zip(self.cells[cell].nodes) {
                for a in 0..3 {
                    force[3 * node as usize + a] += n * p.pull[a] * p.area;
                }
            }
        }

        // Conjugate gradients.
        let easy = Easier::new(self, &grips)?;
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let mut x = vec![0.0; force.len()];
        let mut r = force;
        let mut z = easy.solve(self, &r);
        let mut p = z.clone();
        let mut q = vec![0.0; r.len()];
        let mut size = dot(&r, &z);
        let first = size;
        for _ in 0..4000 {
            if size <= left * first {
                let at = x.as_chunks::<3>().0.to_vec();
                return Some(Bent::new(self, at));
            }
            self.times(&grips, &p, &mut q);
            let step = size / dot(&p, &q);
            if !step.is_finite() {
                return None;
            }
            x.iter_mut().zip(&p).for_each(|(x, p)| *x += step * p);
            r.iter_mut().zip(&q).for_each(|(r, q)| *r -= step * q);
            z = easy.solve(self, &r);
            let next = dot(&r, &z);
            let turn = next / size;
            size = next;
            p.iter_mut().zip(&z).for_each(|(p, z)| *p = z + turn * *p);
        }
        None
    }
}

/// Solves nearly the same equations at once: every node for itself, and every cell of which
/// little is solid together with what its neighbours do to its nodes, and all of it on a coarse
/// grid, which carries a force from one end to the other in one step.
struct Easier {
    nodes: Vec<[f64; 6]>,
    cells: Vec<(usize, Matrix)>,
    /// Of each node, the corners of the coarse grid around it and their shares.
    corners: Vec<[(usize, f64); 8]>,
    coarse: Matrix,
    size: usize,
}

impl Easier {
    fn new(grid: &Grid, grips: &[(usize, Matrix)]) -> Option<Easier> {
        let grip = |cell: usize| grips.binary_search_by_key(&cell, |h| h.0).ok().map(|h| &grips[h].1);
        let parts = |cell: usize| std::iter::once(grid.cells[cell].own.as_ref().unwrap_or(&grid.full)).chain(grip(cell));
        let mut nodes = vec![[0.0; 6]; grid.nodes];
        for (i, c) in grid.cells.iter().enumerate() {
            for k in parts(i) {
                for (n, node) in c.nodes.iter().enumerate() {
                    let at = |a: usize, b: usize| k[(3 * n + a) * N + 3 * n + b];
                    let block = [at(0, 0), at(1, 0), at(1, 1), at(2, 0), at(2, 1), at(2, 2)];
                    nodes[*node as usize].iter_mut().zip(block).for_each(|(s, b)| *s += b);
                }
            }
        }
        for n in &mut nodes {
            let mut full = vec![n[0], 0.0, 0.0, n[1], n[2], 0.0, n[3], n[4], n[5]];
            factor(&mut full, 3)?;
            *n = [full[0], full[3], full[4], full[6], full[7], full[8]];
        }
        let mut cells = Vec::new();
        for (i, c) in grid.cells.iter().enumerate().filter(|(_, c)| c.filled < THIN) {
            let place: BTreeMap<u32, usize> = c.nodes.iter().enumerate().map(|(n, node)| (*node, n)).collect();
            let mut sum = vec![0.0; N * N];
            for k in 0..27 {
                let index = [c.index[0] + k % 3, c.index[1] + k / 3 % 3, c.index[2] + k / 9].map(|v| v.wrapping_sub(1));
                let Some(other) = grid.by_index.get(&index) else { continue };
                let shared: Vec<(usize, usize)> =
                    grid.cells[*other].nodes.iter().enumerate().filter_map(|(n, node)| Some((n, *place.get(node)?))).collect();
                for m in parts(*other) {
                    for (i, to_i) in &shared {
                        for (j, to_j) in &shared {
                            for ab in 0..9 {
                                sum[(3 * to_i + ab / 3) * N + 3 * to_j + ab % 3] += m[(3 * i + ab / 3) * N + 3 * j + ab % 3];
                            }
                        }
                    }
                }
            }
            factor(&mut sum, N)?;
            cells.push((i, sum));
        }

        let mut numbers: BTreeMap<[usize; 3], usize> = BTreeMap::new();
        let mut corners = vec![[(0, 0.0); 8]; grid.nodes];
        for c in &grid.cells {
            for (n, node) in NODES.iter().zip(c.nodes) {
                let block = c.index.map(|i| i / COARSE);
                let q = [0, 1, 2].map(|a| (2 * (c.index[a] % COARSE) + n[a]) as f64 / (2 * COARSE) as f64);
                corners[node as usize] = std::array::from_fn(|k| {
                    let far = [k % 2, k / 2 % 2, k / 4];
                    let next = numbers.len();
                    let number = *numbers.entry([0, 1, 2].map(|a| block[a] + far[a])).or_insert(next);
                    (number, (0..3).map(|a| if far[a] == 1 { q[a] } else { 1.0 - q[a] }).product())
                });
            }
        }
        // Corners that no node hangs on have no equation.
        let mut used = vec![usize::MAX; numbers.len()];
        let mut count = 0;
        for (corner, share) in corners.iter_mut().flatten() {
            if *share == 0.0 {
                *corner = 0;
                continue;
            }
            if used[*corner] == usize::MAX {
                used[*corner] = count;
                count += 1;
            }
            *corner = used[*corner];
        }
        let size = 3 * count;
        let mut coarse = vec![0.0; size * size];
        for (i, c) in grid.cells.iter().enumerate() {
            for k in parts(i) {
                // First the columns, then the rows.
                let mut near: Vec<usize> = c.nodes.iter().flat_map(|n| corners[*n as usize]).filter(|c| c.1 != 0.0).map(|c| c.0).collect();
                near.sort_unstable();
                near.dedup();
                let width = 3 * near.len();
                let place = |corner: usize| near.binary_search(&corner).unwrap_or_default();
                let mut half = vec![0.0; N * width];
                for row in 0..N {
                    for (n, node) in c.nodes.iter().enumerate() {
                        for (corner, share) in corners[*node as usize].iter().filter(|c| c.1 != 0.0) {
                            let to = 3 * place(*corner);
                            (0..3).for_each(|a| half[row * width + to + a] += share * k[row * N + 3 * n + a]);
                        }
                    }
                }
                for (n, node) in c.nodes.iter().enumerate() {
                    for (corner, share) in corners[*node as usize].iter().filter(|c| c.1 != 0.0) {
                        for a in 0..3 {
                            let row = (3 * corner + a) * size;
                            for (m, other) in near.iter().enumerate() {
                                (0..3).for_each(|b| coarse[row + 3 * other + b] += share * half[(3 * n + a) * width + 3 * m + b]);
                            }
                        }
                    }
                }
            }
        }
        factor(&mut coarse, size)?;
        Some(Easier { nodes, cells, corners, coarse, size })
    }

    fn solve(&self, grid: &Grid, r: &[f64]) -> Vec<f64> {
        let mut out = Vec::with_capacity(r.len());
        for (l, r) in self.nodes.iter().zip(r.as_chunks::<3>().0) {
            let a = r[0] / l[0];
            let b = (r[1] - l[1] * a) / l[2];
            let c = (r[2] - l[3] * a - l[4] * b) / l[5];
            let z = c / l[5];
            let y = (b - l[4] * z) / l[2];
            out.extend([(a - l[1] * y - l[3] * z) / l[0], y, z]);
        }
        for (cell, l) in &self.cells {
            let nodes = &grid.cells[*cell].nodes;
            let mut v = [0.0; N];
            for (n, node) in nodes.iter().enumerate() {
                v[3 * n..3 * n + 3].copy_from_slice(&r[3 * *node as usize..3 * *node as usize + 3]);
            }
            solve(l, &mut v);
            for (n, node) in nodes.iter().enumerate() {
                (0..3).for_each(|a| out[3 * *node as usize + a] += v[3 * n + a]);
            }
        }
        let mut few = vec![0.0; self.size];
        for (corners, r) in self.corners.iter().zip(r.as_chunks::<3>().0) {
            for (corner, share) in corners {
                (0..3).for_each(|a| few[3 * corner + a] += share * r[a]);
            }
        }
        solve(&self.coarse, &mut few);
        for (corners, out) in self.corners.iter().zip(out.as_chunks_mut::<3>().0) {
            for (corner, share) in corners {
                (0..3).for_each(|a| out[a] += share * few[3 * corner + a]);
            }
        }
        out
    }
}

/// With the lower half that `factor` made.
fn solve(l: &[f64], v: &mut [f64]) {
    let n = v.len();
    for i in 0..n {
        let known: f64 = l[i * n..i * n + i].iter().zip(&*v).map(|(a, b)| a * b).sum();
        v[i] = (v[i] - known) / l[i * n + i];
    }
    for i in (0..n).rev() {
        v[i] /= l[i * n + i];
        let x = v[i];
        l[i * n..i * n + i].iter().zip(&mut *v).for_each(|(a, b)| *b -= a * x);
    }
}

/// Cholesky, into the lower half. Fails if the matrix is not clearly positive.
fn factor(m: &mut [f64], n: usize) -> Option<()> {
    for i in 0..n {
        let least = 1e-12 * m[i * n + i];
        for j in 0..=i {
            let (head, tail) = m.split_at(i * n);
            let row = &tail[..n];
            let other = if j == i { row } else { &head[j * n..j * n + n] };
            let s = row[j] - row[..j].iter().zip(other).map(|(a, b)| a * b).sum::<f64>();
            m[i * n + j] = if j < i {
                s / m[j * n + j]
            } else if s > least {
                s.sqrt()
            } else {
                return None;
            };
        }
    }
    Some(())
}

impl Bent<'_> {
    pub fn new(grid: &Grid, at: Vec<V>) -> Bent<'_> {
        let mut bent = Bent { grid, at, stress: Vec::new() };
        let best: [V; 8] = std::array::from_fn(|k| [GAUSS2[k % 2], GAUSS2[k / 2 % 2], GAUSS2[k / 4]]);
        bent.stress = grid.cells.iter().map(|c| best.map(|p| bent.strained(c, p))).collect();
        bent
    }

    pub fn moved(&self, p: V) -> Option<V> {
        let (cell, at) = self.grid.find(p, 1e-3)?;
        let (n, _) = shapes(at);
        let mut out = [0.0; 3];
        for (n, node) in n.iter().zip(cell.nodes) {
            (0..3).for_each(|a| out[a] += n * self.at[node as usize][a]);
        }
        Some(out)
    }

    /// xx yy zz xy xz yz in MPa: a smooth function through the points around, where the cells
    /// know their strains best (Zienkiewicz and Zhu 1992).
    pub fn stress(&self, p: V) -> Option<[f64; 6]> {
        let g = self.grid;
        let q = [0, 1, 2].map(|i| (p[i] - g.low[i]) / g.step[i]);
        let base = q.map(|v| v.floor() as i64);
        let mut known: Vec<(V, f64, [f64; 6])> = Vec::new();
        for k in 0..125 {
            let index = [base[0] + k % 5 - 2, base[1] + k / 5 % 5 - 2, base[2] + k / 25 - 2].map(|v| usize::try_from(v).ok());
            let [Some(x), Some(y), Some(z)] = index else { continue };
            let Some(number) = g.by_index.get(&[x, y, z]).copied() else { continue };
            let cell = &g.cells[number];
            for k in (0..8).filter(|k| cell.inside >> k & 1 == 1) {
                let at = [GAUSS2[k % 2], GAUSS2[k / 2 % 2], GAUSS2[k / 4]];
                let away = [0, 1, 2].map(|i| cell.index[i] as f64 + at[i] - q[i]);
                let far = away.iter().map(|v| v * v).sum::<f64>();
                if far < NEAR * NEAR {
                    known.push((away, (1.0 - far / (NEAR * NEAR)).powi_(2), self.stress[number][k]));
                }
            }
        }
        // As many terms as the points can tell apart: squares, planes, or only the mean.
        [10, 4, 1].into_iter().find_map(|terms| {
            if known.len() < 2 * terms && terms > 1 {
                return None;
            }
            let mut m = vec![0.0; terms * terms];
            let mut sums = vec![[0.0; 6]; terms];
            for ([x, y, z], weight, stress) in &known {
                let f = [1.0, *x, *y, *z, x * x, y * y, z * z, x * y, x * z, y * z];
                for i in 0..terms {
                    (0..terms).for_each(|j| m[i * terms + j] += weight * f[i] * f[j]);
                    (0..6).for_each(|c| sums[i][c] += weight * f[i] * stress[c]);
                }
            }
            let scale = m[0];
            if (0..terms).any(|i| m[i * terms + i] < 1e-3 * scale) {
                return None;
            }
            factor(&mut m, terms)?;
            Some(std::array::from_fn(|c| {
                let mut v: Vec<f64> = sums.iter().map(|s| s[c]).collect();
                solve(&m, &mut v);
                v[0]
            }))
        })
    }

    fn strained(&self, cell: &Cell, at: V) -> [f64; 6] {
        let (_, d) = shapes(at);
        let mut g = [[0.0; 3]; 3];
        for (d, node) in d.iter().zip(cell.nodes) {
            for (a, g) in g.iter_mut().enumerate() {
                (0..3).for_each(|b| g[b] += self.at[node as usize][a] * d[b] / self.grid.step[b]);
            }
        }
        let (l, m) = self.grid.elastic.lame();
        let all = l * (g[0][0] + g[1][1] + g[2][2]);
        let one = |a: usize| all + 2.0 * m * g[a][a];
        let shear = |a: usize, b: usize| m * (g[a][b] + g[b][a]);
        [one(0), one(1), one(2), shear(0, 1), shear(0, 2), shear(1, 2)]
    }
}

fn across(i: usize) -> f64 {
    let half = LINES / 2;
    ((i / 2) as f64 + GAUSS2[i % 2]) / half as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mesh;
    use nihilo_ir::solid::{Form, Loop, Outline, Pose, SolidSpec};

    const STEEL: Elastic = Elastic { modulus: 210e3, poisson: 0.3 };

    struct Case {
        mesh: Mesh,
        low: V,
        high: V,
        volume: f64,
    }

    fn case(form: Form, holes: &[(Form, Pose)]) -> Case {
        let mut s = SolidSpec::new("Beam", "").add("beam", form, &[Pose::default()]);
        for (i, (hole, at)) in holes.iter().enumerate() {
            s = s.cut(&format!("hole{i}"), hole.clone(), &[*at]);
        }
        let solid = crate::build(&s).unwrap();
        let (low, high) = solid.bounds().unwrap();
        Case { mesh: solid.mesh(0.01).unwrap(), low, high, volume: solid.volume() }
    }

    /// The surface where a rule holds, as patches of at most a millimetre.
    fn patches(c: &Case, on: impl Fn(V) -> bool, pull: impl Fn(V) -> V) -> Vec<Patch> {
        let owners = vec![(0, 0); c.mesh.triangles.len()];
        crate::making::spots(&c.mesh, &owners, 1.0)
            .into_iter()
            .filter(|s| on(s.at))
            .map(|s| Patch { at: s.at, area: s.area, pull: pull(s.at) })
            .collect()
    }

    /// Timoshenko: a beam 100 long, 10 wide and high, bends by F l3 / 3 E I and F l / k G A.
    #[test]
    fn a_beam_bends_as_the_formula_says() {
        let c = case(Form::Box { low: [0.0; 3], high: [100.0, 10.0, 10.0] }, &[]);
        for cells in [80.0, 700.0] {
            let g = Grid::new(&Rays::new(&c.mesh), c.low, c.high, (c.volume / cells).cbrt_(), STEEL);
            assert!((g.volume / c.volume - 1.0).abs() < 1e-9, "{}", g.volume);
            let bent = g
                .bend(&patches(&c, |p| p[0] < 1e-6, |_| [0.0; 3]), &patches(&c, |p| p[0] > 100.0 - 1e-6, |_| [0.0, 0.0, -1.0]), 1e-9)
                .unwrap();
            let (f, i) = (100.0, 1e4 / 12.0);
            let want = f * 1e6 / (3.0 * 210e3 * i) + f * 100.0 / (5.0 / 6.0 * 210e3 / 2.6 * 100.0);
            let got = -bent.moved([100.0, 5.0, 5.0]).unwrap()[2];
            assert!((got / want - 1.0).abs() < 0.01, "{cells}: {got} {want}");
            let stress = bent.stress([50.0, 5.0, 10.0]).unwrap()[0];
            assert!((stress / (f * 50.0 * 5.0 / i) - 1.0).abs() < 0.01, "{cells}: {stress}");
        }
    }

    /// The same beam lying askew, so that the surface cuts every cell.
    #[test]
    fn a_beam_that_lies_askew_is_no_other() {
        let (c30, s30) = (0.75f64.sqrt(), 0.5);
        let turn = |x: f64, y: f64| [x * c30 - y * s30, x * s30 + y * c30];
        let outline = Loop::polygon(&[turn(0.0, 0.0), turn(100.0, 0.0), turn(100.0, 10.0), turn(0.0, 10.0)]);
        let c = case(Form::Prism { outline: outline.into(), height: 10.0 }, &[]);
        let along = |p: V| p[0] * c30 + p[1] * s30;
        let g = Grid::new(&Rays::new(&c.mesh), c.low, c.high, (c.volume / 700.0).cbrt_(), STEEL);
        assert!((g.volume / c.volume - 1.0).abs() < 2e-3, "{}", g.volume / c.volume);
        let bent = g
            .bend(&patches(&c, |p| along(p) < 1e-6, |_| [0.0; 3]), &patches(&c, |p| along(p) > 100.0 - 1e-6, |_| [0.0, 0.0, -1.0]), 1e-9)
            .unwrap();
        let i = 1e4 / 12.0;
        let want = 1e8 / (3.0 * 210e3 * i) + 1e4 / (5.0 / 6.0 * 210e3 / 2.6 * 100.0);
        let tip = turn(100.0, 5.0);
        let got = -bent.moved([tip[0], tip[1], 5.0]).unwrap()[2];
        assert!((got / want - 1.0).abs() < 0.015, "{got} {want}");
        let top = turn(50.0, 5.0);
        let s = bent.stress([top[0], top[1], 10.0]).unwrap();
        let along = s[0] * c30 * c30 + s[1] * s30 * s30 + 2.0 * s[3] * c30 * s30;
        assert!((along / (1e4 * 50.0 / 100.0 * 5.0 / i) - 1.0).abs() < 0.02, "{along}");
    }

    /// Lamé: a thick tube under pressure from inside.
    #[test]
    fn a_tube_under_pressure() {
        let (a, b, p) = (10.0f64, 20.0f64, 30.0);
        let outline = Outline { outer: Loop::circle([0.0; 2], b), holes: vec![Loop::circle([0.0; 2], a)] };
        let c = case(Form::Prism { outline, height: 10.0 }, &[]);
        let g = Grid::new(&Rays::new(&c.mesh), c.low, c.high, (c.volume / 2400.0).cbrt_(), STEEL);
        let inner = patches(&c, |q| q[0].hypot_(q[1]) < a + 0.1, |q| [p * q[0] / a, p * q[1] / a, 0.0]);
        // Held softly at three lines' worth of the outside it would not be free to widen: a few points of the bottom do.
        let hold = patches(&c, |q| q[2] < 1e-6 && (q[0] - 15.0).hypot_(q[1]) < 1.5, |_| [0.0; 3]);
        let bent = g.bend(&hold, &inner, 1e-9).unwrap();
        for angle in [2.0f64, 2.6, 3.5, 4.2] {
            let (s, co) = angle.sin_cos_();
            let at = |r: f64| bent.stress([r * co, r * s, 5.0]).unwrap();
            let hoop = |t: [f64; 6]| t[0] * s * s + t[1] * co * co - 2.0 * t[3] * s * co;
            let k = p * a * a / (b * b - a * a);
            let (inside, outside) = (hoop(at(a)), hoop(at(b)));
            assert!((inside / (k * (1.0 + b * b / (a * a))) - 1.0).abs() < 0.04, "{angle}: {inside}");
            assert!((outside / (2.0 * k) - 1.0).abs() < 0.04, "{angle}: {outside}");
        }
    }

    #[test]
    fn what_nothing_holds_is_not_answered() {
        let c = case(Form::Box { low: [0.0; 3], high: [20.0, 10.0, 10.0] }, &[]);
        let g = Grid::new(&Rays::new(&c.mesh), c.low, c.high, (c.volume / 50.0).cbrt_(), STEEL);
        assert!(g.bend(&[], &patches(&c, |p| p[0] > 20.0 - 1e-6, |_| [1.0, 0.0, 0.0]), 1e-9).is_none());
    }
}
