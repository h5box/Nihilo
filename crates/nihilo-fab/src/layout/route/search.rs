//! The cheapest way between two sets of nodes of the raster.

use super::raster::{FREE, Raster};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Eight directions, counter-clockwise from positive x; odd ones are diagonal.
pub const DIRECTIONS: usize = 8;
/// Instead of a direction: through the board, and from nowhere.
const DROP: usize = 8;
const START: usize = 9;
/// States of a node in an exact search: a direction of arrival, or none.
const STATES: usize = 9;
/// A pressure under which nobody shares a place.
pub const HARD: u32 = 1 << 20;

/// Prices; a straight step on the upper side is 10.
#[derive(Clone, Copy, Debug)]
pub struct Prices {
    /// Straight and diagonal step, by side.
    pub step: [[u32; 2]; 2],
    pub via: u32,
    /// A bend by 45 and by 90 degrees.
    pub bend: [u32; 2],
    /// A supply track that is thin far from a pad costs that many times more.
    pub thin: u32,
}

/// Where a way may begin or end.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub node: u32,
    /// One bit for every direction in which a track may leave from here.
    pub ways: u8,
}

pub struct Errand<'a> {
    pub owner: u16,
    /// Prefers wide tracks.
    pub supply: bool,
    pub from: &'a [End],
    /// The first `aim` of these are what the search heads for; the others end
    /// it as well.
    pub to: &'a [End],
    pub aim: usize,
    /// The way may also end with a via anywhere, at this price.
    pub to_plane: Option<u32>,
    /// Where thin supply tracks are no fault.
    pub near_pads: &'a [u32],
    /// Vias of the same net, as nodes of the upper side.
    pub vias: &'a [u32],
    /// Price of a place that somebody else uses.
    pub pressure: u32,
    /// Only a way that costs less is of interest.
    pub limit: u32,
}

/// A way over the raster: nodes that follow each other, and for each step
/// whether the track is wide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub nodes: Vec<u32>,
    pub wide: Vec<bool>,
}

/// The best way to a state so far: its price, the search it belongs to, how it
/// came here, whether it is wide and whether it is final.
#[derive(Clone, Copy)]
struct Label(u64);

const WIDE: u64 = 1 << 4;
const FINAL: u64 = 1 << 5;
const ROUND: u32 = 6;

impl Label {
    fn new(price: u32, round: u32, from: usize, wide: bool) -> Label {
        Label(u64::from(price) << 32 | u64::from(round) << ROUND | from as u64 | if wide { WIDE } else { 0 })
    }
    fn price(self) -> u32 {
        (self.0 >> 32) as u32
    }
    fn from(self) -> usize {
        self.0 as usize & 15
    }
    fn of(self, round: u32) -> bool {
        self.0 as u32 >> ROUND == round
    }
}

pub struct Search {
    /// Labels by node, and by state for exact searches. The system provides
    /// this memory only where a search really goes.
    by_node: Vec<u64>,
    by_state: Vec<u64>,
    /// The round in which a node is an end, and its `ways` in the lowest byte.
    starts: Vec<u32>,
    goals: Vec<u32>,
    near: Vec<u32>,
    /// The round in which it was found, and the least that is still to be paid.
    ahead: Vec<u64>,
    round: u32,
    heap: BinaryHeap<Reverse<(u32, u32, u32)>>,
    /// States looked at so far: a measure of time that is the same everywhere.
    pub effort: u64,
    /// Where the last search looked.
    pub seen: Field,
}

/// A rectangle of columns and rows of the raster; both ends belong to it.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub low: (i32, i32),
    pub high: (i32, i32),
}

impl Field {
    pub const EMPTY: Field = Field { low: (i32::MAX, i32::MAX), high: (i32::MIN, i32::MIN) };

    pub fn around(r: &Raster, nodes: impl Iterator<Item = u32>) -> Field {
        let mut f = Field::EMPTY;
        nodes.for_each(|node| f.add(r.place(node as usize)));
        f
    }

    pub fn add(&mut self, (x, y): (i32, i32)) {
        self.low = (self.low.0.min(x), self.low.1.min(y));
        self.high = (self.high.0.max(x), self.high.1.max(y));
    }

    /// Whether the two come closer than `by` steps.
    pub fn near(&self, other: &Field, by: i32) -> bool {
        self.low.0 <= other.high.0 + by
            && other.low.0 <= self.high.0 + by
            && self.low.1 <= other.high.1 + by
            && other.low.1 <= self.high.1 + by
    }

