//! What an arrangement is worth, and what it is worth after a step. Everything
//! is counted in millimetres of track.

use super::crowd::Crowd;
use super::lanes::Way;
use super::model::{Contact, Freedom, Item, Model, Pose, ROW_REACH_MM, Stance, TieKind};
use super::near::{Grid, Set};
use super::room::Block;
use super::support::Taken;
use super::wires::{Wiring, run};
use nihilo_geom::Point;
use nihilo_geom::place::WALL_MM;
use nihilo_geom::plunger;

/// Things that only just clash are as wrong as others.
pub const TOUCH_MM: f64 = 0.1;
/// Less than this is rounding.
const ROUNDING_MM: f64 = 1e-6;
/// By less than this no wish is missed.
const EXACT_MM: f64 = 0.0005;
/// Per millimetre that is missing of the wished gap.
pub const TIGHT: f64 = 1.0;
/// The same between two of which one disturbs the other.
const DISTURBED: f64 = 4.0;
/// The same where vias around the pins of a chip need the room.
const ENCLOSED: f64 = 8.0;
/// Two small parts in line.
const ROW: f64 = 0.8;
/// How far neighbours may be off a common line to be worth something.
const ROW_WIDTH_MM: f64 = 0.5;
/// Per millimetre by which letters are covered that could stand elsewhere: designators,
/// and those that the source asks for.
const UNREADABLE: [f64; 2] = [6.0, 12.0];
/// Letters that reach over the edge of the board or into the room of a screw are not
/// printed at all.
pub const LOST: f64 = 10.0;
/// Per millimetre by which a body keeps a contact of the jig from a test point.
const UNTESTED: f64 = 12.0;
/// Per millimetre by which the dot beside pin 1 is in another part's outline.
const MISLEADING: f64 = 4.0;
/// Per millimetre by which walls, posts or other holes of the case are in the way of a
/// hole that a part needs in it.
pub const HIDDEN: f64 = 6.0;
/// Per millimetre that something takes from the room beside a plunger. Its collar does
/// with less, but not on all sides.
pub const CRAMPED: f64 = 12.0;
/// Per millimetre by which pads are closer than the volts between them allow. No track makes
/// up for it, and the layout has an error.
const SPARKING: f64 = 60.0;
/// Per millimetre by which two plugs are too close at the edge of a board without a case.
/// They may be slimmer than their package allows.
const UNPLUGGED: f64 = 20.0;
/// Per millimetre by which a body reaches over the edge of the board.
pub const OVERHANG: f64 = 5.0;
/// Per millimetre by which something that cracks is too close to where the board bends.
pub const BENT: f64 = 6.0;
/// Per millimetre by which a connector stands away from the edge, and by which it
/// reaches deeper into the board than if it stood along the edge.
pub const INSIDE: f64 = 4.0;
pub const DEEP: f64 = 1.0;
/// A display whose picture is not upright: worse than any detour, better than no board.
pub const SIDEWAYS: f64 = 100.0;

pub fn unreadable(asked: bool) -> f64 {
    UNREADABLE[usize::from(asked)]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    /// Millimetres by which things clash, wishes are missed, or what stands at a
    /// text of the source covers it. 0 in the end.
    pub hard: f64,
    pub soft: f64,
}

impl std::ops::AddAssign for Cost {
    fn add_assign(&mut self, o: Cost) {
        self.hard += o.hard;
        self.soft += o.soft;
    }
}

/// Where everything stands, with the cost of every relation, so that a step
/// needs to calculate only what it changes.
pub struct Arrangement<'m, 'd> {
    pub m: &'m Model<'d>,
    pub poses: Vec<Pose>,
    /// The room around every item, on the board.
    hulls: Vec<Block>,
    /// Of every pair of items; on the diagonal between an item and the board.
    pairs: Vec<Cost>,
    /// For every item: those with which it costs something.
    paid: Vec<Set>,
    /// Where the hulls are.
    grid: Grid,
    ties: Vec<Cost>,
    pub crowd: Crowd,
    /// How far parts reach into the places where the test jig holds the board.
    taken: Taken,
    /// The ways of large currents, what every item takes of them, and what that costs in all.
    ways: Vec<Way>,
    narrowed: Vec<f64>,
    currents: f64,
    pub wiring: Wiring<'m>,
    trial: Trial,
}

