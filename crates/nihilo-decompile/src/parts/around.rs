//! Pads around a place on the list, and what speaks for and against some of them being
//! one part.

use super::Finder;
use super::promise::{Distances, Promise, distances, promise};
use super::set::Set;
use crate::geometry::distance;
use crate::lands::Land;
use nihilo_geom::{Point, Rect};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Face, sin_cos_deg};
use std::collections::BTreeSet;

/// Pads of a part are not further from its place than this.
const REACH_MM: f64 = 100.0;
/// Pads as close as this to a place on the list are for the part that is there.
const CLOSE_MM: f64 = 3.0;
/// Coordinates that mean the same line or the same point.
const EDGE_MM: f64 = 0.05;
pub const POINT_MM: f64 = 0.1;
/// Pads in a row are not further apart than this, in sizes of a pad, and those of the
/// next row not further than this, in distances of the first.
const ROW: f64 = 2.5;
const AS_CLOSE: f64 = 1.25;
/// Ways to divide pads that are tried on other parts with the same footprint, and how
/// much worse than the best they may be.
const TRIED: usize = 6;
const MARGIN: f64 = 15.0;

// Points against pads being one part.
/// Others of the same kind lie between them or next to them, or others of another kind.
pub const TWIN: f64 = 25.0;
const STRANGER: f64 = 20.0;
/// They are of one more kind.
const KIND: f64 = 4.0;
/// They lie to one side of the place on the list.
const ASKEW: f64 = 20.0;
/// There is only one.
const ALONE: f64 = 25.0;
/// None is as far from another as the name of the footprint says.
const ASTRAY: f64 = 25.0;
/// There are two, and both are on the same net.
const BRIDGE: f64 = 15.0;
/// The place is at one of the corners, and what is known to hold connectors is on both
/// ends of the others.
const CORNER: f64 = 4.0;
const HELD: f64 = -6.0;
/// Others belong to them by where they lie: the two sides that a square chip lacks, or what holds a connector.
const LEFT: f64 = 8.0;
/// One that is left out lies on one of them: they are one piece of metal.
const SOLDERED: f64 = 20.0;

/// What holds a connector is not further than this from the line of its pins.
const HOLDER_MM: f64 = 10.0;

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
    /// For every pad those that lie on it.
    over: Vec<Set>,
    /// Those with a plated hole.
    holes: Set,
    /// Pads that are closest to the place of another part.
    others: Set,
    /// The one that the list calls the first.
    first: Option<usize>,
    pub promise: Option<Promise>,
    apart: Vec<Apart>,
}

/// Pads as far from one as the name of the footprint has them.
struct Apart {
    /// Next to it, and those that are closer.
    at_pitch: Option<(Set, Set)>,
    /// In the other row.
    across: Option<Set>,
}

/// Where the place on the list lies among the pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Seat {
    /// If not there, the more it costs.
    Middle,
    Corner,
    /// As a corner, and pads of another kind are on both sides of the others.
    Held,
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
    6.0 * reach.ln_1p_()
}

impl Around {
    pub fn new(finder: &Finder, i: usize) -> Option<Around> {
        let (spot, l) = (finder.spots[i], &finder.list[i]);
        let at = spot.at?;
        let land = |l: &usize| &finder.field.lands[*l];
        let side = l.side.unwrap_or(Face::Top);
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
        let half: Vec<(f64, f64)> = half.collect();
        let n = 0..lands.len();
        let like: Vec<Set> = n.clone().map(|a| n.clone().filter(|b| alike(land(&lands[a]), land(&lands[*b]))).collect()).collect();
        Some(Around {
            first: spot.first.and_then(|p| n.clone().find(|k| distance(land(&lands[*k]).at, p) < POINT_MM)),
            nets: lands.iter().map(|l| land(l).net).collect(),
            promise: promise(l),
            next: closest(&points, &like),
            mirrored: mirrored(&points, &like),
            others: of_others(finder, i, &lands),
            apart: apart(&points, distances(l)),
            holes: n.clone().filter(|k| land(&lands[*k]).hole.is_some()).collect(),
            lands,
            over: over(&points, &half),
            half,
            like,
            points,
        })
    }

