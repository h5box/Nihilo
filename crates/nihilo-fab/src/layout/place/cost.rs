//! What an arrangement is worth, and what it is worth after a step. Everything
//! is counted in millimetres of track.

use super::model::{Contact, Freedom, Model, Pose, ROW_REACH_MM, TieKind};
use super::room::Block;
use nihilo_geom::Point;

/// Things that only just clash are as wrong as others.
pub const TOUCH_MM: f64 = 0.1;
/// Less than this is rounding.
const ROUNDING_MM: f64 = 1e-6;
/// Two tracks that cross need a via or a detour.
const CROSSING: f64 = 4.0;
/// Per millimetre that is missing of the wished gap.
const TIGHT: f64 = 1.0;
/// Two small parts in line.
const ROW: f64 = 0.8;
/// How far neighbours may be off a common line to be worth something.
const ROW_WIDTH_MM: f64 = 0.5;
/// Share of the way around a part that a target behind it costs.
const DETOUR: f64 = 0.5;
/// Per millimetre by which letters are covered.
pub const UNREADABLE: f64 = 6.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    /// Millimetres by which things clash or wishes are missed. 0 in the end.
    pub hard: f64,
    pub soft: f64,
}

impl std::ops::AddAssign for Cost {
    fn add_assign(&mut self, o: Cost) {
        self.hard += o.hard;
        self.soft += o.soft;
    }
}

/// A connection between two contacts.
#[derive(Clone, Copy, Debug)]
pub struct Wire {
    pub from: Point,
    pub to: Point,
}

/// Where everything stands, with the cost of every relation, so that a step
/// needs to calculate only what it changes.
#[derive(Clone)]
pub struct Arrangement<'m, 'd> {
    pub m: &'m Model<'d>,
    pub poses: Vec<Pose>,
    /// The room around every item, on the board.
    hulls: Vec<Block>,
    /// Of every pair of items; on the diagonal between an item and the board.
    pairs: Vec<Cost>,
    ties: Vec<Cost>,
    /// The shortest tree of every net, net after net.
    wires: Vec<Wire>,
    /// First wire of every net, and one more.
    first: Vec<usize>,
    lengths: Vec<f64>,
    /// How often the wires of two nets cross.
    crossed: Vec<u32>,
    /// Around the wires of a net.
    bounds: Vec<Block>,
    scratch: Scratch,
}

/// What a step would change. Kept to save allocations.
#[derive(Clone, Default)]
struct Scratch {
    old: Vec<Pose>,
    /// The step that an item makes, one more than its index.
    moved: Vec<usize>,
    pairs: Vec<(usize, Cost)>,
    ties: Vec<(usize, Cost)>,
    nets: Vec<usize>,
    /// Whether a net is in `nets`.
    touched: Vec<bool>,
    wires: Vec<Wire>,
    lengths: Vec<f64>,
    bounds: Vec<Block>,
    crossed: Vec<(usize, u32)>,
    ends: Vec<Contact>,
    /// Ends that are not yet in the tree: which, how far, and from which.
    rest: Vec<(usize, f64, usize)>,
}

impl<'m, 'd> Arrangement<'m, 'd> {
    pub fn new(m: &'m Model<'d>, poses: Vec<Pose>) -> Arrangement<'m, 'd> {
        let mut first = vec![0];
        for n in &m.nets {
            first.push(first[first.len() - 1] + n.ends.len() - 1);
        }
        let (items, nets) = (m.items.len(), m.nets.len());
        let none = Wire { from: (0.0, 0.0), to: (0.0, 0.0) };
        let mut a = Arrangement {
            m,
            hulls: (0..items).map(|i| m.items[i].stances[poses[i].turn].hull.shifted(poses[i].x, poses[i].y)).collect(),
            poses,
            pairs: vec![Cost::default(); items * items],
            ties: vec![Cost::default(); m.ties.len()],
            wires: vec![none; first[first.len() - 1]],
            first,
            lengths: vec![0.0; nets],
            crossed: vec![0; nets * nets],
            bounds: vec![Block::default(); nets],
            scratch: Scratch { touched: vec![false; nets], moved: vec![0; items], ..Scratch::default() },
        };
        for i in 0..items {
            for j in 0..items {
                a.pairs[i * items + j] = a.between(i, j);
            }
        }
        for t in 0..m.ties.len() {
            a.ties[t] = a.tie(t);
        }
        for n in 0..nets {
            a.scratch.wires.clear();
            a.lengths[n] = a.connect(n);
            a.bounds[n] = hull_of(&a.scratch.wires);
            a.wires[a.first[n]..a.first[n + 1]].copy_from_slice(&a.scratch.wires);
        }
        for n in 0..nets {
            for o in 0..nets {
                a.crossed[n * nets + o] = if n == o { 0 } else { a.crossings(a.of_net(n), &a.bounds[n], o) };
            }
        }
        a
    }

