//! From copper and holes to nets.

use crate::excellon::Hole;
use crate::inner::reaches;
use crate::locate::Locator;
use nihilo_geom::{Point, Shape, bounds, grow, subtract};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Face, Polygon};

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
    /// From the top downwards.
    layers: Vec<Side>,
    pub count: usize,
}

#[derive(Default)]
struct Side {
    /// Number of the net of each piece of copper.
    net: Vec<usize>,
    /// Larger side of the rectangle around each piece, mm.
    size: Vec<f64>,
    locator: Locator,
}

impl Side {
    /// The drill takes copper away that is in its way; without plating nothing
    /// replaces it.
    fn new(mut pieces: Vec<Polygon>, holes: &[Hole]) -> Side {
        let mut locator = Locator::new(&pieces);
        let in_copper = |h: &&Hole| h.plated == Some(false) && around(h).iter().any(|p| locator.find(*p).is_some());
        let drilled: Vec<Polygon> = holes.iter().filter(in_copper).map(removed).collect();
        if !drilled.is_empty() {
            pieces = subtract(&pieces, &nihilo_geom::union(&drilled, &[]));
            locator = Locator::new(&pieces);
        }
        let size = |p: &Polygon| bounds(std::slice::from_ref(p)).map_or(0.0, |r| (r.max.0 - r.min.0).max(r.max.1 - r.min.1));
        Side { net: vec![0; pieces.len()], size: pieces.iter().map(size).collect(), locator }
    }
}

/// What a hole takes from copper that is drawn narrower than it is.
fn removed(h: &Hole) -> Polygon {
    Shape::stroke(h.from, h.to, h.diameter + 2.0 * SHRINK_MM).polygon(0.002).into()
}

impl Nets {
    /// `copper` as drawn, from the top downwards. Holes whose plating the files leave open
    /// are plated where copper reaches them.
    pub fn new(copper: &[&[Polygon]], holes: &[Hole]) -> Nets {
        let mut layers: Vec<Side> = copper.iter().map(|c| Side::new(grow(c, -SHRINK_MM), holes)).collect();
        // Pieces are counted through all layers.
        let mut first_of = vec![0];
        layers.iter().for_each(|l| first_of.push(first_of[first_of.len() - 1] + l.net.len()));
        let mut joined = Joined::new(first_of[layers.len()]);
        for h in holes.iter().filter(|h| h.plated != Some(false)) {
            let mut touched = touched(&layers, h).map(|(layer, piece)| piece + first_of[layer]);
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
        for (l, first) in layers.iter_mut().zip(first_of) {
            let count = l.net.len();
            l.net.copy_from_slice(&all[first..first + count]);
        }
        Nets { layers, count }
    }

    /// The net of the copper at a point.
    pub fn at(&self, layer: Face, p: Point) -> Option<usize> {
        let layer = if layer == Face::Top { self.layers.first() } else { self.layers.last() }?;
        layer.locator.find(p).map(|i| layer.net[i])
    }

    /// Pieces of copper on a layer, the first being 0, that a hole touches.
    pub fn pieces(&self, layer: usize, h: &Hole) -> Vec<usize> {
        if reaches(h, layer) { on(&self.layers[layer], &around(h)) } else { Vec::new() }
    }

    /// Larger side of the rectangle around a piece, mm.
    pub fn size(&self, layer: usize, piece: usize) -> f64 {
        self.layers[layer].size[piece]
    }

    /// The net of the largest piece on every layer.
    pub fn widest(&self) -> Vec<Option<usize>> {
        let widest = |l: &Side| (0..l.net.len()).max_by(|a, b| l.size[*a].total_cmp(&l.size[*b])).map(|i| l.net[i]);
        self.layers.iter().map(widest).collect()
    }

    /// Nets whose copper touches a hole, on any layer.
    pub fn of_hole(&self, h: &Hole) -> Vec<usize> {
        let mut nets: Vec<usize> = touched(&self.layers, h).map(|(layer, piece)| self.layers[layer].net[piece]).collect();
        nets.sort_unstable();
        nets.dedup();
        nets
    }
}

/// Pieces that touch a hole, as layer and index.
fn touched<'a>(layers: &'a [Side], h: &'a Hole) -> impl Iterator<Item = (usize, usize)> + 'a {
    let points = around(h);
    let there = layers.iter().enumerate().filter(|(i, _)| reaches(h, *i));
    there.flat_map(move |(i, layer)| on(layer, &points).into_iter().map(move |p| (i, p)))
}

fn on(layer: &Side, points: &[Point]) -> Vec<usize> {
    let mut found: Vec<usize> = points.iter().filter_map(|p| layer.locator.find(*p)).collect();
    found.sort_unstable();
    found.dedup();
    found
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
                let (s, co) = (std::f64::consts::TAU * i as f64 / steps).sin_cos_();
                out.push((c.0 + r * co, c.1 + r * s));
            }
        }
    }
    out
}

