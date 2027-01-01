//! The shortest tree between the ends of a net. Among ways of the same length the numbers of
//! their ends decide, so there is one such tree only, however it is found.

use std::cmp::Ordering;

/// A way between two ends, the smaller number first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub length: f64,
    /// Which one of the tree before it is.
    old: Option<usize>,
}

impl Edge {
    fn new(i: usize, j: usize, length: f64) -> Edge {
        Edge { a: i.min(j), b: i.max(j), length, old: None }
    }

    fn order(&self, other: &Edge) -> Ordering {
        self.length.total_cmp(&other.length).then_with(|| (self.a, self.b).cmp(&(other.a, other.b)))
    }

    fn is_before(&self, other: &Edge) -> bool {
        self.order(other) == Ordering::Less
    }
}

/// Kept to save allocations.
#[derive(Default)]
pub struct Tree {
    pub edges: Vec<Edge>,
    /// Ends that are not yet in the tree, with the shortest way to it.
    rest: Vec<(usize, Edge)>,
    /// For every end another one of the same piece of the tree, or itself: who goes on from there comes to the same end for all of a piece.
    piece: Vec<usize>,
    sizes: Vec<usize>,
    /// The ways of every end: where its own begin in `ways`, which are other ends and edges.
    first: Vec<usize>,
    ways: Vec<(usize, usize)>,
    /// Ends, each after the one it hangs on, and that one with the way to it.
    order: Vec<(usize, Option<(usize, usize)>)>,
    /// For every end the longest way on the path from it to the end that comes in.
    longest: Vec<Edge>,
}

impl Tree {
    /// Between so many ends, by Prim.
    pub fn grow(&mut self, count: usize, way: impl Fn(usize, usize) -> f64) {
        self.edges.clear();
        self.rest.clear();
        self.rest.extend((1..count).map(|i| (i, Edge::new(0, i, way(0, i)))));
        while !self.rest.is_empty() {
            let mut next = 0;
            for k in 1..self.rest.len() {
                if self.rest[k].1.is_before(&self.rest[next].1) {
                    next = k;
                }
            }
            let (last, edge) = self.rest.swap_remove(next);
            self.edges.push(edge);
            for (i, best) in &mut self.rest {
                let new = Edge::new(last, *i, way(last, *i));
                if new.is_before(best) {
                    *best = new;
                }
            }
        }
    }

    /// The same when only a few ends have moved, from the tree before: what does not lead to
    /// one of them stays as long as nothing shorter takes its place. Edges that stay come first,
    /// in their order.
    pub fn mend(
        &mut self,
        count: usize,
        old: impl Iterator<Item = (usize, usize, f64)>,
        moved: &[bool],
        way: impl Fn(usize, usize) -> f64,
    ) {
        self.edges.clear();
        self.piece.clear();
        self.piece.extend(0..count);
        for (k, (i, j, length)) in old.enumerate() {
            if !moved[i] && !moved[j] {
                self.edges.push(Edge { old: Some(k), ..Edge::new(i, j, length) });
                self.join(i, j);
            }
        }
        let still = moved.iter().filter(|m| !**m).count();
        while self.edges.len() + 1 < still {
            self.bridge(moved, &way);
        }
        for i in (0..count).filter(|i| moved[*i]) {
            self.insert(i, count, &way);
        }
        self.edges.sort_unstable_by_key(|e| (e.old.unwrap_or(usize::MAX), e.a, e.b));
    }

    fn join(&mut self, i: usize, j: usize) {
        let (from, to) = (self.root(i), self.root(j));
        self.piece[from] = to;
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.piece[i] != i {
            self.piece[i] = self.piece[self.piece[i]];
            i = self.piece[i];
        }
        i
    }

    /// Joins the smallest piece with the closest end outside of it.
    fn bridge(&mut self, moved: &[bool], way: &impl Fn(usize, usize) -> f64) {
        self.sizes.clear();
        self.sizes.resize(moved.len(), 0);
        let still = |i: &usize| !moved[*i];
        for i in 0..moved.len() {
            self.piece[i] = self.root(i);
        }
        (0..moved.len()).filter(still).for_each(|i| self.sizes[self.piece[i]] += 1);
        let small = (0..moved.len()).filter(|p| self.sizes[*p] > 0).min_by_key(|p| self.sizes[*p]).expect("there is more than one piece");
        let mut best: Option<Edge> = None;
        for i in (0..moved.len()).filter(still).filter(|i| self.piece[*i] == small) {
            for j in (0..moved.len()).filter(still).filter(|j| self.piece[*j] != small) {
                let new = Edge::new(i, j, way(i, j));
                if best.is_none_or(|b| new.is_before(&b)) {
                    best = Some(new);
                }
            }
        }
        let best = best.expect("there is more than one piece");
        self.edges.push(best);
        self.join(best.a, best.b);
    }

