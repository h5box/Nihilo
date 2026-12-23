//! From copper and holes to nets.

use crate::excellon::Hole;
use crate::locate::Locator;
use nihilo_geom::{Point, area, grow};
use nihilo_ir::{Layer, Polygon};

/// Narrowest copper that a factory makes (docs/FAB.md, "Rules"). What is narrower
/// is etched away and joins nothing.
const NARROWEST_MM: f64 = 0.1;
/// The files round their numbers.
const ROUNDING_MM: f64 = 0.004;
const SHRINK_MM: f64 = (NARROWEST_MM - ROUNDING_MM) / 2.0;
/// Around a hole, where copper has to be to touch its plating.
const REACH_MM: f64 = SHRINK_MM + 0.01;

/// Every piece of copper with its net. Pieces are drawn narrower than they are.
#[derive(Default)]
pub struct Nets {
    sides: [Side; 2],
    pub count: usize,
}

#[derive(Default)]
struct Side {
    pieces: Vec<Polygon>,
    net: Vec<usize>,
    locator: Locator,
}

impl Nets {
    /// `copper` as drawn, top and bottom. Holes whose plating the files leave open
    /// are plated where copper reaches them.
    pub fn new(copper: [&[Polygon]; 2], holes: &[Hole]) -> Nets {
        let sides = copper.map(|c| {
            let pieces = grow(c, -SHRINK_MM);
            let locator = Locator::new(&pieces);
            Side { net: Vec::new(), pieces, locator }
        });
        let first_below = sides[0].pieces.len();
        let mut joined = Joined((0..first_below + sides[1].pieces.len()).collect());
        for h in holes.iter().filter(|h| h.plated != Some(false)) {
            let mut touched = touched(&sides, h).map(|(side, piece)| piece + side * first_below);
            if let Some(first) = touched.next() {
                touched.for_each(|other| joined.join(first, other));
            }
        }
        // Numbers without gaps, in the order of the pieces.
        let mut number = vec![usize::MAX; joined.0.len()];
        let mut count = 0;
        let mut all: Vec<usize> = Vec::with_capacity(number.len());
        for i in 0..number.len() {
            let root = joined.root(i);
            if number[root] == usize::MAX {
                number[root] = count;
                count += 1;
            }
            all.push(number[root]);
        }
        let below = all.split_off(first_below);
        let [mut top, mut bottom] = sides;
        (top.net, bottom.net) = (all, below);
        Nets { sides: [top, bottom], count }
    }

    /// The net of the copper at a point.
    pub fn at(&self, layer: Layer, p: Point) -> Option<usize> {
        let side = &self.sides[layer as usize];
        side.locator.find(p).map(|i| side.net[i])
    }

    /// Nets whose copper touches a hole, on either side.
    pub fn of_hole(&self, h: &Hole) -> Vec<usize> {
        let mut nets: Vec<usize> = touched(&self.sides, h).map(|(side, piece)| self.sides[side].net[piece]).collect();
        nets.sort_unstable();
        nets.dedup();
        nets
    }

    /// Copper of every net in square millimetres.
    pub fn areas(&self) -> Vec<f64> {
        let mut out = vec![0.0; self.count];
        for side in &self.sides {
            for (piece, net) in side.pieces.iter().zip(&side.net) {
                out[*net] += area(std::slice::from_ref(piece));
            }
        }
        out
    }

    pub fn pieces(&self, layer: Layer) -> impl Iterator<Item = (&Polygon, usize)> {
        let side = &self.sides[layer as usize];
        side.pieces.iter().zip(side.net.iter().copied())
    }
}

/// Pieces that touch a hole, as side and index.
fn touched<'a>(sides: &'a [Side; 2], h: &Hole) -> impl Iterator<Item = (usize, usize)> + 'a {
    let points = around(h);
    let on = move |side: &Side| {
        let mut found: Vec<usize> = points.iter().filter_map(|p| side.locator.find(*p)).collect();
        found.sort_unstable();
        found.dedup();
        found
    };
    let found = [on(&sides[0]), on(&sides[1])];
    found.into_iter().enumerate().flat_map(|(side, pieces)| pieces.into_iter().map(move |p| (side, p)))
}

