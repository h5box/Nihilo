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

    /// The same, with the middles of all cells at whole multiples of `cell`: then cells of one grid are cells of every other. Also
    /// says which multiple the first one is.
    pub fn on_lattice((low, high): (V, V), cell: f64, margin: f64) -> (Grid, [i64; 3]) {
        let first = low.map(|v| ((v - margin) / cell).floor() as i64);
        let last = high.map(|v| ((v + margin) / cell).ceil() as i64);
        let count = [0, 1, 2].map(|i| (last[i] - first[i]) as usize + 1);
        (Grid { low: first.map(|v| v as f64 * cell), cell, count }, first)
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
    /// What is `most` or more may come out as more than it is.
    pub fn away(&self, cells: &mut [f32], most: f32) {
        let [x, y, z] = self.count;
        cells.chunks_mut(z).for_each(steps);
        for (count, step) in [(y, z), (x, y * z)] {
            let mut lines = vec![0.0f32; count * AT_ONCE];
            let mut hull = Hull::new(count, most);
            for block in cells.chunks_mut(count * step) {
                for first in (0..step).step_by(AT_ONCE) {
                    let some = AT_ONCE.min(step - first);
                    for q in 0..count {
                        let row = &block[first + q * step..][..some];
                        row.iter().enumerate().for_each(|(l, v)| lines[l * count + q] = *v);
                    }
                    lines.chunks_mut(count).take(some).for_each(|line| hull.away(line));
                    for q in 0..count {
                        let row = &mut block[first + q * step..][..some];
                        row.iter_mut().enumerate().for_each(|(l, v)| *v = lines[l * count + q]);
                    }
                }
            }
        }
    }
}

/// So many lines beside each other are copied out together: they lie in the same pieces of the memory.
const AT_ONCE: usize = 16;

/// The first axis: from each cell of a line to the nearest that is 0, where all others are far.
fn steps(line: &mut [f32]) {
    let mut near = None::<usize>;
    for (i, v) in line.iter_mut().enumerate() {
        near = if *v == 0.0 { Some(i) } else { near };
        *v = near.map_or(*v, |n| ((i - n) * (i - n)) as f32);
    }
    near = None;
    for (i, v) in line.iter_mut().enumerate().rev() {
        near = if *v == 0.0 { Some(i) } else { near };
        *v = near.map_or(*v, |n| v.min(((n - i) * (n - i)) as f32));
    }
}

/// The parabolas over a line that are lowest somewhere, and from where.
struct Hull {
    most: f32,
    /// Of twice so many cells, 1 / that.
    over: Vec<f64>,
    low: Vec<usize>,
    from: Vec<f64>,
    heights: Vec<f64>,
}

impl Hull {
    fn new(count: usize, most: f32) -> Hull {
        let over = (0..count).map(|i| 0.5 / i as f64).collect();
        Hull { most, over, low: vec![0; count], from: vec![0.0; count + 1], heights: vec![0.0; count] }
    }

    fn away(&mut self, line: &mut [f32]) {
        let Hull { most, over, low, from, heights } = self;
        // So many are on the hull. All heights are whole numbers, and where two meet at a whole place it does not matter which one
        // is taken: so rounding changes nothing.
        let mut n = 0;
        for (q, v) in line.iter().enumerate().filter(|(_, v)| **v < *most) {
            let height = f64::from(*v);
            let mut start = f64::NEG_INFINITY;
            while n > 0 {
                let k = low[n - 1];
                start = 0.5 * (q + k) as f64 + (height - heights[n - 1]) * over[q - k];
                if start > from[n - 1] {
                    break;
                }
                start = f64::NEG_INFINITY;
                n -= 1;
            }
            (low[n], from[n], heights[n]) = (q, start, height);
            n += 1;
        }
        if n == 0 {
            line.fill(FAR);
            return;
        }
        from[n] = f64::INFINITY;
        let mut q = 0;
        for k in 0..n {
            while q < line.len() && q as f64 <= from[k + 1] {
                let away = q as f64 - low[k] as f64;
                line[q] = (away * away + heights[k]) as f32;
                q += 1;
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
        let mut near = cells.clone();
        c.away(&mut cells, FAR);
        for (i, v) in cells.iter().enumerate() {
            let near = marks.iter().map(|m| {
                let (a, b) = (c.place(i), c.place(*m));
                (0..3).map(|k| (a[k] as f64 - b[k] as f64).powi_(2)).sum::<f64>()
            });
            assert_eq!(f64::from(*v), near.fold(f64::INFINITY, f64::min));
        }
        // Less than all is as right up to where it goes.
        c.away(&mut near, 5.0);
        assert!(cells.iter().zip(&near).all(|(all, some)| if *all < 5.0 { all == some } else { *some >= 5.0 }));
        assert!(cells.iter().any(|v| *v > 5.0) && cells.contains(&5.0));
    }
}