    fn of_net(&self, n: usize) -> &[Wire] {
        &self.wires[self.first[n]..self.first[n + 1]]
    }

    pub fn total(&self) -> Cost {
        let items = self.poses.len();
        let mut c = Cost::default();
        for i in 0..items {
            for j in i..items {
                c += self.pairs[i * items + j];
            }
        }
        for t in &self.ties {
            c += *t;
        }
        c.soft += self.lengths.iter().sum::<f64>();
        c.soft += CROSSING * (self.crossed.iter().sum::<u32>() / 2) as f64;
        c
    }

    /// Puts items elsewhere if that costs at most `limit` more, where a hard
    /// millimetre counts `weight`.
    pub fn step(&mut self, moves: &[(usize, Pose)], weight: f64, limit: f64) -> bool {
        let mut s = std::mem::take(&mut self.scratch);
        s.old.clear();
        for (k, (i, p)) in moves.iter().enumerate() {
            s.old.push(self.poses[*i]);
            s.moved[*i] = k + 1;
            self.stand(*i, *p);
        }
        let good = self.weigh(moves, weight, limit, &mut s);
        if good {
            self.take(&s);
        }
        for ((i, _), old) in moves.iter().zip(&s.old) {
            s.moved[*i] = 0;
            if !good {
                self.stand(*i, *old);
            }
        }
        for n in &s.nets {
            s.touched[*n] = false;
        }
        self.scratch = s;
        good
    }

    fn stand(&mut self, i: usize, p: Pose) {
        self.poses[i] = p;
        self.hulls[i] = self.m.items[i].stances[p.turn].hull.shifted(p.x, p.y);
    }

    /// Calculates what a step changes, into the scratch space, until it is clear
    /// that it costs too much.
    fn weigh(&self, moves: &[(usize, Pose)], weight: f64, limit: f64, s: &mut Scratch) -> bool {
        let price = |c: Cost| weight * c.hard + c.soft;
        let (items, nets) = (self.poses.len(), self.m.nets.len());
        s.pairs.clear();
        s.ties.clear();
        s.nets.clear();
        s.wires.clear();
        s.lengths.clear();
        s.bounds.clear();
        s.crossed.clear();
        for n in moves.iter().flat_map(|(i, _)| &self.m.nets_of[*i]) {
            if !s.touched[*n] {
                s.touched[*n] = true;
                s.nets.push(*n);
            }
        }
        let mut more = -self.wiring(&s.nets);
        // What was paid so far for all that changes.
        for (k, (i, _)) in moves.iter().enumerate() {
            let row = &self.pairs[i * items..(i + 1) * items];
            more -= row.iter().zip(&s.moved).filter(|(_, m)| **m == 0 || **m > k).map(|(c, _)| price(*c)).sum::<f64>();
            more -= self.ties_from(moves, k, &s.moved).map(|t| price(self.ties[t])).sum::<f64>();
        }
        // From here on it only grows, but for rows of small parts.
        let hopeless = limit + 2.0 * ROW * moves.len() as f64;
        for (k, (i, _)) in moves.iter().enumerate() {
            let (hull, reach) = (self.hulls[*i], self.m.reach(*i));
            for j in 0..items {
                if (s.moved[j] != 0 && s.moved[j] <= k)
                    || (hull.apart(&self.hulls[j]) >= reach[j] && self.pairs[i * items + j] == Cost::default())
                {
                    continue;
                }
                let new = self.between(*i, j);
                more += price(new);
                s.pairs.push((i * items + j, new));
            }
            for t in self.ties_from(moves, k, &s.moved) {
                let new = self.tie(t);
                more += price(new);
                s.ties.push((t, new));
            }
            if more > hopeless {
                return false;
            }
        }
        for k in 0..s.nets.len() {
            if more > limit {
                return false;
            }
            let start = s.wires.len();
            let l = self.connect_into(s.nets[k], s);
            more += l;
            s.lengths.push(l);
            s.bounds.push(hull_of(&s.wires[start..]));
        }
        let mut start = 0;
        for (k, n) in s.nets.iter().enumerate() {
            let end = start + self.m.nets[*n].ends.len() - 1;
            let own = &s.wires[start..end];
            for o in 0..nets {
                if s.touched[o] {
                    continue;
                }
                if more > limit {
                    return false;
                }
                let count = self.crossings(own, &s.bounds[k], o);
                more += CROSSING * f64::from(count);
                s.crossed.push((n * nets + o, count));
            }
            let mut other = 0;
            for (l, o) in s.nets[..k].iter().enumerate() {
                let to = other + self.m.nets[*o].ends.len() - 1;
                let count = if apart(&s.bounds[k], &s.bounds[l]) { 0 } else { crossings(own, &s.wires[other..to]) };
                more += CROSSING * f64::from(count);
                s.crossed.push((n * nets + o, count));
                other = to;
            }
            start = end;
        }
        more <= limit
    }

