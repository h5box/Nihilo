//! Simulated annealing: many small changes, of which bad ones are accepted
//! while it is hot.

use super::array::{Array, Reach};
use super::cost::Arrangement;
use super::model::{Freedom, Model, Pose, TieKind};
use super::random::Random;

/// From an arrangement that is good already.
const WARM: f64 = 3.0;

/// How a search cools down.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub stages: usize,
    /// Per stage and item.
    pub steps: usize,
    /// Millimetres of track that a step may cost on average.
    pub hot: f64,
    pub cold: f64,
    /// What a hard millimetre counts, at both ends.
    pub strict: (f64, f64),
    /// Positions per millimetre, at the end.
    pub raster: f64,
}

/// Share of steps that should be accepted; how far they go is chosen by it.
const LIVELY: f64 = 0.35;
/// Places per millimetre when the whole board is looked through.
const SCAN: f64 = 2.0;
/// Less than this is rounding.
const BETTER: f64 = -1e-6;
/// What stands farther from its leader does not follow it, millimetres.
const NEARBY_MM: f64 = 6.0;

type Moves = Vec<(usize, Pose)>;

pub struct Search<'m, 'd> {
    pub now: Arrangement<'m, 'd>,
    pub random: Random,
    /// Patterns whose items move only together.
    pub arrays: Vec<Array>,
    /// Items that move on their own.
    loose: Vec<usize>,
    /// What is changed next, chosen at random: arrays more often than items.
    actors: Vec<Actor>,
    /// For every item: those that go along when it moves as a group.
    followers: Vec<Vec<usize>>,
}

#[derive(Clone, Copy)]
enum Actor {
    Item(usize),
    Array(usize),
}

impl<'m, 'd> Search<'m, 'd> {
    /// Starts with everything somewhere on the board.
    pub fn new(m: &'m Model<'d>, mut random: Random) -> Search<'m, 'd> {
        let board = (m.board.width, m.board.height);
        let arrays: Vec<Array> = m.alike.iter().map(|a| Array::new(a, &m.items, board, &mut random)).collect();
        let bound: Vec<(usize, Pose)> = arrays.iter().flat_map(Array::poses).collect();
        let mut poses: Vec<Pose> = Vec::with_capacity(m.items.len());
        for i in 0..m.items.len() {
            let given = bound.iter().find(|(b, _)| *b == i).map(|(_, p)| *p);
            let pose = given.unwrap_or_else(|| anywhere(m, i, &poses, &mut random));
            poses.push(pose);
        }
        Search::from(Arrangement::new(m, poses), arrays, random)
    }

    pub fn from(now: Arrangement<'m, 'd>, arrays: Vec<Array>, random: Random) -> Search<'m, 'd> {
        let mut s = Search { followers: followers(now.m), now, random, arrays, loose: Vec::new(), actors: Vec::new() };
        s.cast();
        s
    }

    /// Finds out who moves on its own.
    fn cast(&mut self) {
        let bound: Vec<usize> = self.arrays.iter().flat_map(Array::items).collect();
        let items = &self.now.m.items;
        self.loose = (0..items.len()).filter(|i| !items[*i].is_fixed() && !bound.contains(i)).collect();
        let arrays = self.arrays.iter().enumerate().flat_map(|(k, a)| std::iter::repeat_n(Actor::Array(k), a.freedom()));
        self.actors = self.loose.iter().map(|i| Actor::Item(*i)).chain(arrays).collect();
    }

    /// Gives up the patterns that are in trouble, or all if that is none of them.
    fn dissolve(&mut self) {
        let good: Vec<bool> = (0..self.arrays.len()).map(|k| !self.array_in_trouble(k)).collect();
        let innocent = good.iter().all(|g| *g);
        let mut good = good.into_iter();
        self.arrays.retain(|_| good.next() == Some(true) && !innocent);
        self.cast();
    }

