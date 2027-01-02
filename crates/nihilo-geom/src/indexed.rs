//! A polygon that is asked many times.

use crate::{Grid, Point, Rect, edges, point_segment};
use nihilo_ir::Polygon;

/// Rims have many short edges, and between them long ones.
const CELL_MM: f64 = 0.5;

/// A polygon that finds quickly what of it is near.
pub struct Indexed<'a> {
    pub polygon: &'a Polygon,
    pub edges: Vec<(Point, Point)>,
    grid: Grid,
    /// Beyond this nothing of it is.
    right: f64,
}

impl Indexed<'_> {
    pub fn new(polygon: &Polygon) -> Indexed<'_> {
        let edges: Vec<(Point, Point)> = edges(std::slice::from_ref(polygon)).collect();
        let mut grid = Grid::new(CELL_MM);
        for (a, b) in &edges {
            grid.insert(Rect::around([*a, *b]).expect("two points"));
        }
        let right = polygon.outer.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        Indexed { polygon, edges, grid, right }
    }

    /// Whether the point is inside or on the rim.
    pub fn contains(&self, p: Point) -> bool {
        // On its way to the right a ray from inside crosses the rim an odd number of times.
        let ray = Rect { min: p, max: (self.right.max(p.0), p.1) };
        let mut inside = false;
        for (s, t) in self.near(&ray) {
            if point_segment(p, s, t) < 1e-9 {
                return true;
            }
            if (s.1 > p.1) != (t.1 > p.1) {
                let left = (t.0 - s.0) * (p.1 - s.1) - (t.1 - s.1) * (p.0 - s.0) > 0.0;
                inside ^= left == (t.1 > s.1);
            }
        }
        inside
    }

    /// Edges that come near a box.
    pub fn near(&self, r: &Rect) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.grid.near(r).into_iter().map(|i| self.edges[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;
    use crate::{Shape, contains, union};

    /// It says the same as the count of all edges, on the rim as well.
    #[test]
    fn what_is_near_decides_as_all_does() {
        let mut r = Random::new(5);
        let mut at = || (r.within(0.0, 20.0), r.within(0.0, 20.0));
        let discs: Vec<Polygon> = (0..60).map(|_| Shape::stroke(at(), at(), 0.8).polygon(0.01).into()).collect();
        let whole = union(&discs, &[]);
        let fast: Vec<Indexed> = whole.iter().map(Indexed::new).collect();
        let corners: Vec<Point> = whole.iter().flat_map(|p| p.outer.iter().chain(p.holes.iter().flatten())).copied().collect();
        let (mut inside, mut outside) = (0, 0);
        for p in (0..4000).map(|_| at()).chain(corners) {
            let is = fast.iter().any(|a| a.contains(p));
            assert_eq!(is, contains(&whole, p), "{p:?}");
            if is { inside += 1 } else { outside += 1 }
        }
        assert!(inside > 500 && outside > 500, "{inside} {outside}");
    }
}
