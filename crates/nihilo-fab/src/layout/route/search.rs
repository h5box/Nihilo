//! The cheapest way from what is already connected to one more pad.

use super::raster::{FREE, Raster};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Eight directions, counter-clockwise from positive x; odd ones are diagonal.
pub const DIRECTIONS: usize = 8;
/// Instead of a direction: to the other side of the board.
pub const DROP: u8 = 8;
const START: u8 = 9;
const WIDE: u8 = 0x40;
/// Price that nobody pays.
pub const HARD: u32 = 1 << 20;

/// Prices, 10 for a straight step on the upper side.
#[derive(Clone, Copy, Debug)]
pub struct Prices {
    /// Straight and diagonal step, by side.
    pub step: [[u32; 2]; 2],
    pub via: u32,
    /// A bend by 45 and by 90 degrees.
    pub bend: [u32; 2],
    /// Factor for supply tracks that are thin although no pad is near.
    pub thin: u32,
}

/// Where a way may begin.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub node: u32,
    /// One bit for every direction in which it may leave.
    pub ways: u8,
    pub price: u32,
}

pub struct Errand<'a> {
    pub owner: u16,
    /// Prefers wide tracks.
    pub supply: bool,
    pub from: &'a [Source],
    /// Nodes that end the way, with a price for ending there.
    pub to: &'a [(u32, u32)],
    /// The way may also end with a via anywhere, at this price.
    pub to_plane: Option<u32>,
    /// Where thin supply tracks are no fault.
    pub near_pads: &'a [u32],
    /// Vias of the same net.
    pub vias: &'a [u32],
    /// Price of a place that somebody else uses.
    pub pressure: u32,
    /// Give up beyond this price.
    pub limit: u32,
}

/// A way over the raster: nodes that follow each other, and for each step
/// whether the track is wide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub nodes: Vec<u32>,
    pub wide: Vec<bool>,
}

#[derive(Clone, Copy, Default)]
struct Label {
    price: u32,
    round: u32,
    /// How the way came here; bit 6: in full width.
    from: u8,
    done: bool,
}

pub struct Search {
    labels: Vec<Label>,
    /// Allowed first steps of sources.
    ways: Vec<u8>,
    /// Round in which a node is a goal, and its price.
    goals: Vec<(u32, u32)>,
    near: Vec<u32>,
    round: u32,
    heap: BinaryHeap<Reverse<(u32, u32, u32)>>,
    /// Nodes looked at so far, the measure of time.
    pub effort: u64,
}

/// Bounds of the goals, to estimate what is still ahead.
struct Target {
    low: (i32, i32),
    high: (i32, i32),
    on: [bool; 2],
}

impl Search {
    pub fn new(r: &Raster) -> Search {
        let n = 2 * r.side();
        Search {
            labels: vec![Label::default(); n],
            ways: vec![0; n],
            goals: vec![(0, 0); n],
            near: vec![0; n],
            round: 0,
            heap: BinaryHeap::new(),
            effort: 0,
        }
    }