    /// The whole search. What does not fit at first gets a second chance, and
    /// patterns are given up only then.
    pub fn run(&mut self, plan: &Plan) {
        self.anneal(plan);
        let mut good = self.settle(plan) || self.retry(plan);
        while !good && !self.arrays.is_empty() {
            self.dissolve();
            good = self.retry(plan);
        }
    }

    /// Puts what is in trouble where only smaller things are in its way, and lets
    /// them look for other places.
    fn retry(&mut self, plan: &Plan) -> bool {
        let mut bad: Vec<usize> = self.loose.iter().copied().filter(|i| self.now.trouble(*i) > 0.0).collect();
        bad.sort_by(|a, b| self.size(*b).total_cmp(&self.size(*a)).then(a.cmp(b)));
        for i in bad {
            let size = self.size(i);
            let larger: Vec<bool> = (0..self.now.poses.len()).map(|j| self.size(j) >= size || self.now.m.items[j].is_fixed()).collect();
            let places = self.everywhere(i, SCAN / 2.0);
            // Among equals the one that is closest to where it was.
            let was = self.now.poses[i];
            let far = |p: &Pose| (p.x - was.x).abs() + (p.y - was.y).abs();
            let cost = |s: &mut Self, p: &Pose| s.now.against(i, *p, &|j| larger[j]) + 1e-3 * far(p);
            let costs: Vec<f64> = places.iter().map(|p| cost(self, p)).collect();
            if let Some(k) = (0..places.len()).min_by(|a, b| costs[*a].total_cmp(&costs[*b])) {
                self.step(vec![(i, places[k])], 0.0, f64::INFINITY);
            }
        }
        self.anneal(&Plan { stages: plan.stages / 2, hot: WARM, strict: (plan.strict.1 / 10.0, plan.strict.1), ..*plan });
        self.settle(plan)
    }

    pub fn anneal(&mut self, plan: &Plan) {
        if self.actors.is_empty() {
            return;
        }
        let m = self.now.m;
        let size = m.board.width.max(m.board.height);
        let last = (plan.stages - 1).max(1) as f64;
        let cooling = root(plan.cold / plan.hot, last);
        let hardening = root(plan.strict.1 / plan.strict.0, last);
        let (mut heat, mut strict, mut range) = (plan.hot, plan.strict.0, size);
        let steps = plan.steps * self.actors.len();
        for stage in 0..plan.stages {
            let raster = if stage * 2 < plan.stages { plan.raster.min(2.0) } else { plan.raster };
            let mut accepted = 0;
            for _ in 0..steps {
                let limit = heat * self.random.patience();
                let good = match self.actors[self.random.below(self.actors.len())] {
                    Actor::Item(i) => {
                        let moves = self.propose(i, range, raster);
                        self.step(moves, strict, limit)
                    }
                    Actor::Array(k) => {
                        let board = (m.board.width, m.board.height);
                        let new = self.arrays[k].changed(&mut self.random, &Reach { range, raster, board });
                        self.rearrange(k, new, strict, limit)
                    }
                };
                accepted += usize::from(good);
            }
            let lively = accepted as f64 / steps as f64;
            range = (range * (1.0 - LIVELY + lively)).clamp(2.0 / plan.raster, size);
            heat *= cooling;
            strict *= hardening;
        }
    }

    fn step(&mut self, mut moves: Moves, strict: f64, limit: f64) -> bool {
        self.with_letters(&mut moves);
        !moves.is_empty() && self.now.step(&moves, strict, limit)
    }

    /// Puts another array in the place of one if that costs at most `limit` more.
    fn rearrange(&mut self, k: usize, new: Array, strict: f64, limit: f64) -> bool {
        let limit = limit + self.arrays[k].cost() - new.cost();
        // Most changes concern a few items only.
        let moves: Moves = new.poses().filter(|(i, p)| self.now.poses[*i] != *p).collect();
        let good = if moves.is_empty() { limit >= 0.0 } else { self.step(moves, strict, limit) };
        if good {
            self.arrays[k] = new;
        }
        good
    }

