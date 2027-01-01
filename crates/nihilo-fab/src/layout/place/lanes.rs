//! Ways that want to stay free: those of large currents, and those of pairs, which run side by side
//! and straight or not at all. How much of the width that they need is taken by pads of others.

use super::super::demands::contact_mm2;
use super::model::{Item, Pose, at_origin};
use super::near::{Grid, Set};
use super::room::{Block, blocks};
use nihilo_geom::place::{self, Claim};
use nihilo_geom::{Point, classes};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Per millimetre that the pads of a part take from the width of a way. Of 48 boards with
/// bridges of 3 to 10 A 19 got too warm without this and the next number, 8 with them.
const NARROW: f64 = 2.0;
/// The same for the way of a pair. A part in its middle is a detour of both on the
/// board, and mostly the end of the pair.
const PARTED: f64 = 30.0;
/// Where the pads of a pair stand one behind the other on its way instead of side by side, or in
/// the other order than at its other end: both take a way of their own around the part.
const ACROSS: f64 = 15.0;
/// The two begin at pads that are further apart than they run: room on each side to come
/// together.
const JOINING_MM: f64 = 0.5;
/// Per millimetre of the way, beside what it costs as a track.
const LONG: f64 = 1.0;
/// Heat flows along the board as well: no way has to be wider.
const WIDEST_MM: f64 = 10.0;

/// Where the current of a net gets into the board, or where a pair ends or passes.
struct Stop {
    item: usize,
    /// The middle of the pads by stance, seen from the origin of the item.
    at: Vec<Point>,
    faces: [bool; 2],
    /// From the pads of the one net of a pair to those of the other, by stance, one long. Nothing
    /// for a current.
    order: Vec<Point>,
    /// A plug that fits both ways round has them in both orders: then only the line counts.
    either: bool,
    /// From the middle to where the two of a pair have come together, on their way out.
    lead: f64,
    /// A pair comes in on one side and leaves on the other, as at a protector.
    between: bool,
}

struct Lane {
    stops: Vec<Stop>,
    /// Half the width that it needs.
    half: f64,
    /// Per millimetre that is taken of it.
    price: f64,
    /// Copper that is in the way, with the distance it wants: by item, stance and face.
    others: Vec<Vec<[Vec<Block>; 2]>>,
}

pub struct Lanes {
    lanes: Vec<Lane>,
    /// For every item the lanes that it is a stop of.
    of: Vec<Vec<usize>>,
}

/// A piece of a way.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    from: Point,
    to: Point,
    faces: [bool; 2],
}

/// From stop to stop.
pub struct Way {
    pub pieces: Vec<Piece>,
    /// What its length costs, and how the stops stand along it.
    pub long: f64,
    /// Around all pieces.
    around: Block,
}

impl Lanes {
    /// Of all items; nothing flows through letters, and they are in nobody's way.
    pub fn new(d: &Design, items: &[Item]) -> Lanes {
        let heavy = d.nets.iter().enumerate().filter(|(n, net)| *n != d.ground && classes::is_solid(&d.board, &net.class));
        let currents = heavy.filter_map(|(n, net)| Lane::of_current(d, items, n, net.class.amps?));
        let lanes: Vec<Lane> = currents.chain(d.pairs.iter().filter_map(|p| Lane::of_pair(d, items, p))).collect();
        let on = |i: usize| (0..lanes.len()).filter(|l| lanes[*l].stops.iter().any(|s| s.item == i)).collect();
        Lanes { of: (0..items.len()).map(on).collect(), lanes }
    }

    pub fn len(&self) -> usize {
        self.lanes.len()
    }

    pub fn is_stop(&self, lane: usize, item: usize) -> bool {
        self.of.get(item).is_some_and(|l| l.contains(&lane))
    }

    /// The shortest tree from stop to stop, or the row in which a pair passes them.
    pub fn way(&self, lane: usize, poses: &[Pose]) -> Way {
        let lane = &self.lanes[lane];
        let at: Vec<Point> = lane.stops.iter().map(|s| shifted(s.at[poses[s.item].turn], &poses[s.item])).collect();
        let mut cost = 0.0;
        let pieces = lane.steps(&at).into_iter().map(|(from, to)| {
            let [a, b] = [from, to].map(|s| &lane.stops[s]);
            let both = [a.faces[0] && b.faces[0], a.faces[1] && b.faces[1]];
            let length = apart(at[from], at[to]);
            cost += LONG * length + PARTED * (a.lead + b.lead - length).max(0.0);
            if let (Some(p), Some(q)) = (a.order.get(poses[a.item].turn), b.order.get(poses[b.item].turn)) {
                cost += ACROSS * across(at[from], at[to], [*p, *q], a.either || b.either);
            }
            Piece { from: at[from], to: at[to], faces: if both == [false; 2] { [true; 2] } else { both } }
        });
        let pieces: Vec<Piece> = pieces.collect();
        let around = pieces.iter().map(Piece::bounds).reduce(Block::around).unwrap_or_default();
        Way { pieces, long: cost, around }
    }