    /// Length and crossings of some nets as they are.
    fn wiring(&self, some: &[usize]) -> f64 {
        let nets = self.m.nets.len();
        let mut sum = 0.0;
        for n in some {
            let row = &self.crossed[n * nets..(n + 1) * nets];
            let all: u32 = row.iter().sum();
            // Two of them count half of their crossings each.
            let twice: u32 = some.iter().map(|o| row[*o]).sum();
            sum += self.lengths[*n] + CROSSING * (f64::from(all) - f64::from(twice) / 2.0);
        }
        sum
    }

    /// Ties of the item that moves as number `k`, without those that belong to an
    /// earlier one too.
    fn ties_from<'a>(&'a self, moves: &'a [(usize, Pose)], k: usize, moved: &'a [usize]) -> impl Iterator<Item = usize> + 'a {
        let later = move |i: usize| moved[i] == 0 || moved[i] > k;
        let own = self.m.ties_of[moves[k].0].iter().copied();
        own.filter(move |t| later(self.m.ties[*t].a) && later(self.m.ties[*t].b))
    }

    /// Makes the step in the scratch space real.
    fn take(&mut self, s: &Scratch) {
        let (items, nets) = (self.poses.len(), self.m.nets.len());
        for (at, c) in &s.pairs {
            self.pairs[*at] = *c;
            self.pairs[at % items * items + at / items] = *c;
        }
        for (t, c) in &s.ties {
            self.ties[*t] = *c;
        }
        let mut at = 0;
        for (k, n) in s.nets.iter().enumerate() {
            let own = self.first[*n]..self.first[*n + 1];
            let count = own.len();
            self.wires[own].copy_from_slice(&s.wires[at..at + count]);
            self.lengths[*n] = s.lengths[k];
            self.bounds[*n] = s.bounds[k];
            at += count;
        }
        for (at, c) in &s.crossed {
            self.crossed[*at] = *c;
            self.crossed[at % nets * nets + at / nets] = *c;
        }
    }

    /// How an item clashes with the board, screws and edge.
    fn with_board(&self, i: usize) -> Cost {
        let (item, p) = (&self.m.items[i], &self.poses[i]);
        let mut c = if item.is_fixed() { Cost::default() } else { self.m.board.cost(item, &item.stances[p.turn], p) };
        if let Freedom::Beside(part) = item.freedom {
            // Letters go where their part goes.
            debug_assert!((p.x, p.y, p.turn % 4) == (self.poses[part].x, self.poses[part].y, self.poses[part].turn));
        }
        c.hard = if c.hard < ROUNDING_MM { 0.0 } else { c.hard };
        c
    }

    /// Two items against each other, or an item against the board.
    pub fn between(&self, i: usize, j: usize) -> Cost {
        if i == j {
            return self.with_board(i);
        }
        let pair = self.m.pair(i, j);
        let (a, b) = (&self.m.items[i], &self.m.items[j]);
        let (p, q) = (&self.poses[i], &self.poses[j]);
        let (s, t) = (&a.stances[p.turn], &b.stances[q.turn]);
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        if self.hulls[i].apart(&self.hulls[j]) >= pair.reach {
            return Cost::default();
        }
        let gap = |x: &[Block], y: &[Block]| least_gap(x.iter(), y.iter(), (dx, dy));
        let depth = |gap: f64| if gap < -ROUNDING_MM { TOUCH_MM - gap } else { 0.0 };
        let mut c = Cost::default();
        if let Some(layer) = pair.letters {
            c.soft = UNREADABLE * depth(gap(&s.dark[layer], &t.dark[layer]));
            return c;
        }
        for layer in 0..2 {
            if pair.floor[layer] {
                c.hard += depth(gap(&s.floor[layer], &t.floor[layer]));
            }
        }
        if pair.bodies {
            c.hard += depth(gap(&s.body, &t.body));
        }
        // The openings that a body with this upper face would hide.
        let under = |open: &'m [(Block, f64)], top: f64| open.iter().filter(move |(_, z)| top > *z).map(|(b, _)| b);
        if pair.covers[0] {
            c.hard += depth(least_gap(s.body.iter(), under(&t.open, a.body.1), (dx, dy)));
        }
        if pair.covers[1] {
            c.hard += depth(least_gap(under(&s.open, b.body.1), t.body.iter(), (dx, dy)));
        }
        if pair.apart > 0.0 || pair.row {
            let between = gap(&s.yard, &t.yard).max(0.0);
            c.soft += TIGHT * (pair.apart - between).max(0.0);
            if pair.row && between < ROW_REACH_MM && (p.turn + q.turn) % 2 == 0 {
                let off = dx.abs().min(dy.abs());
                c.soft -= ROW * (1.0 - off / ROW_WIDTH_MM).max(0.0);
            }
        }
        c
    }

    pub fn tie(&self, t: usize) -> Cost {
        let tie = &self.m.ties[t];
        let hard = |missing: f64| Cost { hard: if missing > ROUNDING_MM { missing } else { 0.0 }, soft: 0.0 };
        match &tie.kind {
            TieKind::Reach { from, to, limit } => hard(self.closest((tie.a, from), (tie.b, to), |a, b| straight(a.at, b.at)) - limit),
            TieKind::Close { limit } => hard(self.yard_gap(tie.a, tie.b) - limit),
            TieKind::Away { limit } => hard(limit - self.yard_gap(tie.a, tie.b)),
            TieKind::Loop { out, back, weight } => {
                let way = |(own, other): &(Vec<usize>, Vec<usize>)| self.closest((tie.a, own), (tie.b, other), run);
                Cost { hard: 0.0, soft: weight * (way(out) + way(back)) }
            }
        }
    }

    /// Between the two contacts, one of each item, that are closest to each other.
    fn closest(&self, a: (usize, &[usize]), b: (usize, &[usize]), way: impl Fn(&Contact, &Contact) -> f64) -> f64 {
        let mut least = f64::INFINITY;
        for i in a.1 {
            let near = self.contact(a.0, *i);
            for j in b.1 {
                least = least.min(way(&near, &self.contact(b.0, *j)));
            }
        }
        least
    }

    fn yard_gap(&self, a: usize, b: usize) -> f64 {
        let yard = |i: usize| {
            let p = &self.poses[i];
            self.m.items[i].stances[p.turn].yard.iter().map(|b| b.shifted(p.x, p.y))
        };
        let gaps = yard(a).flat_map(|x| yard(b).map(move |y| x.gap(&y)));
        gaps.fold(f64::INFINITY, f64::min).max(0.0)
    }

    /// On the board.
    fn contact(&self, item: usize, contact: usize) -> Contact {
        let p = &self.poses[item];
        let c = self.m.items[item].stances[p.turn].contacts[contact];
        Contact { at: (c.at.0 + p.x, c.at.1 + p.y), ..c }
    }

    fn connect(&mut self, net: usize) -> f64 {
        let mut s = std::mem::take(&mut self.scratch);
        let length = self.connect_into(net, &mut s);
        self.scratch = s;
        length
    }

    /// Adds the shortest tree of a net to the scratch wires and returns its length.
    fn connect_into(&self, net: usize, s: &mut Scratch) -> f64 {
        let ends = &self.m.nets[net].ends;
        s.ends.clear();
        s.ends.extend(ends.iter().map(|(item, contact)| self.contact(*item, *contact)));
        let at = &s.ends;
        let way = |i: usize, j: usize| if ends[i].0 == ends[j].0 { octile(at[i].at, at[j].at) } else { run(&at[i], &at[j]) };
        if ends.len() == 2 {
            s.wires.push(Wire { from: at[0].at, to: at[1].at });
            return way(0, 1);
        }
        // Prim's algorithm.
        s.rest.clear();
        s.rest.extend((1..ends.len()).map(|i| (i, f64::INFINITY, 0)));
        let (mut last, mut length) = (0, 0.0);
        while !s.rest.is_empty() {
            let (mut next, mut least) = (0, f64::INFINITY);
            for (k, r) in s.rest.iter_mut().enumerate() {
                let d = way(last, r.0);
                if d < r.1 {
                    (r.1, r.2) = (d, last);
                }
                if r.1 < least {
                    (next, least) = (k, r.1);
                }
            }
            let (end, d, from) = s.rest.swap_remove(next);
            s.wires.push(Wire { from: at[from].at, to: at[end].at });
            length += d;
            last = end;
        }
        length
    }

    /// How often wires cross those that another net has now.
    fn crossings(&self, wires: &[Wire], bounds: &Block, other: usize) -> u32 {
        if apart(bounds, &self.bounds[other]) { 0 } else { crossings(wires, self.of_net(other)) }
    }
}