    fn array_in_trouble(&self, k: usize) -> bool {
        self.arrays[k].items().any(|i| self.now.trouble(i) > 0.0)
    }

    /// Looks for a better place for everything that is in trouble: all over the
    /// board, then around where it stands on a finer raster. Returns whether
    /// none is left.
    pub fn settle(&mut self, plan: &Plan) -> bool {
        const ROUNDS: usize = 4;
        for _ in 0..ROUNDS {
            let mut bad: Vec<usize> = self.loose.iter().copied().filter(|i| self.now.trouble(*i) > 0.0).collect();
            let arrays: Vec<usize> = (0..self.arrays.len()).filter(|k| self.array_in_trouble(*k)).collect();
            if bad.is_empty() && arrays.is_empty() {
                return true;
            }
            for k in arrays {
                self.shove(k, plan.strict.1);
                if self.array_in_trouble(k) {
                    self.mend(k, plan.strict.1);
                }
            }
            // The smallest finds a place first.
            bad.sort_by(|a, b| self.size(*a).total_cmp(&self.size(*b)).then(a.cmp(b)));
            for i in bad {
                self.scan(i, self.everywhere(i, SCAN), plan.strict.1);
                self.scan(i, self.around(i, self.now.poses[i]), plan.strict.1);
            }
        }
        self.loose.iter().all(|i| self.now.trouble(*i) == 0.0) && (0..self.arrays.len()).all(|k| !self.array_in_trouble(k))
    }

    /// Looks for better places for the parts of all units, all at once.
    fn mend(&mut self, k: usize, strict: f64) {
        let board = (self.now.m.board.width, self.now.m.board.height);
        for role in 1..self.arrays[k].roles() {
            for (step, close) in [(0.5, false), (0.05, true)] {
                let was = self.arrays[k].clone();
                for new in was.with_role(role, step, close, board) {
                    self.rearrange(k, new, strict, BETTER);
                }
            }
        }
    }

    /// Moves a whole array to the best place nearby.
    fn shove(&mut self, k: usize, strict: f64) {
        for (step, steps) in [(0.5, 10), (0.05, 10)] {
            let at = self.arrays[k].middle();
            let offsets = || (-steps..=steps).map(move |v| f64::from(v) * step);
            for (dx, dy) in offsets().flat_map(|y| offsets().map(move |x| (x, y))) {
                let new = self.arrays[k].moved(Pose { x: at.x + dx, y: at.y + dy, ..at });
                self.rearrange(k, new, strict, BETTER);
            }
        }
    }

    /// Whether an item has a place with nothing else on the board but what is
    /// fixed.
    pub fn finds_room(&mut self, i: usize) -> bool {
        let (mut best, mut least) = (self.now.poses[i], f64::INFINITY);
        for raster in [SCAN / 2.0, SCAN] {
            for p in self.everywhere(i, raster) {
                let trouble = self.alone(i, p);
                if trouble == 0.0 {
                    return true;
                }
                if trouble < least {
                    (best, least) = (p, trouble);
                }
            }
        }
        self.around(i, best).into_iter().any(|p| self.alone(i, p) == 0.0)
    }

    /// By how much an item would clash there with the board and with parts that
    /// are fixed.
    fn alone(&mut self, i: usize, p: Pose) -> f64 {
        let m = self.now.m;
        self.now.against(i, p, &|j| m.items[j].is_fixed() && m.items[j].part.is_some())
    }

    fn size(&self, i: usize) -> f64 {
        let hull = &self.now.m.items[i].stances[0].hull;
        hull.width() * hull.height()
    }

    /// Moves an item to the best of these places.
    fn scan(&mut self, i: usize, places: Vec<Pose>, strict: f64) {
        for p in places {
            self.step(vec![(i, p)], strict, BETTER);
        }
    }

