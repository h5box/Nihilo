//! Pads around a place on the list, and what speaks for and against some of them being
//! one part.

use super::Finder;
use super::promise::{Promise, pitch_of, promise};
use super::set::Set;
use crate::geometry::distance;
use crate::lands::Land;
use nihilo_geom::{Point, Rect};
use nihilo_ir::{Layer, sin_cos_deg};
use std::collections::BTreeSet;

/// Pads of a part are not further from its place than this.
const REACH_MM: f64 = 100.0;
/// Pads as close as this to a place on the list are for the part that is there.
const CLOSE_MM: f64 = 3.0;
/// Coordinates that mean the same line or the same point.
const EDGE_MM: f64 = 0.05;
pub const POINT_MM: f64 = 0.1;
/// Pads in a row are not further apart than this, in sizes of a pad.
const ROW: f64 = 2.5;
/// Ways to divide pads that are tried on other parts with the same footprint, and how
/// much worse than the best they may be.
const TRIED: usize = 6;
const MARGIN: f64 = 15.0;

// Points against pads being one part.
/// They are of one more kind.
const KIND: f64 = 4.0;
/// Others of the same kind lie between them or next to them, or others of another kind.
const TWIN: f64 = 25.0;
const STRANGER: f64 = 20.0;
/// They lie to one side of the place on the list.
const ASKEW: f64 = 20.0;
/// There is only one.
const ALONE: f64 = 25.0;
/// None is as far from another as the name of the footprint says.
const ASTRAY: f64 = 25.0;
/// There are two, and both are on the same net.
const BRIDGE: f64 = 15.0;

/// The free pads around a place, the nearest first. Sets hold their indices.
pub struct Around {
    pub lands: Vec<usize>,
    /// Where they are, seen from the place along the angle on the list, and half
    /// their size.
    points: Vec<Point>,
    half: Vec<(f64, f64)>,
    /// For every pad all that look like it, itself included.
    like: Vec<Set>,
    /// For every pad the distance to the closest one like it, and those that are
    /// about as close.
    next: Vec<(f64, Set)>,
    nets: Vec<Option<usize>>,
    /// Pads with a counterpart on the other side: left and right, up and down, both.
    mirrored: [Set; 3],
    /// Pads that are closest to the place of another part.
    others: Set,
    /// The one that the list calls the first.
    first: Option<usize>,
    pub promise: Option<Promise>,
    /// For every pad those at the distance that the list promises, and those that
    /// are closer.
    apart: Option<Vec<(Set, Set)>>,
}

/// Pads that may belong to one part.
pub struct Candidate {
    /// How far they reach from the place, in mm.
    reach: f64,
    /// What speaks against them.
    pub against: f64,
    pub pads: Set,
}

impl Candidate {
    pub fn cost(&self) -> f64 {
        spread(self.reach) + self.against
    }
}

/// The larger the area, the more it costs: as much for a chip that is twice the size of
/// another as for a connector that is.
fn spread(reach: f64) -> f64 {
    6.0 * reach.ln_1p()
}

impl Around {
    pub fn new(finder: &Finder, i: usize) -> Option<Around> {
        let (spot, l) = (finder.spots[i], &finder.list[i]);
        let at = spot.at?;
        let land = |l: &usize| &finder.field.lands[*l];
        let side = l.side.unwrap_or(Layer::Top);
        let possible = |l: &usize| finder.owner[*l].is_none() && (land(l).hole.is_some() || land(l).layer == side);
        let mut lands: Vec<usize> = finder.field.near(at, REACH_MM).into_iter().filter(possible).collect();
        lands.sort_by(|a, b| distance(land(a).at, at).total_cmp(&distance(land(b).at, at)));
        lands.truncate(Set::SIZE);
        // Nobody knows yet how the list counts angles, but both signs and quarters
        // more or less give the same rectangles.
        let (s, c) = sin_cos_deg(l.rot.unwrap_or(0.0));
        let seen = |p: Point| {
            let d = (p.0 - at.0, p.1 - at.1);
            (c * d.0 + s * d.1, c * d.1 - s * d.0)
        };
        let points: Vec<Point> = lands.iter().map(|l| seen(land(l).at)).collect();
        let half = lands.iter().zip(&points).map(|(l, p)| {
            let far = |of: fn(Point) -> f64, m: f64| land(l).ring.iter().map(|q| (of(seen(*q)) - m).abs()).fold(0.0, f64::max);
            (far(|q| q.0, p.0), far(|q| q.1, p.1))
        });
        let half = half.collect();
        let size = |l: &Land| (l.form.w.min(l.form.h), l.form.w.max(l.form.h));
        let alike = |a: &Land, b: &Land| a.hole.is_some() == b.hole.is_some() && distance(size(a), size(b)) < 0.1;
        let n = 0..lands.len();
        let like: Vec<Set> = n.clone().map(|a| n.clone().filter(|b| alike(land(&lands[a]), land(&lands[*b]))).collect()).collect();
        Some(Around {
            first: spot.first.and_then(|p| n.clone().find(|k| distance(land(&lands[*k]).at, p) < POINT_MM)),
            nets: lands.iter().map(|l| land(l).net).collect(),
            promise: promise(l),
            next: closest(&points, &like),
            mirrored: mirrored(&points, &like),
            others: of_others(finder, i, &lands),
            apart: pitch_of(l).map(|pitch| apart(&points, pitch)),
            lands,
            half,
            like,
            points,
        })
    }

