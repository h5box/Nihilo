//! Fewer triangles for a picture, without a hole in what was closed: edges are drawn together to one corner, those first that change the
//! surface least. After M. Garland and P. Heckbert, "Surface Simplification Using Quadric Error Metrics", SIGGRAPH 1997.

use crate::space::*;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

/// The sum of the squares of the distances from some planes, as the ten numbers of a symmetric matrix.
#[derive(Clone, Copy, Default)]
struct Planes([f64; 10]);

impl Planes {
    fn of(n: V3, d: f64) -> Planes {
        let [a, b, c] = n;
        Planes([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d])
    }

    fn and(self, o: Planes) -> Planes {
        Planes(std::array::from_fn(|i| self.0[i] + o.0[i]))
    }

    fn at(&self, [x, y, z]: V3) -> f64 {
        let q = &self.0;
        let sum = q[0] * x * x + q[4] * y * y + q[7] * z * z + q[9];
        // Rounding may leave a little less than nothing.
        (sum + 2.0 * (q[1] * x * y + q[2] * x * z + q[5] * y * z + q[3] * x + q[6] * y + q[8] * z)).max(0.0)
    }

    /// The point nearest to all of them; none where they meet in a line or not at all.
    fn nearest(&self) -> Option<V3> {
        let q = &self.0;
        let rows = [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]];
        let det = dot(rows[0], cross(rows[1], rows[2]));
        let size = q[0] + q[4] + q[7];
        if det.abs() <= 1e-3 * size * size * size {
            return None;
        }
        // The matrix is symmetric, so its rows are its columns.
        let right = [-q[3], -q[6], -q[8]];
        let of = |a, b, c| dot(a, cross(b, c)) / det;
        Some([of(right, rows[1], rows[2]), of(rows[0], right, rows[2]), of(rows[0], rows[1], right)])
    }
}

/// An edge that could become one corner.
struct Edge {
    cost: f64,
    ends: [u32; 2],
    /// How often each end had been changed when this was worked out.
    seen: [u32; 2],
    to: V3,
}