    /// All places on the board that an item can have, on a raster.
    fn everywhere(&self, i: usize, raster: f64) -> Vec<Pose> {
        let b = &self.now.m.board;
        let rows = |from: f64, to: f64| {
            let count = ((to - from) * raster).round() as usize;
            (0..=count).map(move |k| from + k as f64 / raster)
        };
        match &self.now.m.items[i].freedom {
            Freedom::Free => {
                let all = rows(0.0, b.height).flat_map(|y| rows(0.0, b.width).map(move |x| (x, y)));
                all.flat_map(|(x, y)| (0..4).map(move |turn| Pose { x, y, turn })).collect()
            }
            Freedom::Edge(rails) => {
                rails.iter().flat_map(|r| rows(0.0, if r.upright { b.height } else { b.width }).map(|v| r.at(v))).collect()
            }
            Freedom::Axis(x, y) => (0..4).map(|turn| Pose { x: *x, y: *y, turn }).collect(),
            Freedom::Beside(_) => (0..self.now.m.items[i].stances.len() / 4).map(|k| self.labelled(i, k)).collect(),
            Freedom::Fixed => Vec::new(),
        }
    }

    /// Places close to one, on a fine raster.
    fn around(&self, i: usize, p: Pose) -> Vec<Pose> {
        const STEP: f64 = 0.05;
        const STEPS: i32 = 12;
        let steps = || (-STEPS..=STEPS).map(|k| f64::from(k) * STEP);
        match &self.now.m.items[i].freedom {
            Freedom::Free => {
                let all = steps().flat_map(|y| steps().map(move |x| (p.x + x, p.y + y)));
                all.flat_map(|(x, y)| (0..4).map(move |turn| Pose { x, y, turn })).collect()
            }
            Freedom::Edge(rails) => {
                let rail = rails.iter().find(|r| r.start.turn == p.turn).unwrap_or(&rails[0]);
                steps().map(|v| rail.at(v + if rail.upright { p.y } else { p.x })).collect()
            }
            Freedom::Axis(x, y) => (0..4).map(|turn| Pose { x: *x, y: *y, turn }).collect(),
            Freedom::Beside(_) | Freedom::Fixed => Vec::new(),
        }
    }

    fn propose(&mut self, i: usize, range: f64, raster: f64) -> Moves {
        if matches!(self.now.m.items[i].freedom, Freedom::Beside(_)) {
            return self.relabelled(i);
        }
        if self.now.m.items[i].plugged && self.random.below(5) == 0 {
            return vec![(i, self.docked(i, range, raster))];
        }
        match self.random.below(100) {
            0..45 => vec![(i, self.shifted(i, range, raster))],
            45..55 => vec![(i, self.turned(i))],
            55..67 => self.swapped(i),
            67..81 => self.beside(i, raster),
            81..93 => self.group(i, range, raster),
            _ => vec![(i, self.thrown(i, raster))],
        }
    }

    /// Letters stay with their part.
    fn with_letters(&self, moves: &mut Moves) {
        for k in 0..moves.len() {
            let (i, p) = moves[k];
            for l in &self.now.m.letters_of[i] {
                moves.push((*l, Pose { turn: self.now.poses[*l].turn / 4 * 4 + p.turn, ..p }));
            }
        }
    }

    /// Another place beside the same part.
    fn relabelled(&mut self, i: usize) -> Moves {
        let places = self.now.m.items[i].stances.len() / 4;
        let k = self.random.below(places);
        vec![(i, self.labelled(i, k))]
    }

    fn labelled(&self, i: usize, place: usize) -> Pose {
        let p = self.now.poses[i];
        Pose { turn: 4 * place + p.turn % 4, ..p }
    }

    fn shifted(&mut self, i: usize, range: f64, raster: f64) -> Pose {
        let p = self.now.poses[i];
        let (dx, dy) = (self.random.about(range), self.random.about(range));
        self.placed(i, p.x + dx, p.y + dy, p.turn, raster)
    }

    /// Anywhere: the way out for something that is trapped.
    fn thrown(&mut self, i: usize, raster: f64) -> Pose {
        let b = &self.now.m.board;
        let (x, y) = (self.random.share() * b.width, self.random.share() * b.height);
        let turn = self.random.below(4);
        self.placed(i, x, y, turn, raster)
    }