    /// Adds all items that may take something of a way, and some more.
    pub fn beside(&self, lane: usize, way: &Way, grid: &Grid, into: &mut Set) {
        way.pieces.iter().for_each(|w| grid.gather(&w.bounds(), self.lanes[lane].half, into));
    }

    /// What an item costs that stands beside or in the way.
    pub fn taken(&self, lane: usize, way: &Way, item: usize, p: &Pose, hull: &Block) -> f64 {
        let lane = &self.lanes[lane];
        if hull.apart(&way.around) >= lane.half {
            return 0.0;
        }
        let stance = &lane.others[item][p.turn];
        let near = |w: &&Piece| hull.apart(&w.bounds()) < lane.half;
        let missing = |w: &Piece| {
            // On the side where more is free.
            let on = |face: usize| {
                let gaps = stance[face].iter().map(|b| w.gap(&b.shifted(p.x, p.y)));
                (lane.half - gaps.fold(lane.half, f64::min)).max(0.0)
            };
            (0..2).filter(|f| w.faces[*f]).map(on).fold(f64::INFINITY, f64::min)
        };
        lane.price * way.pieces.iter().filter(near).map(missing).sum::<f64>()
    }
}

impl Lane {
    /// Which stops follow each other.
    fn steps(&self, at: &[Point]) -> Vec<(usize, usize)> {
        let mut ends = (0..at.len()).filter(|s| !self.stops[*s].between);
        if let (true, Some(first), Some(last), None) = (ends.clone().count() < at.len(), ends.next(), ends.next(), ends.next()) {
            let mut rest: Vec<usize> = (0..at.len()).filter(|s| self.stops[*s].between).collect();
            let mut here = first;
            let mut out = Vec::with_capacity(at.len() - 1);
            while let Some(k) = (0..rest.len()).min_by(|a, b| apart(at[here], at[rest[*a]]).total_cmp(&apart(at[here], at[rest[*b]]))) {
                let next = rest.swap_remove(k);
                out.push((here, next));
                here = next;
            }
            out.push((here, last));
            return out;
        }
        let mut rest: Vec<(usize, f64, usize)> = (1..at.len()).map(|i| (i, apart(at[0], at[i]), 0)).collect();
        let mut out = Vec::with_capacity(rest.len());
        while let Some(k) = (0..rest.len()).min_by(|a, b| rest[*a].1.total_cmp(&rest[*b].1)) {
            let (to, _, from) = rest.swap_remove(k);
            out.push((from, to));
            for r in &mut rest {
                let d = apart(at[to], at[r.0]);
                if d < r.1 {
                    (r.1, r.2) = (d, to);
                }
            }
        }
        out
    }

    fn of_current(d: &Design, items: &[Item], net: NetId, amps: f64) -> Option<Lane> {
        let half = classes::width_for_mm(&d.board, Copper::TOP, amps).min(WIDEST_MM) / 2.0;
        Lane::new(d, items, &[net], (half, NARROW), |part| contact_mm2(d, part, net).is_some())
    }

    fn of_pair(d: &Design, items: &[Item], pair: &NetPair) -> Option<Lane> {
        let form = classes::pair_form(&d.board, Copper::TOP, pair.ohms);
        let half = form.width_mm + form.gap_mm / 2.0 + JOINING_MM;
        let has = |part: PartId, net: NetId| d.footprint(part).pads.iter().any(|p| d.pad_net(part, p) == Some(net));
        Lane::new(d, items, &pair.nets, (half, PARTED), |part| pair.nets.iter().all(|n| has(part, *n)))
    }