    /// Ways to take the pads in a rectangle around the place, or with a corner there,
    /// or those of one kind among them; the best first.
    pub fn divided(&self) -> Vec<Candidate> {
        let mut best: Vec<Candidate> = Vec::new();
        let mut known: BTreeSet<Set> = BTreeSet::new();
        // Whatever costs more than this is of no use.
        let limit = |best: &[Candidate]| match best {
            [] => f64::INFINITY,
            [first, ..] => first.cost() + best.get(TRIED - 1).map_or(MARGIN, |last| (last.cost() - first.cost()).min(MARGIN)),
        };
        let mut from = -1.0;
        for to in [4.0, 8.0, 16.0, 32.0, 64.0, 128.0] {
            let most = self.promise.map_or(Set::SIZE, |p| p.most(limit(&best)));
            for (reach, centred, inside) in self.rectangles(from, to, most) {
                let left = limit(&best) - spread(reach);
                if left <= 0.0 {
                    return best;
                }
                if !known.insert(inside) {
                    continue;
                }
                let kinds = self.kinds(inside, left);
                let alone = kinds.iter().copied().filter(|_| kinds.len() > 1);
                for pads in std::iter::once(inside).chain(alone.filter(|k| known.insert(*k)).collect::<Vec<_>>()) {
                    // A part that is placed by a corner has a pad there: the nearest.
                    if self.first.is_some_and(|f| !pads.has(f)) || !centred && !pads.has(0) {
                        continue;
                    }
                    let Some(against) = self.unlikely(pads, centred, limit(&best) - spread(reach)) else { continue };
                    let new = Candidate { reach, against, pads };
                    best.insert(best.partition_point(|b| b.cost() <= new.cost()), new);
                    best.truncate(TRIED);
                }
            }
            from = to;
        }
        best
    }