    /// Ways to take the pads in a rectangle around the place, or with a corner there,
    /// or those of one kind among them; the best first.
    pub fn divided(&self) -> Vec<Candidate> {
        let mut all = self.candidates();
        // The place is the middle of all that a part has: pads to one side of it, which make up a centred whole with
        // others that are left, are half of a connector.
        let halves: Vec<bool> = all.iter().map(|a| all.iter().any(|b| self.is_half(a, b))).collect();
        all.iter_mut().zip(halves).filter(|(_, half)| *half).for_each(|(a, _)| a.against += LEFT);
        all.sort_by(|a, b| a.cost().total_cmp(&b.cost()));
        all
    }

    fn is_half(&self, a: &Candidate, b: &Candidate) -> bool {
        let (more, less) = (b.pads.without(a.pads), a.pads.without(b.pads));
        let is_likely = b.against < a.against + KIND;
        is_likely && less.is_empty() && !more.is_empty() && !self.is_cornered(a.pads) && self.askew(b.pads) + 1.0 < self.askew(a.pads)
    }

    fn candidates(&self) -> Vec<Candidate> {
        let mut best: Vec<Candidate> = Vec::new();
        let mut known: BTreeSet<(Set, Seat)> = BTreeSet::new();
        // Whatever costs more than this is of no use.
        let limit = |best: &[Candidate]| match best {
            [] => f64::INFINITY,
            [first, ..] => first.cost() + best.get(TRIED - 1).map_or(MARGIN, |last| (last.cost() - first.cost()).min(MARGIN)),
        };
        let mut from = -1.0;
        for to in [4.0, 8.0, 16.0, 32.0, 64.0, 128.0] {
            let most = self.promise.map_or(Set::SIZE, |p| p.most(limit(&best)));
            for (reach, seat, inside) in self.rectangles(from, to, most) {
                let left = limit(&best) - spread(reach);
                if left <= 0.0 {
                    return best;
                }
                if !known.insert((inside, seat)) {
                    continue;
                }
                let (inside, seat) = if seat == Seat::Middle { (inside, seat) } else { self.completed(inside) };
                let judged = match seat {
                    Seat::Middle => false,
                    // Around the place they were judged as if it were a corner, too.
                    Seat::Corner => known.contains(&(inside, Seat::Middle)),
                    Seat::Held => !known.insert((inside, seat)),
                };
                if judged {
                    continue;
                }
                let kinds = self.kinds(inside, left);
                let alone = kinds.iter().copied().filter(|k| kinds.len() > 1 && known.insert((*k, Seat::Middle))).map(|k| (k, seat));
                let mut choices: Vec<(Set, Seat)> = std::iter::once((inside, seat)).chain(alone).collect();
                // The place of a connector may be the middle of its pins, not of all that it has.
                if seat == Seat::Middle {
                    let held = kinds.iter().filter_map(|k| Some(k.or(self.holders(*k)?))).find(|h| h.without(inside).is_empty());
                    let whole = inside.without(self.beside(self.main(inside)));
                    choices.extend(Some(whole).filter(|w| known.insert((*w, seat))).map(|w| (w, seat)));
                    choices.extend(held.filter(|h| known.insert((*h, Seat::Held))).map(|h| (h, Seat::Held)));
                }
                for (pads, seat) in choices {
                    // A part that is placed by a corner has a pad there: the nearest.
                    if self.first.is_some_and(|f| !pads.has(f)) || seat != Seat::Middle && !pads.has(0) {
                        continue;
                    }
                    let Some(against) = self.unlikely(pads, seat, limit(&best) - spread(reach)) else { continue };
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
    /// the nearest first. Those that hold too many are left out.
    fn rectangles(&self, from: f64, to: f64, most: usize) -> Vec<(f64, Seat, Set)> {
        let mut out: Vec<(f64, Seat, Set)> = Vec::new();
        let there = self.points.partition_point(|p| p.0.hypot_(p.1) <= to + 2.0 * EDGE_MM);
        // Quadrants that a rectangle reaches into: all, or one or two of them.
        for (xs, ys) in [
            ((-1.0, 1.0), (-1.0, 1.0)),
            ((0.0, 1.0), (-1.0, 0.0)),
            ((0.0, 1.0), (0.0, 1.0)),
            ((-1.0, 0.0), (-1.0, 0.0)),
            ((-1.0, 0.0), (0.0, 1.0)),
        ] {
            let seat = if xs.0 < 0.0 && xs.1 > 0.0 { Seat::Middle } else { Seat::Corner };
            if seat == Seat::Corner && self.points.first().is_none_or(|p| p.0.hypot_(p.1) >= POINT_MM) {
                continue;
            }
            let rows = strips(&self.points[..there], |p| p.1, ys);
            for (w, column) in strips(&self.points[..there], |p| p.0, xs) {
                for (h, row) in &rows {
                    let (reach, inside) = (w.hypot_(*h), column.and(*row));
                    if reach > to || inside.len() > most {
                        break;
                    }
                    if from < reach && !inside.is_empty() {
                        out.push((reach, seat, inside));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// Pads that are not around the place but to one side of it, with those that the
    /// other half has as well: what holds a connector is on both ends, and its place may
    /// be the first pin.
    fn completed(&self, pads: Set) -> (Set, Seat) {
        let main = self.like[pads.iter().next().unwrap_or(0)].and(pads);
        let others = pads.without(main);
        let Some(room) = Rect::around(main.iter().map(|k| self.points[k])).filter(|_| main.len() >= 3 && !others.is_empty()) else {
            return (pads, Seat::Corner);
        };
        let twice = (room.min.0 + room.max.0, room.min.1 + room.max.1);
        for across in [true, false] {
            let image = |p: Point| if across { (twice.0 - p.0, p.1) } else { (p.0, twice.1 - p.1) };
            let partner = |k: usize| self.like[k].iter().find(|o| distance(self.points[*o], image(self.points[k])) < POINT_MM);
            let is_whole = main.iter().all(|k| partner(k).is_some_and(|o| main.has(o)));
            let partners: Option<Vec<usize>> = others.iter().map(partner).collect();
            if let Some(partners) = partners.filter(|_| is_whole)
                && others.iter().zip(&partners).any(|(a, b)| a != *b)
            {
                return (pads.or(partners.into_iter().collect()), Seat::Held);
            }
        }
        (pads, Seat::Corner)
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
    fn unlikely(&self, pads: Set, seat: Seat, limit: f64) -> Option<f64> {
        let mut cost = self.promise.map_or(0.0, |p| p.broken(pads.len()).min(p.broken(self.pieces(pads))));
        if pads.len() == 1 && self.kept(pads).is_none() {
            cost += ALONE;
        }
        if !self.others.and(pads).is_empty() {
            cost += TWIN;
        }
        if cost > limit {
            return None;
        }
        cost += KIND * (self.kinds(pads, limit).len() as f64 - 1.0) + self.astray(pads);
        cost += match seat {
            Seat::Middle if self.is_cornered(pads) => self.askew(pads).min(CORNER),
            Seat::Middle => self.askew(pads),
            Seat::Corner => CORNER,
            Seat::Held => HELD,
        };
        if self.is_bridge(pads) {
            cost += BRIDGE;
        }
        if cost > limit {
            return None;
        }
        if self.leaves(pads) {
            cost += LEFT;
        }
        if pads.iter().any(|k| !self.over[k].without(pads).is_empty()) {
            cost += SOLDERED;
        }
        let weight = self.weight(pads);
        let between = self.within(self.room(pads)).without(pads);
        let alike = |k: usize| !self.like[k].and(pads).is_empty();
        let main = self.main(pads);
        // What holds the next connector is as close as it likes.
        let holds = |k: usize| main.len() >= 3 && !main.has(k) && self.like[k].and(pads).len() == 2;
        if pads.iter().any(|k| !holds(k) && self.goes_on(pads, k)) || between.iter().any(alike) {
            cost += weight * TWIN;
        } else if !between.without(self.beside(main)).is_empty() {
            cost += weight * STRANGER;
        }
        (cost <= limit).then_some(cost)
    }

    /// The two pads that hold a connector: alike, on both ends of its row and as far from the place, which is the
    /// middle of the row. None if there are more of that kind.
    fn holders(&self, row: Set) -> Option<Set> {
        if row.len() < 2 {
            return None;
        }
        let free = (0..self.points.len()).filter(|k| !row.has(*k) && !self.others.has(*k));
        let free: Set = free.collect();
        for across in [true, false] {
            let along = |k: usize| if across { self.points[k].0 } else { self.points[k].1 };
            let aside = |k: usize| if across { self.points[k].1 } else { self.points[k].0 };
            let end = row.iter().map(|k| along(k).abs()).fold(0.0, f64::max);
            let is_row = end > POINT_MM
                && row.without(self.mirrored[usize::from(!across)]).is_empty()
                && row.iter().all(|k| aside(k).abs() < POINT_MM);
            if !is_row {
                continue;
            }
            let pitch = row.iter().map(|k| self.next[k].0).fold(f64::INFINITY, f64::min);
            let near = |k: &usize| (end + EDGE_MM..end + 2.0 * pitch).contains(&along(*k).abs()) && aside(*k).abs() < HOLDER_MM;
            let ends: Set = free.iter().filter(near).collect();
            let pair = |k: usize| ends.and(self.like[k]).iter().find(|o| distance(self.points[*o], self.image(k, across)) < POINT_MM);
            let mut pairs = ends.iter().filter_map(|k| pair(k).filter(|o| k < *o).map(|o| (k, o)));
            if let (Some((a, b)), None) = (pairs.next(), pairs.next())
                && ends.and(self.like[a]).len() == 2
            {
                return Some([a, b].into_iter().collect());
            }
        }
        None
    }

    fn image(&self, k: usize, across: bool) -> Point {
        let p = self.points[k];
        if across { (-p.0, p.1) } else { (p.0, -p.1) }
    }

    /// Whether pads are left out that look as if they belonged to these.
    fn leaves(&self, pads: Set) -> bool {
        let main = self.main(pads);
        self.holders(main).is_some_and(|h| !h.without(pads).is_empty()) || self.sides(main).without(pads).len() >= 4
    }

    /// How many pads there are if those that lie on each other are one.
    fn pieces(&self, pads: Set) -> usize {
        let (mut left, mut pieces) = (pads, 0);
        while let Some(first) = left.iter().next() {
            let mut piece: Set = std::iter::once(first).collect();
            loop {
                let more = piece.iter().map(|k| self.over[k].and(left)).fold(piece, Set::or);
                if more.without(piece).is_empty() {
                    break;
                }
                piece = more;
            }
            left = left.without(piece);
            pieces += 1;
        }
        pieces
    }

    /// The kind of which there are most.
    fn main(&self, pads: Set) -> Set {
        pads.iter().map(|k| self.like[k].and(pads)).max_by_key(|m| m.len()).unwrap_or_default()
    }

    /// Single holes beside a row of pads without any, which has the place in its middle: for a needle or a wire.
    fn beside(&self, main: Set) -> Set {
        let Some(k) = main.iter().next().filter(|k| main.len() >= 3 && !self.holes.has(*k)) else { return Set::default() };
        let Some(axis) = [0, 1].into_iter().find(|a| main.without(self.mirrored[*a]).is_empty()) else { return Set::default() };
        self.holes.without(self.like[k]).without(self.mirrored[axis])
    }

    /// Pads around the same place that are like these, but turned by a quarter.
    fn sides(&self, main: Set) -> Set {
        let Some(k) = main.iter().next().filter(|_| main.len() >= 8) else { return Set::default() };
        let (w, h) = self.half[k];
        let turned = |o: &usize| (self.half[*o].0 - h).abs() < EDGE_MM && (self.half[*o].1 - w).abs() < EDGE_MM;
        if (w - h).abs() < EDGE_MM {
            return Set::default();
        }
        let far = |k: usize| self.points[k].0.hypot_(self.points[k].1);
        let reach = main.iter().map(far).fold(0.0, f64::max) * AS_CLOSE;
        self.like[k].and(self.mirrored[2]).without(self.others).iter().filter(|o| far(*o) < reach).filter(turned).collect()
    }

    fn kept(&self, pads: Set) -> Option<Promise> {
        self.promise.filter(|p| p.kept(pads.len()))
    }

    /// How much it counts that others lie between the pads or next to them: with all
    /// the pads that it should have, a part may well stand over others or beside its
    /// like.
    pub fn weight(&self, pads: Set) -> f64 {
        match self.kept(pads) {
            Some(Promise { sure: true, .. }) => 0.25,
            Some(_) => 0.4,
            None => 1.0,
        }
    }

    /// Two pads on one net are rarely one part.
    fn is_bridge(&self, pads: Set) -> bool {
        let mut nets = pads.iter().map(|k| self.nets[k]);
        matches!((nets.next(), nets.next(), nets.next()), (Some(Some(a)), Some(Some(b)), None) if a == b)
    }

    /// How many pads are not as far apart as the name of the footprint says.
    fn astray(&self, pads: Set) -> f64 {
        let none = |s: Set| s.and(pads).is_empty();
        let is_astray = |k: &usize| {
            let Apart { at_pitch, across } = &self.apart[*k];
            at_pitch.is_some_and(|(at, closer)| none(at) || !none(closer)) || across.is_some_and(none)
        };
        ASTRAY * pads.iter().filter(is_astray).count() as f64 / pads.len() as f64
    }

    /// Whether the place is the nearest pad, and that is at a corner or an end.
    fn is_cornered(&self, pads: Set) -> bool {
        let at_place = pads.has(0) && distance(self.points[0], (0.0, 0.0)) < POINT_MM;
        let ends = |of: fn(Point) -> f64| {
            let (low, high) = pads.iter().map(|k| of(self.points[k])).fold((0.0_f64, 0.0_f64), |a, v| (a.0.min(v), a.1.max(v)));
            low > -POINT_MM || high < POINT_MM
        };
        at_place && ends(|p| p.0) && ends(|p| p.1)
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
        closest < if own.is_finite() { AS_CLOSE * own } else { alone }
    }
}

/// Whether two pads look like pads of one part.
pub fn alike(a: &Land, b: &Land) -> bool {
    let size = |l: &Land| (l.form.w.min(l.form.h), l.form.w.max(l.form.h));
    a.hole.is_some() == b.hole.is_some() && distance(size(a), size(b)) < 0.1
}

/// For every point the distance to the closest one like it, and those that are about as
/// close.
fn closest(points: &[Point], like: &[Set]) -> Vec<(f64, Set)> {
    let of = |a: usize| {
        let far = |b: &usize| distance(points[a], points[*b]);
        let others = || like[a].iter().filter(move |b| *b != a);
        let closest = others().map(|b| far(&b)).fold(f64::INFINITY, f64::min);
        (closest, others().filter(|b| far(b) < AS_CLOSE * closest).collect())
    };
    (0..points.len()).map(of).collect()
}

/// For every pad those that lie on it or touch it.
fn over(points: &[Point], half: &[(f64, f64)]) -> Vec<Set> {
    let meets = |a: usize, b: usize| {
        let far = ((points[a].0 - points[b].0).abs(), (points[a].1 - points[b].1).abs());
        far.0 < half[a].0 + half[b].0 + EDGE_MM && far.1 < half[a].1 + half[b].1 + EDGE_MM
    };
    (0..points.len()).map(|a| (0..points.len()).filter(|b| *b != a && meets(a, *b)).collect()).collect()
}

/// The points that have one like them on the other side: left and right, up and down,
/// both.
fn mirrored(points: &[Point], like: &[Set]) -> [Set; 3] {
    [(-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(sx, sy)| {
        let meets = |a: usize, b: usize| distance(points[b], (sx * points[a].0, sy * points[a].1)) < POINT_MM;
        (0..points.len()).filter(|a| like[*a].iter().any(|b| meets(*a, b))).collect()
    })
}

/// For every point those at the distances that the name of the footprint tells.
fn apart(points: &[Point], Distances { pitch, rows }: Distances) -> Vec<Apart> {
    let of = |a: usize| {
        let all = |of: &dyn Fn(f64) -> bool| (0..points.len()).filter(|b| *b != a && of(distance(points[a], points[*b]))).collect();
        let at = |d: f64| all(&|far| (far - d).abs() < EDGE_MM);
        Apart { at_pitch: pitch.map(|p| (at(p), all(&|far| far < p - EDGE_MM))), across: rows.map(at) }
    };
    (0..points.len()).map(of).collect()
}

/// Pads that are closest to the place of another part on the list which has none yet.
fn of_others(finder: &Finder, i: usize, lands: &[usize]) -> Set {
    let Some(own) = finder.spots[i].at else { return Set::default() };
    let side = finder.list[i].side.unwrap_or(Face::Top);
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