    /// `stops` tells which parts have to do with it.
    fn new(d: &Design, items: &[Item], nets: &[NetId], (half, price): (f64, f64), stops: impl Fn(PartId) -> bool) -> Option<Lane> {
        let own = |part: PartId, p: &Pad| d.pad_net(part, p).is_some_and(|n| nets.contains(&n));
        let turns = |i: &Item| 0..i.stances.len();
        let stop = |(item, i): (usize, &Item)| {
            let part = i.part.filter(|p| stops(*p))?;
            let pads: Vec<&Pad> = d.footprint(part).pads.iter().filter(|p| own(part, p)).collect();
            let copper: f64 = pads.iter().map(|p| p.w * p.h).sum();
            let middle = |of: fn(&Pad) -> f64| pads.iter().map(|p| of(p) * p.w * p.h).sum::<f64>() / copper;
            let middle = (middle(|p| p.x), middle(|p| p.y));
            let through = pads.iter().any(|p| p.kind != PadKind::Smd);
            let faces = Face::ALL.map(|f| through || f == i.layer);
            let at: Vec<Point> = turns(i).map(|t| at_origin(d, part, i.lean_deg, t).apply(middle)).collect();
            let of = |net: NetId| -> Vec<Point> {
                let own = pads.iter().filter(|p| d.pad_net(part, p) == Some(net));
                own.map(|p| (p.x, p.y)).collect()
            };
            let ends = match nets {
                [a, b] => Some(row(&of(*a), &of(*b))),
                _ => None,
            };
            let either = ends.is_some_and(|(_, either)| either);
            // How far a pad is before or behind the middle, as seen along the way.
            let deep = |p: &Pad, line: Point| (p.x - middle.0) * line.1 - (p.y - middle.1) * line.0;
            let (lead, between) = ends.map_or((0.0, false), |((a, b), _)| {
                let line = unit(a, b);
                let far = pads.iter().map(|p| deep(p, line).abs() + p.w.max(p.h) / 2.0).fold(0.0, f64::max);
                let on = |net: NetId, side: f64| {
                    pads.iter().any(|p| d.pad_net(part, p) == Some(net) && side * deep(p, line) > p.w.min(p.h) / 2.0)
                };
                (far + apart(a, b) / 2.0 + JOINING_MM, nets.iter().all(|n| on(*n, 1.0) && on(*n, -1.0)))
            });
            let order = turns(i).filter_map(|t| {
                ends.map(|((a, b), _)| unit(at_origin(d, part, i.lean_deg, t).apply(a), at_origin(d, part, i.lean_deg, t).apply(b)))
            });
            let order = order.collect();
            Some(Stop { item, at, faces, order, either, lead, between })
        };
        let found: Vec<Stop> = items.iter().enumerate().filter_map(stop).collect();
        let others = |i: &Item| {
            // Letters lie on the solder mask and take no copper, and a pair passes the pins between its own, as
            // those of a protector: they do not part it.
            let part = i.part.filter(|p| nets.len() == 1 || !stops(*p));
            let Some(part) = part else { return turns(i).map(|_| Default::default()).collect() };
            let on = |turn: usize, face: Face| {
                let pads = d.footprint(part).pads.iter().filter(|p| !own(part, p));
                let pads = pads.filter(|p| p.kind != PadKind::Smd || face == i.layer);
                let grown = pads.flat_map(|p| {
                    let (w, h) = (p.w / 2.0, p.h / 2.0);
                    let area = RectMm { x0: p.x - w, y0: p.y - h, x1: p.x + w, y1: p.y + h };
                    blocks(&at_origin(d, part, i.lean_deg, turn), &Claim { area, corner_mm: place::corner(p) })
                });
                grown.map(|b| Block { round: b.round + d.board.rules.clearance_mm, ..b }).collect()
            };
            turns(i).map(|t| Face::ALL.map(|f| on(t, f))).collect()
        };
        (found.len() > 1).then(|| Lane { others: items.iter().map(others).collect(), stops: found, half, price })
    }
}

/// From one place to another, one long; nothing if they are the same.
fn unit(a: Point, b: Point) -> Point {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let long = x.hypot_(y);
    if long < 1e-6 { (0.0, 0.0) } else { (x / long, y / long) }
}

