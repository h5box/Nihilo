//! Keeps the ground in one piece: finds out what the areas on both sides will
//! connect, joins what they leave apart, and stitches the two sides together.

use super::negotiate::Router;
use super::net::{Net, Sets};
use super::raster::{FREE, Raster, owner};
use super::scene::{CLEAR_OF_KEEPOUT, Scene};
use super::search::{End, Errand, HARD, Path};
use nihilo_geom::{Point, Shape};

/// Nothing is poured here.
const BARE: u32 = u32::MAX;
/// Way over the copper of one side to the nearest connection to the other.
const STITCH_MM: f64 = 6.0;
/// Smaller areas without any pad are not worth a via.
const WORTH_MM2: f64 = 1.5;
/// Vias are put on a coarse raster of their own where there is room.
const TIDY_MM: f64 = 0.5;
/// Around the ground pad of a part that gets warm: further vias, and how far away.
const HEAT_VIAS: usize = 3;
const HEAT_MM: f64 = 2.0;
/// Prices of joining two pieces: as much as it takes with free places only, and
/// for every place that somebody else uses.
const LIMIT: u32 = 8000;
const PRESSURE: u32 = 60;
/// The pressure under which the others then look for new places.
const PUSH: u32 = 200;

/// Nodes where no area may be although a track may: `true` for each.
pub fn bare(s: &Scene, r: &Raster) -> Vec<bool> {
    let mut bare = vec![false; 2 * r.side()];
    let rules = &s.board.rules;
    let mut close = |shape: &Shape, on: [bool; 2], by: f64| {
        for k in r.around(shape, by).filter(|k| shape.distance_to(r.point(*k)) < by) {
            (0..2).filter(|side| on[*side]).for_each(|side| bare[side * r.side() + k] = true);
        }
    };
    for k in s.closed.iter().filter(|k| k.pour) {
        close(&k.area, k.on, CLEAR_OF_KEEPOUT + rules.track_mm / 2.0);
    }
    for p in s.pads.iter().filter(|p| p.through && p.net == s.poured) {
        close(&p.shape, p.on, rules.clearance_mm + rules.track_mm / 2.0);
    }
    bare
}

/// The areas as they will be, in cells between four nodes each.
struct Areas {
    /// The piece that a cell belongs to.
    piece: Vec<u32>,
    /// Cells of each piece.
    size: Vec<usize>,
}

impl Areas {
    fn new(r: &Raster, bare: &[bool], who: u16) -> Areas {
        let open: Vec<bool> =
            r.tracks[0].iter().zip(bare).map(|(s, bare)| !bare && s.busy == 0 && (s.owner == FREE || s.owner == who)).collect();
        let nx = r.nx;
        let inner = |k: usize| k % r.side() % nx + 1 < nx && k % r.side() / nx + 1 < r.ny;
        let filled = |k: usize| inner(k) && open[k] && open[k + 1] && open[k + nx] && open[k + nx + 1];
        let mut a = Areas { piece: (0..2 * r.side()).map(|k| if filled(k) { FRESH } else { BARE }).collect(), size: Vec::new() };
        let mut left = Vec::new();
        for start in 0..a.piece.len() {
            if a.piece[start] != FRESH {
                continue;
            }
            let id = a.size.len() as u32;
            a.piece[start] = id;
            left.push(start);
            let mut size = 0;
            while let Some(k) = left.pop() {
                size += 1;
                for next in [k + 1, k - 1, k + nx, k - nx] {
                    if a.piece[next] == FRESH {
                        a.piece[next] = id;
                        left.push(next);
                    }
                }
            }
            a.size.push(size);
        }
        a
    }

    /// Pieces that touch a node.
    fn at(&self, r: &Raster, node: usize) -> impl Iterator<Item = usize> + use<> {
        let cells = [node, node - 1, node - r.nx, node - r.nx - 1].map(|k| self.piece[k]);
        cells.into_iter().filter(|p| *p != BARE).map(|p| p as usize)
    }
}

/// Filled, but not yet known to belong to a piece.
const FRESH: u32 = u32::MAX - 1;