/// Which pieces belong together: each points to another one, or to itself.
pub struct Joined(Vec<usize>);

impl Joined {
    pub fn new(count: usize) -> Joined {
        Joined((0..count).collect())
    }

    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::union;

    fn stroke(from: Point, to: Point, width: f64) -> Polygon {
        Shape::stroke(from, to, width).polygon(0.001).into()
    }

    fn hole(at: Point, diameter: f64, plated: Option<bool>) -> Hole {
        Hole { from: at, to: at, diameter, plated, function: None, span: None }
    }

    #[test]
    fn holes_join_sides() {
        let top = union(&[stroke((0.0, 0.0), (5.0, 0.0), 0.2), stroke((0.0, 3.0), (5.0, 3.0), 0.2)], &[]);
        let bottom = union(&[stroke((5.0, -1.0), (5.0, 4.0), 0.6)], &[]);
        let nets = |a: Option<bool>, b: Option<bool>| Nets::new(&[&top, &bottom], &[hole((5.0, 0.0), 0.3, a), hole((5.0, 3.0), 0.3, b)]);
        let joined = nets(Some(true), None);
        assert_eq!(joined.count, 1);
        assert_eq!(joined.at(Face::Top, (1.0, 0.0)), Some(0));
        assert_eq!(joined.at(Face::Top, (1.0, 1.5)), None);
        assert_eq!(nets(Some(true), Some(false)).count, 2);
        assert_eq!(nets(Some(false), Some(false)).count, 3);
    }

    #[test]
    fn a_hole_without_plating_cuts_a_track() {
        let track = union(&[stroke((0.0, 0.0), (6.0, 0.0), 0.4)], &[]);
        let nets = |diameter: f64, plated: bool| Nets::new(&[&track, &[]], &[hole((3.0, 0.1), diameter, Some(plated))]);
        assert_eq!(nets(1.0, true).count, 1);
        // What is left beside the smaller one is wide enough to be made.
        assert_eq!(nets(0.3, false).count, 1);
        assert_eq!(nets(0.5, false).count, 2);
        let cut = nets(1.0, false);
        assert_eq!((cut.count, cut.of_hole(&hole((3.0, 0.1), 1.0, Some(false)))), (2, vec![0, 1]));
        assert_eq!(cut.at(Face::Top, (3.0, 0.0)), None);
    }

    #[test]
    fn hairs_do_not_connect() {
        let pads = [stroke((0.0, 0.0), (0.0, 0.0), 1.0), stroke((3.0, 0.0), (3.0, 0.0), 1.0)];
        for (width, count) in [(0.08, 2), (0.1, 1), (0.2, 1)] {
            let copper = union(&[pads.to_vec(), vec![stroke((0.0, 0.0), (3.0, 0.0), width)]].concat(), &[]);
            assert_eq!(Nets::new(&[&copper, &[]], &[]).count, count, "{width}");
        }
    }

    #[test]
    fn slots_and_rings() {
        // A ring around a slot, drawn with the hole left out, and a line on the
        // other side that ends at the far end of the slot.
        let slot = Hole { from: (0.0, 0.0), to: (2.0, 0.0), diameter: 0.6, plated: Some(true), function: None, span: None };
        let ring = nihilo_geom::subtract(&[stroke((0.0, 0.0), (2.0, 0.0), 1.2)], &[stroke((0.0, 0.0), (2.0, 0.0), 0.6)]);
        let line = union(&[stroke((2.2, 0.0), (5.0, 0.0), 0.2)], &[]);
        assert_eq!(Nets::new(&[&ring, &line], std::slice::from_ref(&slot)).count, 1);
        let beside = union(&[stroke((2.6, 0.0), (5.0, 0.0), 0.2)], &[]);
        assert_eq!(Nets::new(&[&ring, &beside], &[slot]).count, 2);
    }
}
