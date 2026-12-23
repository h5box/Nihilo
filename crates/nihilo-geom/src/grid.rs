use crate::Rect;
use std::collections::HashMap;

/// Finds things that are close to each other.
#[derive(Clone, Debug)]
pub struct Grid {
    cell: f64,
    boxes: Vec<Rect>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

impl Grid {
    /// `cell` is best about as large as the things in it.
    pub fn new(cell: f64) -> Grid {
        Grid { cell, boxes: Vec::new(), cells: HashMap::new() }
    }

    fn cells(&self, r: &Rect) -> impl Iterator<Item = (i32, i32)> + use<> {
        let at = |v: f64| (v / self.cell).floor() as i32;
        let (x, y) = (at(r.min.0)..=at(r.max.0), at(r.min.1)..=at(r.max.1));
        x.flat_map(move |x| y.clone().map(move |y| (x, y)))
    }

    /// Adds a box and returns its number, counting from 0.
    pub fn insert(&mut self, r: Rect) -> usize {
        let id = self.boxes.len();
        for c in self.cells(&r) {
            self.cells.entry(c).or_default().push(id);
        }
        self.boxes.push(r);
        id
    }

    /// Numbers of the boxes that touch `r`, ascending.
    pub fn near(&self, r: &Rect) -> Vec<usize> {
        let mut found: Vec<usize> = self.cells(r).filter_map(|c| self.cells.get(&c)).flatten().copied().collect();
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
        let boxes: Vec<Rect> = (0..200).map(|_| some()).collect();
        let mut g = Grid::new(1.7);
        for b in &boxes {
            g.insert(*b);
        }
        for _ in 0..200 {
            let q = some();
            let all: Vec<usize> = (0..boxes.len()).filter(|i| boxes[*i].touches(&q)).collect();
            assert_eq!(g.near(&q), all);
        }
    }
}