    /// Straight and diagonal steps to the rectangle.
    fn steps_to(&self, (x, y): (i32, i32)) -> (u32, u32) {
        let dx = (self.low.0 - x).max(x - self.high.0).max(0) as u32;
        let dy = (self.low.1 - y).max(y - self.high.1).max(0) as u32;
        (dx.abs_diff(dy), dx.min(dy))
    }

    pub fn longest_side(&self) -> i32 {
        (self.high.0 - self.low.0).max(self.high.1 - self.low.1)
    }
}

impl Search {
    pub fn new(r: &Raster) -> Search {
        let n = 2 * r.side();
        Search {
            by_node: vec![0; n],
            by_state: vec![0; n * STATES],
            starts: vec![0; n],
            goals: vec![0; n],
            near: vec![0; n],
            ahead: vec![0; n],
            round: 0,
            heap: BinaryHeap::new(),
            effort: 0,
            seen: Field::EMPTY,
        }
    }

    /// A cheap way and its price. Every node remembers only the best way to it,
    /// so bends are not always counted right.
    pub fn quick(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<(Path, u32)> {
        self.run(Walk::<false>::new(r, extra, prices, e))
    }

    /// The cheapest way and its price.
    pub fn exact(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<(Path, u32)> {
        self.run(Walk::<true>::new(r, extra, prices, e))
    }

    /// The same way with the widths that are possible now, and its price; `None`
    /// if it is not possible any more.
    pub fn again(&self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand, nodes: &[u32]) -> Option<(Path, u32)> {
        let w = Walk::<true>::new(r, extra, prices, e);
        let mut path = Path { nodes: nodes.to_vec(), wide: Vec::new() };
        let (mut price, mut came) = (0, START);
        for step in nodes.windows(2) {
            let (a, b) = (step[0] as usize, step[1] as usize);
            let Some(d) = r.direction(a, b) else {
                price += w.drop(a)? + prices.via;
                path.wide.push(false);
                came = DROP;
                continue;
            };
            let (step, wide) = w.step(a, b, d, e.near_pads.binary_search(&(b as u32)).is_ok())?;
            price += step + w.turn(came, d)?;
            path.wide.push(wide);
            came = d;
        }
        Some((path, price))
    }

    fn run<const EXACT: bool>(&mut self, w: Walk<EXACT>) -> Option<(Path, u32)> {
        self.round = (self.round + 1) & 0xff_ffff;
        self.heap.clear();
        self.seen = Field::EMPTY;
        let mut labels = std::mem::take(if EXACT { &mut self.by_state } else { &mut self.by_node });
        self.mark(&w, &mut labels);
        let found = self.expand(&w, &mut labels);
        let path = found.map(|(state, onto_plane, price)| (w.trace(&labels, state, onto_plane), price));
        *(if EXACT { &mut self.by_state } else { &mut self.by_node }) = labels;
        path
    }

    fn mark<const EXACT: bool>(&mut self, w: &Walk<EXACT>, labels: &mut [u64]) {
        let round = self.round;
        let put = |map: &mut [u32], end: &End| {
            let m = &mut map[end.node as usize];
            let before = if *m >> 8 == round { *m as u8 } else { 0 };
            // Whoever may leave a pad in any direction may do so also on a track.
            *m = round << 8 | u32::from(before | end.ways);
        };
        w.errand.to.iter().for_each(|end| put(&mut self.goals, end));
        w.errand.near_pads.iter().for_each(|node| self.near[*node as usize] = round);
        for end in w.errand.from {
            put(&mut self.starts, end);
            let i = w.state(end.node as usize, START);
            if !Label(labels[i]).of(round) {
                labels[i] = Label::new(0, round, START, false).0;
                let ahead = w.ahead(&mut self.ahead, round, end.node as usize);
                self.heap.push(Reverse((ahead, ahead, i as u32)));
            }
        }
    }

    /// The last state of the best way, whether a via to the plane follows, and
    /// the price.
    fn expand<const EXACT: bool>(&mut self, w: &Walk<EXACT>, labels: &mut [u64]) -> Option<(usize, bool, u32)> {
        let (round, e) = (self.round, w.errand);
        let mut plane: Option<(u32, usize)> = None;
        while let Some(Reverse((total, _, i))) = self.heap.pop() {
            let i = i as usize;
            let here = Label(labels[i]);
            if here.0 & FINAL != 0 {
                continue;
            }
            labels[i] |= FINAL;
            self.effort += 1;
            let price = here.price();
            if let Some((best, i)) = plane.filter(|(best, _)| price >= *best) {
                return (best < e.limit).then_some((i, true, best));
            }
            if total >= e.limit {
                return None;
            }
            let (node, came) = w.place(i, here);
            self.seen.add(w.raster.place(node));
            if came != START && self.goals[node] >> 8 == round {
                return Some((i, false, price));
            }
            let mut offer = |node: usize, d: usize, price: u32, from: usize, wide: bool| {
                let i = w.state(node, d);
                let l = Label(labels[i]);
                if !l.of(round) || l.0 & FINAL == 0 && price < l.price() {
                    labels[i] = Label::new(price, round, from, wide).0;
                    let ahead = w.ahead(&mut self.ahead, round, node);
                    self.heap.push(Reverse((price + ahead, ahead, i as u32)));
                }
            };
            for d in 0..DIRECTIONS {
                if came == START && self.starts[node] >> d & 1 == 0 {
                    continue;
                }
                let Some(turn) = w.turn(came, d) else { continue };
                let next = node.wrapping_add_signed(w.step[d]);
                let goal = self.goals[next];
                if goal >> 8 == round && goal >> ((d + 4) % DIRECTIONS) & 1 == 0 {
                    continue;
                }
                let Some((step, wide)) = w.step(node, next, d, self.near[next] == round) else { continue };
                offer(next, d, price + turn + step, if EXACT { came.min(DROP) } else { d }, wide);
            }
            if came == DROP {
                continue;
            }
            let Some(drop) = w.drop(node) else { continue };
            match e.to_plane {
                Some(p) if plane.is_none_or(|(best, _)| price + drop + p < best) => plane = Some((price + drop + p, i)),
                Some(_) => {}
                None => offer(w.raster.across(node), DROP, price + drop + w.prices.via, if EXACT { came.min(DROP) } else { DROP }, false),
            }
        }
        plane.filter(|(best, _)| *best < e.limit).map(|(best, i)| (i, true, best))
    }
}

/// One search: what a step costs and where it leads.
struct Walk<'a, const EXACT: bool> {
    raster: &'a Raster,
    nodes: usize,
    extra: &'a [u16],
    prices: &'a Prices,
    errand: &'a Errand<'a>,
    target: Target,
    /// From a node to the next one in each direction, and to the cell that a
    /// diagonal step crosses.
    step: [isize; DIRECTIONS],
    cell: [isize; DIRECTIONS],
}

impl<'a, const EXACT: bool> Walk<'a, EXACT> {
    fn new(raster: &'a Raster, extra: &'a [u16], prices: &'a Prices, errand: &'a Errand<'a>) -> Self {
        let nx = raster.nx as isize;
        let target = Target::around(raster, &errand.to[..errand.aim]);
        Walk {
            raster,
            nodes: 2 * raster.side(),
            extra,
            prices,
            errand,
            target,
            step: raster.steps(),
            cell: [0, 0, 0, -1, 0, -nx - 1, 0, -nx],
        }
    }