    /// With its longer side at an edge of the board.
    fn docked(&mut self, i: usize, range: f64, raster: f64) -> Pose {
        let (m, p) = (self.now.m, self.now.poses[i]);
        let turn = self.random.below(4);
        let yard = m.items[i].stances[turn].whole_yard();
        let along = self.random.about(range);
        let inwards =
            |low: f64, high: f64, near: bool| if near { (low * raster).ceil() / raster } else { (high * raster).floor() / raster };
        let near = self.random.below(2) == 0;
        let (x, y) = if yard.height() > yard.width() {
            (inwards(-yard.x0, m.board.width - yard.x1, near), p.y + along)
        } else {
            (p.x + along, inwards(-yard.y0, m.board.height - yard.y1, near))
        };
        self.placed(i, x, y, turn, raster)
    }

    /// On the raster and not off the board.
    fn placed(&self, i: usize, x: f64, y: f64, turn: usize, raster: f64) -> Pose {
        let b = &self.now.m.board;
        let snap = |v: f64, most: f64| (v.clamp(0.0, most) * raster).round() / raster;
        let (x, y) = (snap(x, b.width), snap(y, b.height));
        match &self.now.m.items[i].freedom {
            Freedom::Edge(rails) => {
                let r = rails.iter().find(|r| r.start.turn == self.now.poses[i].turn).unwrap_or(&rails[0]);
                r.at(if r.upright { y } else { x })
            }
            Freedom::Free => Pose { x, y, turn },
            Freedom::Axis(x, y) => Pose { x: *x, y: *y, turn },
            Freedom::Fixed | Freedom::Beside(_) => self.now.poses[i],
        }
    }

    fn turned(&mut self, i: usize) -> Pose {
        let p = self.now.poses[i];
        match &self.now.m.items[i].freedom {
            Freedom::Edge(rails) => {
                let b = &self.now.m.board;
                let r = &rails[self.random.below(rails.len())];
                let along = self.random.share() * if r.upright { b.height } else { b.width };
                r.at(along.round())
            }
            _ => Pose { turn: (p.turn + 1 + self.random.below(3)) % 4, ..p },
        }
    }

    /// Two items change places; each keeps its orientation or takes over the other's.
    fn swapped(&mut self, i: usize) -> Moves {
        let m = self.now.m;
        let j = self.loose[self.random.below(self.loose.len())];
        let free = |i: usize| matches!(m.items[i].freedom, Freedom::Free);
        if i == j || !free(i) || !free(j) || m.items[i].layer != m.items[j].layer {
            return Vec::new();
        }
        let (p, q) = (self.now.poses[i], self.now.poses[j]);
        let (a, b) = if self.random.below(2) == 0 { (p.turn, q.turn) } else { (q.turn, p.turn) };
        vec![(i, Pose { turn: a, ..q }), (j, Pose { turn: b, ..p })]
    }

    /// Next to something it is connected to.
    fn beside(&mut self, i: usize, raster: f64) -> Moves {
        let m = self.now.m;
        let Some((net, end)) = m.ends_of[i].get(self.random.below(m.ends_of[i].len())) else { return Vec::new() };
        let ends = &m.nets[*net].ends;
        let (own, other) = (ends[*end], ends[self.random.below(ends.len())]);
        if other.0 == i {
            return Vec::new();
        }
        let turn = self.random.below(4);
        let q = self.now.poses[other.0];
        let there = m.items[other.0].stances[q.turn].contacts[other.1];
        let here = m.items[i].stances[turn].contacts[own.1];
        let away = self.random.share() * 3.0 + 1.0;
        let x = q.x + there.at.0 + there.out.0 * away - here.at.0 + self.random.about(2.0);
        let y = q.y + there.at.1 + there.out.1 * away - here.at.1 + self.random.about(2.0);
        vec![(i, self.placed(i, x, y, turn, raster))]
    }