/// From the pads of the one net of a part to those of the other, and whether they have both orders,
/// as in a plug that fits both ways round.
fn row(a: &[Point], b: &[Point]) -> ((Point, Point), bool) {
    let mean = |all: &[Point]| {
        let n = all.len() as f64;
        (all.iter().map(|p| p.0).sum::<f64>() / n, all.iter().map(|p| p.1).sum::<f64>() / n)
    };
    let (from, to) = (mean(a), mean(b));
    let mut line = unit(from, to);
    if line == (0.0, 0.0) {
        let couples = a.iter().flat_map(|p| b.iter().map(move |q| (*p, *q)));
        let far = couples.max_by(|x, y| apart(x.0, x.1).total_cmp(&apart(y.0, y.1)));
        line = far.map_or(line, |(p, q)| unit(p, q));
    }
    let at = |p: &Point| p.0 * line.0 + p.1 * line.1;
    let mixed = a.iter().any(|p| b.iter().any(|q| at(q) < at(p) + 1e-6));
    // Each net then begins at the pads that are closest to one of the other.
    let next = |p: &&Point| b.iter().map(|q| apart(**p, *q)).fold(f64::INFINITY, f64::min);
    let half = a.iter().min_by(|p, q| next(p).total_cmp(&next(q))).map_or(0.0, |p| next(&p) / 2.0);
    let middle = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    let end = |by: f64| (middle.0 + by * line.0, middle.1 + by * line.1);
    (if mixed { (end(-half), end(half)) } else { (from, to) }, mixed)
}

/// How badly the pads of a pair stand at both ends of a way, from 0 to 3: each may be turned by a
/// quarter against it, and the one may have the other order.
fn across(from: Point, to: Point, order: [Point; 2], either: bool) -> f64 {
    let way = unit(from, to);
    let along = order.map(|o| (way.0 * o.0 + way.1 * o.1).abs());
    let [a, b] = order.map(|o| way.0 * o.1 - way.1 * o.0);
    along[0] + along[1] + if either { 0.0 } else { (-a * b).max(0.0) }
}

fn apart(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot_(a.1 - b.1)
}

fn shifted(p: Point, by: &Pose) -> Point {
    (p.0 + by.x, p.1 + by.y)
}

impl Piece {
    fn bounds(&self) -> Block {
        let (a, b) = (self.from, self.to);
        Block::new((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)), 0.0)
    }

    /// Between its middle line and a block; 0 if they meet.
    fn gap(&self, b: &Block) -> f64 {
        let (d, o) = ((self.to.0 - self.from.0, self.to.1 - self.from.1), self.from);
        // The part of the line inside the rectangle, if there is any.
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (o, d, low, high) in [(o.0, d.0, b.x0, b.x1), (o.1, d.1, b.y0, b.y1)] {
            if d == 0.0 {
                if o < low || o > high {
                    to = -1.0;
                }
                continue;
            }
            let (s, t) = ((low - o) / d, (high - o) / d);
            (from, to) = (from.max(s.min(t)), to.min(s.max(t)));
        }
        if from <= to {
            return 0.0;
        }
        let length = (d.0 * d.0 + d.1 * d.1).max(f64::MIN_POSITIVE);
        let corner = |x: f64, y: f64| {
            let t = (((x - o.0) * d.0 + (y - o.1) * d.1) / length).clamp(0.0, 1.0);
            nihilo_geom::length((o.0 + t * d.0 - x, o.1 + t * d.1 - y))
        };
        let corners = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)].map(|(x, y)| corner(x, y));
        let sharp = Block { round: 0.0, ..*b };
        let ends = [self.from, self.to].map(|p| sharp.gap_to(p));
        (corners.into_iter().chain(ends).fold(f64::INFINITY, f64::min) - b.round).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_stands_where_in_a_pair() {
        // A protector: each net passes along one side of it.
        let ((a, b), either) = row(&[(-1.15, 0.95), (1.15, 0.95)], &[(-1.15, -0.95), (1.15, -0.95)]);
        assert_eq!((unit(a, b), apart(a, b), either), ((0.0, -1.0), 1.9, false));
        // USB-C: D- D+ D- D+ in a row.
        let ((a, b), either) = row(&[(-0.25, 3.0), (0.75, 3.0)], &[(-0.75, 3.0), (0.25, 3.0)]);
        assert_eq!((unit(a, b), either), ((-1.0, 0.0), true));
        assert!((apart(a, b) - 0.5).abs() < 1e-9);
        // The same middle.
        let ((a, b), either) = row(&[(-0.75, 0.0), (0.75, 0.0)], &[(-0.25, 0.0), (0.25, 0.0)]);
        assert!(either && unit(a, b).1 == 0.0 && (apart(a, b) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn ends_that_face_each_other_cost_nothing() {
        let (up, right, left) = ((0.0, 1.0), (1.0, 0.0), (-1.0, 0.0));
        let cost = |order, either| across((0.0, 0.0), (0.0, 7.0), order, either);
        assert_eq!(cost([right, right], false), 0.0);
        assert_eq!(cost([right, left], false), 1.0);
        assert_eq!(cost([right, left], true), 0.0);
        assert_eq!(cost([up, left], false), 1.0);
    }
}