impl Router<'_> {
    /// Joins pieces of the ground that contain pads. Tells whether anything had to
    /// be done for it.
    pub fn join_ground(&mut self, order: &[usize]) -> bool {
        let Some(n) = self.ground else { return false };
        let mut changed = false;
        for _ in 0..JOINS {
            self.lift(n);
            let hard = self.link(n, HARD);
            let soft = !hard && self.link(n, PRESSURE);
            self.lay(n);
            if soft {
                self.settle(order, PUSH);
            } else if !hard {
                break;
            }
            changed = true;
        }
        changed
    }

    /// Takes away the links that are not needed any more because others moved.
    pub fn prune_links(&mut self) {
        let Some(n) = self.ground else { return };
        self.lift(n);
        let split = |router: &Self| {
            let net = &router.nets[n];
            let areas = Areas::new(&router.raster, &router.bare, owner(Some(net.id)));
            let first = areas.size.len();
            let mut groups = router.ground_groups(net, &areas).0[first..first + net.pads.len()].to_vec();
            groups.sort_unstable();
            groups.dedup();
            groups.len()
        };
        let needed = if self.nets[n].links.is_empty() { 0 } else { split(self) };
        for i in (0..self.nets[n].links.len()).rev() {
            let link = self.nets[n].links.remove(i);
            if split(self) > needed {
                self.nets[n].links.insert(i, link);
            }
        }
        self.lay(n);
    }

    /// Finds a way from every loose group of ground pads to the largest one.
    fn link(&mut self, n: usize, pressure: u32) -> bool {
        let mut found = false;
        // Every way joins two groups; the others are looked at again after it.
        for _ in 0..self.nets[n].pads.len() {
            let net = &self.nets[n];
            let areas = Areas::new(&self.raster, &self.bare, owner(Some(net.id)));
            let (groups, main) = self.ground_groups(net, &areas);
            let pads = areas.size.len()..areas.size.len() + net.pads.len();
            let loose: Vec<usize> = groups[pads].iter().copied().filter(|g| *g != main).collect();
            let mut tried: Vec<usize> = Vec::new();
            let mut path = None;
            for g in loose {
                if path.is_none() && !tried.contains(&g) {
                    tried.push(g);
                    let from = self.ground_ends(net, &areas, &groups, g);
                    let to = self.ground_ends(net, &areas, &groups, main);
                    let vias = net.vias(&self.raster);
                    let e = Errand {
                        from: &from,
                        to: &to,
                        vias: &vias,
                        limit: LIMIT.saturating_mul(pressure.min(PRESSURE)),
                        ..net.errand(pressure)
                    };
                    path = self.search.quick(&self.raster, &self.calm, &self.prices, &e);
                }
            }
            let Some((path, _)) = path else { break };
            self.nets[n].links.push(path);
            found = true;
        }
        found
    }

    /// For every piece of the areas, every pad and every path the number of its
    /// group, and the group with the most pads.
    fn ground_groups(&self, net: &Net, areas: &Areas) -> (Vec<usize>, usize) {
        let r = &self.raster;
        let (pieces, pads) = (areas.size.len(), net.pads.len());
        let mut sets = Sets::new(pieces + pads + net.chains.len() + net.links.len());
        let mut nodes: Vec<(u32, usize)> = net.at.iter().map(|(node, pad)| (*node, pieces + *pad as usize)).collect();
        for (i, p) in net.chains.iter().chain(&net.links).enumerate() {
            nodes.extend(p.nodes.iter().map(|node| (*node, pieces + pads + i)));
        }
        nodes.sort_unstable();
        nodes.windows(2).filter(|w| w[0].0 == w[1].0).for_each(|w| sets.join(w[0].1, w[1].1));
        for (node, item) in nodes {
            // A pad with a hole keeps a gap all around.
            let through = item < pieces + pads && self.scene.pads[net.pads[item - pieces]].through;
            if !through {
                areas.at(r, node as usize).for_each(|p| sets.join(p, item));
            }
        }
        for (i, pad) in net.pads.iter().enumerate() {
            for end in self.spoke_ends(net, *pad) {
                areas.at(r, end).for_each(|p| sets.join(p, pieces + i));
            }
        }
        let (groups, count) = sets.numbers();
        let mut members = vec![0; count];
        groups[pieces..pieces + pads].iter().for_each(|g| members[*g] += 1);
        let main = (0..count).max_by_key(|g| (members[*g], std::cmp::Reverse(*g))).unwrap_or(0);
        (groups, main)
    }

    /// Nodes at the outer ends of the spokes that there is room for.
    fn spoke_ends(&self, net: &Net, pad: usize) -> Vec<usize> {
        let (r, rules, p) = (&self.raster, &self.scene.board.rules, &self.scene.pads[pad]);
        if !p.through {
            return Vec::new();
        }
        let who = owner(Some(net.id));
        let free = |side: usize, at: Point| {
            let s = r.nearest(at).map(|k| r.tracks[1][side * r.side() + k]);
            s.is_some_and(|s| s.busy == 0 && (s.owner == FREE || s.owner == who))
        };
        let mut ends = Vec::new();
        for side in 0..2 {
            let clear = |to: &Point| (0..=20).all(|i| free(side, along(p.at, *to, f64::from(i) / 20.0)));
            let star = |ends: [Point; 4]| ends.into_iter().filter(clear).collect::<Vec<_>>();
            let [straight, diagonal] = p.spokes(rules.clearance_mm, rules.track_mm).map(star);
            let star = if straight.len() < 2 && diagonal.len() > straight.len() { diagonal } else { straight };
            ends.extend(star.into_iter().filter_map(|to| r.nearest(to)).map(|k| side * r.side() + k));
        }
        ends
    }

    /// All nodes of a group, as beginnings or ends of a way.
    fn ground_ends(&self, net: &Net, areas: &Areas, groups: &[usize], g: usize) -> Vec<End> {
        let (r, pieces, pads) = (&self.raster, areas.size.len(), net.pads.len());
        let mut nodes: Vec<u32> = Vec::new();
        for (i, p) in net.chains.iter().chain(&net.links).enumerate().filter(|(i, _)| groups[pieces + pads + i] == g) {
            let _ = i;
            nodes.extend(&p.nodes);
        }
        (0..pads).filter(|i| groups[pieces + i] == g).for_each(|i| nodes.extend(&net.inner[i]));
        for (k, _) in areas.piece.iter().enumerate().filter(|(_, p)| **p != BARE && groups[**p as usize] == g) {
            nodes.extend([k as u32, k as u32 + 1, (k + r.nx) as u32, (k + r.nx) as u32 + 1]);
        }
        nodes.sort_unstable();
        nodes.dedup();
        nodes.into_iter().map(|node| End { node, ways: 0xff }).collect()
    }

    /// Adds vias between the areas of both sides, until it is nowhere far to one:
    /// return currents change sides next to their signals. To be called when all
    /// other copper is in its place.
    pub fn stitch(&mut self) {
        let Some(n) = self.ground else { return };
        self.lift(n);
        let net = &self.nets[n];
        let mut s = Stitcher::new(self, net);
        for pad in net.pads.iter().map(|p| &self.scene.pads[*p]).filter(|p| p.hot && !p.through) {
            s.spread_heat(&pad.shape);
        }
        s.fill(TIDY_MM, 0.0);
        s.fill(0.0, 1.5 * STITCH_MM);
        let new = s.new;
        let side = self.raster.side() as u32;
        self.nets[n].links.extend(new.into_iter().map(|k| Path { nodes: vec![k as u32, k as u32 + side], wide: vec![false] }));
        self.lay(n);
    }
}

