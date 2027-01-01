//! The shortest tree of every net, how often trees cross, and what a step would
//! make of them.

use super::model::{Contact, Model, Net};
use super::near::{Grid, Set};
use super::room::Block;
use super::tree::Tree;
use nihilo_geom::Point;

/// Two tracks that cross need a via or a detour.
const CROSSING: f64 = 4.0;
/// Share of the way around a part that a target behind it costs.
const DETOUR: f64 = 0.5;

/// A connection between two ends of a net.
#[derive(Clone, Copy, Debug)]
pub struct Wire {
    from: Point,
    to: Point,
    ends: (usize, usize),
    length: f64,
}

pub struct Wiring<'m> {
    nets: &'m [Net],
    wires: Vec<Wire>,
    /// First wire of every net, and one more.
    first: Vec<usize>,
    lengths: Vec<f64>,
    /// Around the wires of a net.
    bounds: Vec<Block>,
    /// How often the wires of two nets cross.
    crossed: Vec<u32>,
    /// For every net: those that it crosses, and how often in all.
    crosses: Vec<(Set, u32)>,
    /// Where the bounds are.
    grid: Grid,
    /// For every end of every net the length of the wires that meet there.
    loads: Vec<f64>,
    trial: Trial,
}

/// What a step would change. Kept to save allocations.
#[derive(Default)]
struct Trial {
    /// Nets that a moving item is on, small ones first.
    nets: Vec<usize>,
    /// Whether a net is in `nets`.
    touched: Vec<bool>,
    /// The most that a net can become shorter.
    saving: Vec<f64>,
    wires: Vec<Wire>,
    /// First wire of every net in `nets`, and one more.
    first: Vec<usize>,
    lengths: Vec<f64>,
    bounds: Vec<Block>,
    crossed: Vec<(usize, u32)>,
    ends: Vec<Contact>,
    /// Of every end of every net whether it moves, and which do.
    moves: Vec<bool>,
    moving: Vec<(usize, usize)>,
    tree: Tree,
    /// Wires that are new, and those that are gone.
    fresh: Vec<Wire>,
    gone: Vec<Wire>,
    /// Nets that may cross the one that is looked at.
    near: Set,
}

