//! What an arrangement is worth, and what it is worth after a step. Everything
//! is counted in millimetres of track.

use super::model::{Contact, Freedom, Model, Pose, TieKind};
use super::room::Block;
use nihilo_geom::Point;

/// Things that only just clash are as wrong as others.
pub const TOUCH_MM: f64 = 0.1;
/// Two tracks that cross need a via or a detour.
const CROSSING: f64 = 4.0;
/// Per millimetre that is missing of the wished gap.
const TIGHT: f64 = 1.0;
/// Two small parts in line.
const ROW: f64 = 0.8;
/// Over how many millimetres neighbours are seen as neighbours, and how far they
/// may be off a common line to be worth something.
const ROW_REACH: f64 = 2.0;
const ROW_WIDTH: f64 = 0.5;
/// Share of the way around a part that a target behind it costs.
const DETOUR: f64 = 0.5;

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

#[derive(Clone)]
pub struct Arrangement<'m, 'd> {
    pub m: &'m Model<'d>,
    pub poses: Vec<Pose>,
    /// The shortest tree of every net, net after net.
    wires: Vec<Wire>,
    /// First wire of every net, and one more.
    first: Vec<usize>,
    lengths: Vec<f64>,
    scratch: Scratch,
}

#[derive(Clone, Default)]
struct Scratch {
    nets: Vec<usize>,
    /// Whether a net is in `nets`.
    touched: Vec<bool>,
    wires: Vec<Wire>,
    lengths: Vec<f64>,
    old: Vec<Pose>,
    ends: Vec<Contact>,
    tree: Vec<(f64, usize)>,
}

impl<'m, 'd> Arrangement<'m, 'd> {
    pub fn new(m: &'m Model<'d>, poses: Vec<Pose>) -> Arrangement<'m, 'd> {
        let mut first = vec![0];
        for n in &m.nets {
            first.push(first[first.len() - 1] + n.ends.len() - 1);
        }
        let none = Wire { from: (0.0, 0.0), to: (0.0, 0.0) };
        let mut a = Arrangement {
            m,
            poses,
            wires: vec![none; first[first.len() - 1]],
            first,
            lengths: vec![0.0; m.nets.len()],
            scratch: Scratch { touched: vec![false; m.nets.len()], ..Scratch::default() },
        };
        a.rewire();
        a
    }

    /// Computes all wires again.
    fn rewire(&mut self) {
        for n in 0..self.m.nets.len() {
            self.scratch.wires.clear();
            self.lengths[n] = self.connect(n);
            self.wires[self.first[n]..self.first[n + 1]].copy_from_slice(&self.scratch.wires);
        }
    }

    pub fn wires(&self) -> impl Iterator<Item = (usize, &[Wire])> {
        (0..self.m.nets.len()).map(|n| (n, self.of_net(n)))
    }

    fn of_net(&self, n: usize) -> &[Wire] {
        &self.wires[self.first[n]..self.first[n + 1]]
    }

    pub fn total(&self) -> Cost {
        let mut c = Cost::default();
        for i in 0..self.poses.len() {
            c.hard += self.with_board(i);
            for j in i + 1..self.poses.len() {
                c += self.between(i, j);
            }
        }
        for t in 0..self.m.ties.len() {
            c += self.tie(t);
        }
        c.soft += self.lengths.iter().sum::<f64>();
        let all: Vec<usize> = (0..self.m.nets.len()).collect();
        c.soft += CROSSING * self.crossings(&all, &vec![true; all.len()]) as f64;
        c
    }

