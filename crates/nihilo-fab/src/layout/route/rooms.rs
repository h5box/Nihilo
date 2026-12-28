//! Nets that carry more than a track can get an area outside: room is set aside for it before
//! anything is routed, along the ways between the pads that carry the current that get least
//! warm. Others may pass through it, for a price.

use super::Care;
use super::raster::Raster;
use super::scene::{CLEAR_OF_KEEPOUT, Kind, Role, Scene, Sheets, Terminal};
use crate::layout::back::Back;
use crate::layout::demands::{contact_mm2, places, takes};
use nihilo_geom::{Point, Rect, Shape, classes, contains, grow, union};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Copper, Design, NetClass, NetId, PartId, Polygon};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Between the places at which the room for an area is looked at.
const STEP_MM: f64 = 0.25;
/// A larger board is looked at with longer steps.
const MOST_PLACES: f64 = 1e5;
/// A net needs no wider way than this anywhere: heat flows along the board as well.
const WIDEST_MM: f64 = 10.0;
/// The room is wider than asked for by so much: its rim has steps.
const SPARE: f64 = 1.1;
/// Going through the board costs as much as so many millimetres in full width.
const THROUGH_MM: f64 = 5.0;
/// Of the width that a way should have; from there on it needs no help from the other side.
const ENOUGH: f64 = 0.9;
/// Curves are drawn as closely as this.
const ERROR_MM: f64 = 0.01;
/// What a step of others through a room costs beyond its length.
pub const TOLL: u16 = 400;

/// The room of one net.
pub struct Room {
    pub net: NetId,
    /// Side by side these carry all of the current from one layer to another.
    pub vias: usize,
    pub areas: Vec<(Copper, Shape)>,
    /// Where the current changes the layer: pads and vias go here.
    pub changes: Vec<Shape>,
}

impl Room {
    pub fn on(&self, layer: usize) -> impl Iterator<Item = &Shape> {
        self.areas.iter().filter(move |(c, _)| c.index() == layer).map(|(_, s)| s)
    }

    /// Places of the raster in it or closer to it than `by`, once each.
    pub fn nodes(&self, r: &Raster, by: f64) -> Vec<u32> {
        let of = |(layer, s): &(Copper, Shape)| {
            let first = layer.index() * r.side();
            r.around(s, by).filter(|k| s.distance_to(r.point(*k)) <= by).map(|k| (first + k) as u32).collect::<Vec<_>>()
        };
        let mut nodes: Vec<u32> = self.areas.iter().flat_map(of).collect();
        nodes.sort_unstable();
        nodes.dedup();
        nodes
    }

    /// Where others would rather not lay tracks: in the room, and above and below it in the
    /// layers where the net has an area as a supply. That one takes its share of the current, and
    /// a slot across it lets that crowd at its ends.
    pub fn guarded(&self, s: &Scene, r: &Raster, by: f64) -> Vec<u32> {
        let mut nodes = self.nodes(r, by);
        if s.supplies.contains(&self.net) {
            let side = r.side() as u32;
            for layer in (0..s.roles.len() as u32).filter(|layer| s.roles[*layer as usize] == Role::Supplies) {
                nodes.extend(nodes.clone().iter().map(|k| layer * side + k % side));
            }
            nodes.sort_unstable();
            nodes.dedup();
        }
        nodes
    }
}

/// Rooms for all nets that need them: those of `care.first`, then those with the fewest contacts. Ground is poured wherever the others leave
/// room, and gets one only if it is among the first: then it is kept free of them, and poured like the rest.
pub fn rooms(d: &Design, s: &Scene, care: &Care) -> Vec<Room> {
    let mut heavy: Vec<(NetId, f64, f64, Vec<Vec<usize>>)> = Vec::new();
    let told = |net: NetId| care.flows.ground.as_ref().filter(|_| net == d.ground);
    for (net, n) in d.nets.iter().enumerate().filter(|(net, _)| s.poured != Some(*net) || care.first.contains(net)) {
        let Some(amps) = told(net).map(Back::amps).or(n.class.amps) else { continue };
        let width = classes::width_for_mm(&d.board, Copper::TOP, amps);
        // Only a net that got too warm has a room between the holes of one part.
        let contacts = contacts(d, s, net, care.first.contains(&net));
        if classes::is_solid(&d.board, &NetClass { amps: Some(amps), ..n.class }) && contacts.len() > 1 {
            heavy.push((net, amps, width, contacts));
        }
    }
    heavy.sort_by_key(|(net, _, _, contacts)| (!care.first.contains(net), contacts.len(), *net));
    let mut out: Vec<Room> = Vec::new();
    for (net, amps, width, contacts) in heavy {
        let vias = classes::vias_for(&d.board, amps);
        let map = Map::new(s, net, (SPARE * width).min(WIDEST_MM), vias, &out);
        let of = |part: PartId| told(net).map_or_else(|| takes(d, &care.flows.most, net, part), |back| back.at(part));
        let takes: Vec<f64> = contacts.iter().map(|pads| of(s.pads[pads[0]].part)).collect();
        let wide = |most: f64| classes::width_for_mm(&d.board, Copper::TOP, amps.min(most)).max(d.board.rules.power_track_mm);
        let half = |most: f64| (SPARE * wide(most)).min(WIDEST_MM) / 2.0;
        let (areas, changes) = map.join(s, &contacts, &takes, half);
        if !areas.is_empty() {
            out.push(Room { net, vias, areas, changes });
        }
    }
    out
}

