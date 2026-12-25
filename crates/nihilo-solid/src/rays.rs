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
            let size = sub(high, low);
            let axis = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
            let middle = |t: &usize| self.triangles[*t].iter().map(|p| p[axis]).sum::<f64>();
            let compare = |a: &usize, b: &usize| middle(a).total_cmp(&middle(b)).then(a.cmp(b));
            let half = range.start + range.len() / 2;
            if range.len() > 8 {
                // Which come first is enough: their own halves sort them.
                self.order[range.clone()].select_nth_unstable_by(half - range.start, compare);
            } else {
                self.order[range.clone()].sort_unstable_by(compare);
            }
            let halves = [self.node(range.start..half), self.node(half..range.end)];
            self.nodes[me].next = Ok(halves);
        }
        me
    }

    /// At least as far as the farthest point from here.
    pub fn reach(&self, from: V) -> f64 {
        self.nodes.first().map_or(0.0, |all| (0..3).map(|i| (from[i] - all.low[i]).abs().max((all.high[i] - from[i]).abs())).sum())
    }

    /// How far it goes until it meets a triangle, and which.
    pub fn first(&self, from: V, way: V) -> Option<(f64, usize)> {
        let mut best: Option<(f64, usize)> = None;
        let mut todo = vec![0];
        while let Some(n) = todo.pop() {
            let node = &self.nodes[n];
            let (mut enter, mut leave) = (0.0, best.map_or(f64::INFINITY, |b| b.0));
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
            // A flat box may be missed by a rounding error.
            if enter > leave + 1e-9 {
                continue;
            }
            match &node.next {
                Ok(halves) => todo.extend(halves),
                Err(range) => {
                    for t in &self.order[range.clone()] {
                        if let Some(d) = hit(&self.triangles[*t], from, way)
                            && best.is_none_or(|b| d < b.0)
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
