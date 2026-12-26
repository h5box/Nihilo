//! One net on the raster: its pads and the copper between them.

use super::raster::{Raster, owner};
use super::scene::{Kind, Scene};
use super::search::{DIRECTIONS, End, Errand, Field, Path};
use super::zone::Zone;
use nihilo_geom::{Point, Shape};
use nihilo_ir::{NetId, NetKind};

/// Supply tracks may be thin this close to a pad.
const NECK_MM: f64 = 1.0;
/// Every direction.
const ANY: u8 = 0xff;

pub struct Net {
    pub id: NetId,
    pub supply: bool,
    /// Its pads are connected through the area on the other side.
    pub plane: bool,
    /// Numbers in the scene.
    pub pads: Vec<usize>,
    /// Nodes at which a track may end in each pad.
    pub inner: Vec<Vec<u32>>,
    /// Directions in which a track may leave each pad.
    ways: Vec<u8>,
    /// The same, ascending by node, with the number of the pad among `pads`.
    pub at: Vec<(u32, u32)>,
    near: Vec<u32>,
    /// Pads that belong together from the beginning: something was laid between them.
    joined: Vec<(usize, usize)>,
    /// Paths that end in pads or where they meet.
    pub chains: Vec<Path>,
    /// Pads that are joined straight with each other before all others, and stay so.
    pub first: Vec<(usize, usize)>,
    /// What joins pieces of the ground: these stay where they are.
    pub links: Vec<Path>,
    /// Pads that no way could be found between.
    pub missing: Vec<(usize, usize)>,
    /// Chains that cannot become cheaper as long as nothing changes in the field
    /// that was searched, with the number of changes until then.
    pub settled: Vec<(Vec<u32>, Field, usize)>,
    pub zone: Zone,
    /// A way was looked for at least once.
    pub tried: bool,
}

impl Net {
    pub fn new(s: &Scene, r: &Raster, id: NetId, pads: Vec<usize>) -> Net {
        let supply = s.kinds[id] != NetKind::Signal;
        let (mut near, mut inner) = (Vec::new(), Vec::new());
        for pad in pads.iter().map(|p| &s.pads[*p]) {
            let nodes = |shape: &Shape, by: f64| -> Vec<u32> {
                let close: Vec<usize> = r.around(shape, by).filter(|k| shape.distance_to(r.point(*k)) <= by).collect();
                let layers = (0..r.layers).filter(|l| pad.on.has(*l)).map(|l| l * r.side());
                layers.flat_map(|first| close.iter().map(move |k| (first + k) as u32)).collect()
            };
            let usable = |shape: &Shape| -> Vec<u32> {
                nodes(shape, 0.0).into_iter().filter(|node| r.may_pass(*node as usize, owner(Some(id)))).collect()
            };
            let own = usable(&pad.core(r.half[0] - 0.01));
            // Very narrow pads can lie between the lines of the raster.
            inner.push(if own.is_empty() { usable(&pad.shape) } else { own });
            if supply {
                near.extend(nodes(&pad.shape, NECK_MM));
            }
        }
        near.sort_unstable();
        near.dedup();
        let ways = pads.iter().map(|p| s.pads[*p].arm.map_or(ANY, |arm| away_from(s.pads[*p].at, arm))).collect();
        let mut at: Vec<(u32, u32)> = inner.iter().enumerate().flat_map(|(i, nodes)| nodes.iter().map(move |n| (*n, i as u32))).collect();
        at.sort_unstable();
        let joined = joined(s, &pads);
        Net {
            id,
            supply,
            plane: s.poured == Some(id),
            pads,
            inner,
            ways,
            at,
            near,
            joined,
            chains: Vec::new(),
            first: Vec::new(),
            links: Vec::new(),
            missing: Vec::new(),
            settled: Vec::new(),
            zone: Zone::default(),
            tried: false,
        }
    }