/// What a step would change. Kept to save allocations.
#[derive(Default)]
struct Trial {
    old: Vec<Pose>,
    /// The step that an item makes, one more than its index; 0 if it stays.
    moved: Vec<usize>,
    /// For every step how far it goes, if the item is not turned.
    shifts: Vec<Option<Point>>,
    pairs: Vec<(usize, Cost)>,
    ties: Vec<(usize, Cost)>,
    ways: Vec<(usize, Way)>,
    narrowed: Vec<(usize, f64)>,
    taken: Taken,
    /// Those that may matter to the item that is looked at.
    near: Set,
}

impl Trial {
    /// Whether an item goes with the one that moves as number `k`, which changes nothing
    /// between the two.
    fn together(&self, k: usize, j: usize) -> bool {
        let same = |a: f64, b: f64| (a - b).abs() < ROUNDING_MM;
        self.moved[j] > 0
            && self.moved[j] != k + 1
            && matches!((self.shifts[k], self.shifts[self.moved[j] - 1]), (Some(a), Some(b)) if same(a.0, b.0) && same(a.1, b.1))
    }
}

impl<'m, 'd> Arrangement<'m, 'd> {
    pub fn new(m: &'m Model<'d>, poses: Vec<Pose>) -> Arrangement<'m, 'd> {
        let items = m.items.len();
        let mut a = Arrangement {
            m,
            hulls: (0..items).map(|i| m.items[i].stances[poses[i].turn].hull.shifted(poses[i].x, poses[i].y)).collect(),
            wiring: Wiring::new(m, |item, contact| on_board(m, &poses, item, contact)),
            poses,
            pairs: vec![Cost::default(); items * items],
            paid: vec![Set::new(items); items],
            grid: Grid::new(items, m.board.width, m.board.height),
            ties: vec![Cost::default(); m.ties.len()],
            ways: Vec::new(),
            narrowed: Vec::new(),
            currents: 0.0,
            taken: Taken::default(),
            crowd: Crowd::new(m),
            trial: Trial { moved: vec![0; items], near: Set::new(items), ..Trial::default() },
        };
        for i in 0..items {
            a.grid.put(i, &a.hulls[i], true);
            for j in 0..items {
                a.pay(i, j, a.between(i, j));
            }
        }
        for t in 0..m.ties.len() {
            a.ties[t] = a.tie(t);
        }
        for l in 0..m.lanes.len() {
            let way = m.lanes.way(l, &a.poses);
            a.narrowed.extend((0..items).map(|i| m.lanes.taken(l, &way, i, &a.poses[i], &a.hulls[i])));
            a.ways.push(way);
        }
        a.currents = a.sum_of_currents();
        for i in 0..items {
            a.take(i, 1.0, a.poses[i]);
        }
        a.taken = a.trial.taken;
        for i in 0..items {
            a.crowd.take(m, i, 1, a.poses[i]);
        }
        a.crowd.finish(true);
        a
    }

    pub fn total(&self) -> Cost {
        let items = self.poses.len();
        let mut c =
            Cost { hard: 0.0, soft: self.wiring.cost() + self.m.board.supports.cost(&self.taken) + self.currents + self.crowd.cost() };
        for i in 0..items {
            for j in i..items {
                c += self.pairs[i * items + j];
            }
        }
        for t in &self.ties {
            c += *t;
        }
        c
    }

    /// What the ways of large currents cost.
    fn sum_of_currents(&self) -> f64 {
        self.ways.iter().map(|w| &w.long).chain(&self.narrowed).sum()
    }

