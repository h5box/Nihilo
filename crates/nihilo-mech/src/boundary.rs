//! The surface of a [`Solid`]: faces that share their edges, each edge between
//! exactly two faces.

use crate::solid::{Layer, Solid};
use nihilo_geom::Point;
use nihilo_geom::exact::{self, Area, Circle, Edge};
use nihilo_ir::math::Exact as _;
use std::collections::BTreeMap;

/// Corners closer than this are the same.
const SAME_MM: f64 = 1e-5;

/// Runs from corner `a` to corner `b`; an arc runs counter-clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Curve {
    Line {
        level: usize,
        a: usize,
        b: usize,
    },
    Arc {
        level: usize,
        circle: usize,
        a: usize,
        b: usize,
    },
    /// Between two levels.
    Upright {
        corner: usize,
        from: usize,
        to: usize,
    },
}

/// An edge as a face uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Use {
    pub curve: Curve,
    pub forward: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// Horizontal, facing up or down.
    Flat { level: usize, up: bool },
    /// Upright plane through a corner; the unit vector points along it, with
    /// the outside to its right.
    Wall { corner: usize, along: Point },
    /// Upright cylinder; `hollow` when the material is outside of it.
    Round { circle: usize, hollow: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub surface: Surface,
    /// The first loop is the outer one. Counter-clockwise seen from outside.
    pub loops: Vec<Vec<Use>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boundary {
    pub corners: Vec<Point>,
    pub circles: Vec<Circle>,
    pub levels: Vec<f64>,
    pub faces: Vec<Face>,
}

impl Boundary {
    fn corner(&mut self, p: Point) -> usize {
        let near = |q: &Point| (q.0 - p.0).hypot_(q.1 - p.1) < SAME_MM;
        self.corners.iter().position(near).unwrap_or_else(|| {
            self.corners.push(p);
            self.corners.len() - 1
        })
    }

    fn circle(&mut self, c: Circle) -> usize {
        let same =
            |o: &Circle| (o.centre.0 - c.centre.0).hypot_(o.centre.1 - c.centre.1) < SAME_MM && (o.radius - c.radius).abs() < SAME_MM;
        self.circles.iter().position(same).unwrap_or_else(|| {
            self.circles.push(c);
            self.circles.len() - 1
        })
    }

    /// The edge on one level, cut at every corner in `at` that lies on it.
    fn split(&mut self, e: &Edge, level: usize, at: &[usize]) -> Vec<Use> {
        let (from, to) = (self.corner(e.from), self.corner(e.to));
        // Position along the edge, from 0 to 1; `None` for corners beside it.
        let position = |p: Point| -> Option<f64> {
            match e.arc {
                None => {
                    let d = (e.to.0 - e.from.0, e.to.1 - e.from.1);
                    let l = d.0.hypot_(d.1);
                    let q = (p.0 - e.from.0, p.1 - e.from.1);
                    let off = (d.0 * q.1 - d.1 * q.0) / l;
                    (off.abs() < SAME_MM).then_some((d.0 * q.0 + d.1 * q.1) / (l * l))
                }
                Some((c, ccw)) => {
                    let r = (p.0 - c.centre.0).hypot_(p.1 - c.centre.1);
                    let part = Edge { to: p, arc: Some((c, ccw)), ..*e };
                    ((r - c.radius).abs() < SAME_MM).then(|| part.sweep() / e.sweep())
                }
            }
        };
        let mut cuts: Vec<(f64, usize)> = at
            .iter()
            .filter(|c| **c != from && **c != to)
            .filter_map(|c| Some((position(self.corners[*c])?, *c)))
            .filter(|(t, _)| *t > 0.0 && *t < 1.0)
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        cuts.dedup_by_key(|(_, c)| *c);
        let mut stops = vec![from];
        stops.extend(cuts.into_iter().map(|(_, c)| c));
        stops.push(to);
        let arc = e.arc.map(|(c, ccw)| (self.circle(c), ccw));
        stops.windows(2).map(|w| self.piece(level, w[0], w[1], arc)).collect()
    }

    fn piece(&self, level: usize, a: usize, b: usize, arc: Option<(usize, bool)>) -> Use {
        match arc {
            None => Use { curve: Curve::Line { level, a: a.min(b), b: a.max(b) }, forward: a < b },
            Some((circle, true)) => Use { curve: Curve::Arc { level, circle, a, b }, forward: true },
            Some((circle, false)) => Use { curve: Curve::Arc { level, circle, a: b, b: a }, forward: false },
        }
    }

    pub fn of(solid: &Solid) -> Boundary {
        let mut b = Boundary::default();
        let layers = solid.layers();
        let Some(first) = layers.first() else { return b };
        b.levels = std::iter::once(first.from).chain(layers.iter().map(|l| l.to)).collect();

        // Flat faces, and which corners play a role on each level.
        let none = Vec::new();
        let area = |i: Option<usize>| i.and_then(|i| layers.get(i)).map_or(&none, |l: &Layer| &l.area);
        let mut flats: Vec<(usize, bool, Vec<Area>)> = Vec::new();
        let mut corners: Vec<Vec<usize>> = Vec::new();
        for level in 0..b.levels.len() {
            let (below, above) = (area(level.checked_sub(1)), area(Some(level)));
            let (up, down) = (exact::subtract(below, above), exact::subtract(above, below));
            let all = [below, above, &up, &down].into_iter().flatten().flat_map(Area::rings).flatten();
            let mut here: Vec<usize> = all.map(|e| b.corner(e.from)).collect();
            here.sort_unstable();
            here.dedup();
            corners.push(here);
            flats.push((level, true, up));
            flats.push((level, false, down));
        }
        for (level, up, areas) in flats {
            for a in areas {
                let loops = a.rings().map(|ring| {
                    let uses: Vec<Use> = ring.iter().flat_map(|e| b.split(e, level, &corners[level])).collect();
                    if up { uses } else { reversed(&uses) }
                });
                let loops = loops.collect();
                b.faces.push(Face { surface: Surface::Flat { level, up }, loops });
            }
        }

        // Side faces. One that goes on unchanged in the next layer is one face.
        type Side = (Edge, usize, usize);
        let mut sides: Vec<Side> = Vec::new();
        for (i, l) in layers.iter().enumerate() {
            for e in l.area.iter().flat_map(Area::rings).flatten() {
                let same = |s: &Side| s.2 == i && s.0.arc.is_some() == e.arc.is_some() && close(s.0, *e);
                match sides.iter_mut().find(|s| same(s)) {
                    Some(s) => s.2 = i + 1,
                    None => sides.push((*e, i, i + 1)),
                }
            }
        }
        for (e, low, high) in sides {
            let (from, to) = (b.corner(e.from), b.corner(e.to));
            let upright = |corner: usize, forward: bool| {
                let step = move |k: usize| Use { curve: Curve::Upright { corner, from: k, to: k + 1 }, forward };
                (low..high).map(step).collect::<Vec<_>>()
            };
            let mut around = b.split(&e, low, &corners[low]);
            around.extend(upright(to, true));
            around.extend(reversed(&b.split(&e, high, &corners[high])));
            around.extend(upright(from, false).into_iter().rev());
            let surface = match e.arc {
                Some((c, ccw)) => Surface::Round { circle: b.circle(c), hollow: !ccw },
                None => {
                    let d = (e.to.0 - e.from.0, e.to.1 - e.from.1);
                    let l = d.0.hypot_(d.1);
                    Surface::Wall { corner: from, along: (d.0 / l, d.1 / l) }
                }
            };
            b.faces.push(Face { surface, loops: vec![around] });
        }
        b
    }

    /// Faces in groups that hang together, one group per separate body.
    pub fn shells(&self) -> Vec<Vec<usize>> {
        let mut by_curve: BTreeMap<Curve, Vec<usize>> = BTreeMap::new();
        for (i, f) in self.faces.iter().enumerate() {
            for u in f.loops.iter().flatten() {
                by_curve.entry(u.curve).or_default().push(i);
            }
        }
        let mut group: Vec<usize> = (0..self.faces.len()).collect();
        fn root(group: &mut [usize], mut i: usize) -> usize {
            while group[i] != i {
                group[i] = group[group[i]];
                i = group[i];
            }
            i
        }
        for faces in by_curve.values() {
            for f in faces {
                let (a, b) = (root(&mut group, faces[0]), root(&mut group, *f));
                group[a.max(b)] = a.min(b);
            }
        }
        let mut shells: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..self.faces.len() {
            shells.entry(root(&mut group, i)).or_default().push(i);
        }
        shells.into_values().collect()
    }

    /// An edge that is not between exactly two faces, if there is one: the solid
    /// touches itself there.
    pub fn flaw(&self) -> Option<[f64; 3]> {
        let mut uses: BTreeMap<Curve, (u32, u32)> = BTreeMap::new();
        for u in self.faces.iter().flat_map(|f| &f.loops).flatten() {
            let n = uses.entry(u.curve).or_default();
            if u.forward { n.0 += 1 } else { n.1 += 1 }
        }
        let bad = uses.into_iter().find(|(_, n)| *n != (1, 1))?.0;
        let (corner, level) = match bad {
            Curve::Line { level, a, .. } | Curve::Arc { level, a, .. } => (a, level),
            Curve::Upright { corner, from, .. } => (corner, from),
        };
        Some([self.corners[corner].0, self.corners[corner].1, self.levels[level]])
    }
}

fn close(a: Edge, b: Edge) -> bool {
    let near = |p: Point, q: Point| (p.0 - q.0).hypot_(p.1 - q.1) < SAME_MM;
    near(a.from, b.from) && near(a.to, b.to) && (a.sweep() - b.sweep()).abs() < 1e-6
}

fn reversed(uses: &[Use]) -> Vec<Use> {
    uses.iter().rev().map(|u| Use { curve: u.curve, forward: !u.forward }).collect()
}
