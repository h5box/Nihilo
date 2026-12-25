//! Where the board rests, where it is pressed down, and what keeps it from lying
//! in the jig in a wrong way.

use super::{AIR_MM, CLEAR_MM, Column, Jig, Plate, SPARE_MM, contacts, frame};
use crate::device::{Block, Item, between, joins, meets, nearest, spot};
use crate::print::WALL_MM;
use nihilo_geom::exact::{self, Area, polygon, rounded_rect};
use nihilo_geom::{Point, Rect};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{BoardHole, Design, Polygon};

/// Radius of a pillar, and of a pin that presses from the other side.
const PILLAR_MM: f64 = 1.5;
/// Around a screw the board rests on a ring this much smaller than what is free of
/// parts there: the least air that `inspect` wants beside a part.
const INSIDE_MM: f64 = SPARE_MM;
/// Farther than this from a contact the board has to be held at another place, as
/// close as there is one: it would bend.
const REACH_MM: f64 = 12.0;
/// A pillar of the bed in the way of a wrong board: its radius, and how far it ends
/// below the right one.
const STOP_MM: (f64, f64) = (1.2, 0.3);
/// Radius of such a pillar on the clamp where there is little room.
const THIN_MM: f64 = 1.0;
/// How far a wrong board gets out of the way: sideways in the pocket, with something to
/// spare, and upwards until the keys no longer go in.
const PLAY_MM: (f64, f64) = (0.6, 0.4);

/// Radius of the ring that the board rests on around a screw hole.
pub(super) fn rest(h: &BoardHole) -> f64 {
    h.keepout_mm / 2.0 - INSIDE_MM
}

/// A wrong way to lay the board in, about its middle, seen from above.
struct Pose {
    name: &'static str,
    turn: [[f64; 2]; 2],
}

/// All ways other than the right one in which the outline fits into the pocket.
fn poses(d: &Design) -> Vec<Pose> {
    let pose = |name, turn| Pose { name, turn };
    let mut all = vec![
        pose("turned by 180 degrees", [[-1.0, 0.0], [0.0, -1.0]]),
        pose("upside down", [[1.0, 0.0], [0.0, -1.0]]),
        pose("upside down", [[-1.0, 0.0], [0.0, 1.0]]),
    ];
    if (d.board.width_mm - d.board.height_mm).abs() < 2.0 * CLEAR_MM {
        all.extend([
            pose("turned by 90 degrees", [[0.0, -1.0], [1.0, 0.0]]),
            pose("turned by 90 degrees", [[0.0, 1.0], [-1.0, 0.0]]),
            pose("upside down", [[0.0, 1.0], [1.0, 0.0]]),
            pose("upside down", [[0.0, -1.0], [-1.0, 0.0]]),
        ]);
    }
    all
}

impl Pose {
    fn flips(&self) -> bool {
        self.turn[0][0] * self.turn[1][1] < self.turn[0][1] * self.turn[1][0]
    }

    fn point(&self, d: &Design, p: Point) -> Point {
        let c = (d.board.width_mm / 2.0, d.board.height_mm / 2.0);
        let (x, y) = (p.0 - c.0, p.1 - c.1);
        let [a, b] = self.turn;
        (c.0 + a[0] * x + a[1] * y, c.1 + b[0] * x + b[1] * y)
    }

    fn block(&self, d: &Design, b: &Block) -> Block {
        let one = |a: &Area| {
            let mut corners: Vec<Point> = a.outer.iter().map(|e| self.point(d, e.from)).collect();
            if self.flips() {
                corners.reverse();
            }
            polygon(&corners)
        };
        let t = d.board.thickness_mm;
        let (low, high) = if self.flips() { (-t - b.high, -t - b.low) } else { (b.low, b.high) };
        Block { plan: b.plan.iter().map(one).collect(), low, high }
    }
}