    /// Puts items elsewhere if that costs at most `limit` more, where a hard
    /// millimetre counts `weight`.
    pub fn step(&mut self, moves: &[(usize, Pose)], weight: f64, limit: f64) -> bool {
        let cost = |c: Cost| weight * c.hard + c.soft;
        let before = cost(self.around(moves));
        self.scratch.old.clear();
        for (i, p) in moves {
            self.scratch.old.push(self.poses[*i]);
            self.poses[*i] = *p;
        }
        let mut more = cost(self.around(moves)) - before;
        let mut nets = std::mem::take(&mut self.scratch.nets);
        let mut touched = std::mem::take(&mut self.scratch.touched);
        nets.clear();
        for n in moves.iter().flat_map(|(i, _)| &self.m.nets_of[*i]) {
            if !touched[*n] {
                touched[*n] = true;
                nets.push(*n);
            }
        }
        more -= nets.iter().map(|n| self.lengths[*n]).sum::<f64>();
        more -= CROSSING * self.crossings(&nets, &touched) as f64;
        // Wires cannot cost less than nothing: many steps end here.
        let mut good = more <= limit;
        if good {
            self.scratch.wires.clear();
            self.scratch.lengths.clear();
            for n in &nets {
                let l = self.connect(*n);
                self.scratch.lengths.push(l);
                more += l;
            }
            good = more <= limit;
        }
        if good {
            self.exchange(&nets);
            more += CROSSING * self.crossings(&nets, &touched) as f64;
            good = more <= limit;
            if !good {
                self.exchange(&nets);
            }
        }
        if !good {
            for ((i, _), old) in moves.iter().zip(&self.scratch.old) {
                self.poses[*i] = *old;
            }
        }
        for n in &nets {
            touched[*n] = false;
        }
        self.scratch.nets = nets;
        self.scratch.touched = touched;
        good
    }

    /// Swaps the wires of these nets with those in the scratch space.
    fn exchange(&mut self, nets: &[usize]) {
        let mut at = 0;
        for (k, n) in nets.iter().enumerate() {
            let own = self.first[*n]..self.first[*n + 1];
            let count = own.len();
            self.wires[own].swap_with_slice(&mut self.scratch.wires[at..at + count]);
            std::mem::swap(&mut self.lengths[*n], &mut self.scratch.lengths[k]);
            at += count;
        }
    }

    /// Everything but wires that depends on where these items stand.
    fn around(&self, moves: &[(usize, Pose)]) -> Cost {
        let mut c = Cost::default();
        for (k, (i, _)) in moves.iter().enumerate() {
            c.hard += self.with_board(*i);
            for j in 0..self.poses.len() {
                if !moves[..k].iter().any(|(earlier, _)| *earlier == j) {
                    c += self.between(*i, j);
                }
            }
            for t in &self.m.ties_of[*i] {
                let (a, b) = (self.m.ties[*t].a, self.m.ties[*t].b);
                if !moves[..k].iter().any(|(earlier, _)| *earlier == a || *earlier == b) {
                    c += self.tie(*t);
                }
            }
        }
        c
    }

    pub fn with_board(&self, i: usize) -> f64 {
        let item = &self.m.items[i];
        if item.is_fixed() {
            return 0.0;
        }
        self.m.board.clash(item, &item.stances[self.poses[i].turn], &self.poses[i])
    }

    /// Two items against each other.
    pub fn between(&self, i: usize, j: usize) -> Cost {
        let pair = self.m.pair(i, j);
        let (a, b) = (&self.m.items[i], &self.m.items[j]);
        let (p, q) = (&self.poses[i], &self.poses[j]);
        let (s, t) = (&a.stances[p.turn], &b.stances[q.turn]);
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        let reach = if pair.row { ROW_REACH } else { pair.apart };
        if s.hull.gap(&t.hull.shifted(dx, dy)) >= reach {
            return Cost::default();
        }
        let gap = |x: &[Block], y: &[Block]| {
            let mut least = f64::INFINITY;
            for v in y {
                let v = v.shifted(dx, dy);
                for u in x {
                    least = least.min(u.gap(&v));
                }
            }
            least
        };
        let mut c = Cost::default();
        let mut clash = |gap: f64| {
            if gap < -1e-6 {
                c.hard += TOUCH_MM - gap;
            }
        };
        for layer in 0..2 {
            if pair.floor[layer] {
                clash(gap(&s.floor[layer], &t.floor[layer]));
            }
        }
        if pair.bodies {
            clash(gap(&s.body, &t.body));
        }
        for (hides, over, open, back) in [(pair.covers[0], &s.body, &t.open, false), (pair.covers[1], &t.body, &s.open, true)] {
            if hides {
                let top = if back { b.body.1 } else { a.body.1 };
                let (dx, dy) = if back { (-dx, -dy) } else { (dx, dy) };
                let under = open.iter().filter(|(_, z)| top > *z).map(|(o, _)| o.shifted(dx, dy));
                clash(under.flat_map(|o| over.iter().map(move |b| b.gap(&o))).fold(f64::INFINITY, f64::min));
            }
        }
        if pair.apart > 0.0 || pair.row {
            let between = gap(&s.yard, &t.yard).max(0.0);
            c.soft += TIGHT * (pair.apart - between).max(0.0);
            if pair.row && between < ROW_REACH && (p.turn + q.turn) % 2 == 0 {
                let off = dx.abs().min(dy.abs());
                c.soft -= ROW * (1.0 - off / ROW_WIDTH).max(0.0);
            }
        }
        c
    }

