//! The cheapest way between two sets of nodes of the raster.

use super::raster::{FREE, Raster};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Eight directions, counter-clockwise from positive x; odd ones are diagonal.
pub const DIRECTIONS: usize = 8;
/// Instead of a direction: through the board, and from nowhere.
const DROP: usize = 8;
const START: usize = 9;
/// States of a node in an exact search: a direction of arrival, or none.
const STATES: usize = 9;
/// A pressure under which nobody shares a place.
pub const HARD: u32 = 1 << 20;
/// So many nodes are looked at for a pocket around an end.
const POCKET: usize = 10_000;
/// What the bends of most ways cost together.
const BENDS: u32 = 60;

/// More layers of copper than a board can have.
pub const MOST_LAYERS: usize = 8;

/// Prices; a straight step of a signal on the component side is 10.
#[derive(Clone, Copy, Debug)]
pub struct Prices {
    /// Straight and diagonal step of a signal and of a supply, by layer.
    pub step: [[[u32; 2]; MOST_LAYERS]; 2],
    /// Of a signal and of a supply: the wall of a hole is thin, and a wide track cuts
    /// more out of the ground below.
    pub via: [u32; 2],
    /// A bend by 45 and by 90 degrees.
    pub bend: [u32; 2],
    /// What a thin supply track costs more near a pad and elsewhere, in percent.
    pub thin: [u32; 2],
    /// What a signal costs more where a supply track would not fit, in percent:
    /// closer to others than need be.
    pub tight: u32,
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
    /// Where thin supply tracks are no fault, only less good.
    pub near_pads: &'a [u32],
    /// Vias of the same net, as nodes of the first layer.
    pub vias: &'a [u32],
    /// Price of a place that somebody else uses.
    pub pressure: u32,
    /// Only a way that costs less is of interest.
    pub limit: u32,
}

/// A way over the raster: nodes that follow each other, and for each step whether the
/// track is wide. A via is a step from layer to layer for each that it passes.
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
/// The layer from which a hole was entered.
const LAYER: u32 = 6;
const ROUND: u32 = 9;
/// Rounds are counted up to this and then from 0 again.
const ROUNDS: u32 = (1 << (32 - ROUND)) - 1;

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
    fn layer(self) -> usize {
        (self.0 >> LAYER) as usize % MOST_LAYERS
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
    /// The round in which a node was reached, times two, and one more if from the target.
    pocket: Vec<u64>,
    /// The round in which it was found, and the least way to the target.
    ahead: Vec<u64>,
    round: u32,
    heap: BinaryHeap<Reverse<(u32, u32, u32)>>,
    /// States looked at so far: a measure of time that is the same everywhere.
    pub effort: u64,
    /// A search that may push others aside begins in the pocket if an end lies in one. From outside it would
    /// look at the whole board before it paid for breaking in; from inside it pays first and goes straight on.
    pub from_pockets: bool,
    /// The effort after which nothing is found any more.
    pub most: u64,
    /// Where the last search looked.
    pub seen: Field,
    /// Nobody wants to know any more: nothing is found from then on.
    pub given_up: Arc<AtomicBool>,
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
}

/// Bits for the number of a node.
fn node_bits(r: &Raster) -> u32 {
    r.nodes().next_power_of_two().ilog2()
}

impl Search {
    pub fn new(r: &Raster, most: u64) -> Search {
        let n = r.nodes();
        Search {
            by_node: vec![0; n],
            by_state: vec![0; STATES << node_bits(r)],
            starts: vec![0; n],
            goals: vec![0; n],
            near: vec![0; n],
            pocket: vec![0; n],
            ahead: vec![0; n],
            round: 0,
            heap: BinaryHeap::new(),
            effort: 0,
            from_pockets: false,
            most,
            seen: Field::EMPTY,
            given_up: Arc::default(),
        }
    }