    /// A search for this net, still without beginning and end.
    pub fn errand(&self, pressure: u32) -> Errand<'_> {
        Errand {
            owner: owner(Some(self.id)),
            supply: self.supply,
            from: &[],
            to: &[],
            aim: 0,
            to_plane: None,
            near_pads: &self.near,
            vias: &[],
            pressure,
            limit: u32::MAX,
        }
    }

    /// All its copper.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.chains.iter().chain(&self.links)
    }

    /// Pads with a place at this node.
    pub fn pads_at(&self, node: u32) -> impl Iterator<Item = usize> + '_ {
        let first = self.at.partition_point(|(n, _)| *n < node);
        self.at[first..].iter().take_while(move |(n, _)| *n == node).map(|(_, i)| *i as usize)
    }

    /// Vias of the net, as nodes of the first layer; one for each layer that they pass.
    pub fn vias(&self, r: &Raster) -> Vec<u32> {
        let side = r.side() as u32;
        let steps = self.paths().flat_map(|c| c.nodes.windows(2));
        steps.filter(|w| w[0] % side == w[1] % side).map(|w| w[0] % side).collect()
    }

    /// Adds a path and cuts all chains anew: at pads and where they meet. What
    /// leads nowhere goes.
    pub fn add(&mut self, path: Path, r: &Raster) {
        self.chains.push(path);
        self.tidy(r);
    }

    pub fn tidy(&mut self, r: &Raster) {
        let side = r.side();
        let mut steps: Vec<(u32, u32, bool)> = Vec::new();
        for c in &self.chains {
            for (w, wide) in c.nodes.windows(2).zip(&c.wide) {
                if r.layers > 2 && w[0] % side as u32 == w[1] % side as u32 {
                    // It goes through all layers, whoever joins it in which; what nobody
                    // needs of it hangs loose.
                    let column: Vec<u32> = r.column(w[0] as usize).map(|k| k as u32).collect();
                    steps.extend(column.windows(2).map(|w| (w[0], w[1], false)));
                    continue;
                }
                // The copper of a pad connects what lies in it.
                if !self.pads_at(w[0]).any(|p| self.pads_at(w[1]).any(|q| p == q)) {
                    steps.push((w[0].min(w[1]), w[0].max(w[1]), *wide));
                }
            }
        }
        steps.sort_unstable();
        steps.dedup_by_key(|s| (s.0, s.1));
        let mut plane: Vec<u32> = Vec::new();
        if self.plane {
            plane = steps.iter().filter(|s| s.1 - s.0 == side as u32).flat_map(|s| [s.0, s.1]).collect();
            plane.sort_unstable();
        }
        let held = |node: u32| self.pads_at(node).next().is_some() || plane.binary_search(&node).is_ok();
        self.chains = Web::new(&steps).chains(held);
    }

    /// Groups of connected pads and chains: a number for each pad, then for
    /// each chain, and how many groups there are.
    pub fn groups(&self) -> (Vec<usize>, usize) {
        let pads = self.pads.len();
        let mut sets = Sets::new(pads + self.chains.len());
        for w in self.at.windows(2).filter(|w| w[0].0 == w[1].0) {
            sets.join(w[0].1 as usize, w[1].1 as usize);
        }
        self.joined.iter().for_each(|(a, b)| sets.join(*a, *b));
        let mut ends: Vec<(u32, usize)> = Vec::new();
        for (i, c) in self.chains.iter().enumerate() {
            for node in [c.nodes[0], c.nodes[c.nodes.len() - 1]] {
                self.pads_at(node).for_each(|p| sets.join(p, pads + i));
                ends.push((node, pads + i));
            }
        }
        ends.sort_unstable();
        ends.windows(2).filter(|w| w[0].0 == w[1].0).for_each(|w| sets.join(w[0].1, w[1].1));
        sets.numbers()
    }

    /// The group of what lies at a node.
    pub fn group_at(&self, groups: &[usize], node: u32) -> Option<usize> {
        let chain = || self.chains.iter().position(|c| c.nodes.contains(&node)).map(|c| self.pads.len() + c);
        self.pads_at(node).next().or_else(chain).map(|i| groups[i])
    }

    /// Where a track can join one of the groups.
    pub fn ends(&self, r: &Raster, groups: &[usize], wanted: impl Fn(usize) -> bool) -> Vec<End> {
        let pads = self.pads.len();
        let mut ends: Vec<End> = Vec::new();
        for c in self.chains.iter().enumerate().filter(|(i, _)| wanted(groups[pads + i])).map(|(_, c)| c) {
            let steps: Vec<Option<usize>> = c.nodes.windows(2).map(|w| r.direction(w[0] as usize, w[1] as usize)).collect();
            for (i, node) in c.nodes.iter().enumerate() {
                let back = i.checked_sub(1).map(|i| steps[i].map(|d| (d + 4) % DIRECTIONS));
                let on = steps.get(i).copied();
                let ways = back.map_or(ANY, room_beside) & on.map_or(ANY, room_beside);
                ends.push(End { node: *node, ways });
                if r.layers > 2 && (back == Some(None) || on == Some(None)) {
                    let others = r.column(*node as usize).filter(|k| !r.shut[k / r.side()] && *k != *node as usize);
                    ends.extend(others.map(|k| End { node: k as u32, ways: ANY }));
                }
            }
        }
        ends.retain(|e| !r.shut[e.node as usize / r.side()]);
        ends.sort_unstable_by_key(|e| e.node);
        ends.dedup_by(|b, a| {
            let same = a.node == b.node;
            if same {
                a.ways &= b.ways;
            }
            same
        });
        let pads = (0..pads).filter(|i| wanted(groups[*i])).flat_map(|i| self.inner[i].iter().map(move |node| (*node, self.ways[i])));
        ends.extend(pads.map(|(node, ways)| End { node, ways }));
        ends
    }
}

