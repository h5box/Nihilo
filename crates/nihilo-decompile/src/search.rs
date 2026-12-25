//! Finds a land pattern among the pads of a board, at any angle and on both sides.

use crate::excellon::Hole;
use crate::geometry::distance;
use crate::lands::{Land, deviation, drawn};
use nihilo_geom::{Grid, Point, Rect};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Face, Footprint, Pad, PadKind, Placement, sin_cos_deg};

/// How far pads may be from where the pattern has them, and how much larger or
/// smaller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slack {
    pub place: f64,
    pub shape: f64,
    /// A square pad may be round instead, whatever its size.
    pub round: bool,
}

/// The same drawing, but for rounded numbers.
pub const SAME: Slack = Slack { place: 0.03, shape: 0.04, round: false };
/// The same part, drawn by someone else.
pub const ALIKE: Slack = Slack { place: 0.25, shape: 0.35, round: false };
/// Pads of the same footprint: in a pour the mask makes them, elsewhere the copper,
/// which is smaller, and the first pin or the ground has corners on some.
pub const REDRAWN: Slack = Slack { place: 0.06, shape: 0.25, round: true };

/// A pattern lying on pads.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub at: Point,
    /// As [`Placement::rot_deg`].
    pub rot: f64,
    pub layer: Face,
    /// The pad of the board under each pad of the pattern, in its order; None for
    /// holes without copper.
    pub lands: Vec<Option<usize>>,
    /// Unplated holes of the board that belong to it.
    pub holes: Vec<usize>,
    /// Largest distance between a pad and its place in the pattern.
    pub off: f64,
}

impl Fit {
    /// Turned a little around the middle of its pads.
    pub fn turned_to(mut self, rot: f64, pattern: &Footprint) -> Fit {
        let pads: Vec<Point> = pattern.pads.iter().filter(|p| p.kind.is_land()).map(|p| (p.x, p.y)).collect();
        let n = pads.len().max(1) as f64;
        let middle = pads.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
        let on_board = placed(self.at, self.rot, self.layer, middle);
        let offset = placed((0.0, 0.0), rot, self.layer, middle);
        self.at = (on_board.0 - offset.0, on_board.1 - offset.1);
        self.rot = rot.rem_euclid(360.0);
        self
    }
    /// The pads in ascending order: two poses with the same ones exclude each other.
    pub fn ground(&self) -> Vec<usize> {
        let mut out: Vec<usize> = self.lands.iter().flatten().copied().collect();
        out.sort_unstable();
        out
    }
}

/// Where to look for a pattern.
#[derive(Clone, Copy, Debug)]
pub enum Where {
    Anywhere,
    /// Its outermost pad is no further from a point than this along either axis.
    Near(Point, f64),
    /// Its origin is at a point, give or take.
    At(Point, f64),
}

/// Pads and holes, ready to be searched.
pub struct Field<'a> {
    pub lands: &'a [Land],
    pub holes: &'a [Hole],
    grid: Grid,
    hole_grid: Grid,
}