    /// A cheap way and its price. Every node remembers only the best way to it,
    /// so bends are not always counted right.
    pub fn quick(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<(Path, u32)> {
        if e.to_plane.is_none() && (e.pressure >= HARD || self.from_pockets) {
            let alone = Errand { pressure: HARD, ..*e };
            match self.pocket_of(&Walk::new(r, extra, prices, &alone)) {
                Some(_) if e.pressure >= HARD => return None,
                Some(1) => return self.quick_back(r, extra, prices, e),
                _ => {}
            }
        }
        self.spaced(r, e, |search, e| search.any(r, extra, prices, e))
    }

    /// The same from the other end.
    fn quick_back(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<(Path, u32)> {
        let (from, others) = e.to.split_at(e.aim);
        let to: Vec<End> = e.from.iter().chain(others).copied().collect();
        let back = Errand { from, to: &to, aim: e.from.len(), ..*e };
        let (mut path, price) = self.spaced(r, &back, |search, e| search.any(r, extra, prices, e))?;
        path.nodes.reverse();
        path.wide.reverse();
        Some((path, price))
    }

    /// The cheapest way and its price.
    pub fn exact(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<(Path, u32)> {
        self.spaced(r, e, |search, e| search.cheapest(r, extra, prices, e))
    }

    /// A search knows the vias that are there, but not those of the way that it follows. If two of
    /// these are too close to each other, it goes again, and keeps away from the second.
    fn spaced(&mut self, r: &Raster, e: &Errand, find: impl Fn(&mut Search, &Errand) -> Option<(Path, u32)>) -> Option<(Path, u32)> {
        let mut vias = e.vias.to_vec();
        loop {
            let found = find(self, &Errand { vias: &vias, ..*e })?;
            match crowded(r, &found.0) {
                Some(via) => vias.push(via),
                None => return Some(found),
            }
        }
    }

    /// Which of the two ends lies in a small pocket without a way out, if one does. A search would look at
    /// the whole board before it knew.
    fn pocket_of(&mut self, w: &Walk<false>) -> Option<usize> {
        self.begin(w);
        let sides = [2 * u64::from(self.round), 2 * u64::from(self.round) + 1];
        let mut open = [w.errand.from, w.errand.to].map(|ends| ends.iter().map(|end| end.node as usize).collect::<Vec<_>>());
        for (nodes, side) in open.iter().zip(sides) {
            nodes.iter().for_each(|node| self.pocket[*node] = side);
        }
        // By turns, so that the smaller pocket ends the search.
        for _ in 0..POCKET {
            for i in 0..2 {
                let Some(node) = open[i].pop() else { return Some(i) };
                self.effort += 1;
                let along = (0..DIRECTIONS).filter_map(|d| {
                    let next = node.wrapping_add_signed(w.step[d]);
                    (next < w.nodes).then(|| (next, w.others(0, node, next, d).is_some()))
                });
                let through = w.other_layers(node).filter(|_| w.drop(node).is_some()).map(|k| (k, w.free(w.thin(k))));
                for (next, free) in along.chain(through) {
                    // The end itself may lie where nothing else may.
                    if self.pocket[next] == sides[1 - i] {
                        return None;
                    }
                    if free && self.pocket[next] != sides[i] {
                        self.pocket[next] = sides[i];
                        open[i].push(next);
                    }
                }
            }
        }
        None
    }

    fn any(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<(Path, u32)> {
        self.run(&Walk::<false>::new(r, extra, prices, e), e.limit)
    }

    fn cheapest(&mut self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand) -> Option<(Path, u32)> {
        let w = Walk::<true>::new(r, extra, prices, e);
        self.seen = Field::EMPTY;
        // The survey does not count bends, so the first margins can be too small.
        for margin in [BENDS, 10 * BENDS, u32::MAX] {
            let most = self.survey(&w, margin)?;
            let found = self.run(&w, most);
            if found.is_some() || most == e.limit {
                return found;
            }
        }
        None
    }

    /// The same way with the widths that are possible now, and its price; `None`
    /// if it is not possible any more.
    pub fn again(&self, r: &Raster, extra: &[u16], prices: &Prices, e: &Errand, nodes: &[u32]) -> Option<(Path, u32)> {
        let w = Walk::<true>::new(r, extra, prices, e);
        let mut path = Path { nodes: nodes.to_vec(), wide: Vec::new() };
        let (mut price, mut came) = (0, START);
        for (i, step) in nodes.windows(2).enumerate() {
            let (a, b) = (step[0] as usize, step[1] as usize);
            let Some(d) = r.direction(a, b) else {
                if came != DROP {
                    price += w.drop(a)? + w.via();
                }
                let through = nodes.get(i + 2).is_some_and(|c| r.direction(b, *c as usize).is_none());
                if !through && !w.free(w.thin(b)) {
                    return None;
                }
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

    fn run<const EXACT: bool>(&mut self, w: &Walk<EXACT>, most: u32) -> Option<(Path, u32)> {
        self.begin(w);
        let mut labels = std::mem::take(if EXACT { &mut self.by_state } else { &mut self.by_node });
        self.start(w, &mut labels);
        let found = self.expand(w, &mut labels, most);
        let path = found.map(|(state, onto_plane, price)| (w.trace(&labels, state, onto_plane), price));
        *(if EXACT { &mut self.by_state } else { &mut self.by_node }) = labels;
        path
    }

    /// Marks beginnings, ends and what is near pads for a new round.
    fn begin<const EXACT: bool>(&mut self, w: &Walk<EXACT>) {
        if self.given_up.load(Ordering::Relaxed) {
            self.effort = self.effort.max(self.most.saturating_add(1));
        }
        self.round = (self.round + 1) & ROUNDS;
        self.heap.clear();
        let round = self.round;
        // Whoever may leave a pad in any direction may do so also on a track.
        let put = |map: &mut [u32], end: &End| {
            let m = &mut map[end.node as usize];
            let before = if *m >> 8 == round { *m as u8 } else { 0 };
            *m = round << 8 | u32::from(before | end.ways);
        };
        w.errand.from.iter().for_each(|end| put(&mut self.starts, end));
        w.errand.to.iter().for_each(|end| put(&mut self.goals, end));
        w.errand.near_pads.iter().for_each(|node| self.near[*node as usize] = round);
    }

    /// Goes backwards from the ends without counting bends, and so learns for
    /// every node what is at least still to be paid from there. It stops at ways
    /// that are by `margin` dearer than the best, and returns that price; no way
    /// below it leads through a node that was not looked at. `None` if there is
    /// no way at all below the limit.
    fn survey(&mut self, w: &Walk<true>, margin: u32) -> Option<u32> {
        self.begin(w);
        let mut most = w.errand.limit;
        let mut reached = false;
        for end in w.errand.to {
            self.offer_before(w, end.node as usize, 0);
        }
        while let Some(Reverse((total, _, node))) = self.heap.pop() {
            let node = node as usize;
            let here = Label(self.by_node[node]);
            if here.0 & FINAL != 0 {
                continue;
            }
            if total >= most || self.effort > self.most {
                break;
            }
            self.by_node[node] |= FINAL;
            self.effort += 1;
            self.seen.add(w.raster.place(node));
            if !reached && self.starts[node] >> 8 == self.round {
                reached = true;
                most = most.min(here.price().saturating_add(margin));
            }
            self.spread_back(w, node, here.price());
        }
        reached.then_some(most)
    }

    /// Offers `price` for the rest of the way to all nodes before this one.
    fn spread_back(&mut self, w: &Walk<true>, node: usize, price: u32) {
        let goal = self.goals[node];
        let near = self.near[node] == self.round;
        for d in 0..DIRECTIONS {
            if goal >> 8 == self.round && goal >> ((d + 4) % DIRECTIONS) & 1 == 0 {
                continue;
            }
            let before = node.wrapping_add_signed(-w.step[d]);
            if before < w.nodes
                && w.free(w.thin(before))
                && let Some((step, _)) = w.step(before, node, d, near)
            {
                self.offer_before(w, before, price + step);
            }
        }
        if w.free(w.thin(node))
            && let Some(drop) = w.drop(node)
        {
            for other in w.other_layers(node) {
                self.offer_before(w, other, price + drop + w.via());
            }
        }
    }

    fn offer_before(&mut self, w: &Walk<true>, node: usize, price: u32) {
        let l = Label(self.by_node[node]);
        if !l.of(self.round) || l.0 & FINAL == 0 && price < l.price() {
            self.by_node[node] = Label::new(price, self.round, START, false).0;
            let ahead = w.ahead(&mut self.ahead, self.round, node);
            self.heap.push(Reverse((price + ahead, ahead, node as u32)));
        }
    }

    fn start<const EXACT: bool>(&mut self, w: &Walk<EXACT>, labels: &mut [u64]) {
        for end in w.errand.from {
            let i = w.state(end.node as usize, START);
            if !Label(labels[i]).of(self.round)
                && let Some(ahead) = self.left(w, end.node as usize)
            {
                labels[i] = Label::new(0, self.round, START, false).0;
                self.heap.push(Reverse((ahead, ahead, i as u32)));
            }
        }
    }

    /// What is at least still to be paid from a node; `None` if that is too much.
    fn left<const EXACT: bool>(&mut self, w: &Walk<EXACT>, node: usize) -> Option<u32> {
        if EXACT {
            let l = Label(self.by_node[node]);
            return (l.of(self.round.wrapping_sub(1) & ROUNDS) && l.0 & FINAL != 0).then(|| l.price());
        }
        Some(w.ahead(&mut self.ahead, self.round, node))
    }

    /// The last state of the best way, whether a via to the plane follows, and
    /// the price.
    fn expand<const EXACT: bool>(&mut self, w: &Walk<EXACT>, labels: &mut [u64], most: u32) -> Option<(usize, bool, u32)> {
        let mut plane: Option<(u32, usize)> = None;
        while let Some(Reverse((total, _, i))) = self.heap.pop() {
            let i = i as usize;
            let here = Label(labels[i]);
            if here.0 & FINAL != 0 {
                continue;
            }
            labels[i] |= FINAL;
            self.effort += 1;
            if self.effort > self.most {
                return None;
            }
            let price = here.price();
            if let Some((best, i)) = plane.filter(|(best, _)| price >= *best) {
                return (best < most).then_some((i, true, best));
            }
            if total >= most {
                return None;
            }
            let (node, came) = w.place(i, here);
            if came != START && self.goals[node] >> 8 == self.round {
                return Some((i, false, price));
            }
            self.spread(w, labels, (node, came), price);
            if let Some(p) = w.errand.to_plane
                && came != DROP
                && w.landing(node).is_some_and(|k| w.free(w.thin(k)))
                && let Some(drop) = w.drop(node)
                && plane.is_none_or(|(best, _)| price + drop + p < best)
            {
                plane = Some((price + drop + p, i));
            }
        }
        plane.filter(|(best, _)| *best < most).map(|(best, i)| (i, true, best))
    }

    /// Offers `price` for the way so far to all nodes after this one.
    fn spread<const EXACT: bool>(&mut self, w: &Walk<EXACT>, labels: &mut [u64], (node, came): (usize, usize), price: u32) {
        for d in 0..DIRECTIONS {
            if came == START && self.starts[node] >> d & 1 == 0 {
                continue;
            }
            let Some(turn) = w.turn(came, d) else { continue };
            let next = node.wrapping_add_signed(w.step[d]);
            let goal = self.goals[next];
            if goal >> 8 == self.round && goal >> ((d + 4) % DIRECTIONS) & 1 == 0 {
                continue;
            }
            if let Some((step, wide)) = w.step(node, next, d, self.near[next] == self.round) {
                self.offer(w, labels, (next, d), (node, came), price + turn + step, wide);
            }
        }
        if w.errand.to_plane.is_none()
            && came != DROP
            && let Some(drop) = w.drop(node)
        {
            for other in w.other_layers(node).filter(|other| w.free(w.thin(*other))) {
                self.offer(w, labels, (other, DROP), (node, came), price + drop + w.via(), false);
            }
        }
    }

    fn offer<const EXACT: bool>(
        &mut self,
        w: &Walk<EXACT>,
        labels: &mut [u64],
        (node, d): (usize, usize),
        (before, came): (usize, usize),
        price: u32,
        wide: bool,
    ) {
        let i = w.state(node, d);
        let l = Label(labels[i]);
        if (!l.of(self.round) || l.0 & FINAL == 0 && price < l.price())
            && let Some(ahead) = self.left(w, node)
        {
            let from = if EXACT { came.min(DROP) } else { d };
            let layer = (before / w.side) as u64;
            labels[i] = Label::new(price, self.round, from, wide).0 | layer << LAYER;
            self.heap.push(Reverse((price + ahead, ahead, i as u32)));
        }
    }
}

/// The later of two vias of a way whose holes are too close to each other.
fn crowded(r: &Raster, path: &Path) -> Option<u32> {
    let side = r.side() as u32;
    let mut vias: Vec<u32> = path.nodes.windows(2).filter(|w| w[0] % side == w[1] % side).map(|w| w[0] % side).collect();
    vias.dedup();
    let close = |i: &usize| vias[..*i].iter().any(|v| *v != vias[*i] && r.too_close(*v as usize, vias[*i] as usize));
    (1..vias.len()).find(close).map(|i| vias[i])
}

/// One search: what a step costs and where it leads.
struct Walk<'a, const EXACT: bool> {
    raster: &'a Raster,
    nodes: usize,
    /// Nodes of one layer.
    side: usize,
    /// A state is a direction above this many bits for the node.
    bits: u32,
    extra: &'a [u16],
    prices: &'a Prices,
    errand: &'a Errand<'a>,
    /// Of the net.
    level: usize,
    target: Target,
    /// From a node to the next one in each direction, and to the cell that a
    /// diagonal step crosses.
    step: [isize; DIRECTIONS],
    cell: [isize; DIRECTIONS],
}

impl<'a, const EXACT: bool> Walk<'a, EXACT> {
    fn new(raster: &'a Raster, extra: &'a [u16], prices: &'a Prices, errand: &'a Errand<'a>) -> Self {
        let nx = raster.nx as isize;
        // An exact search begins with a survey from the other end.
        let step = prices.step[usize::from(errand.supply)];
        let target = Target::around(raster, step, if EXACT { errand.from } else { &errand.to[..errand.aim] });
        Walk {
            raster,
            nodes: raster.nodes(),
            side: raster.side(),
            bits: node_bits(raster),
            extra,
            prices,
            errand,
            level: raster.level(errand.owner),
            target,
            step: raster.steps(),
            cell: [0, 0, 0, -1, 0, -nx - 1, 0, -nx],
        }
    }

    fn state(&self, node: usize, d: usize) -> usize {
        if EXACT { d.min(DROP) << self.bits | node } else { node }
    }

    /// Node of a state and the direction in which it was reached.
    fn place(&self, i: usize, l: Label) -> (usize, usize) {
        let node = i & ((1 << self.bits) - 1);
        match i >> self.bits {
            _ if !EXACT => (i, l.from()),
            DROP if l.from() == START => (node, START),
            d => (node, d),
        }
    }

    fn via(&self) -> u32 {
        self.prices.via[usize::from(self.errand.supply)]
    }

    /// At least so much is to be paid from a node to the target.
    fn ahead(&self, known: &mut [u64], round: u32, node: usize) -> u32 {
        if self.errand.to_plane.is_some() {
            return 0;
        }
        if known[node] >> 32 != u64::from(round) {
            known[node] = u64::from(round) << 32 | u64::from(self.target.ahead(self.raster, self.via(), node));
        }
        known[node] as u32
    }

    /// Who owns a node as a thin track sees it.
    fn thin(&self, node: usize) -> u16 {
        self.raster.tracks[2 * self.level][node].owner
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
        let spots = &self.raster.tracks[2 * self.level + class];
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
        let (e, p) = (self.errand, self.prices);
        let plain = p.step[usize::from(e.supply)][node / self.side][d % 2];
        let base = plain + u32::from(self.extra[next]);
        let thin = self.others(0, node, next, d)? * e.pressure;
        let wide = self.others(1, node, next, d).map(|busy| busy * e.pressure);
        if !e.supply {
            let tight = if wide == Some(0) { 0 } else { plain * p.tight / 100 };
            return Some((base + thin + tight, false));
        }
        let thin = thin + plain * p.thin[usize::from(!near_pad)] / 100;
        match wide {
            Some(wide) if wide <= thin => Some((base + wide, true)),
            _ => Some((base + thin, false)),
        }
    }

    /// The same place in the other layers that take tracks.
    fn other_layers(&self, node: usize) -> impl Iterator<Item = usize> + use<'a, EXACT> {
        let (shut, side) = (&self.raster.shut, self.side);
        self.raster.column(node).filter(move |k| *k != node && !shut[k / side])
    }

    /// Where a via from here meets the area of ground: in a layer of its own, or on the
    /// other side of the board.
    fn landing(&self, node: usize) -> Option<usize> {
        let below = |layer: usize| layer * self.side + node % self.side;
        self.raster.shut.iter().position(|shut| *shut).map(below).or_else(|| self.other_layers(node).last())
    }

    /// Price of a via here beyond that of the hole itself.
    fn drop(&self, node: usize) -> Option<u32> {
        let (e, r) = (self.errand, self.raster);
        let k = node % self.side;
        let v = r.vias[self.level][k];
        let hard = v.busy > 0 && e.pressure >= HARD;
        if !self.free(v.owner) || hard || e.vias.iter().any(|other| r.too_close(*other as usize, k)) {
            return None;
        }
        Some(u32::from(v.busy) * e.pressure + r.column(k).map(|k| u32::from(self.extra[k])).sum::<u32>())
    }

    fn trace(&self, labels: &[u64], state: usize, onto_plane: bool) -> Path {
        let (mut node, mut d) = self.place(state, Label(labels[state]));
        let mut p = Path { nodes: vec![node as u32], wide: Vec::new() };
        while d != START {
            let l = Label(labels[self.state(node, d)]);
            if d == DROP {
                let from = l.layer() * self.side + node % self.side;
                self.pass(&mut p, node, from);
                node = from;
            } else {
                node = node.wrapping_add_signed(-self.step[d]);
                p.nodes.push(node as u32);
                p.wide.push(l.0 & WIDE != 0);
            }
            let before = self.state(node, if EXACT { l.from() } else { 0 });
            d = self.place(before, Label(labels[before])).1;
        }
        p.nodes.reverse();
        p.wide.reverse();
        let last = p.nodes[p.nodes.len() - 1] as usize;
        if let Some(plane) = self.landing(last).filter(|_| onto_plane) {
            self.pass(&mut p, last, plane);
        }
        p
    }

    /// Goes on through the board, layer by layer.
    fn pass(&self, p: &mut Path, from: usize, to: usize) {
        let (from, to) = (from as u32, to as u32);
        let mut node = from;
        while node != to {
            node = if from < to { node + self.side as u32 } else { node - self.side as u32 };
            p.nodes.push(node);
            p.wide.push(false);
        }
    }
}

/// Where a search heads for: rectangles around a few goals each.
struct Target {
    /// Each with the layers in which its goals are.
    fields: Vec<(Field, [bool; MOST_LAYERS])>,
    /// Straight and diagonal step by layer, and the least of all.
    step: [[u32; 2]; MOST_LAYERS],
    least: [u32; 2],
}

/// Longest side of such a rectangle, in steps.
const TILE: i32 = 16;

impl Target {
    fn around(r: &Raster, step: [[u32; 2]; MOST_LAYERS], to: &[End]) -> Target {
        let tile = |end: &End| {
            let (x, y) = r.place(end.node as usize);
            (y / TILE, x / TILE)
        };
        let mut nodes: Vec<((i32, i32), u32)> = to.iter().map(|end| (tile(end), end.node)).collect();
        nodes.sort_unstable();
        let field = |some: &[((i32, i32), u32)]| {
            let on = std::array::from_fn(|layer| some.iter().any(|(_, node)| *node as usize / r.side() == layer));
            (Field::around(r, some.iter().map(|(_, node)| *node)), on)
        };
        let least = [0, 1].map(|way| (0..r.layers).filter(|l| !r.shut[*l]).map(|l| step[l][way]).min().unwrap_or(0));
        Target { step, least, fields: nodes.chunk_by(|a, b| a.0 == b.0).map(field).collect() }
    }

    /// Never more than what is really still to be paid.
    fn ahead(&self, r: &Raster, via: u32, node: usize) -> u32 {
        let (layer, place) = (node / r.side(), r.place(node));
        let price = |(field, on): &(Field, [bool; MOST_LAYERS])| {
            let (straight, diagonal) = field.steps_to(place);
            let along = |step: [u32; 2]| straight * step[0] + diagonal * step[1];
            let cheap = along(self.least) + via;
            if on[layer] { along(self.step[layer]).min(cheap) } else { cheap }
        };
        self.fields.iter().map(price).min().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::raster::{CLOSED, Spot, ViaSpot};
    use super::super::trial::Random;
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    const ME: u16 = 7;

    /// A small raster with obstacles, places of others and crowded ones. Where there are more
    /// than two layers, the second takes no tracks.
    fn random(rng: &mut Random, layers: usize) -> Raster {
        let (nx, ny) = (26, 20);
        let mut r = Raster {
            nx,
            ny,
            layers,
            shut: (0..layers).map(|l| layers > 2 && l == 1).collect(),
            pitch: 0.1,
            first: [0.0; 2],
            half: [0.1, 0.2, 0.3],
            via_apart: 0.45,
            levels: Vec::new(),
            tracks: vec![vec![Spot::default(); layers * nx * ny]; 2],
            vias: vec![vec![ViaSpot::default(); nx * ny]],
        };
        for _ in 0..9 * layers {
            let (x, y, w, h) = (rng.below(nx), rng.below(ny), 1 + rng.below(9), 1 + rng.below(5));
            let (side, what) = (rng.below(layers), rng.below(4));
            for j in y..(y + h).min(ny) {
                for i in x..(x + w).min(nx) {
                    let k = side * nx * ny + j * nx + i;
                    for (class, tracks) in r.tracks.iter_mut().enumerate() {
                        let s = &mut tracks[k];
                        match what {
                            0 => (s.owner, s.cell_owner) = (CLOSED, CLOSED),
                            1 => (s.owner, s.cell_owner) = (ME, ME),
                            2 if class == 1 => (s.owner, s.cell_owner) = (CLOSED, CLOSED),
                            _ => (s.busy, s.cell_busy) = (s.busy + 1, s.cell_busy + 1),
                        }
                    }
                    let v = &mut r.vias[0][k % (nx * ny)];
                    if what == 0 { v.owner = CLOSED } else { v.busy += (what == 3) as u16 }
                }
            }
        }
        // Nobody walks over the rim.
        for k in 0..layers * nx * ny {
            let (x, y) = r.place(k);
            if x == 0 || y == 0 || x as usize == nx - 1 || y as usize == ny - 1 {
                r.tracks.iter_mut().for_each(|t| t[k].owner = CLOSED);
            }
        }
        r
    }

    /// The least price, found the slow way: state by state, without an estimate.
    fn least(r: &Raster, extra: &[u16], p: &Prices, e: &Errand) -> Option<u32> {
        let ways =
            |ends: &[End], node: usize| ends.iter().filter(|x| x.node as usize == node).fold(None, |w, x| Some(w.unwrap_or(0) | x.ways));
        let mine = |o: u16| o == FREE || o == e.owner;
        let mut best: BTreeMap<(usize, usize), u32> = BTreeMap::new();
        let mut open: BTreeSet<(u32, usize, usize)> = e.from.iter().map(|x| (0, x.node as usize, START)).collect();
        while let Some((price, node, came)) = open.pop_first() {
            if best.get(&(node, came)).is_some_and(|b| *b <= price) {
                continue;
            }
            best.insert((node, came), price);
            if came != START && ways(e.to, node).is_some() {
                return Some(price);
            }
            for d in 0..8usize {
                let turn = if came >= DROP { 0 } else { (d + 8 - came) % 8 };
                let bend = [0, p.bend[0], p.bend[1], u32::MAX, u32::MAX, u32::MAX, p.bend[1], p.bend[0]][turn];
                let next = node.wrapping_add_signed(r.steps()[d]);
                let shut = came == START && ways(e.from, node).is_some_and(|w| w >> d & 1 == 0)
                    || ways(e.to, next).is_some_and(|w| w >> ((d + 4) % 8) & 1 == 0);
                if bend == u32::MAX || shut {
                    continue;
                }
                let cell = super::super::zone::crossed(node, next, r.nx);
                let busy = |class: usize| {
                    let t = &r.tracks[class];
                    let cells = cell.map(|c| (t[c].cell_owner, t[c].cell_busy));
                    let from = (class == 1).then(|| (t[node].owner, t[node].busy));
                    let all: Vec<(u16, u16)> = std::iter::once((t[next].owner, t[next].busy)).chain(cells).chain(from).collect();
                    all.iter().all(|(o, _)| mine(*o)).then(|| all.iter().map(|x| u32::from(x.1)).max().unwrap() * e.pressure)
                };
                let plain = p.step[usize::from(e.supply)][node / r.side()][d % 2];
                let Some(thin) = busy(0) else { continue };
                let near = e.near_pads.contains(&(next as u32));
                let step = match (e.supply, busy(1)) {
                    (true, wide) => wide.unwrap_or(u32::MAX).min(thin + plain * p.thin[usize::from(!near)] / 100),
                    (false, Some(0)) => thin,
                    (false, _) => thin + plain * p.tight / 100,
                };
                open.insert((price + bend + plain + step + u32::from(extra[next]), next, d));
            }
            let k = node % r.side();
            let apart = e.vias.iter().all(|v| !r.too_close(*v as usize, k));
            if came != DROP && apart && mine(r.vias[0][k].owner) {
                let there: u32 = r.column(k).map(|k| u32::from(extra[k])).sum();
                let price = price + p.via[usize::from(e.supply)] + u32::from(r.vias[0][k].busy) * e.pressure + there;
                let others = r.column(k).filter(|o| *o != node && !r.shut[*o / r.side()] && mine(r.tracks[0][*o].owner));
                open.extend(others.map(|other| (price, other, DROP)));
            }
        }
        None
    }

    /// Whoever is said to be enclosed finds no way, however long the search takes.
    #[test]
    fn who_is_enclosed_has_no_way() {
        let mut rng = Random(9);
        let prices = Prices { step: [[[10, 14]; MOST_LAYERS]; 2], via: [60, 90], bend: [8, 40], thin: [30, 300], tight: 20 };
        let mut seen = [0; 2];
        for round in 0..2000 {
            let r = random(&mut rng, [2, 2, 4, 3][round % 4]);
            let extra = vec![0; r.nodes()];
            let open: Vec<u32> = (0..r.nodes() as u32).filter(|k| r.may_pass(*k as usize, ME)).collect();
            let mut end = || [End { node: open[rng.below(open.len())], ways: 0xff }];
            let (from, to) = (end(), end());
            if from[0].node == to[0].node {
                continue;
            }
            let e = Errand {
                owner: ME,
                supply: false,
                from: &from,
                to: &to,
                aim: 1,
                to_plane: None,
                near_pads: &[],
                vias: &[],
                pressure: HARD,
                limit: u32::MAX,
            };
            let mut search = Search::new(&r, u64::MAX);
            let enclosed = search.pocket_of(&Walk::new(&r, &extra, &prices, &e)).is_some();
            let found = search.any(&r, &extra, &prices, &e).filter(|(_, price)| *price < HARD);
            assert!(!enclosed || found.is_none(), "round {round}");
            seen[usize::from(enclosed)] += 1;
        }
        assert!(seen.iter().all(|n| *n > 40), "{seen:?}");
    }

    /// Who may push others aside gets the same way from inside a pocket as from outside, in the same direction.
    #[test]
    fn a_way_out_of_a_pocket_is_as_good_as_the_way_in() {
        let mut rng = Random(12);
        let prices = Prices { step: [[[10, 14]; MOST_LAYERS]; 2], via: [60, 90], bend: [8, 40], thin: [30, 300], tight: 20 };
        let mut back = 0;
        for round in 0..2000 {
            let r = random(&mut rng, [2, 2, 4, 3][round % 4]);
            let extra = vec![0; r.nodes()];
            let open: Vec<u32> = (0..r.nodes() as u32).filter(|k| r.may_pass(*k as usize, ME)).collect();
            let mut end = || [End { node: open[rng.below(open.len())], ways: 0xff }];
            let (from, to) = (end(), end());
            if from[0].node == to[0].node {
                continue;
            }
            let e = Errand {
                owner: ME,
                supply: round % 8 > 3,
                from: &from,
                to: &to,
                aim: 1,
                to_plane: None,
                near_pads: &[],
                vias: &[],
                pressure: 25,
                limit: u32::MAX,
            };
            let mut search = Search::new(&r, u64::MAX);
            let there = search.quick(&r, &extra, &prices, &e);
            back += usize::from(search.pocket_of(&Walk::new(&r, &extra, &prices, &Errand { pressure: HARD, ..e })) == Some(1));
            search.from_pockets = true;
            let other = search.quick(&r, &extra, &prices, &e);
            assert_eq!(there.is_some(), other.is_some(), "round {round}");
            let (Some((there, _)), Some((other, _))) = (there, other) else { continue };
            let ends = (other.nodes[0], other.nodes[other.nodes.len() - 1]);
            assert_eq!(ends, (from[0].node, to[0].node), "round {round}");
            let price = |p: &Path| search.again(&r, &extra, &prices, &e, &p.nodes).expect("the way exists").1;
            assert!(price(&other) * 10 <= price(&there) * 13, "round {round}: {} {}", price(&other), price(&there));
        }
        assert!(back > 40, "{back}");
    }

    #[test]
    fn finds_the_cheapest_way() {
        let mut rng = Random(4);
        let mut step = [[[10, 14]; MOST_LAYERS]; 2];
        (step[0][1], step[1][1], step[0][2], step[1][2]) = ([15, 21], [15, 21], [30, 42], [5, 7]);
        let prices = Prices { step, via: [60, 90], bend: [8, 40], thin: [30, 300], tight: 20 };
        let (mut found, mut same) = (0, 0);
        for round in 0..150 {
            let r = random(&mut rng, [2, 2, 4, 3][round % 4]);
            let extra: Vec<u16> = (0..r.nodes()).map(|_| if rng.below(4) == 0 { rng.below(30) as u16 } else { 0 }).collect();
            let open: Vec<u32> = (0..r.nodes() as u32).filter(|k| r.may_pass(*k as usize, ME)).collect();
            let mut ends = |n: usize| -> Vec<End> {
                let mut nodes: Vec<u32> = (0..n).map(|_| open[rng.below(open.len())]).collect();
                nodes.sort_unstable();
                nodes.dedup();
                nodes
                    .into_iter()
                    .map(|node| End { node, ways: if rng.below(2) == 0 { 0xff } else { 1 << rng.below(8) | 1 << rng.below(8) } })
                    .collect()
            };
            let (from, to) = (ends(3), ends(4));
            let near: Vec<u32> = (0..r.nodes() as u32).filter(|k| k % 5 == 0).collect();
            let vias = [open[0] % r.side() as u32, open[open.len() / 2] % r.side() as u32];
            let e = Errand {
                owner: ME,
                supply: round % 2 == 0,
                from: &from,
                to: &to,
                aim: to.len(),
                to_plane: None,
                near_pads: &near,
                vias: &vias,
                pressure: 25,
                limit: u32::MAX,
            };
            let mut search = Search::new(&r, u64::MAX);
            let least = least(&r, &extra, &prices, &e);
            let exact = search.cheapest(&r, &extra, &prices, &e);
            assert_eq!(exact.as_ref().map(|x| x.1), least, "round {round}");
            let Some((path, price)) = exact else { continue };
            // The way leads from one end to another and costs what it says.
            let is_end = |ends: &[End], node: u32| ends.iter().any(|x| x.node == node);
            assert!(is_end(&from, path.nodes[0]) && is_end(&to, path.nodes[path.nodes.len() - 1]));
            let again = search.again(&r, &extra, &prices, &e, &path.nodes).expect("the way exists");
            assert_eq!(again, (path, price));
            // The quick search finds a way as well, and hardly a dearer one.
            let (path, price) = search.any(&r, &extra, &prices, &e).expect("there is a way");
            let real = search.again(&r, &extra, &prices, &e, &path.nodes).expect("the way exists").1;
            assert!(real >= least.unwrap() && f64::from(real) < 2.0 * f64::from(price) + 100.0, "{real} {price} {least:?}");
            found += 1;
            same += usize::from(real == least.unwrap());
            // Nothing is found below the least price.
            let tight = Errand { limit: price.min(least.unwrap()), ..e };
            assert!(search.cheapest(&r, &extra, &prices, &tight).is_none());
        }
        assert!(found > 100 && same * 2 > found, "{found} {same}");
    }

    /// Two vias of one way need as much board between their holes as any others.
    #[test]
    fn vias_of_a_way_keep_apart() {
        let mut rng = Random(11);
        let prices = Prices { step: [[[10, 14]; MOST_LAYERS]; 2], via: [5, 5], bend: [8, 40], thin: [30, 300], tight: 20 };
        let (mut changed, mut found) = (0, 0);
        for _ in 0..300 {
            let r = random(&mut rng, 2);
            let extra: Vec<u16> = (0..r.nodes()).map(|_| if rng.below(3) == 0 { 60 } else { 0 }).collect();
            let open: Vec<u32> = (0..r.nodes() as u32).filter(|k| r.may_pass(*k as usize, ME)).collect();
            let mut end = || [End { node: open[rng.below(open.len())], ways: 0xff }];
            let (from, to) = (end(), end());
            let e = Errand {
                owner: ME,
                supply: false,
                from: &from,
                to: &to,
                aim: 1,
                to_plane: None,
                near_pads: &[],
                vias: &[],
                pressure: 25,
                limit: u32::MAX,
            };
            let mut search = Search::new(&r, u64::MAX);
            changed += usize::from(search.cheapest(&r, &extra, &prices, &e).is_some_and(|(path, _)| crowded(&r, &path).is_some()));
            for (path, _) in [search.exact(&r, &extra, &prices, &e), search.quick(&r, &extra, &prices, &e)].into_iter().flatten() {
                let vias: Vec<u32> =
                    path.nodes.windows(2).filter(|w| w[0].abs_diff(w[1]) == r.side() as u32).map(|w| w[0].min(w[1])).collect();
                let close = |i: usize, j: usize| r.too_close(vias[i] as usize, vias[j] as usize);
                assert!((0..vias.len()).all(|i| (0..i).all(|j| !close(i, j))), "{path:?}");
                found += 1;
            }
        }
        assert!(changed > 10 && found > 300, "{changed} {found}");
    }
}