    /// What a step changes of that.
    fn divert(&mut self, moves: &[(usize, Pose)]) -> f64 {
        let (lanes, items) = (&self.m.lanes, self.poses.len());
        self.trial.ways.clear();
        self.trial.narrowed.clear();
        let mut more = 0.0;
        for l in 0..lanes.len() {
            let mut offer = |i: usize, way: &Way| {
                let new = lanes.taken(l, way, i, &self.poses[i], &self.hulls[i]);
                let old = self.narrowed[l * items + i];
                if new != old {
                    self.trial.narrowed.push((l * items + i, new));
                    more += new - old;
                }
            };
            if moves.iter().any(|(i, _)| lanes.is_stop(l, *i)) {
                let way = lanes.way(l, &self.poses);
                // Nothing changes for whoever took nothing and is not near.
                let near = &mut self.trial.near;
                near.clear();
                let row = &self.narrowed[l * items..][..items];
                row.iter().enumerate().filter(|(_, by)| **by != 0.0).for_each(|(i, _)| near.put(i, true));
                lanes.beside(l, &way, &self.grid, near);
                near.iter().for_each(|i| offer(i, &way));
                more += way.long - self.ways[l].long;
                self.trial.ways.push((l, way));
            } else {
                moves.iter().for_each(|(i, _)| offer(*i, &self.ways[l]));
            }
        }
        more
    }

    /// What an item contributes to clashes and missed wishes.
    pub fn trouble(&self, i: usize) -> f64 {
        let row = &self.pairs[i * self.poses.len()..][..self.poses.len()];
        row.iter().map(|c| c.hard).sum::<f64>() + self.m.ties_of[i].iter().map(|t| self.ties[*t].hard).sum::<f64>()
    }

    /// By how much an item would clash there with the board and with those others
    /// that count.
    pub fn against(&mut self, i: usize, p: Pose, counts: &dyn Fn(usize) -> bool) -> f64 {
        let before = self.poses[i];
        self.stand(i, p);
        let sum = (0..self.poses.len()).filter(|j| *j == i || counts(*j)).map(|j| self.between(i, j).hard).sum();
        self.stand(i, before);
        sum
    }

    /// Puts items elsewhere if that costs at most `limit` more, where a hard
    /// millimetre counts `weight`.
    pub fn step(&mut self, moves: &[(usize, Pose)], weight: f64, limit: f64) -> bool {
        self.trial.old.clear();
        self.trial.shifts.clear();
        for (k, (i, p)) in moves.iter().enumerate() {
            let was = self.poses[*i];
            self.trial.old.push(was);
            self.trial.shifts.push((was.turn == p.turn).then_some((p.x - was.x, p.y - was.y)));
            self.trial.moved[*i] = k + 1;
            self.crowd.take(self.m, *i, -1, was);
            self.stand(*i, *p);
            self.crowd.take(self.m, *i, 1, *p);
        }
        let good = self.weigh(moves, weight, limit);
        if good {
            self.accept();
        }
        for (k, (i, _)) in moves.iter().enumerate() {
            self.trial.moved[*i] = 0;
            if !good {
                self.stand(*i, self.trial.old[k]);
            }
        }
        self.wiring.finish();
        self.crowd.finish(good);
        good
    }

    fn stand(&mut self, i: usize, p: Pose) {
        self.poses[i] = p;
        self.grid.put(i, &self.hulls[i], false);
        self.hulls[i] = self.m.items[i].stances[p.turn].hull.shifted(p.x, p.y);
        self.grid.put(i, &self.hulls[i], true);
    }

    fn pay(&mut self, i: usize, j: usize, c: Cost) {
        self.pairs[i * self.poses.len() + j] = c;
        self.paid[i].put(j, c != Cost::default());
    }

