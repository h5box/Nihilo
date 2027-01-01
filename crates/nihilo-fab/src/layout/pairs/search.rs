//! The way of the line in the middle of a pair, over a grid through its beginning: straight,
//! with bends of 45 degrees far enough apart for both tracks, and with vias where there is
//! another layer to go to.

use super::field::Field;
use super::{Couple, Form, along, dot, left, length, minus};
use crate::layout::route::scene::Scene;
use nihilo_geom::{Point, Shape};
use nihilo_ir::NetId;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// From one point of the grid to the next.
const STEP_MM: f64 = 0.1;
/// What a bend of 45 degrees and a change of the layer are worth, in millimetres.
const BEND_MM: f64 = 0.5;
const VIA_MM: f64 = 8.0;
/// A change of the layer is tried once in so many steps: it takes long to see whether it fits.
const EACH_VIA: i32 = 4;
/// Below a part a way counts so many times: shells of plugs are metal and switches are loud.
const COVERED: f64 = 4.0;
/// States that the search for one way may look at, from all places where it can begin together.
const EFFORT: usize = 1_000_000;
/// How far straight out of the pads the two run before they come together: the closest place
/// with room, and then a little more.
const OUT_STEP_MM: f64 = 0.05;
const OUT_MOST_MM: f64 = 2.0;
const OUT_MORE_MM: [f64; 3] = [0.0, 0.5, 1.2];
/// The corner of the outer track at a bend lies this much farther out: 1 / cos(22.5 degrees).
const CORNER: f64 = 1.082_392_200_292_394;
/// Between two bends, by the distance of a track from the middle: 2 tan(22.5 degrees), so
/// that the inner track still has a piece between them.
const BETWEEN_BENDS: f64 = 0.9;
/// Angles and places that are the same but for rounding.
const SAME: f64 = 1e-6;

/// How a pair leaves two pads, or comes to them.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub couple: Couple,
    pub form: Form,
    /// Away from the pads.
    pub out: Point,
    /// Straight out of the pads, before the two come together.
    pub straight: f64,
    /// Of the tracks up to where they are together: pads may be narrower than these.
    pub width: f64,
    /// Where the pair begins.
    pub at: Point,
    /// Seen along `out`, the first net lies on the left.
    is_left: bool,
}

/// A place where the pair goes on in another layer.
#[derive(Clone, Copy, Debug)]
pub struct Change {
    pub to: Form,
    /// Middle between the two vias, and the direction there.
    pub at: Point,
    pub way: Point,
    /// From the middle to each via.
    pub half: f64,
    /// Middles of the vias of ground beside them.
    pub ground: [Option<Point>; 2],
}

pub struct Way {
    pub from: End,
    pub to: End,
    /// Corners of the line in the middle, those before the first change of the layer first.
    pub pieces: Vec<Vec<Point>>,
    pub changes: Vec<Change>,
    /// Seen along the way.
    pub first_is_left: bool,
}

pub struct Search<'a> {
    pub s: &'a Scene<'a>,
    pub field: &'a Field<'a>,
    /// What lies below the body of a part, with its layer.
    pub covered: &'a [(usize, Shape)],
    pub forms: &'a [Form],
    pub nets: [NetId; 2],
    /// Beside the pads of the two each track is looked at by itself. Out of pins 0.5 mm apart there is no other way, but where
    /// there is one the pair keeps farther away from them.
    pub is_close: bool,
}

/// Place on the grid, direction, and number of the form.
type State = (i32, i32, u8, u8);

#[derive(Clone, Copy)]
enum From {
    Start,
    /// Straight on, or around a corner at the state before.
    Track(State),
    Via(State, Change),
}

/// What waits to be looked at; with an end where it would be reached from there.
type Waiting = Reverse<(u64, u64, State, Option<usize>)>;

const WAYS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

fn unit(way: usize) -> Point {
    let (x, y) = WAYS[way];
    let by = if x != 0 && y != 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
    (f64::from(x) * by, f64::from(y) * by)
}

fn cost(mm: f64) -> u64 {
    (mm * 1000.0).round() as u64
}

