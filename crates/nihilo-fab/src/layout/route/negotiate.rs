//! All nets find their way at once and pay for places that others want too, a
//! little more every round, until nobody shares one. What stays in conflict in
//! the end gives way.

use super::raster::{Raster, owner};
use super::scene::Scene;
use super::search::{DIRECTIONS, Errand, HARD, Path, Prices, Search, Source};
use nihilo_ir::{NetId, NetKind};

/// Rounds of negotiation, and of polishing afterwards.
const ROUNDS: usize = 40;
const POLISH: usize = 3;
/// Supply tracks may be thin this close to a pad.
pub const NECK_MM: f64 = 1.0;
/// Price of a via from a ground pad to the other side; it is wanted anyway.
const GROUND_VIA: u32 = 20;

/// One net and its copper on the raster.
#[derive(Clone, Default)]
pub struct Net {
    pub id: NetId,
    pub supply: bool,
    /// Every pad on its own gets a way to the ground on the other side.
    pub plane: bool,
    /// Pads of the scene, and the nodes at which a track may end in them.
    pub pads: Vec<usize>,
    inner: Vec<Vec<u32>>,
    near: Vec<u32>,
    pub ways: Vec<Way>,
    /// Pairs of pads with no way between them.
    pub missing: Vec<(usize, usize)>,
    /// Nodes that the copper keeps others away from.
    zone: Zone,
}

/// A path that connects one pad to what was there before.
#[derive(Clone, Debug)]
pub struct Way {
    pub pad: usize,
    pub path: Path,
}

pub struct Router<'a> {
    pub scene: &'a Scene<'a>,
    pub raster: Raster,
    pub nets: Vec<Net>,
    pub prices: Prices,
    /// What a node costs beyond its length: marks of earlier conflicts.
    extra: Vec<u16>,
    calm: Vec<u16>,
    search: Search,
    stamps: Stamps,
}