/// Pads through which the current of a net gets into the board, by part, or `apart` by the places that a part has.
fn contacts(d: &Design, s: &Scene, net: NetId, apart: bool) -> Vec<Vec<usize>> {
    let place =
        |p: &Terminal| p.pin.and_then(|pin| places(d, net, p.part).iter().position(|x| x.contains(&pin))).filter(|_| apart).unwrap_or(0);
    let mut by_part: Vec<((PartId, usize), Vec<usize>)> = Vec::new();
    for (i, p) in s.pads.iter().enumerate().filter(|(_, p)| p.net == Some(net)) {
        let here = (p.part, place(p));
        match by_part.iter_mut().find(|(x, _)| *x == here) {
            Some((_, pads)) => pads.push(i),
            None => by_part.push((here, vec![i])),
        }
    }
    by_part.into_iter().filter(|((part, _), _)| contact_mm2(d, *part, net).is_some()).map(|(_, pads)| pads).collect()
}

/// The most that can go through each way, one after the other as they were joined: what the
/// contacts beyond it take, or all the others give, whichever is less. A way begins at a contact
/// that it reaches and ends at an earlier way, at a contact reached before, or at the first one.
fn loads(ways: &[Vec<usize>], at: &[usize], takes: &[f64]) -> Vec<f64> {
    let before = |i: usize| {
        let end = ways[i][ways[i].len() - 1];
        let through = |way: &Vec<usize>| way.contains(&end) || at[end] > 0 && at[way[0]] == at[end];
        ways[..i].iter().position(through)
    };
    let mut beyond: Vec<f64> = ways.iter().map(|way| takes[at[way[0]] - 1]).collect();
    for i in (0..ways.len()).rev() {
        if let Some(earlier) = before(i) {
            beyond[earlier] += beyond[i];
        }
    }
    // Contacts on the near side of each way.
    let inside = |i: usize| {
        let mut far = vec![false; ways.len()];
        far[i] = true;
        (i + 1..ways.len()).for_each(|k| far[k] = before(k).is_some_and(|b| far[b]));
        far
    };
    let near =
        |i: usize| takes[0] + inside(i).iter().zip(ways).filter(|(far, _)| !**far).map(|(_, way)| takes[at[way[0]] - 1]).sum::<f64>();
    (0..ways.len()).map(|i| beyond[i].min(near(i))).collect()
}

/// How wide the way of one net can be everywhere on both sides of the board.
struct Map {
    step: f64,
    nx: usize,
    ny: usize,
    layers: [Copper; 2],
    /// Half the width by place, one side after the other; negative where nothing fits.
    half: Vec<f64>,
    /// What a way needs, and what a place needs that has room for all vias.
    most: f64,
    bundle: f64,
}