impl<'a> Field<'a> {
    pub fn new(lands: &'a [Land], holes: &'a [Hole]) -> Field<'a> {
        let mut field = Field { lands, holes, grid: Grid::new(2.0), hole_grid: Grid::new(2.0) };
        for l in lands {
            field.grid.insert(Rect { min: l.at, max: l.at });
        }
        for h in holes {
            let m = middle(h);
            field.hole_grid.insert(Rect { min: m, max: m });
        }
        field
    }

    /// Pads within a square around a point.
    pub fn near(&self, p: Point, reach: f64) -> Vec<usize> {
        self.grid.near(&Rect { min: p, max: p }.grown(reach))
    }

    /// Every way the pattern lies on pads that `free` allows.
    pub fn fits(&self, pattern: &Footprint, slack: Slack, place: Where, free: &dyn Fn(usize) -> bool) -> Vec<Fit> {
        let pads: Vec<(usize, &Pad)> = pattern.pads.iter().enumerate().filter(|(i, _)| is_seen(pattern, *i)).collect();
        // The pad furthest out and the one furthest from it: that fixes the angle best.
        let Some((first, second)) = anchors(&pads) else { return Vec::new() };
        let mut out: Vec<Fit> = Vec::new();
        let starts: Vec<usize> = match place {
            Where::Anywhere => (0..self.lands.len()).collect(),
            Where::Near(p, reach) => self.near(p, reach),
            Where::At(p, off) => {
                let (far, off) = (first.x.hypot_(first.y), off + slack.place);
                let on_circle = |l: &usize| (distance(self.lands[*l].at, p) - far).abs() <= off;
                self.near(p, far + off).into_iter().filter(on_circle).collect()
            }
        };
        let here = |fit: &Fit| !matches!(place, Where::At(p, off) if distance(fit.at, p) > off);
        for a in starts.into_iter().filter(|a| free(*a) && alike(&self.lands[*a], first, slack, self.holes)) {
            for layer in Face::ALL {
                if self.lands[a].hole.is_none() && self.lands[a].layer != layer {
                    continue;
                }
                for rot in self.angles(a, first, second, layer, slack, free) {
                    if let Some(fit) = self.fit(pattern, a, first, rot, layer, slack, free)
                        && here(&fit)
                        && !out.iter().any(|o| o.layer == fit.layer && distance(o.at, fit.at) < 0.05 && turn(o.rot, fit.rot).abs() < 1.0)
                    {
                        out.push(fit);
                    }
                }
            }
        }
        out
    }

    /// Angles at which the second anchor also meets a pad.
    fn angles(&self, a: usize, first: &Pad, second: Option<&Pad>, layer: Face, slack: Slack, free: &dyn Fn(usize) -> bool) -> Vec<f64> {
        let at = self.lands[a].at;
        let Some(second) = second else {
            // A single pad can only be turned by quarters, a round one not at all.
            let own = self.lands[a].form.rot;
            let steps: &[f64] =
                if first.w == first.h && first.shape == nihilo_ir::PadShape::Circle { &[0.0] } else { &[0.0, 90.0, 180.0, 270.0] };
            return steps.iter().map(|s| (own + s).rem_euclid(360.0)).collect();
        };
        let mirror = if layer == Face::Bottom { -1.0 } else { 1.0 };
        let v = (mirror * (second.x - first.x), second.y - first.y);
        let length = v.0.hypot_(v.1);
        let mut out = Vec::new();
        for b in self.near(at, length + slack.place) {
            let to = (self.lands[b].at.0 - at.0, self.lands[b].at.1 - at.1);
            if b == a
                || (to.0.hypot_(to.1) - length).abs() > 2.0 * slack.place
                || !free(b)
                || !alike(&self.lands[b], second, slack, self.holes)
            {
                continue;
            }
            out.push((to.1.atan2_(to.0) - v.1.atan2_(v.0)).to_degrees().rem_euclid(360.0));
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn fit(
        &self,
        pattern: &Footprint,
        a: usize,
        first: &Pad,
        rot: f64,
        layer: Face,
        slack: Slack,
        free: &dyn Fn(usize) -> bool,
    ) -> Option<Fit> {
        let offset = placed((0.0, 0.0), rot, layer, (first.x, first.y));
        let at = (self.lands[a].at.0 - offset.0, self.lands[a].at.1 - offset.1);
        // The angle comes from two pads that may both be a little off.
        let loose = 2.0 * slack.place + 0.01;
        let mut lands: Vec<Option<usize>> = Vec::with_capacity(pattern.pads.len());
        let mut pairs = Vec::new();
        for (i, p) in pattern.pads.iter().enumerate() {
            if !is_seen(pattern, i) {
                lands.push(None);
                continue;
            }
            let expected = placed(at, rot, layer, (p.x, p.y));
            let found = self
                .near(expected, loose)
                .into_iter()
                .filter(|l| free(*l) && !lands.contains(&Some(*l)))
                .filter(|l| self.lands[*l].hole.is_some() || self.lands[*l].layer == layer)
                .filter(|l| alike(&self.lands[*l], p, slack, self.holes))
                .min_by(|a, b| distance(self.lands[*a].at, expected).total_cmp(&distance(self.lands[*b].at, expected)))?;
            lands.push(Some(found));
            pairs.push(((p.x, p.y), self.lands[found].at));
        }
        let (at, rot) = best_pose(&pairs, rot, layer);
        let off = pairs.iter().map(|(p, q)| distance(placed(at, rot, layer, *p), *q)).fold(0.0, f64::max);
        if off > slack.place {
            return None;
        }
        for (p, l) in pattern.pads.iter().zip(&lands) {
            let Some(l) = l else { continue };
            let spin = if layer == Face::Bottom { rot + 180.0 } else { rot };
            let expected = placed(at, rot, layer, (p.x, p.y));
            let shape = drawn(p.shape, expected, p.w, p.h, spin);
            if slack.round && one_size([p.w, p.h, self.lands[*l].form.w, self.lands[*l].form.h]) {
                continue;
            }
            // The pattern has a simple shape in the place of an odd one, and so its twin differs from it as much.
            let odd = if slack.round { self.lands[*l].form.error } else { 0.0 };
            let far = slack.shape + odd + distance(expected, self.lands[*l].at);
            if quick_gap(&self.lands[*l], p, spin) > far || deviation(&self.lands[*l].ring, &shape) > far {
                return None;
            }
        }
        let holes = self.bare_holes(pattern, at, rot, layer, slack)?;
        Some(Fit { at, rot, layer, lands, holes, off })
    }

    /// The unplated holes of the pattern; all have to be there.
    fn bare_holes(&self, pattern: &Footprint, at: Point, rot: f64, layer: Face, slack: Slack) -> Option<Vec<usize>> {
        let mut out = Vec::new();
        for p in pattern.pads.iter().filter(|p| p.kind == PadKind::Npth) {
            let expected = placed(at, rot, layer, (p.x, p.y));
            let size = p.drill.unwrap_or((p.w, p.h));
            let near = self.hole_grid.near(&Rect { min: expected, max: expected }.grown(slack.place + 0.02));
            out.push(near.into_iter().find(|h| {
                let h = &self.holes[*h];
                h.plated != Some(true) && (h.diameter - size.0.min(size.1)).abs() < 0.03 + slack.place
            })?);
        }
        Some(out)
    }
}

pub fn middle(h: &Hole) -> Point {
    ((h.from.0 + h.to.0) / 2.0, (h.from.1 + h.to.1) / 2.0)
}

/// Where a point of a pattern comes to lie.
pub fn placed(at: Point, rot: f64, layer: Face, p: Point) -> Point {
    Placement { part: 0, x_mm: at.0, y_mm: at.1, rot_deg: rot, face: layer }.apply(p)
}

/// Smallest turn from one angle to the other.
pub fn turn(from: f64, to: f64) -> f64 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

/// Whether a pad of a pattern is one on the board. Several within a large one, which divide its solder paste, are not.
pub fn is_seen(f: &Footprint, i: usize) -> bool {
    let p = &f.pads[i];
    let holds = |q: &Pad| (q.x - p.x).abs() + p.w / 2.0 < q.w / 2.0 + 0.001 && (q.y - p.y).abs() + p.h / 2.0 < q.h / 2.0 + 0.001;
    let within = |q: &Pad| q.num == p.num && q.drill.is_none() && q.kind.is_land() && q.w * q.h > p.w * p.h && holds(q);
    p.kind.is_land() && (p.drill.is_some() || !f.pads.iter().any(within))
}

fn anchors<'p>(pads: &[(usize, &'p Pad)]) -> Option<(&'p Pad, Option<&'p Pad>)> {
    let first = pads
        .iter()
        .max_by(|a, b| {
            (a.1.x.hypot_(a.1.y), std::cmp::Reverse(a.0))
                .partial_cmp(&(b.1.x.hypot_(b.1.y), std::cmp::Reverse(b.0)))
                .unwrap_or(std::cmp::Ordering::Equal)
        })?
        .1;
    let far = |p: &Pad| (p.x - first.x).hypot_(p.y - first.y);
    let second = pads.iter().map(|(_, p)| *p).max_by(|a, b| far(a).total_cmp(&far(b))).filter(|p| far(p) > 0.05);
    Some((first, second))
}

