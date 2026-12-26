//! Many lines the same way through many triangles: seen along that way, each line has to do with a few of them only.

use crate::rays::{Rays, V};

/// With fewer triangles a line finds its own as fast by their boxes.
const LEAST: usize = 500;
/// If a cell would hold more on average, the triangles are long and lie across: then their boxes sort them better.
const CROWDED: usize = 24;
/// Farther than any rounding of a place.
const EDGE_MM: f64 = 1e-6;

/// A grid across the way of the lines. Each of its cells knows the triangles above it.
pub(crate) struct Columns {
    low: [f64; 2],
    cell: f64,
    wide: [usize; 2],
    /// Of each cell the first of `items`, and the end.
    begin: Vec<u32>,
    items: Vec<u32>,
}

impl Columns {
    /// `seen` says where a point is seen by somebody who looks along the lines. None if it would not be faster.
    pub fn new(rays: &Rays, seen: impl Fn(V) -> [f64; 2]) -> Option<Columns> {
        if rays.triangles.len() < LEAST {
            return None;
        }
        let ends = |t: &[V; 3]| {
            let p = t.map(&seen);
            let of = |k: usize, f: fn(f64, f64) -> f64| f(f(p[0][k], p[1][k]), p[2][k]);
            ([0, 1].map(|k| of(k, f64::min) - EDGE_MM), [0, 1].map(|k| of(k, f64::max) + EDGE_MM))
        };
        let boxes: Vec<([f64; 2], [f64; 2])> = rays.triangles.iter().map(ends).collect();
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for (l, h) in &boxes {
            low = [low[0].min(l[0]), low[1].min(l[1])];
            high = [high[0].max(h[0]), high[1].max(h[1])];
        }
        let size = [high[0] - low[0], high[1] - low[1]];
        let cell = (size[0] * size[1] / boxes.len() as f64).sqrt().max(size[0].max(size[1]) / 4096.0);
        if !cell.is_finite() || cell <= 0.0 {
            return None;
        }
        let wide = size.map(|s| (s / cell) as usize + 1);
        let mut out = Columns { low, cell, wide, begin: vec![0; wide[0] * wide[1] + 1], items: Vec::new() };
        let cells = |(l, h): &([f64; 2], [f64; 2])| [0, 1].map(|k| (out.index(k, l[k]), out.index(k, h[k])));
        let ranges: Vec<[(usize, usize); 2]> = boxes.iter().map(cells).collect();
        let all: usize = ranges.iter().map(|[a, b]| (a.1 - a.0 + 1) * (b.1 - b.0 + 1)).sum();
        if all > CROWDED * wide[0] * wide[1] {
            return None;
        }
        // First how many each cell has, then who they are, in the order of the triangles.
        for [a, b] in &ranges {
            for i in a.0..=a.1 {
                for j in b.0..=b.1 {
                    out.begin[i * wide[1] + j + 1] += 1;
                }
            }
        }
        for c in 1..out.begin.len() {
            out.begin[c] += out.begin[c - 1];
        }
        let mut next = out.begin.clone();
        out.items = vec![0; all];
        for (t, [a, b]) in ranges.iter().enumerate() {
            for i in a.0..=a.1 {
                for j in b.0..=b.1 {
                    let at = &mut next[i * wide[1] + j];
                    out.items[*at as usize] = t as u32;
                    *at += 1;
                }
            }
        }
        Some(out)
    }

    fn index(&self, k: usize, at: f64) -> usize {
        (((at - self.low[k]) / self.cell).max(0.0) as usize).min(self.wide[k] - 1)
    }

    /// The triangles that a line can meet which is seen as this point.
    pub fn at(&self, seen: [f64; 2]) -> &[u32] {
        if (0..2).any(|k| seen[k] < self.low[k] || seen[k] > self.low[k] + self.cell * self.wide[k] as f64) {
            return &[];
        }
        let c = self.index(0, seen[0]) * self.wide[1] + self.index(1, seen[1]);
        &self.items[self.begin[c] as usize..self.begin[c + 1] as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mesh;
    use crate::rays::unit;
    use nihilo_ir::math::Exact as _;

    /// A ball of many triangles, and beside it a box of twelve.
    fn thing() -> Rays {
        let (rows, columns) = (40u32, 60u32);
        let mut all = Mesh::block([12.0, -3.0, -4.0], [30.0, 3.0, 4.0]);
        let first = all.corners.len() as u32;
        for i in 0..=rows {
            for j in 0..columns {
                let (s, c) = (std::f64::consts::PI * f64::from(i) / f64::from(rows)).sin_cos_();
                let (t, u) = (std::f64::consts::TAU * f64::from(j) / f64::from(columns)).sin_cos_();
                all.corners.push(if i % rows == 0 { [0.0, 0.0, 10.0 * c.signum()] } else { [10.0 * s * u, 10.0 * s * t, 10.0 * c] });
            }
        }
        let id = |i: u32, j: u32| first + i * columns + j % columns;
        for i in 0..rows {
            for j in 0..columns {
                all.triangles.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
                all.triangles.push([id(i, j), id(i + 1, j + 1), id(i, j + 1)]);
            }
        }
        Rays::new(&all)
    }

    #[test]
    fn a_line_finds_what_it_finds_among_all() {
        let rays = thing();
        let mut inside = 0;
        for way in [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], unit([0.3, -0.5, 0.8])] {
            let across = unit(crate::rays::cross(way, if way[0] == 1.0 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }));
            let other = crate::rays::cross(way, across);
            let seen = |p: V| [crate::rays::dot(p, across), crate::rays::dot(p, other)];
            let columns = Columns::new(&rays, seen).expect("so many triangles are sorted");
            for i in 0..90 {
                for j in 0..90 {
                    let (a, b) = (f64::from(i) * 0.71 - 32.03, f64::from(j) * 0.71 - 32.03);
                    let from = [0, 1, 2].map(|k| across[k] * a + other[k] * b - 60.0 * way[k]);
                    let (one, two) = (rays.through(from, way), rays.through_some(columns.at(seen(from)), from, way));
                    assert_eq!(one, two, "{way:?} {a} {b}");
                    inside += one.len();
                }
            }
        }
        assert!(inside > 1500, "{inside}");
    }

    /// The sides of a long rod lie across the whole grid.
    #[test]
    fn long_triangles_are_left_to_their_boxes() {
        assert!(Columns::new(&Rays::new(&Mesh::rod(30.0, 300.0, 1e-5)), |p| [p[0] + p[2], p[2] - p[0]]).is_none());
    }
}