    /// An item with what belongs to it and stands near, shifted or turned together.
    fn group(&mut self, i: usize, range: f64, raster: f64) -> Moves {
        let m = self.now.m;
        if self.followers[i].is_empty() || !matches!(m.items[i].freedom, Freedom::Free) {
            return Vec::new();
        }
        let centre = self.now.poses[i];
        let to = if self.random.below(3) == 0 { self.thrown(i, raster) } else { self.shifted(i, range, raster) };
        let turns = [0, 0, 1, 2, 3][self.random.below(5)];
        let mut out = vec![(i, Pose { turn: (centre.turn + turns) % 4, ..to })];
        for &f in &self.followers[i] {
            let p = self.now.poses[f];
            let near = m.items[i].stances[centre.turn].hull.shifted(centre.x, centre.y).gap_to((p.x, p.y)) < NEARBY_MM;
            if near && matches!(m.items[f].freedom, Freedom::Free) && self.loose.binary_search(&f).is_ok() {
                let (x, y) = (p.x - centre.x, p.y - centre.y);
                let (x, y) = [(x, y), (-y, x), (-x, -y), (y, -x)][turns];
                let turn = (p.turn + turns) % 4;
                out.push((f, self.placed(f, to.x + x, to.y + y, turn, raster)));
            }
        }
        out
    }
}

/// `x` to the power of `1 / n`, by bisection: only operations that all machines
/// round alike.
fn root(x: f64, n: f64) -> f64 {
    let power = |b: f64| (0..n as usize).fold(1.0, |p, _| p * b);
    let (mut low, mut high) = (0.0, x.max(1.0));
    for _ in 0..80 {
        let middle = (low + high) / 2.0;
        if power(middle) < x { low = middle } else { high = middle }
    }
    (low + high) / 2.0
}

/// Letters come after the part they belong to, whose pose is in `earlier`.
fn anywhere(m: &Model, i: usize, earlier: &[Pose], r: &mut Random) -> Pose {
    let (x, y) = ((r.share() * m.board.width).round(), (r.share() * m.board.height).round());
    let turn = r.below(4);
    match &m.items[i].freedom {
        Freedom::Fixed => m.items[i].home,
        Freedom::Edge(rails) => {
            let r = &rails[turn % rails.len()];
            r.at(if r.upright { y } else { x })
        }
        Freedom::Free => Pose { x, y, turn },
        Freedom::Axis(x, y) => Pose { x: *x, y: *y, turn },
        Freedom::Beside(part) => earlier[*part],
    }
}

/// Small parts that hang on a larger one by a wish or by a wire of their own.
fn followers(m: &Model) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); m.items.len()];
    let size = |i: usize| m.items[i].stances[0].contacts.len();
    let mut follow = |leader: usize, f: usize| {
        if leader != f && !out[leader].contains(&f) {
            out[leader].push(f);
        }
    };
    for t in &m.ties {
        if matches!(t.kind, TieKind::Reach { .. } | TieKind::Close { .. } | TieKind::Loop { .. }) {
            follow(t.b, t.a);
        }
        if matches!(t.kind, TieKind::Ring { .. }) {
            follow(t.b, t.a);
            t.others.iter().for_each(|f| follow(t.b, *f));
        }
    }
    for n in m.nets.iter().filter(|n| n.ends.len() <= 4) {
        for (a, _) in &n.ends {
            for (b, _) in &n.ends {
                if m.items[*b].small && size(*a) > size(*b) {
                    follow(*a, *b);
                }
            }
        }
    }
    // Followers bring their own.
    for i in 0..out.len() {
        let mut k = 0;
        while k < out[i].len() {
            let more = out[out[i][k]].clone();
            for f in more {
                if f != i && !out[i].contains(&f) && !m.items[f].is_fixed() {
                    out[i].push(f);
                }
            }
            k += 1;
        }
        out[i].truncate(24);
    }
    out
}