/// Whether size and hole agree, whatever the angle.
fn alike(l: &Land, p: &Pad, slack: Slack, holes: &[Hole]) -> bool {
    let sorted = |a: f64, b: f64| (a.min(b), a.max(b));
    let (have, want) = (sorted(l.form.w, l.form.h), sorted(p.w, p.h));
    let near = |a: f64, b: f64| (a - b).abs() <= 2.0 * slack.shape;
    let drill = match (p.drill, l.hole) {
        (None, None) => true,
        (Some(d), Some(h)) => {
            let (h, d) = (&holes[h], sorted(d.0, d.1));
            let long = h.diameter + distance(h.from, h.to);
            (h.diameter - d.0).abs() <= 0.02 + slack.place && (long - d.1).abs() <= 0.02 + slack.place
        }
        _ => false,
    };
    drill && near(have.0, want.0) && near(have.1, want.1)
}

/// How much a pad and its image differ at least, from their sizes and angles alone.
fn quick_gap(l: &Land, p: &Pad, rot: f64) -> f64 {
    let extent = |w: f64, h: f64, rot: f64| {
        let (s, c) = sin_cos_deg(rot);
        (w * c.abs() + h * s.abs(), w * s.abs() + h * c.abs())
    };
    if l.form.error > 0.05 || p.shape != nihilo_ir::PadShape::Rect || l.form.shape != p.shape {
        return 0.0;
    }
    let (a, b) = (extent(l.form.w, l.form.h, l.form.rot), extent(p.w, p.h, rot));
    ((a.0 - b.0).abs().max((a.1 - b.1).abs())) / 2.0
}