impl<'m> Wiring<'m> {
    pub fn new(m: &'m Model, at: impl Fn(usize, usize) -> Contact) -> Wiring<'m> {
        let nets = &m.nets;
        let mut first = vec![0];
        for n in nets {
            first.push(first[first.len() - 1] + n.ends.len() - 1);
        }
        let (count, wires) = (nets.len(), first[nets.len()]);
        let none = Wire { from: (0.0, 0.0), to: (0.0, 0.0), ends: (0, 0), length: 0.0 };
        let mut w = Wiring {
            nets,
            wires: vec![none; wires],
            first,
            lengths: vec![0.0; count],
            bounds: vec![Block::default(); count],
            crossed: vec![0; count * count],
            crosses: vec![(Set::new(count), 0); count],
            grid: Grid::new(count, m.board.width, m.board.height),
            loads: vec![0.0; wires + count],
            trial: Trial {
                touched: vec![false; count],
                saving: vec![0.0; count],
                moves: vec![false; wires + count],
                near: Set::new(count),
                ..Trial::default()
            },
        };
        // All nets are new.
        w.trial.nets = (0..count).collect();
        w.trial.touched.fill(true);
        w.trial.first.push(0);
        for k in 0..count {
            w.connect(k, &at);
        }
        w.cross(f64::NEG_INFINITY, f64::INFINITY);
        w.accept();
        w.finish();
        w
    }

    fn of_net(&self, n: usize) -> &[Wire] {
        &self.wires[self.first[n]..self.first[n + 1]]
    }

    pub fn cost(&self) -> f64 {
        self.lengths.iter().sum::<f64>() + CROSSING * f64::from(self.crossed.iter().sum::<u32>() / 2)
    }

    /// Begins a step that moves these ends, given as net and index. Returns the
    /// most that it can save.
    pub fn begin(&mut self, moved: impl Iterator<Item = (usize, usize)>) -> f64 {
        let t = &mut self.trial;
        t.nets.clear();
        t.wires.clear();
        t.first.clear();
        t.first.push(0);
        t.lengths.clear();
        t.bounds.clear();
        t.crossed.clear();
        for (n, end) in moved {
            if !t.touched[n] {
                t.touched[n] = true;
                t.saving[n] = 0.0;
                t.nets.push(n);
            }
            t.saving[n] += self.loads[self.first[n] + n + end];
            t.moves[self.first[n] + n + end] = true;
            t.moving.push((n, end));
        }
        t.nets.sort_unstable_by_key(|n| (self.nets[*n].ends.len(), *n));
        let count = self.nets.len();
        let mut most = 0.0;
        for n in &t.nets {
            t.saving[*n] = t.saving[*n].min(self.lengths[*n]);
            let row = &self.crossed[n * count..(n + 1) * count];
            // Two of these nets count half of their crossings each.
            let twice: u32 = t.nets.iter().map(|o| row[*o]).sum();
            most += t.saving[*n] + CROSSING * (f64::from(self.crosses[*n].1) - f64::from(twice) / 2.0);
        }
        most
    }

    /// Finds out what the step costs, `more` than what [`Self::begin`] promised,
    /// or that it is beyond the limit.
    pub fn weigh(&mut self, mut more: f64, limit: f64, at: impl Fn(usize, usize) -> Contact) -> Option<f64> {
        for k in 0..self.trial.nets.len() {
            if more > limit {
                return None;
            }
            let n = self.trial.nets[k];
            more += self.connect(k, &at) - self.lengths[n] + self.trial.saving[n];
        }
        self.cross(more, limit)
    }

    /// Finds the shortest tree of a touched net and returns its length. `at` is
    /// where a contact of an item is.
    fn connect(&mut self, k: usize, at: &impl Fn(usize, usize) -> Contact) -> f64 {
        let t = &mut self.trial;
        let n = t.nets[k];
        let Net { ends, weight } = &self.nets[n];
        t.ends.clear();
        t.ends.extend(ends.iter().map(|(item, contact)| at(*item, *contact)));
        let at = &t.ends;
        let way = |i: usize, j: usize| weight * if ends[i].0 == ends[j].0 { octile(at[i].at, at[j].at) } else { run(&at[i], &at[j]) };
        // Where only a few of many have moved most of the tree is known. The first tree of all has
        // none before it, and nothing that moves.
        const MANY: usize = 10;
        const SHARE: usize = 3;
        let moves = &t.moves[self.first[n] + n..][..ends.len()];
        let moving = moves.iter().filter(|m| **m).count();
        if ends.len() >= MANY && (1..=ends.len() / SHARE).contains(&moving) {
            let old = self.wires[self.first[n]..self.first[n + 1]].iter().map(|w| (w.ends.0, w.ends.1, w.length));
            t.tree.mend(ends.len(), old, moves, way);
        } else {
            t.tree.grow(ends.len(), way);
        }
        let sum = t.tree.edges.iter().map(|e| e.length).sum();
        t.wires.extend(t.tree.edges.iter().map(|e| Wire { from: at[e.a].at, to: at[e.b].at, ends: (e.a, e.b), length: e.length }));
        t.bounds.push(hull_of(&t.wires[t.first[k]..]));
        t.first.push(t.wires.len());
        t.lengths.push(sum);
        sum
    }

    /// Counts the crossings of the new wires.
    fn cross(&mut self, mut more: f64, limit: f64) -> Option<f64> {
        let mut t = std::mem::take(&mut self.trial);
        let mut good = true;
        for k in 0..t.nets.len() {
            good = good && more <= limit;
            if good {
                let enough = |sum: u32| more + CROSSING * f64::from(sum) > limit;
                more += CROSSING * f64::from(self.cross_net(k, &mut t, enough));
            }
        }
        self.trial = t;
        (good && more <= limit).then_some(more)
    }

    /// With all untouched nets and the touched ones before it. Once there are `enough` to refuse the step nobody counts the rest.
    fn cross_net(&self, k: usize, t: &mut Trial, enough: impl Fn(u32) -> bool) -> u32 {
        let (n, count) = (t.nets[k], self.nets.len());
        let own = &t.wires[t.first[k]..t.first[k + 1]];
        // Of a large net most wires stay, with all that crosses them.
        const LARGE: usize = 6;
        let differs = own.len() >= LARGE && {
            changes(self.of_net(n), own, &mut t.fresh, &mut t.gone);
            t.fresh.len() * 2 < own.len()
        };
        let (fresh, gone) = (hull_of(&t.fresh), hull_of(&t.gone));
        let mut sum = 0;
        t.near.copy(&self.crosses[n].0);
        self.grid.gather(&t.bounds[k], 0.0, &mut t.near);
        for o in t.near.iter() {
            if t.touched[o] {
                continue;
            }
            let others = self.of_net(o);
            let c = if differs {
                self.crossed[n * count + o] + crossings(&t.fresh, &fresh, others, &self.bounds[o])
                    - crossings(&t.gone, &gone, others, &self.bounds[o])
            } else {
                crossings(own, &t.bounds[k], others, &self.bounds[o])
            };
            t.crossed.push((n * count + o, c));
            sum += c;
            if c > 0 && enough(sum) {
                return sum;
            }
        }
        for l in 0..k {
            let c = crossings(own, &t.bounds[k], &t.wires[t.first[l]..t.first[l + 1]], &t.bounds[l]);
            t.crossed.push((n * count + t.nets[l], c));
            sum += c;
        }
        sum
    }

    /// Makes the step real.
    pub fn accept(&mut self) {
        let (t, count) = (&self.trial, self.nets.len());
        for (k, n) in t.nets.iter().enumerate() {
            let own = &t.wires[t.first[k]..t.first[k + 1]];
            self.wires[self.first[*n]..self.first[n + 1]].copy_from_slice(own);
            self.lengths[*n] = t.lengths[k];
            self.grid.put(*n, &self.bounds[*n], false);
            self.bounds[*n] = t.bounds[k];
            self.grid.put(*n, &self.bounds[*n], true);
            let loads = &mut self.loads[self.first[*n] + n..self.first[n + 1] + n + 1];
            loads.fill(0.0);
            for w in own {
                loads[w.ends.0] += w.length;
                loads[w.ends.1] += w.length;
            }
        }
        for (at, c) in &t.crossed {
            let was = self.crossed[*at];
            for (n, o) in [(at / count, at % count), (at % count, at / count)] {
                self.crossed[n * count + o] = *c;
                let (which, sum) = &mut self.crosses[n];
                which.put(o, *c > 0);
                *sum = *sum + c - was;
            }
        }
    }

    /// Has to end every step.
    pub fn finish(&mut self) {
        for n in &self.trial.nets {
            self.trial.touched[*n] = false;
        }
        for (n, end) in self.trial.moving.drain(..) {
            self.trial.moves[self.first[n] + n + end] = false;
        }
    }
}

/// Wires that are new, and those that are gone. A mended tree has what stays in its old order and
/// the rest behind it. Of another one a wire may be in both, which adds what it takes away.
fn changes(old: &[Wire], new: &[Wire], fresh: &mut Vec<Wire>, gone: &mut Vec<Wire>) {
    let same = |a: &Wire, b: &Wire| a.ends == b.ends && (a.from, a.to) == (b.from, b.to);
    fresh.clear();
    gone.clear();
    let mut stays = 0;
    for o in old {
        if new.get(stays).is_some_and(|n| same(o, n)) { stays += 1 } else { gone.push(*o) }
    }
    fresh.extend_from_slice(&new[stays..]);
}

fn apart(a: &Block, b: &Block) -> bool {
    a.x0 >= b.x1 || b.x0 >= a.x1 || a.y0 >= b.y1 || b.y0 >= a.y1
}

/// The rectangle around wires, wider than nothing so that parallel lines count.
fn hull_of(wires: &[Wire]) -> Block {
    const THIN: f64 = 1e-3;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in wires.iter().flat_map(|w| [w.from, w.to]) {
        (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
    }
    Block { x0: x0 - THIN, y0: y0 - THIN, x1: x1 + THIN, y1: y1 + THIN, round: 0.0 }
}

fn crossings(a: &[Wire], around_a: &Block, b: &[Wire], around_b: &Block) -> u32 {
    if apart(around_a, around_b) {
        return 0;
    }
    let beside = |a: &&Wire| {
        let (x, y) = ((a.from.0, a.to.0), (a.from.1, a.to.1));
        let b = around_b;
        x.0.max(x.1) < b.x0 || x.0.min(x.1) > b.x1 || y.0.max(y.1) < b.y0 || y.0.min(y.1) > b.y1
    };
    a.iter().filter(|a| !beside(a)).map(|a| b.iter().filter(|b| cross(a, b)).count() as u32).sum()
}

/// Whether two wires cross, not counting ends that touch the other.
fn cross(a: &Wire, b: &Wire) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    side(a.from, a.to, b.from) * side(a.from, a.to, b.to) < 0.0 && side(b.from, b.to, a.from) * side(b.from, b.to, a.to) < 0.0
}

/// Length of a track that runs along the sides of the board and at 45 degrees.
fn octile(a: Point, b: Point) -> f64 {
    let (x, y) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
    x.max(y) + (std::f64::consts::SQRT_2 - 1.0) * x.min(y)
}

/// Length of a track between two contacts that has to leave each of them on its
/// open side.
pub fn run(a: &Contact, b: &Contact) -> f64 {
    let (x, y) = (b.at.0 - a.at.0, b.at.1 - a.at.1);
    let behind = |c: &Contact, x: f64, y: f64| (-(x * c.out.0 + y * c.out.1)).max(0.0).min(c.depth);
    octile(a.at, b.at) + DETOUR * (behind(a, x, y) + behind(b, -x, -y))
}
