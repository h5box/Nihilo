use crate::Rect;
use std::collections::HashMap;

/// What covers more cells than this is looked at each time instead. One line to a
/// point far away would fill the memory with cells.
const MOST_CELLS: i64 = 100_000;

/// Finds things that are close to each other.
#[derive(Clone, Debug)]
pub struct Grid {
    cell: f64,
    boxes: Vec<Rect>,
    cells: HashMap<(i32, i32), Vec<usize>>,
    large: Vec<usize>,
}

impl Grid {
    /// `cell` is best about as large as the things in it.
    pub fn new(cell: f64) -> Grid {
        Grid { cell, boxes: Vec::new(), cells: HashMap::new(), large: Vec::new() }
    }

    /// The cells under a box, unless there are more than `most`.
    fn cells(&self, r: &Rect, most: i64) -> Option<impl Iterator<Item = (i32, i32)> + use<>> {
        let at = |v: f64| (v / self.cell).floor() as i32;
        let (x, y) = (at(r.min.0)..=at(r.max.0), at(r.min.1)..=at(r.max.1));
        let steps = |from: i32, to: i32| i64::from(to) - i64::from(from) + 1;
        let few = steps(*x.start(), *x.end()).saturating_mul(steps(*y.start(), *y.end())) <= most;
        few.then(|| x.flat_map(move |x| y.clone().map(move |y| (x, y))))
    }

    /// Adds a box and returns its number, counting from 0.
    pub fn insert(&mut self, r: Rect) -> usize {
        let id = self.boxes.len();
        match self.cells(&r, MOST_CELLS) {
            Some(cells) => cells.for_each(|c| self.cells.entry(c).or_default().push(id)),
            None => self.large.push(id),
        }
        self.boxes.push(r);
        id
    }

    /// Numbers of the boxes that touch `r`, ascending.
    pub fn near(&self, r: &Rect) -> Vec<usize> {
        // To go through all boxes is quicker than to go through more cells than there are boxes.
        let most = MOST_CELLS.min(self.boxes.len() as i64);
        let mut found: Vec<usize> = match self.cells(r, most) {
            Some(cells) => cells.filter_map(|c| self.cells.get(&c)).flatten().chain(&self.large).copied().collect(),
            None => (0..self.boxes.len()).collect(),
        };
        found.sort_unstable();
        found.dedup();
        found.retain(|i| self.boxes[*i].touches(r));
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    #[test]
    fn finds_what_a_full_search_finds() {
        let mut r = Random::new(3);
        let mut some = || {
            let min = (r.within(-20.0, 20.0), r.within(-20.0, 20.0));
            Rect { min, max: (min.0 + r.within(0.0, 5.0), min.1 + r.within(0.0, 5.0)) }
        };
        let mut boxes: Vec<Rect> = (0..200).map(|_| some()).collect();
        boxes[7].max = (1e6, 1e6);
        boxes[8].min.1 = -1e12;
        let mut g = Grid::new(1.7);
        for b in &boxes {
            g.insert(*b);
        }
        for i in 0..200 {
            // Over more cells than there are boxes as well.
            let q = some().grown(if i % 2 == 0 { 0.0 } else { 30.0 });
            let all: Vec<usize> = (0..boxes.len()).filter(|i| boxes[*i].touches(&q)).collect();
            assert_eq!(g.near(&q), all);
        }
    }
}