    fn state(&self, node: usize, d: usize) -> usize {
        if EXACT { d.min(DROP) * self.nodes + node } else { node }
    }

    /// Node of a state and the direction in which it was reached.
    fn place(&self, i: usize, l: Label) -> (usize, usize) {
        match i / self.nodes {
            _ if !EXACT => (i, l.from()),
            DROP if l.from() == START => (i % self.nodes, START),
            d => (i % self.nodes, d),
        }
    }

    fn ahead(&self, known: &mut [u64], round: u32, node: usize) -> u32 {
        if self.errand.to_plane.is_some() {
            return 0;
        }
        if known[node] >> 32 != u64::from(round) {
            known[node] = u64::from(round) << 32 | u64::from(self.target.ahead(self.raster, self.prices, node));
        }
        known[node] as u32
    }

    fn free(&self, owner: u16) -> bool {
        owner == FREE || owner == self.errand.owner
    }

    /// Price of going on in direction `d`; `None` for a sharp bend.
    fn turn(&self, came: usize, d: usize) -> Option<u32> {
        if came >= DROP {
            return Some(0);
        }
        match (d + DIRECTIONS - came) % DIRECTIONS {
            0 => Some(0),
            1 | 7 => Some(self.prices.bend[0]),
            2 | 6 => Some(self.prices.bend[1]),
            _ => None,
        }
    }