impl Jig<'_> {
    /// Rests, pillars and pins: around the screws, at corners without any, and close
    /// to the contacts.
    pub(super) fn hold(&mut self) {
        let apart = self.views(WALL_MM - AIR_MM);
        self.clamp.taken.things.extend(apart.iter().map(Polygon::from));
        for h in &self.d.board.holes {
            self.rest(spot(h), rest(h), 0.0);
            self.clamp.add(spot(h), rest(h), 0.0);
        }
        let (w, h) = (self.d.board.width_mm, self.d.board.height_mm);
        for corner in [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)] {
            let within = 0.2 * w.hypot_(h);
            // On a narrow board one place would do for both corners of an end, and two of
            // them hold no more than a line.
            if self.bed.hold(corner) < within.min(0.5 * w.min(h)) {
                continue;
            }
            if let Some(p) = free(&[&self.bed, &self.clamp], corner, within) {
                self.rest(p, PILLAR_MM, 0.0);
                self.clamp.add(p, PILLAR_MM, 0.0);
            }
        }
        for c in self.contacts {
            // The board is held on the side that the contact pushes it to.
            let against = if c.below { &mut self.clamp } else { &mut self.bed };
            // Under a large part that is the closest place beside it.
            let held = against.hold(c.at);
            if held > REACH_MM
                && let Some(p) = free(&[&*against], c.at, held)
            {
                against.add(p, PILLAR_MM, 0.0);
            }
        }
        for i in 0..self.contacts.len() {
            let c = &self.contacts[i];
            let (at, end) = (c.at, c.mouth);
            if c.below {
                self.rest(at, contacts::RING_MM, end);
            } else {
                self.clamp.add(at, contacts::RING_MM, end);
            }
        }
        if self.bed.triangle(&self.clamp) < 0.1 * w * h {
            let help = "leave a disc of 4 mm in a corner of the board free on both sides, or add a screw hole there";
            self.refuse(None, "the board would tilt in the jig: nothing holds it at three places far enough apart".into(), help.into());
        }
    }

    /// A column of the bed, with the slit between it and the rim filled.
    fn rest(&mut self, at: Point, radius: f64, end: f64) {
        self.bed.add(at, radius, end);
        let fill = joins(self.d, CLEAR_MM, at, radius);
        if fill.is_empty() {
            return;
        }
        let (low, high) = self.bed.half.span(end, self.bed.half.inside);
        let ways = self.items.iter().flat_map(Item::ways).map(|w| frame::channel(self.d, &w, AIR_MM));
        let mut near = self.items.iter().flat_map(|i| i.blocks(AIR_MM)).chain(ways).filter(|b| b.low < high && b.high > low);
        if near.any(|b| !exact::intersect(&fill, &b.plan).is_empty()) {
            return;
        }
        // Beside a gap in the rim it would hang on to little more than an edge.
        let (b, c) = (&self.d.board, CLEAR_MM);
        let wider = fill.iter().map(Area::bounds).map(|r| rounded_rect((r.min.0 - c, r.min.1 - c), (r.max.0 + c, r.max.1 + c), 0.0));
        let beside =
            exact::subtract(&wider.collect::<Vec<_>>(), &[rounded_rect((-c, -c), (b.width_mm + c, b.height_mm + c), b.corner_mm + c)]);
        let layers = self.bed.half.solid.layers().iter().map(|l| (l.from.max(low), l.to.min(high), &l.area)).filter(|l| l.0 < l.1);
        let whole = layers.filter(|l| exact::subtract(&beside, l.2).iter().map(Area::size).sum::<f64>() < 1e-3);
        for (from, to) in whole.map(|l| (l.0, l.1)).collect::<Vec<_>>() {
            self.bed.half.solid.add(from, to, &fill);
        }
    }

    /// Puts something in the way of every wrong board, best in the bed, or else on
    /// the clamp, which then does not go down.
    pub(super) fn allow_one_way(&mut self) {
        for pose in poses(self.d) {
            if self.pins_stop(&pose) || self.stops(&pose, &self.bed) {
                continue;
            }
            if let Some(p) = self.stop(&pose, &self.bed, STOP_MM.0) {
                self.bed.add(p, STOP_MM.0, STOP_MM.1);
            } else if self.stops(&pose, &self.clamp) {
                continue;
            } else if let Some((p, r)) = [PILLAR_MM, THIN_MM].iter().find_map(|r| Some((self.stop(&pose, &self.clamp, *r)?, *r))) {
                self.clamp.add(p, r, 0.0);
            } else {
                let message = format!("the board would go into the jig {} as well", pose.name);
                self.refuse(None, message, "move one of its screw holes by 2 mm: pins of the jig go through them".into());
                return;
            }
        }
    }

    /// Whether a pin of the bed finds no hole in the wrong board.
    fn pins_stop(&self, pose: &Pose) -> bool {
        let holes = &self.d.board.holes;
        let finds =
            |at: Point, pin: f64| holes.iter().any(|o| between(pose.point(self.d, spot(o)), at) + pin < o.drill_mm / 2.0 + PLAY_MM.0);
        holes.iter().any(|h| !finds(spot(h), frame::pin(h)))
    }

    /// The parts of the wrong board, their leads as thin as they are.
    fn wrong(&self, pose: &Pose) -> Vec<Block> {
        let solid = |i: &Item| i.room(0.0).into_iter().chain(i.leads(-0.5)).collect::<Vec<Block>>();
        self.items.iter().flat_map(solid).map(|b| pose.block(self.d, &b)).collect()
    }

    /// Whether a part of the wrong board stands on the bed or in the clamp.
    fn stops(&self, pose: &Pose, plate: &Plate) -> bool {
        let large = self
            .items
            .iter()
            .flat_map(|i| i.blocks(-PLAY_MM.0))
            .map(|b| pose.block(self.d, &b))
            .any(|b| meets(&plate.half.solid, &b).is_some());
        let hit = |b: &Block, c: &Column| plate.reach(b) > c.end + PLAY_MM.1 && b.plan.iter().any(|a| covers(a, c.at, c.radius));
        large || self.wrong(pose).iter().any(|b| plate.columns.iter().any(|c| hit(b, c)))
    }

    /// A place that is free in the right board, and below or above a part in the
    /// wrong one.
    fn stop(&self, pose: &Pose, plate: &Plate, radius: f64) -> Option<Point> {
        let end = if plate.half.below { STOP_MM.1 } else { 0.0 };
        let mut all: Vec<(f64, Point)> = Vec::new();
        for b in self.wrong(pose) {
            let reach = plate.reach(&b);
            if reach > end + PLAY_MM.1 {
                let around = |a: &Area| {
                    let r = a.bounds();
                    grid(Rect { min: (r.min.0 - radius, r.min.1 - radius), max: (r.max.0 + radius, r.max.1 + radius) })
                };
                all.extend(b.plan.iter().flat_map(|a| around(a).filter(|p| covers(a, *p, radius))).map(|p| (reach, p)));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.into_iter().map(|a| a.1).find(|p| plate.taken.room(*p) >= radius + AIR_MM)
    }
}

/// Whether a column hits the part wherever the board is pushed to.
fn covers(part: &Area, at: Point, radius: f64) -> bool {
    // With less than this over the edge one could slip off the other.
    const OVER_MM: f64 = 0.2;
    between(nearest(part, at), at) + PLAY_MM.0 + OVER_MM <= radius
}

impl Plate {
    /// How far something stands off the board on this side.
    fn reach(&self, b: &Block) -> f64 {
        self.half.height(if self.half.below { b.low } else { b.high })
    }

    /// Largest triangle between the places where the board is held from both sides:
    /// contacts push it down as well as up.
    fn triangle(&self, other: &Plate) -> f64 {
        const SAME_MM: f64 = 0.5;
        let rests = self.columns.iter().filter(|c| c.end == 0.0);
        let at: Vec<Point> = rests.map(|c| c.at).filter(|p| other.hold(*p) < SAME_MM).collect();
        let size = |a: Point, b: Point, c: Point| ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0;
        let pairs = |i: usize| (0..i).flat_map(move |j| (0..j).map(move |k| (j, k)));
        (0..at.len()).flat_map(|i| pairs(i).map(move |(j, k)| (i, j, k))).map(|(i, j, k)| size(at[i], at[j], at[k])).fold(0.0, f64::max)
    }
}

/// Points of a rectangle on a grid of 0.5 mm.
fn grid(r: Rect) -> impl Iterator<Item = Point> {
    const STEP: f64 = 0.5;
    let count = |from: f64, to: f64| ((to - from) / STEP + 1e-6).floor() as i32;
    let at = |from: f64, k: i32| from + f64::from(k) * STEP;
    (0..=count(r.min.0, r.max.0)).flat_map(move |i| (0..=count(r.min.1, r.max.1)).map(move |j| (at(r.min.0, i), at(r.min.1, j))))
}

/// The place closest to `near` where a pillar has room on all of the plates.
fn free(plates: &[&Plate], near: Point, within: f64) -> Option<Point> {
    let board = nihilo_geom::bounds(std::slice::from_ref(&plates[0].taken.inside))?;
    let mut all: Vec<Point> = grid(board).filter(|p| between(*p, near) <= within).collect();
    all.sort_by(|a, b| between(*a, near).total_cmp(&between(*b, near)));
    all.into_iter().find(|p| plates.iter().all(|s| s.taken.room(*p) >= PILLAR_MM + AIR_MM))
}