impl<'a> Router<'a> {
    pub fn new(scene: &'a Scene<'a>, prices: Prices) -> Router<'a> {
        let raster = Raster::new(scene);
        let n = 2 * raster.side();
        let mut nets = Vec::new();
        for id in 0..scene.kinds.len() {
            let pads: Vec<usize> = (0..scene.pads.len()).filter(|p| scene.pads[*p].net == Some(id)).collect();
            if pads.len() > 1 {
                nets.push(Net::new(scene, &raster, id, pads));
            }
        }
        let (search, stamps) = (Search::new(&raster), Stamps::new(scene, &raster));
        Router { scene, raster, nets, prices, extra: vec![0; n], calm: vec![0; n], search, stamps }
    }

    /// Routes everything. `order` lists the nets, by their number in `nets`.
    pub fn run(&mut self, order: &[usize]) {
        let mut pressure = 6;
        for round in 0..ROUNDS {
            let mut quiet = true;
            for &n in order {
                if round == 0 || self.in_conflict(n, true) {
                    quiet &= round == 0;
                    self.lift(n);
                    self.lay(n, pressure, false);
                    self.drop(n);
                }
            }
            if quiet && round > 0 {
                break;
            }
            pressure = (pressure * 3 / 2).min(4000);
        }
        let losers: Vec<usize> = order.iter().copied().filter(|n| self.in_conflict(*n, false)).collect();
        for &n in &losers {
            self.lift(n);
        }
        for &n in &losers {
            self.lay(n, HARD, true);
            self.drop(n);
        }
        for _ in 0..POLISH {
            let mut changed = false;
            for &n in order {
                changed |= self.polish(n);
            }
            if !changed {
                break;
            }
        }
    }

    /// Tries again for one net, now that everybody else has found a place.
    fn polish(&mut self, n: usize) -> bool {
        self.lift(n);
        let before = (std::mem::take(&mut self.nets[n].ways), std::mem::take(&mut self.nets[n].missing));
        let old = (before.1.len(), self.price(n, &before.0));
        self.lay(n, HARD, true);
        let new = (self.nets[n].missing.len(), self.price(n, &self.nets[n].ways));
        let better = new < old;
        if !better {
            (self.nets[n].ways, self.nets[n].missing) = before;
        }
        self.drop(n);
        better
    }

    /// Whether somebody else is too close. `learn`: remember these places as
    /// expensive.
    fn in_conflict(&mut self, n: usize, learn: bool) -> bool {
        let (r, side) = (&self.raster, self.raster.side());
        let mut shared = Vec::new();
        for w in &self.nets[n].ways {
            for (step, wide) in w.path.nodes.windows(2).zip(&w.path.wide) {
                let (a, b) = (step[0] as usize, step[1] as usize);
                if a % side == b % side {
                    if r.vias[a % side].busy > 1 {
                        shared.extend([a, b]);
                    }
                    continue;
                }
                let spots = &r.tracks[usize::from(*wide)];
                if spots[a].busy > 1 || spots[b].busy > 1 || diagonal(a, b, r.nx).is_some_and(|c| spots[c].cell_busy > 1) {
                    shared.push(b);
                }
            }
        }
        if learn {
            for node in &shared {
                self.extra[*node] = (self.extra[*node] + 3).min(2000);
            }
        }
        !shared.is_empty()
    }

    /// Finds ways for one net from nothing.
    fn lay(&mut self, n: usize, pressure: u32, calm: bool) {
        (self.nets[n].ways, self.nets[n].missing) =
            if self.nets[n].plane { self.to_plane(n, pressure, calm) } else { self.together(n, pressure, calm) };
    }

    /// Connects all pads of a net with each other.
    fn together(&mut self, n: usize, pressure: u32, calm: bool) -> (Vec<Way>, Vec<(usize, usize)>) {
        let net = &self.nets[n];
        let extra = if calm { &self.calm } else { &self.extra };
        let (mut ways, mut missing) = (Vec::new(), Vec::new());
        let mut left: Vec<usize> = (0..net.pads.len()).collect();
        let mut first = None;
        while !left.is_empty() {
            // Whatever the tree does not reach begins another one.
            let root = left.remove(left.iter().position(|i| !net.inner[*i].is_empty()).unwrap_or(0));
            missing.extend(first.map(|f| (f, root)));
            first.get_or_insert(root);
            let mut tree = Tree::default();
            tree.pad(&net.inner[root]);
            let mut near: Vec<(f64, usize)> = left.iter().map(|i| (self.apart(net, root, *i), *i)).collect();
            left.clear();
            while let Some(k) = (0..near.len()).min_by(|a, b| near[*a].0.total_cmp(&near[*b].0)) {
                let (_, i) = near.swap_remove(k);
                if net.inner[i].iter().any(|node| tree.nodes.iter().any(|s| s.node == *node)) {
                    tree.pad(&net.inner[i]);
                    continue;
                }
                let to: Vec<(u32, u32)> = net.inner[i].iter().map(|node| (*node, 0)).collect();
                let e = Errand { from: &tree.nodes, to: &to, to_plane: None, vias: &tree.vias, ..net.errand(pressure) };
                let found = if to.is_empty() { None } else { self.search.run(&self.raster, extra, &self.prices, &e) };
                let Some(path) = found else {
                    left.push(i);
                    continue;
                };
                for (d, j) in &mut near {
                    let to = self.scene.pads[net.pads[*j]].at;
                    let along = path.nodes.iter().step_by(4).map(|node| self.raster.point(*node as usize));
                    let closest = along.map(|p| (p.0 - to.0).hypot(p.1 - to.1)).fold(self.apart(net, i, *j), f64::min);
                    *d = d.min(closest);
                }
                tree.path(&path, &self.raster);
                tree.pad(&net.inner[i]);
                ways.push(Way { pad: i, path });
            }
        }
        (ways, missing)
    }

    /// Gives every surface pad a way to a via, or to something that has one.
    fn to_plane(&mut self, n: usize, pressure: u32, calm: bool) -> (Vec<Way>, Vec<(usize, usize)>) {
        let net = &self.nets[n];
        let extra = if calm { &self.calm } else { &self.extra };
        let side = self.raster.side() as u32;
        let (mut ways, mut missing) = (Vec::new(), Vec::new());
        let through = |i: &usize| self.scene.pads[net.pads[*i]].through;
        let mut done: Vec<(u32, u32)> = Vec::new();
        let mut vias: Vec<u32> = Vec::new();
        for i in (0..net.pads.len()).filter(through) {
            done.extend(net.inner[i].iter().map(|node| (*node, 0)));
        }
        for i in (0..net.pads.len()).filter(|i| !through(i)) {
            let from: Vec<Source> = net.inner[i].iter().map(|node| Source { node: *node, ways: 0xff, price: 0 }).collect();
            let limit = 3000 + 40 * pressure.min(100);
            let e = Errand { from: &from, to: &done, to_plane: Some(GROUND_VIA), vias: &vias, limit, ..net.errand(pressure) };
            let Some(path) = self.search.run(&self.raster, extra, &self.prices, &e) else {
                missing.push((i, i));
                continue;
            };
            if let [.., a, b] = path.nodes[..]
                && a % side == b % side
            {
                vias.push(b);
                done.extend([(a, 0), (b, 0)]);
            }
            ways.push(Way { pad: i, path });
        }
        (ways, missing)
    }

    fn apart(&self, net: &Net, i: usize, j: usize) -> f64 {
        let (a, b) = (&self.scene.pads[net.pads[i]], &self.scene.pads[net.pads[j]]);
        a.shape.distance(&b.shape)
    }

    /// Price of ways without what is paid for conflicts.
    fn price(&self, n: usize, ways: &[Way]) -> u32 {
        let r = &self.raster;
        let (side, nx) = (r.side(), r.nx);
        let net = &self.nets[n];
        let mut sum = 0;
        for w in ways {
            let mut came = None;
            for (step, wide) in w.path.nodes.windows(2).zip(&w.path.wide) {
                let (a, b) = (step[0] as usize, step[1] as usize);
                let Some(d) = direction(a, b, nx) else {
                    sum += self.prices.via;
                    came = None;
                    continue;
                };
                let plain = self.prices.step[a / side][d & 1];
                sum += plain;
                if net.supply && !wide && net.near.binary_search(&(b as u32)).is_err() {
                    sum += plain * self.prices.thin;
                }
                sum += came.map_or(0, |c: usize| match (d + DIRECTIONS - c) % DIRECTIONS {
                    0 => 0,
                    1 | 7 => self.prices.bend[0],
                    _ => self.prices.bend[1],
                });
                came = Some(d);
            }
        }
        sum
    }

    /// Takes the copper of a net off the board.
    fn lift(&mut self, n: usize) {
        let zone = std::mem::take(&mut self.nets[n].zone);
        zone.count(&mut self.raster, u16::MAX);
    }

    /// Puts it on.
    fn drop(&mut self, n: usize) {
        let zone = self.stamps.zone(&self.raster, &self.nets[n].ways);
        zone.count(&mut self.raster, 1);
        self.nets[n].zone = zone;
    }

    pub fn effort(&self) -> u64 {
        self.search.effort
    }
}

