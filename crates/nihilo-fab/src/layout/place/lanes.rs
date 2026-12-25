//! Ways that want to stay free: those of large currents, and those of pairs, which run side by side
//! and straight or not at all. How much of the width that they need is taken by pads of others.

use super::model::{Item, Pose, at_origin};
use super::room::{Block, blocks};
use nihilo_geom::place::{self, Claim};
use nihilo_geom::{Point, classes, length};
use nihilo_ir::*;

/// Per millimetre that the pads of a part take from the width of a way. Of 48 boards with
/// bridges of 3 to 10 A 19 got too warm without this and the next number, 8 with them.
const NARROW: f64 = 2.0;
/// The same for the way of a pair. A part in its middle is a detour of both on the
/// board, and mostly the end of the pair.
const PARTED: f64 = 30.0;
/// The two begin at pads that are further apart than they run: room on each side to come
/// together.
const JOINING_MM: f64 = 0.5;
/// Per millimetre of the way, beside what it costs as a track.
const LONG: f64 = 1.0;
/// Pads of a part on one net with less copper only listen, or belong to a small capacitor,
/// square millimetres. The router says the same.
const CONTACT_MM2: f64 = 1.5;
/// Heat flows along the board as well: no way has to be wider.
const WIDEST_MM: f64 = 10.0;

/// Where the current of a net gets into the board, or where a pair ends or passes.
struct Stop {
    item: usize,
    /// The middle of the pads by stance, seen from the origin of the item.
    at: Vec<Point>,
    faces: [bool; 2],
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

    /// The shortest tree from stop to stop, and what its length costs.
    pub fn way(&self, lane: usize, poses: &[Pose]) -> (Vec<Piece>, f64) {
        let lane = &self.lanes[lane];
        let at: Vec<Point> = lane.stops.iter().map(|s| shifted(s.at[poses[s.item].turn], &poses[s.item])).collect();
        let far = |a: Point, b: Point| length((a.0 - b.0, a.1 - b.1));
        let mut rest: Vec<(usize, f64, usize)> = (1..at.len()).map(|i| (i, far(at[0], at[i]), 0)).collect();
        let (mut pieces, mut sum) = (Vec::with_capacity(rest.len()), 0.0);
        while let Some(k) = (0..rest.len()).min_by(|a, b| rest[*a].1.total_cmp(&rest[*b].1)) {
            let (to, length, from) = rest.swap_remove(k);
            let (a, b) = (lane.stops[from].faces, lane.stops[to].faces);
            let both = [a[0] && b[0], a[1] && b[1]];
            let faces = if both == [false; 2] { [true; 2] } else { both };
            pieces.push(Piece { from: at[from], to: at[to], faces });
            sum += length;
            for r in &mut rest {
                let d = far(at[to], at[r.0]);
                if d < r.1 {
                    (r.1, r.2) = (d, to);
                }
            }
        }
        (pieces, LONG * sum)
    }

    /// What an item costs that stands beside or in the way.
    pub fn taken(&self, lane: usize, way: &[Piece], item: usize, p: &Pose, hull: &Block) -> f64 {
        let lane = &self.lanes[lane];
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
        lane.price * way.iter().filter(near).map(missing).sum::<f64>()
    }
}

/// Copper through which a large current gets from a part into the board, if there is enough. What
/// is wired to the board, or stands beside it in a simulation, has none.
pub fn contact_mm2(d: &Design, part: PartId, net: NetId) -> Option<f64> {
    if !d.def(part).on_board() {
        return None;
    }
    let pads = d.footprint(part).pads.iter().filter(|p| d.pad_net(part, p) == Some(net));
    Some(pads.map(|p| p.w * p.h).sum()).filter(|copper| *copper >= CONTACT_MM2)
}

impl Lane {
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
            Some(Stop { item, at: turns(i).map(|t| at_origin(d, part, i.lean_deg, t).apply(middle)).collect(), faces })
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