impl Map {
    fn new(s: &Scene, net: NetId, width: f64, vias: usize, others: &[Room]) -> Map {
        let b = s.board;
        let step = STEP_MM.max((b.width_mm * b.height_mm / MOST_PLACES).sqrt());
        let count = |mm: f64| (mm / step).floor() as usize + 1;
        let (nx, ny, most) = (count(b.width_mm), count(b.height_mm), width / 2.0);
        let layers = [Copper::TOP, Copper(b.layers - 1)];
        let bundle = (vias as f64).sqrt() * s.vias_apart() / 2.0;
        let far = most.max(bundle);
        let mut m = Map { step, nx, ny, layers, half: vec![far; 2 * nx * ny], most, bundle };
        for k in 0..nx * ny {
            let p = m.point(k);
            if !s.inside(p, far) {
                // Halves the way to the widest that stays away from the edge.
                let (mut fits, mut not) = (-1.0, far);
                while s.inside(p, 0.0) && not - fits > 0.01 {
                    let half = (fits + not) / 2.0;
                    if s.inside(p, half) { fits = half } else { not = half }
                }
                (m.half[k], m.half[k + nx * ny]) = (fits, fits);
            }
        }
        for p in s.pads.iter().filter(|p| p.net != Some(net)) {
            for layer in layers.into_iter().filter(|c| p.on.has(c.index())) {
                m.keep(&p.shape, Sheets::one(layer), s.apart.between(p.net, Some(net), layer.index()));
            }
        }
        for h in s.holes.iter().filter(|h| !h.plated || h.net != Some(net)) {
            m.keep(&h.shape, Sheets::ALL, h.keep.unwrap_or(0.0));
        }
        for k in s.closed.iter().filter(|k| k.pour) {
            m.keep(&k.area, k.on, CLEAR_OF_KEEPOUT);
        }
        for o in others {
            for (layer, shape) in &o.areas {
                m.keep(shape, Sheets::one(*layer), s.apart.between(Some(o.net), Some(net), layer.index()));
            }
        }
        m
    }

    fn side(&self) -> usize {
        self.nx * self.ny
    }

    fn point(&self, k: usize) -> Point {
        let k = k % self.side();
        ((k % self.nx) as f64 * self.step, (k / self.nx) as f64 * self.step)
    }

    fn nearest(&self, p: Point) -> usize {
        let line = |x: f64, count: usize| ((x / self.step).round().max(0.0) as usize).min(count - 1);
        line(p.1, self.ny) * self.nx + line(p.0, self.nx)
    }

    /// Places of the first side in the rectangle around a shape.
    fn around(&self, s: &Shape, by: f64) -> impl Iterator<Item = usize> + use<> {
        let (b, step, nx) = (s.bounds().grown(by), self.step, self.nx);
        let lines = |from: f64, to: f64, count: usize| {
            ((from / step).ceil().max(0.0) as usize).min(count)..(((to / step).floor() + 1.0).max(0.0) as usize).min(count)
        };
        let (columns, rows) = (lines(b.min.0, b.max.0, self.nx), lines(b.min.1, b.max.1, self.ny));
        rows.flat_map(move |j| columns.clone().map(move |i| j * nx + i))
    }

    fn keep(&mut self, s: &Shape, on: Sheets, gap: f64) {
        for k in self.around(s, self.most.max(self.bundle) + gap) {
            let half = s.distance_to(self.point(k)) - gap;
            for side in 0..2 {
                if on.has(self.layers[side].index()) {
                    let at = &mut self.half[side * self.nx * self.ny + k];
                    *at = at.min(half);
                }
            }
        }
    }