    pub fn run(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<Path> {
        self.round += 1;
        self.heap.clear();
        let round = self.round;
        for (node, price) in e.to {
            self.goals[*node as usize] = (round, *price);
        }
        for node in e.near_pads {
            self.near[*node as usize] = round;
        }
        let target = Target::around(r, e.to);
        let ahead = |node: usize| if e.to_plane.is_some() { 0 } else { target.ahead(r, prices, node) };
        for s in e.from {
            let node = s.node as usize;
            let l = &mut self.labels[node];
            if l.round != round || s.price < l.price {
                *l = Label { price: s.price, round, from: START, done: false };
                self.ways[node] = s.ways;
                let h = ahead(node);
                self.heap.push(Reverse((s.price + h, h, s.node)));
            }
        }
        let side = r.side();
        let nx = r.nx as isize;
        let step = [1, nx + 1, nx, nx - 1, -1, -nx - 1, -nx, 1 - nx];
        let cell = [0, 0, 0, -1, 0, -nx - 1, 0, -nx];
        let free = |owner: u16| owner == FREE || owner == e.owner;
        let mut plane: Option<(u32, usize)> = None;
        while let Some(Reverse((_, _, node))) = self.heap.pop() {
            let node = node as usize;
            let here = self.labels[node];
            if here.done {
                continue;
            }
            self.labels[node].done = true;
            self.effort += 1;
            if plane.is_some_and(|(price, _)| here.price >= price) {
                break;
            }
            if self.goals[node].0 == round {
                return Some(self.trace(r, node));
            }
            if here.price > e.limit {
                break;
            }
            let layer = node / side;
            let came = here.from & 15;
            let room = r.tracks[1][node];
            let room = free(room.owner) && room.busy == 0;
            for d in 0..DIRECTIONS {
                let turn = match came {
                    START if self.ways[node] >> d & 1 == 0 => continue,
                    START | DROP => 0,
                    c => match (d as u8).wrapping_sub(c) & 7 {
                        0 => 0,
                        1 | 7 => prices.bend[0],
                        2 | 6 => prices.bend[1],
                        _ => continue,
                    },
                };
                let next = node.wrapping_add_signed(step[d]);
                let spot = r.tracks[0][next];
                if !free(spot.owner) || self.labels[next].round == round && self.labels[next].done {
                    continue;
                }
                let mut busy = spot.busy;
                let square = node.wrapping_add_signed(cell[d]);
                if d & 1 == 1 {
                    let c = r.tracks[0][square];
                    if !free(c.cell_owner) {
                        continue;
                    }
                    busy = busy.max(c.cell_busy);
                }
                if busy > 0 && e.pressure >= HARD {
                    continue;
                }
                let plain = prices.step[layer][d & 1];
                let mut price = here.price + plain + turn + u32::from(extra[next]) + u32::from(busy) * e.pressure;
                let mut from = d as u8;
                if e.supply {
                    let w = r.tracks[1][next];
                    let mut wide = room && free(w.owner) && w.busy == 0;
                    if wide && d & 1 == 1 {
                        let c = r.tracks[1][square];
                        wide = free(c.cell_owner) && c.cell_busy == 0;
                    }
                    if wide {
                        from |= WIDE;
                    } else if self.near[next] != round {
                        price += plain * prices.thin;
                    }
                }
                if self.goals[next].0 == round {
                    price += self.goals[next].1;
                }
                let l = &mut self.labels[next];
                if l.round != round || price < l.price {
                    *l = Label { price, round, from, done: false };
                    let h = ahead(next);
                    self.heap.push(Reverse((price + h, h, next as u32)));
                }
            }
            if came == DROP {
                continue;
            }
            let k = node % side;
            let v = r.vias[k];
            if !free(v.owner) || v.busy > 0 && e.pressure >= HARD || !far_from(r, e.vias, k) {
                continue;
            }
            let other = across(node, side);
            let price = here.price + u32::from(v.busy) * e.pressure + u32::from(extra[k]) + u32::from(extra[side + k]);
            if let Some(p) = e.to_plane {
                if plane.is_none_or(|(best, _)| price + p < best) {
                    plane = Some((price + p, node));
                }
                continue;
            }
            let l = self.labels[other];
            let there = r.tracks[0][other];
            let price = price + prices.via;
            if free(there.owner) && !(l.round == round && (l.done || l.price <= price)) {
                self.labels[other] = Label { price, round, from: DROP, done: false };
                let h = ahead(other);
                self.heap.push(Reverse((price + h, h, other as u32)));
            }
        }
        plane.map(|(_, node)| {
            let mut p = self.trace(r, node);
            p.nodes.push((across(node, side)) as u32);
            p.wide.push(false);
            p
        })
    }

    fn trace(&self, r: &Raster, end: usize) -> Path {
        let nx = r.nx as isize;
        let step = [1, nx + 1, nx, nx - 1, -1, -nx - 1, -nx, 1 - nx];
        let mut p = Path { nodes: vec![end as u32], wide: Vec::new() };
        let mut node = end;
        loop {
            let from = self.labels[node].from;
            node = match from & 15 {
                START => break,
                DROP => across(node, r.side()),
                d => node.wrapping_add_signed(-step[d as usize]),
            };
            p.nodes.push(node as u32);
            p.wide.push(from & WIDE != 0);
        }
        p.nodes.reverse();
        p.wide.reverse();
        p
    }
}

/// The same place on the other side of the board.
fn across(node: usize, side: usize) -> usize {
    if node < side { node + side } else { node - side }
}

/// Holes of one net need their distance, too.
fn far_from(r: &Raster, vias: &[u32], k: usize) -> bool {
    let at = |k: usize| ((k % r.nx) as f64, (k / r.nx) as f64);
    let p = at(k);
    vias.iter().all(|v| {
        let q = at(*v as usize % r.side());
        (p.0 - q.0).hypot(p.1 - q.1) * r.pitch >= r.via_apart - 1e-6
    })
}

impl Target {
    fn around(r: &Raster, to: &[(u32, u32)]) -> Target {
        let mut t = Target { low: (i32::MAX, i32::MAX), high: (i32::MIN, i32::MIN), on: [false; 2] };
        for (node, _) in to {
            let k = *node as usize % r.side();
            let (x, y) = ((k % r.nx) as i32, (k / r.nx) as i32);
            t.low = (t.low.0.min(x), t.low.1.min(y));
            t.high = (t.high.0.max(x), t.high.1.max(y));
            t.on[*node as usize / r.side()] = true;
        }
        t
    }

    /// Never more than the way really costs.
    fn ahead(&self, r: &Raster, p: &Prices, node: usize) -> u32 {
        let (layer, k) = (node / r.side(), node % r.side());
        let (x, y) = ((k % r.nx) as i32, (k / r.nx) as i32);
        let dx = (self.low.0 - x).max(x - self.high.0).max(0) as u32;
        let dy = (self.low.1 - y).max(y - self.high.1).max(0) as u32;
        let (long, short) = (dx.max(dy), dx.min(dy));
        let on = |layer: usize| (long - short) * p.step[layer][0] + short * p.step[layer][1];
        let cheap = on(0).min(on(1));
        if self.on[layer] { on(layer).min(cheap + p.via) } else { cheap + p.via }
    }
}