impl Search<'_> {
    /// The cheapest way from any couple to any other.
    pub fn best(&self, from: &[Couple], to: &[Couple]) -> Option<Way> {
        let ends = |couples: &[Couple]| couples.iter().flat_map(|c| self.ends(c)).collect::<Vec<End>>();
        let (starts, ends) = (ends(from), ends(to));
        let mut best: Option<(u64, Way)> = None;
        let mut effort = EFFORT;
        for start in &starts {
            let limit = best.as_ref().map_or(u64::MAX, |(c, _)| *c);
            // Who leaves on the left arrives on the left, which seen from there is the right.
            let there: Vec<End> = ends.iter().filter(|e| e.is_left != start.is_left).copied().collect();
            best = self.from(start, &there, limit, &mut effort).or(best);
        }
        best.map(|(_, way)| way)
    }

    /// Ways out of two pads, on both sides of the line between them.
    fn ends(&self, c: &Couple) -> Vec<End> {
        let mut out = Vec::new();
        for (form, side) in self.forms.iter().flat_map(|f| [(f, 1.0), (f, -1.0)]) {
            let n = left(c.across);
            let way = (side * n.0, side * n.1);
            if !c.pads.iter().all(|p| self.field.is_on(*p, form.layer)) || !(0..8).any(|k| length(minus(unit(k), way)) < SAME) {
                continue;
            }
            let thinnest = c.pads.iter().map(|p| self.s.pads[*p].size.0.min(self.s.pads[*p].size.1)).fold(form.width, f64::min);
            let width = thinnest.max(self.s.board.rules.track_mm);
            let end = |straight: f64| {
                let together = straight + (c.apart / 2.0 - form.half).abs();
                End { couple: *c, form: *form, out: way, straight, width, at: along(c.middle, way, together), is_left: side > 0.0 }
            };
            let steps = (0..=(OUT_MOST_MM / OUT_STEP_MM) as u32).map(|k| f64::from(k) * OUT_STEP_MM);
            let Some(first) = steps.into_iter().find(|mm| self.is_open(&end(*mm))) else { continue };
            out.extend(OUT_MORE_MM.map(|more| end(first + more)).into_iter().filter(|e| self.is_open(e)));
        }
        out
    }

    fn is_open(&self, e: &End) -> bool {
        (0..2).all(|k| {
            let p = e.points(self.s, k);
            p.windows(2).all(|w| self.field.takes_track(e.form.layer, self.nets[k], (w[0], w[1]), e.width))
        })
    }

    /// Whether the pair finds room at a place. In line with the pads of an end they are not in
    /// the way: there the two have come from them already.
    fn has_room(&self, f: &Form, p: Point, ends: &[&End]) -> bool {
        let mut but = Vec::new();
        for e in ends.iter().filter(|e| e.form.layer == f.layer) {
            let to = minus(p, e.at);
            if dot(to, e.out) > -SAME && dot(to, left(e.out)).abs() < SAME {
                but.extend(e.couple.pads);
            }
        }
        // Between two points of the grid the way is a little closer to things than at them.
        self.field.takes_pair(f.layer, p, f.half * CORNER + f.width / 2.0 + STEP_MM * STEP_MM / 2.0, &but)
    }

    /// The same for who goes `way` with the first net on the left or not.
    fn has_room_on(&self, f: &Form, p: Point, way: Point, first_is_left: bool, ends: &[&End]) -> bool {
        if !self.is_close {
            return self.has_room(f, p, ends);
        }
        let half = f.half * if first_is_left { 1.0 } else { -1.0 };
        let middles = [(self.nets[0], along(p, left(way), half)), (self.nets[1], along(p, left(way), -half))];
        self.field.takes_pair_closely(f.layer, p, f.half * CORNER + f.width / 2.0 + STEP_MM * STEP_MM / 2.0, middles, f.width)
    }

    fn from(&self, start: &End, ends: &[End], limit: u64, effort: &mut usize) -> Option<(u64, Way)> {
        if ends.is_empty() {
            return None;
        }
        let first = self.forms.iter().position(|f| f.layer == start.form.layer)?;
        let way = (0..8).find(|k| length(minus(unit(*k), start.out)) < SAME)?;
        let point = |s: State| (start.at.0 + STEP_MM * f64::from(s.0), start.at.1 + STEP_MM * f64::from(s.1));
        let around: Vec<&End> = ends.iter().chain([start]).collect();
        let mut room: HashMap<State, bool> = HashMap::new();
        let mut open = |s: State| {
            // Mostly it is the same whichever way one goes.
            let place = (s.0, s.1, if self.is_close { s.2 } else { 0 }, s.3);
            let look = || self.has_room_on(&self.forms[s.3 as usize], point(s), unit(s.2.into()), start.is_left, &around);
            *room.entry(place).or_insert_with(look)
        };
        let below =
            |f: &Form, p: Point| if self.covered.iter().any(|(l, c)| *l == f.layer && c.distance_to(p) == 0.0) { COVERED } else { 1.0 };
        let left_over = |p: Point| ends.iter().map(|e| length(minus(p, e.at))).fold(f64::INFINITY, f64::min);
        let ahead = |s: State, k: i32| (s.0 + k * WAYS[s.2 as usize].0, s.1 + k * WAYS[s.2 as usize].1, s.2, s.3);
        let bends = |f: &Form| (BETWEEN_BENDS * f.half / STEP_MM).ceil() as i32;

        let mut far: HashMap<State, (u64, From)> = HashMap::new();
        let mut waiting: BinaryHeap<Waiting> = BinaryHeap::new();
        let begin: State = (0, 0, way as u8, first as u8);
        // Straight on until the first bend can come.
        let lead = bends(&start.form);
        if !(0..=lead).all(|k| open(ahead(begin, k))) {
            return None;
        }
        let begin = ahead(begin, lead);
        far.insert(begin, (cost(STEP_MM * f64::from(lead) * length_of(way)), From::Start));
        waiting.push(Reverse((cost(left_over(point(begin))), far[&begin].0, begin, None)));
        while let Some(Reverse((least, so_far, at, end))) = waiting.pop() {
            if least >= limit {
                return None;
            }
            if let Some(e) = end {
                return Some((so_far, self.way(start, &ends[e], at, &far, point)));
            }
            if far[&at].0 < so_far {
                continue;
            }
            *effort = effort.checked_sub(1)?;
            let (dir, p, f) = (usize::from(at.2), point(at), &self.forms[at.3 as usize]);
            let mut found: Vec<(State, f64, From)> = Vec::new();
            let on = ahead(at, 1);
            if open(on) {
                found.push((on, STEP_MM * length_of(dir), From::Track(at)));
            }
            for turned in [(dir + 1) % 8, (dir + 7) % 8] {
                let to = (at.0, at.1, turned as u8, at.3);
                let steps = bends(f);
                if (1..=steps).all(|k| open(ahead(to, k))) {
                    found.push((ahead(to, steps), f64::from(steps) * STEP_MM * length_of(turned) + BEND_MM, From::Track(at)));
                }
            }
            let along_it = at.0 * WAYS[dir].0 + at.1 * WAYS[dir].1;
            let others = self.forms.iter().enumerate().filter(|(k, _)| *k != usize::from(at.3) && along_it % EACH_VIA == 0);
            for (k, other) in others {
                let Some((mm, change)) = self.change(f, other, p, unit(dir)) else { continue };
                let steps = (mm / (STEP_MM * length_of(dir))).ceil() as i32;
                let to = (at.0, at.1, at.2, k as u8);
                if open(ahead(to, steps)) {
                    found.push((ahead(to, steps), f64::from(steps) * STEP_MM * length_of(dir) + VIA_MM, From::Via(at, change)));
                }
            }
            for (to, mm, from) in found {
                let sum = so_far + cost(mm * below(f, point(to)));
                if far.get(&to).is_none_or(|(old, _)| sum < *old) {
                    far.insert(to, (sum, from));
                    waiting.push(Reverse((sum + cost(left_over(point(to))), sum, to, None)));
                }
            }
            for (k, e) in ends.iter().enumerate() {
                if let Some((mm, _)) = self.arrives(e, f, p, dir, start.is_left, &around) {
                    let sum = so_far + cost(mm);
                    waiting.push(Reverse((sum, sum, at, Some(k))));
                }
            }
        }
        None
    }

    /// Whether the line that comes along here meets the one out of an end before the next point
    /// of the grid: how much farther it is, and the corner if there is one.
    fn arrives(&self, e: &End, f: &Form, p: Point, dir: usize, first_is_left: bool, around: &[&End]) -> Option<(f64, Option<Point>)> {
        if e.form.layer != f.layer {
            return None;
        }
        let (to, way) = (minus(p, e.at), unit(dir));
        let (out, aside) = (dot(to, e.out), dot(to, left(e.out)));
        let towards = -dot(way, e.out);
        let clear = |a: Point, b: Point| {
            let mm = length(minus(b, a));
            let steps = (mm / STEP_MM).ceil().max(1.0);
            let on = if mm > SAME { ((b.0 - a.0) / mm, (b.1 - a.1) / mm) } else { way };
            (0..=steps as u32).all(|k| {
                let part = f64::from(k) / steps;
                self.has_room_on(f, (a.0 + part * (b.0 - a.0), a.1 + part * (b.1 - a.1)), on, first_is_left, around)
            })
        };
        if towards > 1.0 - SAME {
            return (aside.abs() < SAME && out >= 0.0 && clear(p, e.at)).then_some((out, None));
        }
        if (towards - std::f64::consts::FRAC_1_SQRT_2).abs() > SAME {
            return None;
        }
        let mm = -aside / dot(way, left(e.out));
        if !(-SAME..STEP_MM * length_of(dir) - SAME).contains(&mm) {
            return None;
        }
        let corner = along(p, way, mm);
        let rest = dot(minus(corner, e.at), e.out);
        (rest >= BETWEEN_BENDS * f.half && clear(p, corner) && clear(corner, e.at)).then_some((mm + rest + BEND_MM, Some(corner)))
    }

    /// A change of the layer that begins at `p`: how far along it ends.
    fn change(&self, f: &Form, other: &Form, p: Point, way: Point) -> Option<(f64, Change)> {
        let r = &self.s.board.rules;
        let ground = self.s.poured?;
        let least = (r.via_mm + r.clearance_mm).max(r.via_drill_mm + r.hole_to_hole_mm);
        // Copper of the one via stays away from the hole of the other, too.
        let least = least.max((r.via_mm + r.via_drill_mm) / 2.0 + r.hole_clearance_mm);
        let half = (least / 2.0).max(f.half).max(other.half);
        let (before, after) = (half - f.half, half - other.half);
        let at = along(p, way, before);
        let end = along(at, way, after);
        for (k, side) in [1.0, -1.0].into_iter().enumerate() {
            // Which of the two nets lies where makes no difference to what is in the way.
            let net = self.nets[k];
            let of = |q: Point, by: f64| along(q, left(way), side * by);
            let via = of(at, half);
            let laid = self.field.takes_track(f.layer, net, (of(p, f.half), via), f.width)
                && self.field.takes_track(other.layer, net, (via, of(end, other.half)), other.width)
                && self.nets.iter().all(|n| self.field.takes_via(*n, via));
            if !laid {
                return None;
            }
        }
        let beside = [1.0, -1.0].map(|side| {
            let q = along(at, left(way), side * (half + least));
            Some(q).filter(|q| self.field.takes_via(ground, *q))
        });
        // Then straight on until the next bend can come.
        let mm = before + after + BETWEEN_BENDS * other.half;
        beside.iter().any(Option::is_some).then_some((mm, Change { to: *other, at, way, half, ground: beside }))
    }

    fn way(&self, start: &End, end: &End, last: State, far: &HashMap<State, (u64, From)>, point: impl Fn(State) -> Point) -> Way {
        let f = &self.forms[last.3 as usize];
        let corner = self.arrives(end, f, point(last), usize::from(last.2), start.is_left, &[start, end]).and_then(|(_, corner)| corner);
        // Backwards from the end, layer by layer.
        let mut pieces = vec![vec![end.at]];
        pieces[0].extend(corner);
        let mut changes = Vec::new();
        let mut at = last;
        loop {
            pieces.last_mut().expect("there is one").push(point(at));
            match far[&at].1 {
                From::Start => break,
                From::Track(before) => at = before,
                From::Via(before, change) => {
                    changes.push(change);
                    pieces.push(Vec::new());
                    at = before;
                }
            }
        }
        pieces.last_mut().expect("there is one").push(start.at);
        pieces.reverse();
        changes.reverse();
        pieces.iter_mut().for_each(|p| {
            p.reverse();
            straighten(p);
        });
        Way { from: *start, to: *end, pieces, changes, first_is_left: start.is_left }
    }
}

/// Millimetres of a step, in steps.
fn length_of(way: usize) -> f64 {
    if way % 2 == 1 { std::f64::consts::SQRT_2 } else { 1.0 }
}

/// Leaves only the corners of a line.
fn straighten(points: &mut Vec<Point>) {
    points.dedup_by(|b, a| length(minus(*b, *a)) < SAME);
    let mut i = 1;
    while i + 1 < points.len() {
        let (a, b) = (minus(points[i], points[i - 1]), minus(points[i + 1], points[i]));
        if dot(a, left(b)).abs() < SAME * length(a) * length(b) && dot(a, b) > 0.0 {
            points.remove(i);
        } else {
            i += 1;
        }
    }
}

impl End {
    /// The track of one net, from its pad to where the pair begins.
    pub fn points(&self, s: &Scene, net: usize) -> Vec<Point> {
        let pad = s.pads[self.couple.pads[net]].at;
        let side = if net == 0 { -1.0 } else { 1.0 };
        let mut out = vec![pad, along(pad, self.out, self.straight), along(self.at, self.couple.across, side * self.form.half)];
        straighten(&mut out);
        out
    }
}