/// Between the closest two blocks, one of `a` and one of `b`, which is shifted.
fn least_gap<'a>(a: impl Iterator<Item = &'a Block>, b: impl Iterator<Item = &'a Block> + Clone, shift: Point) -> f64 {
    let mut least = f64::INFINITY;
    for x in a {
        for y in b.clone() {
            least = least.min(x.gap(&y.shifted(shift.0, shift.1)));
        }
    }
    least
}

fn apart(a: &Block, b: &Block) -> bool {
    a.x0 >= b.x1 || b.x0 >= a.x1 || a.y0 >= b.y1 || b.y0 >= a.y1
}

/// The rectangle around wires, wider than nothing so that parallel lines count.
fn hull_of(wires: &[Wire]) -> Block {
    let mut b = Block::new((f64::INFINITY, f64::INFINITY), (f64::NEG_INFINITY, f64::NEG_INFINITY), 0.0);
    for p in wires.iter().flat_map(|w| [w.from, w.to]) {
        b = Block { x0: b.x0.min(p.0), y0: b.y0.min(p.1), x1: b.x1.max(p.0), y1: b.y1.max(p.1), round: 0.0 };
    }
    const THIN: f64 = 1e-3;
    Block { x0: b.x0 - THIN, y0: b.y0 - THIN, x1: b.x1 + THIN, y1: b.y1 + THIN, round: 0.0 }
}