impl Net {
    fn new(s: &Scene, r: &Raster, id: NetId, pads: Vec<usize>) -> Net {
        let supply = s.kinds[id] != NetKind::Signal;
        let mut near = Vec::new();
        let mut inner = Vec::new();
        for &p in &pads {
            let pad = &s.pads[p];
            let core = pad.core(r.half[0] - 0.01);
            let layers = || (0..2).filter(|l| pad.on[*l]).map(|l| l * r.side());
            let nodes = |shape: &nihilo_geom::Shape, by: f64| -> Vec<u32> {
                let close = r.around(shape, by).filter(|k| shape.distance_to(r.point(*k)) <= by);
                let close: Vec<usize> = close.collect();
                layers().flat_map(|l| close.iter().map(move |k| (l + k) as u32)).collect()
            };
            let mut own = nodes(&core, 0.0);
            own.retain(|node| r.may_pass(*node as usize, owner(Some(id))));
            inner.push(own);
            if supply {
                near.extend(nodes(&pad.shape, NECK_MM));
            }
        }
        near.sort_unstable();
        near.dedup();
        Net { id, supply, plane: s.poured == Some(id), pads, inner, near, ..Net::default() }
    }

    fn errand(&self, pressure: u32) -> Errand<'_> {
        Errand {
            owner: owner(Some(self.id)),
            supply: self.supply,
            from: &[],
            to: &[],
            to_plane: None,
            near_pads: &self.near,
            vias: &[],
            pressure,
            limit: u32::MAX / 2,
        }
    }
}

