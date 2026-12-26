//! What a ray meets first among triangles.

use crate::Mesh;

pub(crate) type V = [f64; 3];

pub(crate) fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn scale(a: V, s: f64) -> V {
    a.map(|v| v * s)
}
pub(crate) fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub(crate) fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}
pub(crate) fn unit(a: V) -> V {
    let l = length(a);
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

/// A box around some triangles, cut in two again and again.
pub(crate) struct Node {
    pub low: V,
    pub high: V,
    /// The two halves, or a range of `order`.
    pub next: Result<[usize; 2], std::ops::Range<usize>>,
}

pub(crate) struct Rays {
    pub triangles: Vec<[V; 3]>,
    pub order: Vec<usize>,
    pub nodes: Vec<Node>,
}

type Ends = (V, V);
const EMPTY: Ends = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
/// Between so many places it is looked for the best one to cut.
const BINS: usize = 12;

fn both(a: Ends, b: Ends) -> Ends {
    ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i])))
}

/// Half of that of a box.
fn surface((low, high): Ends) -> f64 {
    let [x, y, z] = sub(high, low);
    x * y + y * z + z * x
}

impl Rays {
    pub fn new(mesh: &Mesh) -> Rays {
        let triangles: Vec<[V; 3]> = mesh.triangles.iter().map(|t| t.map(|i| mesh.corners[i as usize])).collect();
        let order = (0..triangles.len()).collect();
        let mut rays = Rays { triangles, order, nodes: Vec::new() };
        rays.node(0..rays.order.len());
        rays
    }

    fn node(&mut self, range: std::ops::Range<usize>) -> usize {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in self.order[range.clone()].iter().flat_map(|t| self.triangles[*t]) {
            low = [0, 1, 2].map(|i| low[i].min(p[i]));
            high = [0, 1, 2].map(|i| high[i].max(p[i]));
        }
        let me = self.nodes.len();
        self.nodes.push(Node { low, high, next: Err(range.clone()) });
        if range.len() > 4 {
            let half = self.cut(range.clone(), sub(high, low));
            let halves = [self.node(range.start..half), self.node(half..range.end)];
            self.nodes[me].next = Ok(halves);
        }
        me
    }