    /// Calculates what a step changes, cheap things first, until it is clear that
    /// it costs too much.
    fn weigh(&mut self, moves: &[(usize, Pose)], weight: f64, limit: f64) -> bool {
        let price = |c: Cost| weight * c.hard + c.soft;
        let (m, items) = (self.m, self.poses.len());
        self.trial.pairs.clear();
        self.trial.ties.clear();
        let mut more =
            self.tilt(moves) + self.crowd.more() - self.wiring.begin(moves.iter().flat_map(|(i, _)| m.ends_of[*i].iter().copied()));
        // What was paid so far for all that changes.
        for k in 0..moves.len() {
            let row = &self.pairs[moves[k].0 * items..][..items];
            let later = |j: &usize| self.trial.moved[*j] == 0 || self.trial.moved[*j] > k && !self.trial.together(k, *j);
            more -= self.paid[moves[k].0].iter().filter(later).map(|j| price(row[j])).sum::<f64>();
            more -= self.ties_from(moves, k).map(|t| price(self.ties[t])).sum::<f64>();
        }
        let currents = self.currents;
        more -= currents;
        // From here on it only grows, but for rows of small parts.
        let hopeless = limit + 2.0 * ROW * moves.len() as f64;
        let mut near = std::mem::take(&mut self.trial.near);
        let good = (0..moves.len()).all(|k| {
            let i = moves[k].0;
            let (hull, reach) = (self.hulls[i], m.reach(i));
            let (everywhere, farthest) = m.around(i);
            near.copy(everywhere);
            near.add(&self.paid[i]);
            self.grid.gather(&hull, farthest, &mut near);
            for j in near.iter() {
                let earlier = (1..=k).contains(&self.trial.moved[j]);
                let at = i * items + j;
                if earlier || self.trial.together(k, j) || (hull.apart(&self.hulls[j]) >= reach[j] && self.pairs[at] == Cost::default()) {
                    continue;
                }
                let new = self.between(i, j);
                more += price(new);
                self.trial.pairs.push((at, new));
            }
            let mut ties = std::mem::take(&mut self.trial.ties);
            for t in self.ties_from(moves, k) {
                let new = self.tie(t);
                more += price(new);
                ties.push((t, new));
            }
            self.trial.ties = ties;
            more <= hopeless
        });
        self.trial.near = near;
        if !good {
            return false;
        }
        if m.lanes.len() > 0 {
            more += currents + self.divert(moves);
        }
        let poses = &self.poses;
        self.wiring.weigh(more, limit, |item, contact| on_board(m, poses, item, contact)).is_some()
    }

    /// Counts an item that comes to a place, or goes from there with a `sign` of -1,
    /// where the test jig holds the board.
    fn take(&mut self, i: usize, sign: f64, p: Pose) {
        let item = &self.m.items[i];
        if item.part.is_some() {
            let by = self.m.board.supports.taken_by(&item.stances[p.turn].shade, &p);
            self.trial.taken.iter_mut().zip(by).for_each(|(t, by)| *t += sign * by);
        }
    }

    /// What a step costs because the jig holds the board worse.
    fn tilt(&mut self, moves: &[(usize, Pose)]) -> f64 {
        if self.m.board.supports.is_empty() {
            return 0.0;
        }
        self.trial.taken = self.taken;
        for (k, (i, p)) in moves.iter().enumerate() {
            self.take(*i, -1.0, self.trial.old[k]);
            self.take(*i, 1.0, *p);
        }
        self.m.board.supports.cost(&self.trial.taken) - self.m.board.supports.cost(&self.taken)
    }