/// What is connected already, as beginnings for the next way.
#[derive(Default)]
struct Tree {
    nodes: Vec<Source>,
    vias: Vec<u32>,
}

impl Tree {
    fn pad(&mut self, inner: &[u32]) {
        self.nodes.extend(inner.iter().map(|node| Source { node: *node, ways: 0xff, price: 0 }));
    }

    /// A branch leaves a track at a right angle or more.
    fn path(&mut self, p: &Path, r: &Raster) {
        let steps: Vec<Option<usize>> = p.nodes.windows(2).map(|w| direction(w[0] as usize, w[1] as usize, r.nx)).collect();
        for (i, node) in p.nodes.iter().enumerate() {
            let before = if i > 0 { Some(steps[i - 1]) } else { None };
            let after = steps.get(i).copied();
            let mut ways = 0xffu8;
            for arm in [before.map(|d| d.map(|d| (d + 4) % 8)), after] {
                match arm {
                    Some(Some(d)) => (0..DIRECTIONS).filter(|w| matches!((w + 8 - d) % 8, 0 | 1 | 7)).for_each(|w| ways &= !(1 << w)),
                    Some(None) => ways = 0xff,
                    None => {}
                }
            }
            if before == Some(None) || after == Some(None) {
                ways = 0xff;
                self.vias.push(*node);
            }
            self.nodes.push(Source { node: *node, ways, price: 0 });
        }
    }
}

/// Direction of a step, `None` for a change of side.
pub fn direction(a: usize, b: usize, nx: usize) -> Option<usize> {
    let nx = nx as isize;
    [1, nx + 1, nx, nx - 1, -1, -nx - 1, -nx, 1 - nx].iter().position(|s| *s == b as isize - a as isize)
}

/// The cell that a diagonal step crosses.
fn diagonal(a: usize, b: usize, nx: usize) -> Option<usize> {
    match b as isize - a as isize {
        s if s == nx as isize + 1 => Some(a),
        s if s == nx as isize - 1 => Some(a - 1),
        s if s == -(nx as isize) - 1 => Some(b),
        s if s == 1 - nx as isize => Some(b - 1),
        _ => None,
    }
}

/// Places from which a net keeps others away: for thin tracks, for wide ones,
/// each nodes and cells, and for vias.
#[derive(Clone, Default)]
struct Zone {
    nodes: [Vec<u32>; 2],
    cells: [Vec<u32>; 2],
    vias: Vec<u32>,
}

impl Zone {
    /// `by` is added with wrap-around: `u16::MAX` takes one away.
    fn count(&self, r: &mut Raster, by: u16) {
        for class in 0..2 {
            for k in &self.nodes[class] {
                let b = &mut r.tracks[class][*k as usize].busy;
                *b = b.wrapping_add(by);
            }
            for k in &self.cells[class] {
                let b = &mut r.tracks[class][*k as usize].cell_busy;
                *b = b.wrapping_add(by);
            }
        }
        for k in &self.vias {
            let b = &mut r.vias[*k as usize].busy;
            *b = b.wrapping_add(by);
        }
    }
}

/// Discs of nodes and cells that a piece of copper keeps others away from.
struct Stamps {
    /// By what lies there (thin, wide, via) and what comes (thin, wide, via).
    discs: [[Disc; 3]; 3],
    /// The last zone that a node or cell was counted in.
    seen: [Vec<u32>; 5],
    round: u32,
}