    /// Puts some triangles into two groups that lie apart as far as they can, so that a ray meets few of their boxes: where the
    /// surfaces of the two boxes, each as often as it holds triangles, are least. Says where in `order` the second begins.
    fn cut(&mut self, range: std::ops::Range<usize>, size: V) -> usize {
        let middle = |t: usize, axis: usize| self.triangles[t].iter().map(|p| p[axis]).sum::<f64>() / 3.0;
        let mut best: Option<(f64, usize, f64)> = None;
        for axis in 0..3 {
            let all = || self.order[range.clone()].iter().map(|t| middle(*t, axis));
            let (from, to) = all().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            if to - from <= 1e-9 * size[axis] {
                continue;
            }
            let mut bins = [(EMPTY, 0usize); BINS];
            for t in &self.order[range.clone()] {
                let bin = &mut bins[(((middle(*t, axis) - from) / (to - from) * BINS as f64) as usize).min(BINS - 1)];
                bin.0 = self.triangles[*t].iter().fold(bin.0, |b, p| both(b, (*p, *p)));
                bin.1 += 1;
            }
            let mut above = [(EMPTY, 0usize); BINS + 1];
            for i in (0..BINS).rev() {
                above[i] = (both(above[i + 1].0, bins[i].0), above[i + 1].1 + bins[i].1);
            }
            let mut below = (EMPTY, 0usize);
            for i in 1..BINS {
                below = (both(below.0, bins[i - 1].0), below.1 + bins[i - 1].1);
                if below.1 == 0 || above[i].1 == 0 {
                    continue;
                }
                let cost = surface(below.0) * below.1 as f64 + surface(above[i].0) * above[i].1 as f64;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, axis, from + (to - from) * i as f64 / BINS as f64));
                }
            }
        }
        // Where all lie at one place any half is as good as another.
        let Some((_, axis, at)) = best else { return range.start + range.len() / 2 };
        let (low, high): (Vec<usize>, Vec<usize>) = self.order[range.clone()].iter().partition(|t| middle(**t, axis) < at);
        if low.is_empty() || high.is_empty() {
            return range.start + range.len() / 2;
        }
        let half = range.start + low.len();
        self.order[range.start..half].copy_from_slice(&low);
        self.order[half..range.end].copy_from_slice(&high);
        half
    }

    /// At least as far as the farthest point from here.
    pub fn reach(&self, from: V) -> f64 {
        self.nodes.first().map_or(0.0, |all| (0..3).map(|i| (from[i] - all.low[i]).abs().max((all.high[i] - from[i]).abs())).sum())
    }

    /// Where a ray comes into a box, if it does and that is not beyond `most`. `over` is 1 / `way`.
    #[inline(always)]
    fn comes_in(node: &Node, from: V, way: V, over: V, most: f64) -> Option<f64> {
        let (mut enter, mut leave) = (0.0, most);
        for i in 0..3 {
            if way[i] == 0.0 {
                if from[i] < node.low[i] || from[i] > node.high[i] {
                    return None;
                }
                continue;
            }
            let (a, b) = ((node.low[i] - from[i]) * over[i], (node.high[i] - from[i]) * over[i]);
            enter = a.min(b).max(enter);
            leave = a.max(b).min(leave);
        }
        // A flat box may be missed by a rounding error.
        (enter <= leave + 1e-9).then_some(enter)
    }

    /// How far it goes until it meets a triangle, and which: of several at one place the first of the mesh.
    pub fn first(&self, from: V, way: V) -> Option<(f64, usize)> {
        let over = way.map(|w| 1.0 / w);
        let mut best: Option<(f64, usize)> = None;
        let most = |best: &Option<(f64, usize)>| best.map_or(f64::INFINITY, |b| b.0);
        // The nearer half first: what it meets there mostly leaves the other one out.
        let mut todo = Vec::with_capacity(64);
        todo.extend(Self::comes_in(self.nodes.first()?, from, way, over, f64::INFINITY).map(|enter| (0, enter)));
        while let Some((n, enter)) = todo.pop() {
            if enter > most(&best) + 1e-9 {
                continue;
            }
            match &self.nodes[n].next {
                Ok(halves) => {
                    let [a, b] = halves.map(|h| Some((h, Self::comes_in(&self.nodes[h], from, way, over, most(&best))?)));
                    let is_b_nearer = a.zip(b).is_some_and(|(a, b)| b.1 < a.1);
                    todo.extend(if is_b_nearer { [a, b] } else { [b, a] }.into_iter().flatten());
                }
                Err(range) => {
                    for t in &self.order[range.clone()] {
                        if let Some(d) = hit(&self.triangles[*t], from, way)
                            && best.is_none_or(|b| d < b.0 || d == b.0 && *t < b.1)
                        {
                            best = Some((d, *t));
                        }
                    }
                }
            }
        }
        best
    }

    /// Where the line along an axis through a point runs inside, from one coordinate to another.
    pub fn inside(&self, mut from: V, axis: usize) -> Vec<[f64; 2]> {
        // It begins below everything, or it would not see where it comes in.
        from[axis] = self.nodes.first().map_or(0.0, |all| all.low[axis] - 1.0);
        let mut way = [0.0; 3];
        way[axis] = 1.0;
        self.through(from, way).into_iter().map(|run| run.map(|d| from[axis] + d)).collect()
    }

    /// Where a ray that begins outside runs inside, as distances from its beginning in lengths of `way`.
    pub fn through(&self, from: V, way: V) -> Vec<[f64; 2]> {
        let mut hits: Vec<(f64, bool)> = Vec::new();
        let mut todo = vec![0];
        while let Some(n) = todo.pop() {
            let node = &self.nodes[n];
            let (mut enter, mut leave) = (0.0f64, f64::INFINITY);
            for i in 0..3 {
                if way[i] == 0.0 {
                    if from[i] < node.low[i] || from[i] > node.high[i] {
                        leave = -1.0;
                    }
                    continue;
                }
                let (a, b) = ((node.low[i] - from[i]) / way[i], (node.high[i] - from[i]) / way[i]);
                enter = a.min(b).max(enter);
                leave = a.max(b).min(leave);
            }
            if enter > leave + 1e-9 {
                continue;
            }
            match &node.next {
                Ok(halves) => todo.extend(halves),
                Err(range) => {
                    for t in &self.order[range.clone()] {
                        if let Some(d) = hit(&self.triangles[*t], from, way) {
                            hits.push((d, dot(self.normal(*t), way) < 0.0));
                        }
                    }
                }
            }
        }
        runs(hits)
    }

    /// The same if the line can meet only some of the triangles.
    pub fn through_some(&self, some: &[u32], from: V, way: V) -> Vec<[f64; 2]> {
        let one = |t: &u32| Some((hit(&self.triangles[*t as usize], from, way)?, dot(self.normal(*t as usize), way) < 0.0));
        runs(some.iter().filter_map(one).collect())
    }

    /// Of a triangle, outwards.
    pub fn normal(&self, triangle: usize) -> V {
        let [a, b, c] = self.triangles[triangle];
        unit(cross(sub(b, a), sub(c, a)))
    }
}