fn along(a: Point, b: Point, t: f64) -> Point {
    (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
}

/// How often pieces are joined and the others moved out of the way for it.
const JOINS: usize = 8;

struct Stitcher<'a> {
    r: &'a Raster,
    who: u16,
    areas: Areas,
    /// Pieces that are connected with the pads of the net.
    live: Vec<bool>,
    /// Steps over the copper from each cell to the nearest connection.
    far: Vec<u32>,
    vias: Vec<u32>,
    new: Vec<usize>,
}

impl<'a> Stitcher<'a> {
    fn new(router: &'a Router, net: &Net) -> Stitcher<'a> {
        let r = &router.raster;
        let who = owner(Some(net.id));
        let areas = Areas::new(r, &router.bare, who);
        let (groups, main) = router.ground_groups(net, &areas);
        let live = groups[..areas.size.len()].iter().map(|g| *g == main).collect();
        let vias = net.vias(r);
        let mut s = Stitcher { r, who, live, far: vec![u32::MAX; areas.piece.len()], areas, vias, new: Vec::new() };
        let mut starts: Vec<usize> = s.vias.iter().flat_map(|k| [*k as usize, *k as usize + r.side()]).collect();
        starts.extend(net.pads.iter().flat_map(|pad| router.spoke_ends(net, *pad)));
        s.reach(&starts);
        s
    }

    /// Lets the distances know of new connections at these nodes.
    fn reach(&mut self, nodes: &[usize]) {
        let (r, piece, far) = (self.r, &self.areas.piece, &mut self.far);
        let mut wave: Vec<usize> = nodes.iter().flat_map(|k| [*k, k - 1, k - r.nx, k - r.nx - 1]).filter(|k| piece[*k] != BARE).collect();
        wave.iter().for_each(|k| far[*k] = 0);
        let mut steps = 0;
        while !wave.is_empty() {
            steps += 1;
            let mut next = Vec::new();
            for k in wave {
                for q in [k + 1, k - 1, k + r.nx, k - r.nx] {
                    if piece[q] != BARE && far[q] > steps {
                        far[q] = steps;
                        next.push(q);
                    }
                }
            }
            wave = next;
        }
    }

    /// Whether a via here is connected with the pads, by one side at least.
    fn lives(&self, k: usize) -> bool {
        [k, k + self.r.side()].iter().any(|node| self.live[self.areas.piece[*node] as usize])
    }

    /// Whether a via fits here with copper around it on both sides.
    fn fits(&self, k: usize) -> bool {
        let r = self.r;
        let v = r.vias[k];
        let around = |k: usize| [k, k - 1, k - r.nx, k - r.nx - 1].iter().all(|c| self.areas.piece[*c] != BARE);
        v.busy == 0
            && (v.owner == FREE || v.owner == self.who)
            && around(k)
            && around(k + r.side())
            && !self.vias.iter().any(|v| r.too_close(*v as usize, k))
    }

    fn add(&mut self, k: usize) {
        for node in [k, k + self.r.side()] {
            self.live[self.areas.piece[node] as usize] = true;
        }
        self.vias.push(k as u32);
        self.new.push(k);
        self.reach(&[k, k + self.r.side()]);
    }

    /// Puts a via where the way to the next one is longest, again and again.
    /// `raster`: only at multiples of this; `at_least`: beyond the usual distance.
    fn fill(&mut self, raster: f64, at_least: f64) {
        let r = self.r;
        let every = ((raster / r.pitch).round() as usize).max(1);
        let worth = (WORTH_MM2 / r.pitch.powi(2)) as usize;
        let limit = (STITCH_MM.max(at_least) / r.pitch) as u32;
        let rows = (1..r.ny - 1).step_by(every).flat_map(|j| (1..r.nx - 1).step_by(every).map(move |i| j * r.nx + i));
        let mut sites: Vec<usize> = rows.filter(|k| self.fits(*k)).collect();
        loop {
            let score = |k: usize| {
                let side = |k: usize| match self.far[k] {
                    u32::MAX if self.areas.size[self.areas.piece[k] as usize] < worth => 0,
                    far => far.min(10 * limit),
                };
                side(k).max(side(k + r.side()))
            };
            sites.retain(|k| score(*k) > limit && self.fits(*k));
            let live = sites.iter().copied().filter(|k| self.lives(*k));
            let Some(best) = live.max_by_key(|k| (score(*k), std::cmp::Reverse(*k))) else { return };
            self.add(best);
        }
    }

    /// Puts vias right beside a pad.
    fn spread_heat(&mut self, pad: &Shape) {
        for _ in 0..HEAT_VIAS {
            let r = self.r;
            let gap = |k: &usize| (pad.distance_to(r.point(*k)) / r.pitch).round() as u32;
            let sites = r.around(pad, HEAT_MM).filter(|k| self.fits(*k) && self.lives(*k));
            let Some(best) = sites.min_by_key(|k| (gap(k), *k)) else { return };
            self.add(best);
        }
    }
}
