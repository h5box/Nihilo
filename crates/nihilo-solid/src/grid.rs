//! Cells in rows, columns and layers: which of them a mesh fills, and how far each is from the nearest that is filled.

use crate::Mesh;
use crate::making::spots;
use crate::rays::{Rays, V, sub};

/// Squared, from a cell to one that is filled if there is none.
pub(crate) const FAR: f32 = 1e12;

pub(crate) struct Grid {
    /// The middle of the first cell.
    pub low: V,
    pub cell: f64,
    pub count: [usize; 3],
}

impl Grid {
    /// Around a box and so much more at each side.
    pub fn around((low, high): (V, V), cell: f64, margin: f64) -> Grid {
        let count = sub(high, low).map(|s| ((s + 2.0 * margin) / cell).ceil() as usize + 1);
        Grid { low: low.map(|v| v - margin), cell, count }
    }

    pub fn len(&self) -> usize {
        self.count.iter().product()
    }

    pub fn index(&self, [x, y, z]: [usize; 3]) -> usize {
        (x * self.count[1] + y) * self.count[2] + z
    }

    pub fn place(&self, i: usize) -> [usize; 3] {
        let [_, y, z] = self.count;
        [i / z / y, i / z % y, i % z]
    }

    /// The cell of a point, or the last one on its side of the grid.
    pub fn nearest(&self, p: V) -> usize {
        self.index([0, 1, 2].map(|i| (((p[i] - self.low[i]) / self.cell).round().max(0.0) as usize).min(self.count[i] - 1)))
    }

    pub fn middle(&self, i: usize) -> V {
        let at = self.place(i);
        [0, 1, 2].map(|k| self.low[k] + at[k] as f64 * self.cell)
    }

    /// Marks the cells of a mesh, its surface and what is inside of it.
    pub fn fill(&self, mesh: &Mesh, cells: &mut [f32]) {
        let owners = vec![(0, 0); mesh.triangles.len()];
        let mut mark = |p: V| {
            let at = [0, 1, 2].map(|i| ((p[i] - self.low[i]) / self.cell).round().max(0.0) as usize);
            if (0..3).all(|i| at[i] < self.count[i]) {
                cells[self.index(at)] = 0.0;
            }
        };
        mesh.triangles.iter().flatten().for_each(|i| mark(mesh.corners[*i as usize]));
        spots(mesh, &owners, 0.5 * self.cell).iter().for_each(|s| mark(s.at));
        if mesh.triangles.is_empty() {
            return;
        }
        let rays = Rays::new(mesh);
        let (low, high) = crate::drawn::ends(mesh);
        // Only where the mesh is.
        let [xs, ys] = [0, 1].map(|i| {
            let [a, b] = [low[i], high[i]].map(|v| ((v - self.low[i]) / self.cell).max(0.0));
            a.floor() as usize..(b.ceil() as usize + 1).min(self.count[i])
        });
        for x in xs {
            for y in ys.clone() {
                // Beside the middle of the cell, where edges of triangles are likely to be.
                let from = [self.low[0] + (x as f64 + 0.0141) * self.cell, self.low[1] + (y as f64 + 0.0173) * self.cell, 0.0];
                for run in rays.inside(from, 2) {
                    let [a, b] = run.map(|z| (z - self.low[2]) / self.cell);
                    for z in a.ceil().max(0.0) as usize..=(b.floor().max(0.0) as usize).min(self.count[2] - 1) {
                        cells[self.index([x, y, z])] = 0.0;
                    }
                }
            }
        }
    }

    /// From cells that are 0 to the distance of every cell from the nearest of them, squared, after Felzenszwalb and Huttenlocher,
    /// "Distance Transforms of Sampled Functions" (2012): one axis after the other, each line by itself.
    pub fn away(&self, cells: &mut [f32]) {
        let [x, y, z] = self.count;
        for (count, step) in [(z, 1), (y, z), (x, y * z)] {
            let mut line = vec![0.0f32; count];
            let (mut low, mut from) = (vec![0usize; count], vec![0.0f64; count + 1]);
            for first in (0..cells.len()).filter(|i| i / step % count == 0) {
                for (i, v) in line.iter_mut().enumerate() {
                    *v = cells[first + i * step];
                }
                if line.iter().all(|v| *v >= FAR) {
                    continue;
                }
                // The parabolas that are lowest somewhere, and from where.
                let mut last = None::<usize>;
                for q in (0..count).filter(|q| line[*q] < FAR) {
                    let height = |i: usize| f64::from(line[i]) + (i * i) as f64;
                    let mut start = f64::NEG_INFINITY;
                    while let Some(k) = last {
                        start = (height(q) - height(low[k])) / (2.0 * (q - low[k]) as f64);
                        if start > from[k] {
                            break;
                        }
                        start = f64::NEG_INFINITY;
                        last = k.checked_sub(1);
                    }
                    let k = last.map_or(0, |k| k + 1);
                    (low[k], from[k]) = (q, start);
                    last = Some(k);
                }
                let Some(last) = last else { continue };
                let mut k = 0;
                for q in 0..count {
                    while k < last && from[k + 1] < q as f64 {
                        k += 1;
                    }
                    let away = q as f64 - low[k] as f64;
                    cells[first + q * step] = (away * away + f64::from(line[low[k]])) as f32;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::math::Exact as _;

    #[test]
    fn the_way_of_a_line_is_found_like_by_trying_all() {
        let c = Grid { low: [0.0; 3], cell: 1.0, count: [7, 9, 11] };
        let marks: Vec<usize> = (0..693).filter(|i| i * 7919 % 97 == 3).collect();
        let mut cells = vec![FAR; 693];
        marks.iter().for_each(|i| cells[*i] = 0.0);
        c.away(&mut cells);
        for (i, v) in cells.iter().enumerate() {
            let near = marks.iter().map(|m| {
                let (a, b) = (c.place(i), c.place(*m));
                (0..3).map(|k| (a[k] as f64 - b[k] as f64).powi_(2)).sum::<f64>()
            });
            assert_eq!(f64::from(*v), near.fold(f64::INFINITY, f64::min));
        }
    }
}