    /// Takes one more end into the tree. Of every ring that its ways would close the longest way
    /// goes (Chin and Houck, 1978).
    fn insert(&mut self, new: usize, count: usize, way: &impl Fn(usize, usize) -> f64) {
        self.hang(count);
        self.longest.clear();
        self.longest.resize(count, Edge::new(new, new, f64::INFINITY));
        for (i, _) in &self.order {
            self.longest[*i] = Edge::new(*i, new, way(*i, new));
        }
        let edges = std::mem::take(&mut self.edges);
        for (i, up) in self.order.iter().rev() {
            let Some((above, k)) = *up else { continue };
            let (here, step) = (self.longest[*i], edges[k]);
            let (short, long) = if here.is_before(&step) { (here, step) } else { (step, here) };
            self.edges.push(short);
            if long.is_before(&self.longest[above]) {
                self.longest[above] = long;
            }
        }
        self.edges.push(self.longest[self.order[0].0]);
    }

    /// Sorts the ends of the tree so that each comes after the one it hangs on.
    fn hang(&mut self, count: usize) {
        self.first.clear();
        self.first.resize(count + 2, 0);
        for e in &self.edges {
            self.first[e.a + 2] += 1;
            self.first[e.b + 2] += 1;
        }
        for i in 2..self.first.len() {
            self.first[i] += self.first[i - 1];
        }
        self.ways.clear();
        self.ways.resize(2 * self.edges.len(), (0, 0));
        for (k, e) in self.edges.iter().enumerate() {
            for (i, j) in [(e.a, e.b), (e.b, e.a)] {
                self.ways[self.first[i + 1]] = (j, k);
                self.first[i + 1] += 1;
            }
        }
        self.order.clear();
        self.order.push((self.edges[0].a, None));
        let mut next = 0;
        while let Some((i, up)) = self.order.get(next).copied() {
            let ways = &self.ways[self.first[i]..self.first[i + 1]];
            let down = ways.iter().filter(|(_, k)| up.is_none_or(|(_, u)| u != *k));
            self.order.extend(down.map(|(j, k)| (*j, Some((i, *k)))));
            next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::place::Random;

    /// On a coarse raster, where many ways are equally long.
    #[test]
    fn a_mended_tree_is_the_one_that_grows() {
        let mut r = Random::new(5);
        for round in 0..400 {
            let count = 4 + r.below(40);
            let at = |r: &mut Random| (r.below(12) as f64, r.below(12) as f64);
            let mut places: Vec<(f64, f64)> = (0..count).map(|_| at(&mut r)).collect();
            let far = |p: &[(f64, f64)], i: usize, j: usize| (p[i].0 - p[j].0).abs() + 1.5 * (p[i].1 - p[j].1).abs();
            let (mut slow, mut quick) = (Tree::default(), Tree::default());
            slow.grow(count, |i, j| far(&places, i, j));
            let mut old = slow.edges.clone();
            for _ in 0..5 {
                let moved: Vec<bool> = (0..count).map(|_| r.below(5) == 0).collect();
                if moved.iter().filter(|m| !**m).count() < 2 {
                    continue;
                }
                (0..count).filter(|i| moved[*i]).for_each(|i| places[i] = at(&mut r));
                slow.grow(count, |i, j| far(&places, i, j));
                quick.mend(count, old.iter().map(|e| (e.a, e.b, e.length)), &moved, |i, j| far(&places, i, j));
                let sorted = |t: &Tree| {
                    let mut all: Vec<(usize, usize, f64)> = t.edges.iter().map(|e| (e.a, e.b, e.length)).collect();
                    all.sort_by_key(|e| (e.0, e.1));
                    all
                };
                assert_eq!(sorted(&quick), sorted(&slow), "round {round}");
                old = quick.edges.clone();
            }
        }
    }
}