    /// Ways from contact to contact, as the areas that they cover. `takes` says what goes through
    /// each contact at most, `half_for` half the width for so many amperes.
    fn join(&self, s: &Scene, contacts: &[Vec<usize>], takes: &[f64], half_for: impl Fn(f64) -> f64) -> (Vec<(Copper, Shape)>, Vec<Shape>) {
        let side = self.side();
        let least = s.board.rules.power_track_mm.max(s.board.rules.track_mm) / 2.0;
        // The contact at a place, plus one.
        let mut at = vec![0; 2 * side];
        for (c, pads) in contacts.iter().enumerate() {
            for p in pads.iter().map(|i| &s.pads[*i]) {
                let own: Vec<usize> = self.around(&p.shape, 0.0).filter(|k| p.shape.distance_to(self.point(*k)) == 0.0).collect();
                for l in (0..2).filter(|l| p.on.has(self.layers[*l].index())) {
                    own.iter().for_each(|k| at[l * side + k] = c + 1);
                }
            }
        }
        let mut joined = vec![false; contacts.len() + 1];
        joined[1] = true;
        let mut tree: Vec<usize> = (0..2 * side).filter(|k| at[*k] == 1).collect();
        let mut ways: Vec<Vec<usize>> = Vec::new();
        while let Some(way) = self.next(&tree, &at, &joined, least) {
            let reached = at[way[0]];
            joined[reached] = true;
            tree.extend(&way);
            tree.extend((0..2 * side).filter(|k| at[*k] == reached));
            ways.push(way);
        }
        let loads = loads(&ways, &at, takes);

        let (mut areas, mut changes) = (Vec::new(), Vec::new());
        // Contacts from which some of the current has to go to the other side.
        let mut torn = vec![false; contacts.len()];
        for (way, load) in ways.iter().zip(loads) {
            let (reached, most) = (at[way[0]], half_for(load));
            let wide = |k: usize| self.half[k].min(most);
            let narrow = way.iter().filter(|k| at[**k] == 0).any(|k| wide(*k) < ENOUGH * most);
            let other = |k: usize| (k + side) % (2 * side);
            for w in way.windows(2) {
                if w[1] == other(w[0]) {
                    changes.push(Shape::disc(self.point(w[0]), 0.0));
                    let both = [w[0], w[1]].map(|k| {
                        (self.layers[k / side], Shape::disc(self.point(k), 2.0 * self.half[k].min(self.bundle.max(self.most)).max(least)))
                    });
                    areas.extend(both);
                    continue;
                }
                let mut stroke = |a: usize, b: usize, by: f64| {
                    let half = wide(a).min(wide(b)).min(by);
                    if half >= least {
                        areas.push((self.layers[a / side], Shape::stroke(self.point(a), self.point(b), 2.0 * half)));
                    }
                };
                stroke(w[0], w[1], most);
                if narrow {
                    // What is missing, and nowhere so little that few vias fit.
                    let left = most - wide(w[0]).min(wide(w[1]));
                    stroke(other(w[0]), other(w[1]), left.max(most / 2.0));
                }
            }
            if narrow {
                // On to the middle of the pads, where vias can go through the largest.
                for (end, contact) in [(way[0], reached), (way[way.len() - 1], at[way[way.len() - 1]])] {
                    let Some(pads) = contact.checked_sub(1).map(|c| &contacts[c]) else { continue };
                    if let Some(p) = pads.iter().map(|i| &s.pads[*i]).find(|p| p.open) {
                        let room = self.room(other(end) / side, self.point(end), p.at);
                        if room >= least {
                            areas.push((self.layers[other(end) / side], Shape::stroke(self.point(end), p.at, 2.0 * room)));
                        }
                    }
                }
                (torn[reached - 1], torn[at[way[way.len() - 1]].max(1) - 1]) = (true, true);
            }
        }
        // A hole with a wall joins both sides by itself. The pads of a contact are one place.
        for pads in contacts.iter().zip(torn).filter(|(_, torn)| *torn).map(|(pads, _)| pads) {
            if pads.iter().all(|i| s.pads[*i].kind == Kind::Surface) {
                let bounds = pads.iter().map(|i| s.pads[*i].shape.bounds());
                let all = bounds.reduce(|a, b| Rect::around([a.min, a.max, b.min, b.max]).unwrap_or(a));
                changes.extend(all.map(|b| {
                    let middle = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
                    Shape::rect(middle, (b.max.0 - b.min.0, b.max.1 - b.min.1), 0.0, 0.0)
                }));
            }
        }
        // They share the current: what leads to one of them reaches the others.
        for pads in contacts.iter().map(|pads| pads.iter().map(|i| &s.pads[*i]).collect::<Vec<_>>()) {
            for (a, b) in pads.iter().zip(pads.iter().skip(1)) {
                let width = a.size.0.min(a.size.1).min(b.size.0.min(b.size.1));
                if a.shape.distance(&b.shape) > width {
                    continue;
                }
                for l in (0..2).filter(|l| [a, b].iter().all(|p| p.on.has(self.layers[*l].index()))) {
                    // As wide as there is room: current of others may pass here as well.
                    let room = self.room(l, a.at, b.at);
                    areas.push((self.layers[l], Shape::stroke(a.at, b.at, 2.0 * room.max(width / 2.0))));
                }
            }
        }
        let corners = self.corners(&areas, s, contacts);
        areas.extend(corners);
        (areas, changes)
    }