/// Rows of a disc: `(dy, from dx, to dx)`.
type Rows = Vec<(isize, isize, isize)>;

#[derive(Default)]
struct Disc {
    /// Around a node: nodes and cells.
    node: [Rows; 2],
    /// Around the middle of a cell: nodes and cells.
    cell: [Rows; 2],
}

impl Disc {
    fn new(radius: f64) -> Disc {
        // `at` is where the target lies between the lines, seen from the source.
        let rows = |at: f64| -> Rows {
            let reach = radius.ceil() as isize + 1;
            let hit = |dx: isize, dy: isize| (dx as f64 + at).hypot(dy as f64 + at) < radius - 1e-5;
            let row = |dy: isize| {
                let first = (-reach..=reach).find(|dx| hit(*dx, dy))?;
                let last = (-reach..=reach).rev().find(|dx| hit(*dx, dy))?;
                Some((dy, first, last))
            };
            (-reach..=reach).filter_map(row).collect()
        };
        Disc { node: [rows(0.0), rows(0.5)], cell: [rows(-0.5), rows(0.0)] }
    }
}

impl Stamps {
    fn new(s: &Scene, r: &Raster) -> Stamps {
        let clearance = s.board.rules.clearance_mm;
        let discs = std::array::from_fn(|there| {
            std::array::from_fn(|comes| {
                let mut apart = r.half[there] + clearance + r.half[comes];
                if there == 2 && comes == 2 {
                    apart = apart.max(r.via_apart);
                }
                Disc::new(apart / r.pitch)
            })
        });
        let n = r.side();
        Stamps { discs, seen: [vec![0; 2 * n], vec![0; 2 * n], vec![0; 2 * n], vec![0; 2 * n], vec![0; n]], round: 0 }
    }

    fn zone(&mut self, r: &Raster, ways: &[Way]) -> Zone {
        self.round += 1;
        let mut z = Zone::default();
        for w in ways {
            let side = r.side();
            for (step, wide) in w.path.nodes.windows(2).zip(&w.path.wide) {
                let (a, b) = (step[0] as usize, step[1] as usize);
                if a % side == b % side {
                    self.put(r, &mut z, a, 2, false);
                    self.put(r, &mut z, b, 2, false);
                    continue;
                }
                let what = usize::from(*wide);
                self.put(r, &mut z, a, what, false);
                self.put(r, &mut z, b, what, false);
                if let Some(c) = diagonal(a, b, r.nx) {
                    self.put(r, &mut z, c, what, true);
                }
            }
        }
        z
    }

    /// Adds what lies around one node or around the middle of a cell.
    fn put(&mut self, r: &Raster, z: &mut Zone, at: usize, what: usize, middle: bool) {
        let (side, nx, ny) = (r.side(), r.nx as isize, r.ny as isize);
        let (layer, k) = (at / side, at % side);
        let (x, y) = ((k % r.nx) as isize, (k / r.nx) as isize);
        for comes in 0..3 {
            let disc = &self.discs[what][comes];
            let rows = if middle { &disc.cell } else { &disc.node };
            for (kind, rows) in rows.iter().enumerate().filter(|(kind, _)| comes < 2 || *kind == 0) {
                let (seen, list, offset) = match (comes, kind) {
                    (2, _) => (&mut self.seen[4], &mut z.vias, 0),
                    (c, 0) => (&mut self.seen[2 * c], &mut z.nodes[c], layer * side),
                    (c, _) => (&mut self.seen[2 * c + 1], &mut z.cells[c], layer * side),
                };
                for (dy, from, to) in rows {
                    let row = y + dy;
                    if row < 0 || row >= ny {
                        continue;
                    }
                    for column in (x + from).max(0)..=(x + to).min(nx - 1) {
                        let i = offset + (row * nx + column) as usize;
                        if seen[i] != self.round {
                            seen[i] = self.round;
                            list.push(i as u32);
                        }
                    }
                }
            }
        }
    }
}