    /// The pads in all rectangles with a corner between two distances from the place,
    /// the nearest first; whether they have their middle there. Those that hold too
    /// many are left out.
    fn rectangles(&self, from: f64, to: f64, most: usize) -> Vec<(f64, bool, Set)> {
        let mut out: Vec<(f64, bool, Set)> = Vec::new();
        let there = self.points.partition_point(|p| p.0.hypot(p.1) <= to + 2.0 * EDGE_MM);
        // Quadrants that a rectangle reaches into: all, or one or two of them.
        for (xs, ys) in [
            ((-1.0, 1.0), (-1.0, 1.0)),
            ((0.0, 1.0), (-1.0, 0.0)),
            ((0.0, 1.0), (0.0, 1.0)),
            ((-1.0, 0.0), (-1.0, 0.0)),
            ((-1.0, 0.0), (0.0, 1.0)),
        ] {
            let centred = xs.0 < 0.0 && xs.1 > 0.0;
            if !centred && self.points.first().is_none_or(|p| p.0.hypot(p.1) >= POINT_MM) {
                continue;
            }
            let rows = strips(&self.points[..there], |p| p.1, ys);
            for (w, column) in strips(&self.points[..there], |p| p.0, xs) {
                for (h, row) in &rows {
                    let (reach, inside) = (w.hypot(*h), column.and(*row));
                    if reach > to || inside.len() > most {
                        break;
                    }
                    if from < reach && !inside.is_empty() {
                        out.push((reach, centred, inside));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// The pads divided by what they look like. What is in more kinds than the limit
    /// allows is left out.
    fn kinds(&self, pads: Set, limit: f64) -> Vec<Set> {
        let most = 2 + (limit.min(1000.0) / KIND) as usize;
        let mut out = Vec::new();
        let mut rest = pads;
        while let Some(k) = rest.iter().next().filter(|_| out.len() < most) {
            out.push(self.like[k].and(rest));
            rest = rest.without(self.like[k]);
        }
        out
    }

    /// The area that pads take.
    fn room(&self, pads: Set) -> Rect {
        let grown = |k: usize| {
            let (p, (w, h)) = (self.points[k], self.half[k]);
            [(p.0 - w, p.1 - h), (p.0 + w, p.1 + h)]
        };
        Rect::around(pads.iter().flat_map(grown)).unwrap_or(Rect { min: (0.0, 0.0), max: (0.0, 0.0) })
    }

    fn within(&self, room: Rect) -> Set {
        let within = |p: Point| room.min.0 < p.0 && p.0 < room.max.0 && room.min.1 < p.1 && p.1 < room.max.1;
        (0..self.points.len()).filter(|k| within(self.points[*k])).collect()
    }

    /// Pads that have a say in whether a candidate is a good one.
    pub fn concerned(&self, pads: Set) -> impl Iterator<Item = usize> {
        let near = self.within(self.room(pads).grown(3.0));
        pads.iter().map(|k| self.next[k].1).fold(pads.or(near), Set::or).iter().map(|k| self.lands[k])
    }

    /// What speaks against pads belonging to one part; None if that is more than the
    /// limit. What is easy to find out comes first.
    fn unlikely(&self, pads: Set, centred: bool, limit: f64) -> Option<f64> {
        let kept = self.promise.filter(|p| p.pads == pads.len());
        let mut cost = self.promise.map_or(0.0, |p| p.broken(pads.len()));
        if pads.len() == 1 && kept.is_none() {
            cost += ALONE;
        }
        if !self.others.and(pads).is_empty() {
            cost += TWIN;
        }
        if cost > limit {
            return None;
        }
        cost += KIND * (self.kinds(pads, limit).len() as f64 - 1.0) + self.astray(pads);
        cost += if centred { self.askew(pads) } else { ASKEW / 5.0 };
        if self.is_bridge(pads) {
            cost += BRIDGE;
        }
        if cost > limit {
            return None;
        }
        // With all the pads that it should have, a part may well stand over others or
        // beside its like.
        let weight = match kept {
            Some(Promise { sure: true, .. }) => 0.25,
            Some(_) => 0.4,
            None => 1.0,
        };
        let between = self.within(self.room(pads)).without(pads);
        let alike = |k: usize| !self.like[k].and(pads).is_empty();
        if pads.iter().any(|k| self.goes_on(pads, k)) || between.iter().any(alike) {
            cost += weight * TWIN;
        } else if !between.is_empty() {
            cost += weight * STRANGER;
        }
        (cost <= limit).then_some(cost)
    }

    /// Two pads on one net are rarely one part.
    fn is_bridge(&self, pads: Set) -> bool {
        let mut nets = pads.iter().map(|k| self.nets[k]);
        matches!((nets.next(), nets.next(), nets.next()), (Some(Some(a)), Some(Some(b)), None) if a == b)
    }

    /// How many pads are not as far apart as the name of the footprint says.
    fn astray(&self, pads: Set) -> f64 {
        let Some(apart) = &self.apart else { return 0.0 };
        let is_astray = |k: &usize| apart[*k].0.and(pads).is_empty() || !apart[*k].1.and(pads).is_empty();
        ASTRAY * pads.iter().filter(is_astray).count() as f64 / pads.len() as f64
    }

    /// How far pads are from having the place in their middle, and each a counterpart
    /// on the other side.
    fn askew(&self, pads: Set) -> f64 {
        let alone = |m: &Set| pads.without(*m).len() as f64 / pads.len() as f64;
        let share = self.mirrored.iter().map(alone).fold(f64::INFINITY, f64::min);
        let own = Rect::around(pads.iter().map(|k| self.points[k])).unwrap_or(Rect { min: (0.0, 0.0), max: (0.0, 0.0) });
        let off = (own.min.0 + own.max.0).abs() / 2.0 + (own.min.1 + own.max.1).abs() / 2.0;
        ASKEW * share.max(off / 2.0).min(1.0)
    }

    /// Whether a row of pads that one of them is in goes on without them: a pad like it
    /// is as close as they are.
    fn goes_on(&self, pads: Set, k: usize) -> bool {
        let (closest, next) = self.next[k];
        if next.without(pads).is_empty() {
            return false;
        }
        let far = |o: usize| distance(self.points[o], self.points[k]);
        let own = pads.iter().filter(|o| *o != k).map(far).fold(f64::INFINITY, f64::min);
        let alone = ROW * 2.0 * self.half[k].0.max(self.half[k].1);
        closest < if own.is_finite() { 1.1 * own } else { alone }
    }
}

/// For every point the distance to the closest one like it, and those that are about as
/// close.
fn closest(points: &[Point], like: &[Set]) -> Vec<(f64, Set)> {
    let of = |a: usize| {
        let far = |b: &usize| distance(points[a], points[*b]);
        let others = || like[a].iter().filter(move |b| *b != a);
        let closest = others().map(|b| far(&b)).fold(f64::INFINITY, f64::min);
        (closest, others().filter(|b| far(b) < 1.1 * closest).collect())
    };
    (0..points.len()).map(of).collect()
}

/// The points that have one like them on the other side: left and right, up and down,
/// both.
fn mirrored(points: &[Point], like: &[Set]) -> [Set; 3] {
    [(-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(sx, sy)| {
        let meets = |a: usize, b: usize| distance(points[b], (sx * points[a].0, sy * points[a].1)) < POINT_MM;
        (0..points.len()).filter(|a| like[*a].iter().any(|b| meets(*a, b))).collect()
    })
}

/// For every point those at a distance, and those that are closer.
fn apart(points: &[Point], pitch: f64) -> Vec<(Set, Set)> {
    let off = |a: usize, b: usize| distance(points[a], points[b]) - pitch;
    let all = |of: &dyn Fn(&usize) -> bool| (0..points.len()).filter(of).collect();
    let of = |a: usize| (all(&|b| off(a, *b).abs() < EDGE_MM), all(&|b| *b != a && off(a, *b) < -EDGE_MM));
    (0..points.len()).map(of).collect()
}

/// Pads that are closest to the place of another part on the list which has none yet.
fn of_others(finder: &Finder, i: usize, lands: &[usize]) -> Set {
    let Some(own) = finder.spots[i].at else { return Set::default() };
    let side = finder.list[i].side.unwrap_or(Layer::Top);
    let settled: BTreeSet<usize> = finder.parts.iter().filter_map(|p| p.listed).collect();
    let open = |k: usize| k != i && !settled.contains(&k) && finder.list[k].side.is_none_or(|s| s == side);
    let mut out = Set::default();
    for p in finder.spots.iter().enumerate().filter(|(k, _)| open(*k)).filter_map(|(_, s)| s.at) {
        let far = |k: usize| distance(finder.field.lands[lands[k]].at, p);
        let closest = (0..lands.len()).map(far).fold(CLOSE_MM, f64::min);
        let nearer = |k: usize| 2.0 * far(k) < distance(finder.field.lands[lands[k]].at, own);
        out = out.or((0..lands.len()).filter(|k| far(*k) < 1.1 * closest + EDGE_MM && nearer(*k)).collect());
    }
    out
}

/// The points between two lines, for all useful distances of these from the middle.
fn strips(points: &[Point], of: fn(&Point) -> f64, (from, to): (f64, f64)) -> Vec<(f64, Set)> {
    let mut sizes: Vec<f64> = points.iter().map(|p| of(p).abs()).chain([0.0]).collect();
    sizes.sort_by(f64::total_cmp);
    sizes.dedup_by(|a, b| (*a - *b).abs() < EDGE_MM);
    let between = |p: &Point, d: f64| from * d - EDGE_MM <= of(p) && of(p) <= to * d + EDGE_MM;
    sizes.into_iter().map(|d| (d, (0..points.len()).filter(|k| between(&points[*k], d)).collect())).collect()
}