/// From where a line enters to where it leaves, by all places where it does, and whether it enters there.
fn runs(mut hits: Vec<(f64, bool)>) -> Vec<[f64; 2]> {
    // Of two at one place the order must not depend on how they were found.
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    // Through an edge a line meets two triangles, and enters or leaves only once.
    hits.dedup_by(|b, a| b.1 == a.1 && b.0 - a.0 < 1e-6);
    let mut out = Vec::new();
    let mut since = None;
    for (i, &(at, enters)) in hits.iter().enumerate() {
        // Where it leaves and enters at one place it goes on, or it only touches.
        if hits.get(i + 1).is_some_and(|next| next.0 == at) || (i > 0 && hits[i - 1].0 == at) {
            continue;
        }
        match (enters, since) {
            (true, None) => since = Some(at),
            (false, Some(low)) => {
                out.push([low, at]);
                since = None;
            }
            _ => {}
        }
    }
    out
}

/// Möller and Trumbore.
fn hit([a, b, c]: &[V; 3], from: V, way: V) -> Option<f64> {
    let (u, v) = (sub(*b, *a), sub(*c, *a));
    let p = cross(way, v);
    let det = dot(u, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = sub(from, *a);
    let x = dot(s, p) / det;
    let q = cross(s, u);
    let y = dot(way, q) / det;
    let d = dot(v, q) / det;
    (x >= -1e-9 && y >= -1e-9 && x + y <= 1.0 + 1e-9 && d > 0.0).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against all triangles, one after the other. Many rays run along edges and through corners, where several are met at once.
    #[test]
    fn the_first_is_the_first_of_all() {
        let mut mesh = Mesh::rod(5.0, 12.0, 0.01);
        for i in 0..4 {
            let more = Mesh::block([f64::from(i) * 2.0, -3.0, -4.0], [f64::from(i) * 2.0 + 1.0, 3.0, 15.0]);
            let first = mesh.corners.len() as u32;
            mesh.corners.extend(more.corners);
            mesh.triangles.extend(more.triangles.iter().map(|t| t.map(|c| c + first)));
        }
        let rays = Rays::new(&mesh);
        let mut met = 0;
        for i in 0..4000u32 {
            let part = |k: u32, n: u32| f64::from(i * k % n) - f64::from(n / 2);
            let from = [part(7, 31), part(11, 23), part(13, 37)];
            let way =
                unit([[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [part(3, 5), part(17, 7) + 0.5, part(5, 9)]][i as usize % 4]);
            let mut best: Option<(f64, usize)> = None;
            for (t, corners) in rays.triangles.iter().enumerate() {
                if let Some(d) = hit(corners, from, way).filter(|d| best.is_none_or(|b| *d < b.0)) {
                    best = Some((d, t));
                }
            }
            assert_eq!(rays.first(from, way), best, "{from:?} {way:?}");
            met += usize::from(best.is_some());
        }
        assert!((500..3500).contains(&met), "{met}");
    }
}