    /// What is missing where areas of the net meet: all of the current crowds at the inner corner,
    /// so it gets round, as wide as half a way.
    fn corners(&self, areas: &[(Copper, Shape)], s: &Scene, contacts: &[Vec<usize>]) -> Vec<(Copper, Shape)> {
        let (side, by) = (self.side(), self.most / 2.0);
        let mut out = Vec::new();
        for (l, layer) in self.layers.into_iter().enumerate() {
            let pads = contacts.iter().flatten().map(|i| &s.pads[*i]).filter(|p| p.on.has(layer.index())).map(|p| p.shape.clone());
            let there: Vec<Shape> = areas.iter().filter(|(c, _)| *c == layer).map(|(_, a)| a.clone()).chain(pads).collect();
            let polygons: Vec<Polygon> = there.iter().map(|a| Polygon { outer: a.polygon(ERROR_MM), holes: Vec::new() }).collect();
            let round = grow(&grow(&union(&polygons, &[]), by), -by);
            let inside = |p: Point| contains(&round, p);
            // Nothing round is farther from the areas than what they grew by.
            let mut near = vec![false; side];
            let mut taken = vec![false; side];
            for a in &there {
                for k in self.around(a, by) {
                    let gap = a.distance_to(self.point(k));
                    near[k] |= gap <= by;
                    taken[k] |= gap <= 0.0;
                }
            }
            let new = (0..side).filter(|k| near[*k] && !taken[*k] && self.half[l * side + k] >= self.step && inside(self.point(*k)));
            out.extend(new.map(|k| (layer, Shape::disc(self.point(k), 2.0 * self.step))));
        }
        out
    }

    /// Half the width that a straight way can have on one side of the board.
    fn room(&self, l: usize, a: Point, b: Point) -> f64 {
        let count = (nihilo_geom::length((b.0 - a.0, b.1 - a.1)) / self.step).ceil().max(1.0);
        let at = |i: f64| (a.0 + (b.0 - a.0) * i / count, a.1 + (b.1 - a.1) * i / count);
        (0..=count as usize).map(|i| self.half[l * self.side() + self.nearest(at(i as f64))]).fold(self.most, f64::min)
    }

    /// The best way from what is joined to the next contact, from its end. A narrow place costs
    /// by the square: that is how much warmer it gets.
    fn next(&self, tree: &[usize], at: &[usize], joined: &[bool], least: f64) -> Option<Vec<usize>> {
        let (side, nx) = (self.side(), self.nx as isize);
        let mut best = vec![(f64::INFINITY, usize::MAX); 2 * side];
        let mut heap = BinaryHeap::new();
        // Prices as whole numbers: they have an order.
        let key = |price: f64| (price * 1e6) as u64;
        for &k in tree {
            best[k] = (0.0, k);
            heap.push(Reverse((0, k)));
        }
        while let Some(Reverse((price, k))) = heap.pop() {
            if price > key(best[k].0) {
                continue;
            }
            if !joined[at[k]] && at[k] > 0 {
                let mut way = vec![k];
                while best[way[way.len() - 1]].1 != way[way.len() - 1] {
                    way.push(best[way[way.len() - 1]].1);
                }
                return Some(way);
            }
            let (x, y) = (k % side % self.nx, k % side / self.nx);
            let here = best[k].0;
            let open = |q: usize| self.half[q] >= least || at[q] > 0;
            let half = |q: usize| self.half[q].clamp(least, self.most);
            let mut offer = |q: usize, more: f64| {
                if open(q) && here + more < best[q].0 {
                    best[q] = (here + more, k);
                    heap.push(Reverse((key(here + more), q)));
                }
            };
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)] {
                let (i, j) = (x as isize + dx, y as isize + dy);
                if (0..nx).contains(&i) && (0..self.ny as isize).contains(&j) {
                    let q = (k / side) * side + (j * nx + i) as usize;
                    let length = self.step * f64::from((dx * dx + dy * dy) as i32).sqrt();
                    offer(q, length / half(q).min(half(k)).powi_(2));
                }
            }
            let q = (k + side) % (2 * side);
            // Where there is room for a few vias only, each of them carries more.
            let crowd = (self.bundle / self.half[q].min(self.half[k]).max(least)).max(1.0);
            offer(q, THROUGH_MM / self.most.powi_(2) * crowd.powi_(4));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A supply feeds two plugs one behind the other and a motor from the middle of the first way.
    #[test]
    fn ways_carry_what_is_beyond() {
        let mut at = vec![0; 40];
        (at[0], at[9], at[19], at[35]) = (1, 2, 3, 4);
        let ways = vec![(0..=9).rev().collect::<Vec<_>>(), (9..=19).rev().collect(), vec![35, 25, 15, 5]];
        assert_eq!(loads(&ways, &at, &[20.0, 3.0, 2.0, 8.0]), [13.0, 2.0, 8.0]);
        // No more than the supply gives, and what does not say takes everything.
        assert_eq!(loads(&ways, &at, &[6.0, f64::INFINITY, 2.0, 8.0]), [6.0, 2.0, 8.0]);
    }
}