    pub fn tie(&self, t: usize) -> Cost {
        let tie = &self.m.ties[t];
        let hard = |missing: f64| Cost { hard: missing.max(0.0), soft: 0.0 };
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

    /// Adds the shortest tree of a net to the scratch wires and returns its length.
    fn connect(&mut self, net: usize) -> f64 {
        let m = self.m;
        let ends = &m.nets[net].ends;
        self.scratch.ends.clear();
        for (item, contact) in ends {
            let c = self.contact(*item, *contact);
            self.scratch.ends.push(c);
        }
        let Scratch { ends: at, tree, wires, .. } = &mut self.scratch;
        let way = |i: usize, j: usize| if ends[i].0 == ends[j].0 { octile(at[i].at, at[j].at) } else { run(&at[i], &at[j]) };
        if ends.len() == 2 {
            wires.push(Wire { from: at[0].at, to: at[1].at });
            return way(0, 1);
        }
        // Prim's algorithm: distance to the tree, and where it is closest.
        tree.clear();
        tree.extend((0..ends.len()).map(|i| (way(0, i), 0)));
        tree[0].0 = f64::NAN;
        let mut length = 0.0;
        for _ in 1..ends.len() {
            let mut next = 0;
            let mut least = f64::INFINITY;
            for (i, (d, _)) in tree.iter().enumerate() {
                if *d < least {
                    (next, least) = (i, *d);
                }
            }
            length += least;
            wires.push(Wire { from: at[tree[next].1].at, to: at[next].at });
            tree[next].0 = f64::NAN;
            for (i, t) in tree.iter_mut().enumerate() {
                if !t.0.is_nan() {
                    let d = way(next, i);
                    if d < t.0 {
                        *t = (d, next);
                    }
                }
            }
        }
        length
    }

    /// How often wires of these nets cross others and each other.
    fn crossings(&self, nets: &[usize], listed: &[bool]) -> usize {
        let mut count = 0;
        for n in nets {
            for other in 0..self.m.nets.len() {
                if other == *n || (listed[other] && other < *n) {
                    continue;
                }
                for a in self.of_net(*n) {
                    count += self.of_net(other).iter().filter(|b| cross(a, b)).count();
                }
            }
        }
        count
    }
}

/// Start of a search: everything that is not fixed anywhere on the board.
pub fn first_pose(m: &Model, item: usize, x: f64, y: f64, turn: usize) -> Pose {
    match &m.items[item].freedom {
        Freedom::Fixed(p) => Pose { x: p.x_mm, y: p.y_mm, turn: 0 },
        Freedom::Edge(rails) => {
            let r = &rails[turn % rails.len()];
            if r.upright { Pose { y, ..r.start } } else { Pose { x, ..r.start } }
        }
        Freedom::Free => Pose { x, y, turn },
    }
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
    let apart = |p: (f64, f64), q: (f64, f64)| p.0.max(p.1) <= q.0.min(q.1) || q.0.max(q.1) <= p.0.min(p.1);
    if apart((a.from.0, a.to.0), (b.from.0, b.to.0)) && a.from.0 != a.to.0 && b.from.0 != b.to.0 {
        return false;
    }
    if apart((a.from.1, a.to.1), (b.from.1, b.to.1)) && a.from.1 != a.to.1 && b.from.1 != b.to.1 {
        return false;
    }
    let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let (c1, c2) = (side(a.from, a.to, b.from), side(a.from, a.to, b.to));
    if c1 * c2 >= 0.0 {
        return false;
    }
    side(b.from, b.to, a.from) * side(b.from, b.to, a.to) < 0.0
}
