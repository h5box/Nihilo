//! Simulated annealing: many small changes, of which bad ones are accepted
//! while it is hot.

use super::cost::{Arrangement, first_pose};
use super::model::{Freedom, Model, Pose, TieKind};
use super::random::Random;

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

pub struct Search<'m, 'd> {
    pub now: Arrangement<'m, 'd>,
    pub random: Random,
    /// Items that are not fixed.
    loose: Vec<usize>,
    /// For every item: those that go along when it moves as a group.
    followers: Vec<Vec<usize>>,
}

impl<'m, 'd> Search<'m, 'd> {
    /// Starts with everything somewhere on the board.
    pub fn new(m: &'m Model<'d>, mut random: Random) -> Search<'m, 'd> {
        let poses = (0..m.items.len()).map(|i| anywhere(m, i, &mut random)).collect();
        Search::from(Arrangement::new(m, poses), random)
    }

    pub fn from(now: Arrangement<'m, 'd>, random: Random) -> Search<'m, 'd> {
        let m = now.m;
        let loose = (0..m.items.len()).filter(|i| !m.items[*i].is_fixed()).collect();
        Search { now, random, loose, followers: followers(m) }
    }

    pub fn anneal(&mut self, plan: &Plan) {
        if self.loose.is_empty() {
            return;
        }
        let m = self.now.m;
        let size = m.board.width.max(m.board.height);
        let last = (plan.stages - 1).max(1) as f64;
        let cooling = root(plan.cold / plan.hot, last);
        let hardening = root(plan.strict.1 / plan.strict.0, last);
        let (mut heat, mut strict, mut range) = (plan.hot, plan.strict.0, size);
        for stage in 0..plan.stages {
            let raster = if stage * 2 < plan.stages { plan.raster.min(2.0) } else { plan.raster };
            let steps = plan.steps * self.loose.len();
            let mut accepted = 0;
            for _ in 0..steps {
                let moves = self.propose(range, raster);
                let limit = heat * self.random.patience();
                accepted += usize::from(!moves.is_empty() && self.now.step(&moves, strict, limit));
            }
            let lively = accepted as f64 / steps as f64;
            range = (range * (1.0 - LIVELY + lively)).clamp(2.0 / plan.raster, size);
            heat *= cooling;
            strict *= hardening;
        }
    }

    fn propose(&mut self, range: f64, raster: f64) -> Vec<(usize, Pose)> {
        let i = self.loose[self.random.below(self.loose.len())];
        let kind = self.random.below(100);
        match kind {
            0..50 => vec![(i, self.shifted(i, range, raster))],
            50..62 => vec![(i, self.turned(i))],
            62..74 => self.swapped(i),
            74..88 => self.beside(i, raster),
            _ => self.group(i, range, raster),
        }
    }

    fn shifted(&mut self, i: usize, range: f64, raster: f64) -> Pose {
        let p = self.now.poses[i];
        let (dx, dy) = (self.random.about(range), self.random.about(range));
        self.placed(i, p.x + dx, p.y + dy, p.turn, raster)
    }

    /// On the raster and not off the board.
    fn placed(&self, i: usize, x: f64, y: f64, turn: usize, raster: f64) -> Pose {
        let b = &self.now.m.board;
        let snap = |v: f64, most: f64| (v.clamp(0.0, most) * raster).round() / raster;
        let (x, y) = (snap(x, b.width), snap(y, b.height));
        match &self.now.m.items[i].freedom {
            Freedom::Fixed(_) => self.now.poses[i],
            Freedom::Edge(rails) => {
                let r = rails.iter().find(|r| r.start.turn == self.now.poses[i].turn).unwrap_or(&rails[0]);
                if r.upright { Pose { y, ..r.start } } else { Pose { x, ..r.start } }
            }
            Freedom::Free => Pose { x, y, turn },
        }
    }

    fn turned(&mut self, i: usize) -> Pose {
        let p = self.now.poses[i];
        let by = 1 + self.random.below(3);
        match &self.now.m.items[i].freedom {
            Freedom::Edge(rails) if rails.len() > 1 => {
                let share = self.random.share();
                let b = &self.now.m.board;
                first_pose(self.now.m, i, (share * b.width).round(), (share * b.height).round(), by + self.random.below(4))
            }
            Freedom::Free => Pose { turn: (p.turn + by) % 4, ..p },
            _ => p,
        }
    }

    /// Two items change places; each keeps its orientation or takes over the other's.
    fn swapped(&mut self, i: usize) -> Vec<(usize, Pose)> {
        let j = self.loose[self.random.below(self.loose.len())];
        let free = |i: usize| matches!(self.now.m.items[i].freedom, Freedom::Free);
        if i == j || !free(i) || !free(j) || self.now.m.items[i].layer != self.now.m.items[j].layer {
            return Vec::new();
        }
        let (p, q) = (self.now.poses[i], self.now.poses[j]);
        let (a, b) = if self.random.below(2) == 0 { (p.turn, q.turn) } else { (q.turn, p.turn) };
        vec![(i, Pose { turn: a, ..q }), (j, Pose { turn: b, ..p })]
    }

    /// Next to something it is connected to.
    fn beside(&mut self, i: usize, raster: f64) -> Vec<(usize, Pose)> {
        let m = self.now.m;
        if m.nets_of[i].is_empty() {
            return Vec::new();
        }
        let net = &m.nets[m.nets_of[i][self.random.below(m.nets_of[i].len())]];
        let (own, other) = (net.ends[self.random.below(net.ends.len())], net.ends[self.random.below(net.ends.len())]);
        let Some(own) = [own, other].into_iter().chain(net.ends.iter().copied()).find(|e| e.0 == i) else { return Vec::new() };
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
    fn group(&mut self, i: usize, range: f64, raster: f64) -> Vec<(usize, Pose)> {
        let m = self.now.m;
        if self.followers[i].is_empty() || !matches!(m.items[i].freedom, Freedom::Free) {
            return Vec::new();
        }
        let centre = self.now.poses[i];
        let to = self.shifted(i, range, raster);
        let turns = [0, 0, 1, 2, 3][self.random.below(5)];
        let mut out = vec![(i, Pose { turn: (centre.turn + turns) % 4, ..to })];
        for &f in &self.followers[i] {
            let p = self.now.poses[f];
            let near = m.items[i].stances[centre.turn].hull.shifted(centre.x, centre.y).gap_to((p.x, p.y)) < 6.0;
            if near && matches!(m.items[f].freedom, Freedom::Free) {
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

fn anywhere(m: &Model, i: usize, r: &mut Random) -> Pose {
    let (x, y) = (r.share() * m.board.width, r.share() * m.board.height);
    first_pose(m, i, x.round(), y.round(), r.below(4))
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
        if matches!(t.kind, TieKind::Reach { .. } | TieKind::Close { .. }) {
            follow(t.b, t.a);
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