    /// Ties of the item that moves as number `k`, without those that belong to an
    /// earlier one too.
    fn ties_from<'a>(&'a self, moves: &[(usize, Pose)], k: usize) -> impl Iterator<Item = usize> + 'a {
        let later = move |i: usize| !(1..=k).contains(&self.trial.moved[i]);
        let own = self.m.ties_of[moves[k].0].iter().copied();
        own.filter(move |t| {
            let t = &self.m.ties[*t];
            later(t.a) && later(t.b) && t.others.iter().all(|i| later(*i))
        })
    }

    /// Makes the last step real.
    fn accept(&mut self) {
        let items = self.poses.len();
        let pairs = std::mem::take(&mut self.trial.pairs);
        for (at, c) in &pairs {
            self.pay(at / items, at % items, *c);
            self.pay(at % items, at / items, *c);
        }
        self.trial.pairs = pairs;
        for (t, c) in &self.trial.ties {
            self.ties[*t] = *c;
        }
        let diverted = !self.trial.ways.is_empty() || !self.trial.narrowed.is_empty();
        for (at, new) in &self.trial.narrowed {
            self.narrowed[*at] = *new;
        }
        for (l, way) in self.trial.ways.drain(..) {
            self.ways[l] = way;
        }
        if diverted {
            self.currents = self.sum_of_currents();
        }
        self.taken = self.trial.taken;
        self.wiring.accept();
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
            let covered = depth(gap(&s.dark[layer], &t.dark[layer]));
            let soft = unreadable(pair.asked) * covered;
            return if pair.given { Cost { hard: covered, soft: 0.0 } } else { Cost { hard: 0.0, soft } };
        }
        for layer in 0..2 {
            if pair.floor[layer] {
                c.hard += depth(gap(&s.floor[layer], &t.floor[layer]));
            }
        }
        if let Some(air) = pair.bodies {
            c.hard += depth(gap(&s.body, &t.body) - air);
        }
        if pair.volts > 0.0 {
            for (own, others) in s.live.iter().zip(&t.live) {
                for (pad, net) in own {
                    for (other, its) in others {
                        let missing = self.m.volts_mm(*net, *its) - other.shifted(dx, dy).gap(pad);
                        c.soft += if missing > ROUNDING_MM { SPARKING * (TOUCH_MM + missing) } else { 0.0 };
                    }
                }
            }
        }
        if let Some(wrong) = pair.plugs {
            let ways = s.ways.iter().map(|w| w.shifted(p.x, p.y));
            let shared = ways.flat_map(|w| t.ways.iter().map(move |v| w.shared(&v.shifted(q.x, q.y)))).fold(0.0, f64::max);
            if wrong { c.hard += depth(-shared) } else { c.soft += UNPLUGGED * shared }
        }
        // The openings that a body with this upper face would hide.
        let under = |open: &'m [(Block, f64)], top: f64| open.iter().filter(move |(_, z)| top > *z).map(|(b, _)| b);
        let hidden =
            |by: f64, of: &Item| if of.is_test_point { Cost { hard: 0.0, soft: UNTESTED * by } } else { Cost { hard: by, soft: 0.0 } };
        if pair.covers[0] {
            c += hidden(depth(least_gap(s.body.iter(), under(&t.open, a.body.1), (dx, dy))), b);
        }
        if pair.covers[1] {
            c += hidden(depth(least_gap(under(&s.open, b.body.1), t.body.iter(), (dx, dy))), a);
        }
        if pair.holes {
            let web = least_gap(s.holes.iter().map(|h| &h.0), t.holes.iter().map(|h| &h.0), (dx, dy));
            c.soft += HIDDEN * (WALL_MM - web).max(0.0);
        }
        if pair.mouths[0] {
            c.soft += s.ways.iter().map(|w| HIDDEN * self.m.board.beside_mouth(&w.shifted(p.x, p.y), b.layer, t, q)).sum::<f64>();
        }
        if pair.mouths[1] {
            c.soft += t.ways.iter().map(|w| HIDDEN * self.m.board.beside_mouth(&w.shifted(q.x, q.y), a.layer, s, p)).sum::<f64>();
        }
        if pair.barred[0] {
            c.hard += s.ways.iter().map(|w| depth(-self.m.board.in_the_way(&w.shifted(p.x, p.y), t, q))).sum::<f64>();
        }
        if pair.barred[1] {
            c.hard += t.ways.iter().map(|w| depth(-self.m.board.in_the_way(&w.shifted(q.x, q.y), s, p))).sum::<f64>();
        }
        if pair.crowds[0] {
            c.soft += CRAMPED * crowded((a, p.turn), (b, t), (dx, dy), self.m.excess);
        }
        if pair.crowds[1] {
            c.soft += CRAMPED * crowded((b, q.turn), (a, s), (-dx, -dy), self.m.excess);
        }
        if pair.plungers {
            for ((x, y), one) in &s.plungers {
                for ((u, v), other) in &t.plungers {
                    c.soft += CRAMPED * (plunger::apart(one, other) - straight((*x, *y), (u + dx, v + dy))).max(0.0);
                }
            }
        }
        if let (Some(layer), Some(dot)) = (pair.dots[0], &s.dot) {
            c += self.marked(dot, t, layer, (dx, dy));
        }
        if let (Some(layer), Some(dot)) = (pair.dots[1], &t.dot) {
            c += self.marked(dot, s, layer, (-dx, -dy));
        }
        if pair.apart > 0.0 || pair.aloof > 0.0 || pair.escape > 0.0 || pair.row {
            let between = gap(&s.yard, &t.yard).max(0.0);
            c.soft += self.m.tight * (pair.apart - between).max(0.0) + DISTURBED * (pair.aloof - between).max(0.0);
            c.soft += ENCLOSED * (pair.escape - between).max(0.0);
            if pair.row && between < ROW_REACH_MM && (p.turn + q.turn) % 2 == 0 {
                let off = dx.abs().min(dy.abs());
                c.soft -= ROW * (1.0 - off / ROW_WIDTH_MM).max(0.0);
            }
        }
        c
    }

    /// The dot beside pin 1 of a part against another part: solder may not run
    /// over it, and one inside of the other part's outline is misleading.
    fn marked(&self, dot: &Block, other: &Stance, layer: usize, shift: Point) -> Cost {
        let dot = std::slice::from_ref(dot);
        let depth = |blocks: &[Block]| (-least_gap(dot.iter(), blocks.iter(), shift)).max(0.0);
        let hard = depth(&other.openings[layer]);
        Cost { hard: if hard > ROUNDING_MM { hard + TOUCH_MM } else { 0.0 }, soft: MISLEADING * depth(&other.yard) }
    }

    pub fn tie(&self, t: usize) -> Cost {
        let tie = &self.m.ties[t];
        let hard = |missing: f64| Cost { hard: if missing > EXACT_MM { missing } else { 0.0 }, soft: 0.0 };
        match &tie.kind {
            TieKind::Reach { from, to, limit } => hard(self.closest((tie.a, from), (tie.b, to), |a, b| straight(a.at, b.at)) - limit),
            TieKind::Close { limit } => hard(self.yard_gap(tie.a, tie.b) - limit),
            TieKind::Away { limit } => hard(limit - self.yard_gap(tie.a, tie.b)),
            TieKind::Loop { out, back, weight } => {
                let way = |(own, other): &(Vec<usize>, Vec<usize>)| self.closest((tie.a, own), (tie.b, other), run);
                Cost { hard: 0.0, soft: weight * (way(out) + way(back)) }
            }
            TieKind::Ring { stops, weight } => {
                let next = stops.iter().cycle().skip(1);
                let ways = stops.iter().zip(next).map(|(a, b)| self.closest((a.0, &a.2), (b.0, &b.1), run));
                Cost { hard: 0.0, soft: weight * ways.sum::<f64>() }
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

    fn contact(&self, item: usize, contact: usize) -> Contact {
        on_board(self.m, &self.poses, item, contact)
    }
}

/// How much an item takes from the room beside the plungers of another one, which is
/// shifted. On the other side stand its pins, with `excess` around them.
fn crowded((item, turn): (&Item, usize), (under, s): (&Item, &Stance), shift: Point, excess: f64) -> f64 {
    let (layer, height) = (under.layer, item.height(under.layer));
    let more = if layer == item.layer { 0.0 } else { excess };
    let taken = |((x, y), p): &(Point, plunger::Plunger)| {
        let middle = (x + shift.0, y + shift.1);
        let gap = item.beside(layer, turn).iter().map(|b| b.gap_to(middle)).fold(f64::INFINITY, f64::min);
        (p.room() - gap - more).max(0.0)
    };
    s.plungers.iter().filter(|(_, p)| height > p.clear_below()).map(taken).sum()
}

/// A contact where its item stands.
fn on_board(m: &Model, poses: &[Pose], item: usize, contact: usize) -> Contact {
    let p = &poses[item];
    let c = m.items[item].stances[p.turn].contacts[contact];
    Contact { at: (c.at.0 + p.x, c.at.1 + p.y), ..c }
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

fn straight(a: Point, b: Point) -> f64 {
    let (x, y) = (a.0 - b.0, a.1 - b.1);
    (x * x + y * y).sqrt()
}