    /// What tracks of a class find on a step: the number of others in their way,
    /// `None` where the board itself is.
    fn others(&self, class: usize, node: usize, next: usize, d: usize) -> Option<u32> {
        let spots = &self.raster.tracks[class];
        let mut busy = spots[next].busy;
        if !self.free(spots[next].owner) {
            return None;
        }
        if class == 1 {
            busy = busy.max(spots[node].busy);
            if !self.free(spots[node].owner) {
                return None;
            }
        }
        if d % 2 == 1 {
            let cell = spots[node.wrapping_add_signed(self.cell[d])];
            busy = busy.max(cell.cell_busy);
            if !self.free(cell.cell_owner) {
                return None;
            }
        }
        (busy == 0 || self.errand.pressure < HARD).then_some(u32::from(busy))
    }

    /// Price of a step, and whether it is made in full width.
    fn step(&self, node: usize, next: usize, d: usize, near_pad: bool) -> Option<(u32, bool)> {
        let e = self.errand;
        let plain = self.prices.step[node / self.raster.side()][d % 2];
        let thin = self.others(0, node, next, d)? * e.pressure;
        let base = plain + u32::from(self.extra[next]);
        if !e.supply {
            return Some((base + thin, false));
        }
        let thin = thin + if near_pad { 0 } else { plain * self.prices.thin };
        match self.others(1, node, next, d).map(|busy| busy * e.pressure) {
            Some(wide) if wide <= thin => Some((base + wide, true)),
            _ => Some((base + thin, false)),
        }
    }

    /// Price of a via here beyond that of the hole itself.
    fn drop(&self, node: usize) -> Option<u32> {
        let (e, r) = (self.errand, self.raster);
        let k = node % r.side();
        let v = r.vias[k];
        let hard = v.busy > 0 && e.pressure >= HARD;
        if !self.free(v.owner)
            || hard
            || !self.free(r.tracks[0][r.across(node)].owner)
            || e.vias.iter().any(|other| r.too_close(*other as usize, k))
        {
            return None;
        }
        Some(u32::from(v.busy) * e.pressure + u32::from(self.extra[k]) + u32::from(self.extra[k + r.side()]))
    }

    fn trace(&self, labels: &[u64], state: usize, onto_plane: bool) -> Path {
        let (mut node, mut d) = self.place(state, Label(labels[state]));
        let mut p = Path { nodes: vec![node as u32], wide: Vec::new() };
        while d != START {
            let l = Label(labels[self.state(node, d)]);
            node = if d == DROP { self.raster.across(node) } else { node.wrapping_add_signed(-self.step[d]) };
            p.nodes.push(node as u32);
            p.wide.push(l.0 & WIDE != 0);
            let before = self.state(node, if EXACT { l.from() } else { 0 });
            d = self.place(before, Label(labels[before])).1;
        }
        p.nodes.reverse();
        p.wide.reverse();
        if onto_plane {
            p.nodes.push(self.raster.across(p.nodes[p.nodes.len() - 1] as usize) as u32);
            p.wide.push(false);
        }
        p
    }
}

/// Where a search heads for: rectangles around a few goals each.
struct Target {
    fields: Vec<(Field, [bool; 2])>,
}

/// Longest side of such a rectangle, in steps.
const TILE: i32 = 16;

impl Target {
    fn around(r: &Raster, to: &[End]) -> Target {
        let tile = |end: &End| {
            let (x, y) = r.place(end.node as usize);
            (y / TILE, x / TILE)
        };
        let mut nodes: Vec<((i32, i32), u32)> = to.iter().map(|end| (tile(end), end.node)).collect();
        nodes.sort_unstable();
        let field = |some: &[((i32, i32), u32)]| {
            let on = [0, 1].map(|side| some.iter().any(|(_, node)| *node as usize / r.side() == side));
            (Field::around(r, some.iter().map(|(_, node)| *node)), on)
        };
        Target { fields: nodes.chunk_by(|a, b| a.0 == b.0).map(field).collect() }
    }

    /// Never more than what is really still to be paid.
    fn ahead(&self, r: &Raster, p: &Prices, node: usize) -> u32 {
        let (side, place) = (node / r.side(), r.place(node));
        let price = |(field, on): &(Field, [bool; 2])| {
            let (straight, diagonal) = field.steps_to(place);
            let along = |side: usize| straight * p.step[side][0] + diagonal * p.step[side][1];
            let cheap = along(0).min(along(1)) + p.via;
            if on[side] { along(side).min(cheap) } else { cheap }
        };
        self.fields.iter().map(price).min().unwrap_or(0)
    }
}
