//! Who stands near whom. Of hundreds of items only a few matter to one that moves, and
//! a step must not look at all of them to find out.

use super::room::Block;

/// Numbers below some count, one bit each.
#[derive(Clone, Default)]
pub struct Set(Vec<u64>);

impl Set {
    pub fn new(count: usize) -> Set {
        Set(vec![0; count.div_ceil(64)])
    }

    pub fn put(&mut self, k: usize, there: bool) {
        let bit = 1 << (k % 64);
        if there { self.0[k / 64] |= bit } else { self.0[k / 64] &= !bit }
    }

    pub fn clear(&mut self) {
        self.0.fill(0);
    }

    pub fn copy(&mut self, from: &Set) {
        self.0.copy_from_slice(&from.0);
    }

    pub fn add(&mut self, other: &Set) {
        self.0.iter_mut().zip(&other.0).for_each(|(a, b)| *a |= b);
    }

    /// In ascending order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(w, bits)| {
            let mut bits = *bits;
            std::iter::from_fn(move || {
                let next = (bits != 0).then(|| 64 * w + bits.trailing_zeros() as usize);
                bits &= bits.wrapping_sub(1);
                next
            })
        })
    }
}

/// The board in squares, and what reaches into each. What is outside of the board counts
/// to the squares at its edge.
pub struct Grid {
    per_mm: f64,
    columns: usize,
    rows: usize,
    squares: Vec<Set>,
}

impl Grid {
    /// For so many things on a board of this size.
    pub fn new(count: usize, width: f64, height: f64) -> Grid {
        /// About as large as a small part with its letters, millimetres.
        const SQUARE_MM: f64 = 4.0;
        /// Along the longer side.
        const MOST: f64 = 32.0;
        let side = SQUARE_MM.max(width.max(height) / MOST);
        let squares = |v: f64| (v / side).ceil().max(1.0) as usize;
        let (columns, rows) = (squares(width), squares(height));
        Grid { per_mm: 1.0 / side, columns, rows, squares: vec![Set::new(count); columns * rows] }
    }

    /// Whatever overlaps `area` shares a square with it.
    fn over(&self, area: &Block) -> impl Iterator<Item = usize> + use<> {
        let square = |v: f64, count: usize| ((v * self.per_mm).max(0.0) as usize).min(count - 1);
        let (left, right) = (square(area.x0, self.columns), square(area.x1, self.columns));
        let (below, above, columns) = (square(area.y0, self.rows), square(area.y1, self.rows), self.columns);
        (below..=above).flat_map(move |y| (left..=right).map(move |x| y * columns + x))
    }

    pub fn put(&mut self, k: usize, area: &Block, there: bool) {
        for s in self.over(area) {
            self.squares[s].put(k, there);
        }
    }

    /// Adds everything that comes closer to `area` than `reach`, and some more.
    pub fn gather(&self, area: &Block, reach: f64, into: &mut Set) {
        /// More than the rounding of a coordinate.
        const LITTLE: f64 = 1e-6;
        let r = reach + LITTLE;
        for s in self.over(&Block { x0: area.x0 - r, y0: area.y0 - r, x1: area.x1 + r, y1: area.y1 + r, round: 0.0 }) {
            into.add(&self.squares[s]);
        }
    }
}