/// Points in and close around a hole, no two neighbours further apart than copper
/// can hide between.
fn around(h: &Hole) -> Vec<Point> {
    let length = crate::geometry::distance(h.from, h.to);
    let along = (length / 0.2).ceil().max(1.0);
    let reach = h.diameter / 2.0 + REACH_MM;
    let steps = (reach * std::f64::consts::TAU / 0.1).ceil().clamp(16.0, 200.0);
    let mut out = Vec::new();
    for k in 0..=if length > 0.0 { along as usize } else { 0 } {
        let t = k as f64 / along;
        let c = (h.from.0 + t * (h.to.0 - h.from.0), h.from.1 + t * (h.to.1 - h.from.1));
        out.push(c);
        for r in [reach / 2.0, reach] {
            for i in 0..steps as usize {
                let (s, co) = (std::f64::consts::TAU * i as f64 / steps).sin_cos();
                out.push((c.0 + r * co, c.1 + r * s));
            }
        }
    }
    out
}

/// Which pieces belong together: each points to another one, or to itself.
struct Joined(Vec<usize>);

impl Joined {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::{Shape, union};

    fn stroke(from: Point, to: Point, width: f64) -> Polygon {
        Shape::stroke(from, to, width).polygon(0.001).into()
    }

    fn hole(at: Point, diameter: f64, plated: Option<bool>) -> Hole {
        Hole { from: at, to: at, diameter, plated, function: None }
    }

    #[test]
    fn holes_join_sides() {
        let top = union(&[stroke((0.0, 0.0), (5.0, 0.0), 0.2), stroke((0.0, 3.0), (5.0, 3.0), 0.2)], &[]);
        let bottom = union(&[stroke((5.0, -1.0), (5.0, 4.0), 0.6)], &[]);
        let nets = |a: Option<bool>, b: Option<bool>| Nets::new([&top, &bottom], &[hole((5.0, 0.0), 0.3, a), hole((5.0, 3.0), 0.3, b)]);
        let joined = nets(Some(true), None);
        assert_eq!(joined.count, 1);
        assert_eq!(joined.at(Layer::Top, (1.0, 0.0)), Some(0));
        assert_eq!(joined.at(Layer::Top, (1.0, 1.5)), None);
        assert_eq!(nets(Some(true), Some(false)).count, 2);
        assert_eq!(nets(Some(false), Some(false)).count, 3);
    }

    #[test]
    fn hairs_do_not_connect() {
        let pads = [stroke((0.0, 0.0), (0.0, 0.0), 1.0), stroke((3.0, 0.0), (3.0, 0.0), 1.0)];
        for (width, count) in [(0.08, 2), (0.1, 1), (0.2, 1)] {
            let copper = union(&[pads.to_vec(), vec![stroke((0.0, 0.0), (3.0, 0.0), width)]].concat(), &[]);
            assert_eq!(Nets::new([&copper, &[]], &[]).count, count, "{width}");
        }
    }

    #[test]
    fn slots_and_rings() {
        // A ring around a slot, drawn with the hole left out, and a line on the
        // other side that ends at the far end of the slot.
        let slot = Hole { from: (0.0, 0.0), to: (2.0, 0.0), diameter: 0.6, plated: Some(true), function: None };
        let ring = nihilo_geom::subtract(&[stroke((0.0, 0.0), (2.0, 0.0), 1.2)], &[stroke((0.0, 0.0), (2.0, 0.0), 0.6)]);
        let line = union(&[stroke((2.2, 0.0), (5.0, 0.0), 0.2)], &[]);
        assert_eq!(Nets::new([&ring, &line], std::slice::from_ref(&slot)).count, 1);
        let beside = union(&[stroke((2.6, 0.0), (5.0, 0.0), 0.2)], &[]);
        assert_eq!(Nets::new([&ring, &beside], &[slot]).count, 2);
    }
}