/// Pads that touch what was laid before.
fn joined(s: &Scene, pads: &[usize]) -> Vec<(usize, usize)> {
    let laid = (0..pads.len()).filter(|i| s.pads[pads[*i]].kind == Kind::Track);
    let touches = |i: usize, k: usize| {
        let (a, b) = (&s.pads[pads[i]], &s.pads[pads[k]]);
        i != k && (0..s.roles.len()).any(|l| a.on.has(l) && b.on.has(l)) && a.shape.distance(&b.shape) == 0.0
    };
    laid.flat_map(|i| (0..pads.len()).filter(move |k| touches(i, *k)).map(move |k| (i, k))).collect()
}

/// Directions at a right angle or more to a track that comes from `arm`.
fn away_from(at: Point, arm: Point) -> u8 {
    let (dx, dy) = (arm.0 - at.0, arm.1 - at.1);
    let along = |d: usize| {
        let (s, c) = nihilo_ir::sin_cos_deg(45.0 * d as f64);
        (dx * c + dy * s) / nihilo_geom::length((dx, dy))
    };
    (0..DIRECTIONS).filter(|d| along(*d) < 1e-6).fold(0, |ways, d| ways | 1 << d)
}

/// Directions at a right angle or more to an arm of copper. A via, which is no
/// direction, takes tracks from everywhere.
fn room_beside(arm: Option<usize>) -> u8 {
    let Some(arm) = arm else { return ANY };
    (0..DIRECTIONS).filter(|d| !matches!((d + DIRECTIONS - arm) % DIRECTIONS, 0 | 1 | 7)).fold(0, |ways, d| ways | 1 << d)
}

/// Steps between nodes, to be read as chains.
struct Web<'a> {
    steps: &'a [(u32, u32, bool)],
    /// Both ends of every step, ascending by node.
    ends: Vec<(u32, usize)>,
    alive: Vec<bool>,
}

impl<'a> Web<'a> {
    fn new(steps: &'a [(u32, u32, bool)]) -> Self {
        let mut ends: Vec<(u32, usize)> = steps.iter().enumerate().flat_map(|(i, s)| [(s.0, i), (s.1, i)]).collect();
        ends.sort_unstable();
        Web { steps, ends, alive: vec![true; steps.len()] }
    }

    /// Steps at a node.
    fn at(&self, node: u32) -> Vec<usize> {
        let first = self.ends.partition_point(|(n, _)| *n < node);
        let here = self.ends[first..].iter().take_while(|(n, _)| *n == node);
        here.map(|(_, i)| *i).filter(|i| self.alive[*i]).collect()
    }

    fn follow(&mut self, step: usize, from: u32) -> u32 {
        self.alive[step] = false;
        let s = &self.steps[step];
        if s.0 == from { s.1 } else { s.0 }
    }

    /// Takes away what hangs loose.
    fn prune(&mut self, held: impl Fn(u32) -> bool) {
        for i in 0..self.ends.len() {
            let mut node = self.ends[i].0;
            while !held(node)
                && let [only] = self.at(node)[..]
            {
                node = self.follow(only, node);
            }
        }
    }

    /// Chains between nodes that are held or where not just two steps meet.
    fn chains(mut self, held: impl Fn(u32) -> bool) -> Vec<Path> {
        self.prune(&held);
        let mut stops: Vec<u32> = self.ends.iter().map(|(n, _)| *n).collect();
        stops.dedup();
        stops.retain(|n| held(*n) || self.at(*n).len() != 2);
        let mut out = Vec::new();
        for start in &stops {
            for first in self.at(*start) {
                if !self.alive[first] {
                    continue;
                }
                let mut path = Path { nodes: vec![*start], wide: Vec::new() };
                let (mut node, mut step) = (*start, first);
                loop {
                    node = self.follow(step, node);
                    path.nodes.push(node);
                    path.wide.push(self.steps[step].2);
                    if stops.binary_search(&node).is_ok() {
                        break;
                    }
                    step = self.at(node)[0];
                }
                if node != *start {
                    out.push(path);
                }
            }
        }
        out
    }
}

/// Which of many things belong together.
pub struct Sets(Vec<usize>);

impl Sets {
    pub fn new(n: usize) -> Sets {
        Sets((0..n).collect())
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
    /// Numbers from 0 in the order of their first members, and how many.
    pub fn numbers(mut self) -> (Vec<usize>, usize) {
        let mut number = vec![usize::MAX; self.0.len()];
        let mut count = 0;
        let of = (0..self.0.len())
            .map(|i| {
                let root = self.root(i);
                if number[root] == usize::MAX {
                    number[root] = count;
                    count += 1;
                }
                number[root]
            })
            .collect();
        (of, count)
    }
}