fn one_size(sizes: [f64; 4]) -> bool {
    sizes.into_iter().fold(0.0, f64::max) - sizes.into_iter().fold(f64::MAX, f64::min) < 0.1
}

/// The pose that brings the points of the pattern closest to their pads.
fn best_pose(pairs: &[(Point, Point)], rot: f64, layer: Face) -> (Point, f64) {
    let n = pairs.len() as f64;
    let mean = |f: &dyn Fn(&(Point, Point)) -> Point| {
        let sum = pairs.iter().map(f).fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
        (sum.0 / n, sum.1 / n)
    };
    let flip = |p: Point| if layer == Face::Bottom { (-p.0, p.1) } else { p };
    let (from, to) = (mean(&|p| flip(p.0)), mean(&|p| p.1));
    let (mut dot, mut cross) = (0.0, 0.0);
    for (p, q) in pairs {
        let (p, q) = (flip(*p), *q);
        let (p, q) = ((p.0 - from.0, p.1 - from.1), (q.0 - to.0, q.1 - to.1));
        dot += p.0 * q.0 + p.1 * q.1;
        cross += p.0 * q.1 - p.1 * q.0;
    }
    let rot = if dot.hypot_(cross) < 1e-6 { rot } else { cross.atan2_(dot).to_degrees() };
    let rot = tidy(rot, pairs);
    let (s, c) = sin_cos_deg(rot);
    ((to.0 - (c * from.0 - s * from.1), to.1 - (s * from.0 + c * from.1)), rot)
}