fn crossings(a: &[Wire], b: &[Wire]) -> u32 {
    a.iter().map(|a| b.iter().filter(|b| cross(a, b)).count() as u32).sum()
}

fn straight(a: Point, b: Point) -> f64 {
    let (x, y) = (a.0 - b.0, a.1 - b.1);
    (x * x + y * y).sqrt()
}

/// Length of a track that runs along the sides of the board and at 45 degrees.
fn octile(a: Point, b: Point) -> f64 {
    let (x, y) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
    x.max(y) + (std::f64::consts::SQRT_2 - 1.0) * x.min(y)
}

/// Length of a track between two contacts that has to leave each of them on its
/// open side.
fn run(a: &Contact, b: &Contact) -> f64 {
    let (x, y) = (b.at.0 - a.at.0, b.at.1 - a.at.1);
    let behind = |c: &Contact, x: f64, y: f64| (-(x * c.out.0 + y * c.out.1)).max(0.0).min(c.depth);
    octile(a.at, b.at) + DETOUR * (behind(a, x, y) + behind(b, -x, -y))
}

/// Whether two wires cross, not counting ends that touch the other.
fn cross(a: &Wire, b: &Wire) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    side(a.from, a.to, b.from) * side(a.from, a.to, b.to) < 0.0 && side(b.from, b.to, a.from) * side(b.from, b.to, a.to) < 0.0
}