impl PartialEq for Edge {
    fn eq(&self, o: &Edge) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Edge {}
impl PartialOrd for Edge {
    fn partial_cmp(&self, o: &Edge) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
/// The greatest is the cheapest, and among equals that with the lowest numbers: the same mesh always becomes the same.
impl Ord for Edge {
    fn cmp(&self, o: &Edge) -> Ordering {
        o.cost.total_cmp(&self.cost).then_with(|| o.ends.cmp(&self.ends))
    }
}

struct Net {
    at: Vec<V3>,
    faces: Vec<[u32; 3]>,
    alive: Vec<bool>,
    /// The faces around each corner.
    around: Vec<Vec<u32>>,
    planes: Vec<Planes>,
    changed: Vec<u32>,
    /// Which corner it has become, for those that are gone.
    now: Vec<u32>,
    /// It lies on the rim of a surface that is open, and stays where it is.
    rim: Vec<bool>,
}

fn normal(f: [V3; 3]) -> V3 {
    cross(sub(f[1], f[0]), sub(f[2], f[0]))
}

impl Net {
    fn neighbours(&self, v: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self.around[v as usize].iter().flat_map(|&f| self.faces[f as usize]).filter(|&x| x != v).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn edge(&self, a: u32, b: u32) -> Edge {
        let ends = [a.min(b), a.max(b)];
        let [p, q] = ends.map(|v| self.at[v as usize]);
        let all = self.planes[a as usize].and(self.planes[b as usize]);
        let (long, middle) = (sub(q, p), scale(add(p, q), 0.5));
        let near = |c: &V3| {
            let off = sub(*c, middle);
            dot(off, off) <= dot(long, long)
        };
        let (free, both) = match ends.map(|v| self.rim[v as usize]) {
            [false, false] => (all.nearest().filter(near).into_iter().chain([middle]).collect(), vec![p, q]),
            [on, other] => (Vec::new(), [(on, p), (other, q)].into_iter().filter(|_| on != other).filter(|x| x.0).map(|x| x.1).collect()),
        };
        let best = free.into_iter().chain(both).map(|c| (all.at(c), c));
        let (cost, to) = best.reduce(|m, x| if x.0 < m.0 { x } else { m }).unwrap_or((f64::INFINITY, middle));
        Edge { cost, ends, seen: ends.map(|v| self.changed[v as usize]), to }
    }

    /// Whether the surface stays what it is when the edge becomes a corner: closed where it was closed, and no face turned over.
    fn may(&self, e: &Edge) -> bool {
        let [a, b] = e.ends;
        let on = |v: u32| &self.around[v as usize];
        let both: Vec<u32> = on(a).iter().copied().filter(|f| on(b).contains(f)).collect();
        let (na, nb) = (self.neighbours(a), self.neighbours(b));
        let shared = na.iter().filter(|x| nb.binary_search(x).is_ok()).count();
        // The two faces at the edge, and nobody else is a neighbour of both ends.
        if !e.cost.is_finite() || both.len() != 2 || shared != 2 {
            return false;
        }
        [a, b].iter().all(|&v| {
            on(v).iter().filter(|f| !both.contains(f)).all(|&f| {
                let was = self.faces[f as usize].map(|x| self.at[x as usize]);
                let is = self.faces[f as usize].map(|x| if x == v { e.to } else { self.at[x as usize] });
                let (n, m) = (normal(was), normal(is));
                dot(n, m) > 0.2 * (dot(n, n) * dot(m, m)).sqrt()
            })
        })
    }

    /// Returns how many faces are gone.
    fn draw(&mut self, e: &Edge) -> usize {
        let [a, b] = e.ends;
        self.at[a as usize] = e.to;
        self.planes[a as usize] = self.planes[a as usize].and(self.planes[b as usize]);
        self.changed[a as usize] += 1;
        self.changed[b as usize] += 1;
        self.now[b as usize] = a;
        let mut gone = 0;
        for f in std::mem::take(&mut self.around[b as usize]) {
            if self.faces[f as usize].contains(&a) {
                self.alive[f as usize] = false;
                gone += 1;
                for v in self.faces[f as usize] {
                    self.around[v as usize].retain(|x| *x != f);
                }
            } else {
                for v in &mut self.faces[f as usize] {
                    if *v == b {
                        *v = a;
                    }
                }
                self.around[a as usize].push(f);
            }
        }
        gone
    }
}

/// How far a point is from a triangle.
fn away(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = normal([a, b, c]);
    let sides = [(a, b), (b, c), (c, a)];
    if dot(n, n) > 0.0 && sides.iter().all(|&(u, v)| dot(cross(sub(v, u), sub(p, u)), n) >= 0.0) {
        return (dot(sub(p, a), n) / norm(n)).abs();
    }
    let side = |(u, v): (V3, V3)| {
        let way = sub(v, u);
        let long = dot(way, way);
        let share = if long > 0.0 { (dot(sub(p, u), way) / long).clamp(0.0, 1.0) } else { 0.0 };
        norm(sub(p, add(u, scale(way, share))))
    };
    sides.into_iter().map(side).fold(f64::INFINITY, f64::min)
}

/// `corners` with `most` triangles, if that can be done. Corners that are nearer to each other than `step` are one. Says how far a corner of the
/// surface is from the new one at the most.
pub fn thin(corners: &[V3], triangles: &[[u32; 3]], most: usize, step: f64) -> (Vec<V3>, Vec<[u32; 3]>, f64) {
    let mut known: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    let mut at: Vec<V3> = Vec::new();
    let one: Vec<u32> = corners
        .iter()
        .map(|c| {
            *known.entry(c.map(|v| (v / step).round() as i64)).or_insert_with(|| {
                at.push(*c);
                at.len() as u32 - 1
            })
        })
        .collect();
    let faces: Vec<[u32; 3]> =
        triangles.iter().map(|t| t.map(|v| one[v as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
    let count = at.len();
    let mut net = Net {
        at,
        alive: vec![true; faces.len()],
        faces,
        around: vec![Vec::new(); count],
        planes: vec![Planes::default(); count],
        changed: vec![0; count],
        now: (0..count as u32).collect(),
        rim: vec![false; count],
    };
    for (i, f) in net.faces.clone().into_iter().enumerate() {
        let n = normal(f.map(|v| net.at[v as usize]));
        let long = dot(n, n).sqrt();
        let plane = if long > 0.0 {
            let n = n.map(|v| v / long);
            Planes::of(n, -dot(n, net.at[f[0] as usize]))
        } else {
            Planes::default()
        };
        for v in f {
            net.around[v as usize].push(i as u32);
            net.planes[v as usize] = net.planes[v as usize].and(plane);
        }
    }
    let mut sides: BTreeMap<[u32; 2], usize> = BTreeMap::new();
    for f in &net.faces {
        for (a, b) in [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
            *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    for (ends, _) in sides.iter().filter(|(_, faces)| **faces != 2) {
        ends.iter().for_each(|&v| net.rim[v as usize] = true);
    }
    let mut left = net.faces.len();
    let mut open: BinaryHeap<Edge> = sides.keys().map(|&[a, b]| net.edge(a, b)).collect();
    let was = net.at.clone();
    while left > most {
        let Some(e) = open.pop() else { break };
        if e.ends.map(|v| net.changed[v as usize]) != e.seen || !net.may(&e) {
            continue;
        }
        left -= net.draw(&e);
        for n in net.neighbours(e.ends[0]) {
            open.push(net.edge(e.ends[0], n));
        }
    }
    let faces: Vec<[u32; 3]> = net.faces.iter().zip(&net.alive).filter(|(_, alive)| **alive).map(|(f, _)| *f).collect();
    let far = (0..count as u32).filter_map(|own| {
        let mut now = own;
        while net.now[now as usize] != now {
            now = net.now[now as usize];
        }
        // From there over the surface to where it is nearest.
        let about = |v: u32| {
            net.around[v as usize].iter().map(|&f| {
                let f = net.faces[f as usize];
                (away(was[own as usize], f.map(|v| net.at[v as usize])), f)
            })
        };
        let nearer = |a: (f64, [u32; 3]), b: (f64, [u32; 3])| if b.0 < a.0 { b } else { a };
        let mut best = about(now).reduce(nearer)?;
        loop {
            let next = best.1.into_iter().flat_map(about).fold(best, nearer);
            if next.0 >= best.0 {
                return Some(best.0);
            }
            best = next;
        }
    });
    let far = far.fold(0.0, f64::max);
    (net.at, faces, far)
}