/// People turn parts by round angles; the files round the places of pads to a
/// micrometre or so.
fn tidy(rot: f64, pairs: &[(Point, Point)]) -> f64 {
    let size = pairs.iter().map(|(p, _)| distance(*p, pairs[0].0)).fold(0.1, f64::max);
    let blur = (0.004 / size).to_degrees().max(0.003);
    let near = |step: f64, most: f64| Some((rot / step).round() * step).filter(|r| (r - rot).abs() <= blur.min(most));
    let rot = near(45.0, 1.0).or_else(|| near(1.0, 0.04)).or_else(|| near(0.1, 0.04)).unwrap_or((rot * 1000.0).round() / 1000.0);
    rot.rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gerber::Label;
    use crate::lands::measure;
    use crate::library::Library;
    use nihilo_ir::Diags;

    /// Pads as the reader would find them for a pattern at a place.
    pub fn stamp(f: &Footprint, at: Point, rot: f64, layer: Face, lands: &mut Vec<Land>, holes: &mut Vec<Hole>) {
        for (i, p) in f.pads.iter().enumerate() {
            let q = placed(at, rot, layer, (p.x, p.y));
            let spin = if layer == Face::Bottom { rot + 180.0 } else { rot };
            let hole = p.drill.map(|(w, h)| {
                let (long, d) = ((w - h).abs() / 2.0, w.min(h));
                let (x, y) = if w > h { (long, 0.0) } else { (0.0, long) };
                let end = |s: f64| placed(at, rot, layer, (p.x + s * x, p.y + s * y));
                holes.push(Hole {
                    from: end(-1.0),
                    to: end(1.0),
                    diameter: d,
                    plated: Some(p.kind.is_plated()),
                    function: None,
                    span: None,
                });
                holes.len() - 1
            });
            if !is_seen(f, i) {
                continue;
            }
            let ring = drawn(p.shape, q, p.w, p.h, spin).polygon(0.001);
            let (form, middle) = measure(&ring).unwrap();
            let layer = if hole.is_some() { Face::Top } else { layer };
            lands.push(Land { at: middle, layer, hole, ring, form, net: None, paste: p.paste, label: Label::default() });
        }
    }

    #[test]
    fn every_pattern_of_the_registry_is_found() {
        let library = Library::new(&nihilo_lang::Project::detached(), &mut Diags::default());
        let (mut lands, mut holes) = (Vec::new(), Vec::new());
        let mut truth = Vec::new();
        let mut n = 0.0;
        for t in &library.types {
            for f in &t.def.footprints {
                for (rot, layer) in [(0.0, Face::Top), (90.0, Face::Bottom), (37.0, Face::Top), (213.7, Face::Bottom), (315.0, Face::Top)] {
                    // So far apart that nothing within reach belongs to a neighbour.
                    let at = (100.0 * f64::floor(n / 12.0) + 0.123, 100.0 * (n % 12.0) - 0.456);
                    stamp(f, at, rot, layer, &mut lands, &mut holes);
                    truth.push((f, at, rot, layer));
                    n += 1.0;
                }
            }
        }
        let field = Field::new(&lands, &holes);
        for (f, at, rot, layer) in truth {
            // The holder of three cells has both of its pads at one end, 27 mm from the middle.
            let reach = f.pads.iter().map(|p| p.x.hypot_(p.y) + 1.0).fold(20.0, f64::max);
            let found = field.fits(f, SAME, Where::Near(at, reach), &|_| true);
            // Plated holes are the same from both sides.
            // A round pad has no angle.
            let round = f.pads.len() == 1;
            let right = |x: &&Fit| distance(x.at, at) < 0.002 && (round || turn(x.rot, rot).abs() < 0.02) && x.layer == layer;
            assert_eq!(found.iter().filter(right).count(), 1, "{} at {rot} {layer:?}: {found:?}", f.name);
            // Whatever else fits lies on the same pads.
            let ground = found.iter().find(right).unwrap().ground();
            assert!(found.iter().all(|x| x.ground() == ground), "{}: {found:?}", f.name);
        }
    }
}
