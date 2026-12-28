//! Keeps the ground in one piece: finds out what the areas of all layers will
//! connect, joins what they leave apart, and stitches the layers together.

use super::negotiate::{PUSH, Router};
use super::net::{Net, Sets};
use super::raster::{FREE, Raster, owner};
use super::scene::{CLEAR_OF_KEEPOUT, Kind, Scene, Sheets, VIA_TO_OWN_PAD};
use super::search::{End, Errand, HARD, Path};
use nihilo_geom::{Point, Shape};
use nihilo_ir::NetId;
use nihilo_ir::math::Exact as _;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Nothing is poured here.
const BARE: u32 = u32::MAX;
/// Filled, but not yet known to belong to a piece.
const FRESH: u32 = u32::MAX - 1;
/// Way over the copper of one side to the nearest connection to the other.
const STITCH_MM: f64 = 6.0;
/// Smaller areas without any pad are not worth a via.
const WORTH_MM2: f64 = 1.5;
/// Vias are put on a coarse raster of their own where there is room.
const TIDY_MM: f64 = 0.5;
/// Around the ground pad of a part that gets warm: further vias, and how far away.
const HEAT_VIAS: usize = 3;
const HEAT_MM: f64 = 2.0;
/// How far vias that carry the current of an area may be from where they are needed.
const BUNDLE_MM: f64 = 6.0;
/// Prices of joining two pieces: as much as it takes with free places only, and
/// for every place that somebody else uses.
const LIMIT: u32 = 8000;
const PRESSURE: u32 = 60;
/// How often the others are asked to move for it.
const JOINS: usize = 8;

/// Nodes where no area may be although a track may: `true` for each.
pub fn bare(s: &Scene, r: &Raster) -> Vec<bool> {
    let mut bare: Vec<bool> = (0..r.nodes()).map(|k| !s.is_poured(k / r.side())).collect();
    let rules = &s.board.rules;
    let mut close = |shape: &Shape, on: Sheets, by: f64| {
        for k in r.around(shape, by).filter(|k| shape.distance_to(r.point(*k)) < by) {
            (0..r.layers).filter(|layer| on.has(*layer)).for_each(|layer| bare[layer * r.side() + k] = true);
        }
    };
    for k in s.closed.iter().filter(|k| k.pour) {
        close(&k.area, k.on, CLEAR_OF_KEEPOUT + rules.track_mm / 2.0);
    }
    for (net, (layer, area)) in
        s.rooms.iter().filter(|room| s.poured != Some(room.net)).flat_map(|room| room.areas.iter().map(|a| (&room.net, a)))
    {
        let gap = s.apart.between(Some(*net), s.poured, layer.index());
        close(area, Sheets::one(*layer), gap + rules.track_mm / 2.0);
    }
    if let Some(net) = s.poured {
        spare(s, r, net, &mut bare);
    }
    bare
}

/// Marks the gaps around pads of a net that only spokes cross.
fn spare(s: &Scene, r: &Raster, net: NetId, bare: &mut [bool]) {
    let by = s.board.rules.clearance_mm + s.board.rules.track_mm / 2.0;
    for p in s.pads.iter().filter(|p| s.has_spokes(p) && p.net == Some(net)) {
        for k in r.around(&p.shape, by).filter(|k| p.shape.distance_to(r.point(*k)) < by) {
            r.column(k).for_each(|k| bare[k] = true);
        }
    }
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
        let open: Vec<bool> = r.tracks[Raster::class(r.level(who), false)]
            .iter()
            .zip(bare)
            .map(|(s, bare)| !bare && s.busy == 0 && (s.owner == FREE || s.owner == who))
            .collect();
        let nx = r.nx;
        let inner = |k: usize| k % r.side() % nx + 1 < nx && k % r.side() / nx + 1 < r.ny;
        let filled = |k: usize| inner(k) && open[k] && open[k + 1] && open[k + nx] && open[k + nx + 1];
        let mut a = Areas { piece: (0..r.nodes()).map(|k| if filled(k) { FRESH } else { BARE }).collect(), size: Vec::new() };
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

/// What of a poured net is connected: a number for every piece of its areas,
/// every pad, every chain and link, and the group with the most pads.
struct Groups {
    of_pieces: Vec<usize>,
    of_pads: Vec<usize>,
    of_paths: Vec<usize>,
    main: usize,
}

impl Router<'_> {
    /// Joins pieces of the ground that contain pads. Tells whether anything had to
    /// be done for it.
    pub fn join_ground(&mut self, order: &[usize]) -> bool {
        let Some(n) = self.ground else { return false };
        let mut changed = false;
        for left in (0..=JOINS).rev() {
            self.lift(n);
            let hard = self.link(n, HARD);
            let soft = !hard && left > 0 && self.search.effort < self.patience && self.link(n, PRESSURE);
            self.lay(n);
            if soft {
                // It can cost links as well, so this is never the last thing to do.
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
        let areas = self.areas(n);
        let groups = |router: &Self| {
            let mut pads = router.ground_groups(&router.nets[n], &areas).of_pads;
            pads.sort_unstable();
            pads.dedup();
            pads.len()
        };
        let fewest = groups(self);
        for i in (0..self.nets[n].links.len()).rev() {
            let link = self.nets[n].links.remove(i);
            if groups(self) > fewest {
                self.nets[n].links.insert(i, link);
            }
        }
        self.lay(n);
    }

    /// The areas of a net that is not on the board at the moment.
    fn areas(&self, n: usize) -> Areas {
        Areas::new(&self.raster, &self.bare, owner(Some(self.nets[n].id)))
    }

    /// Finds a way from every loose group of ground pads to the largest one.
    pub fn link(&mut self, n: usize, pressure: u32) -> bool {
        let areas = self.areas(n);
        let mut found = false;
        // Every way joins two groups; the others are looked at again after it.
        while let Some(path) = self.next_link(n, &areas, pressure) {
            self.note(&path);
            self.nets[n].links.push(path);
            found = true;
        }
        found
    }

    fn next_link(&mut self, n: usize, areas: &Areas, pressure: u32) -> Option<Path> {
        let net = &self.nets[n];
        let groups = self.ground_groups(net, areas);
        let mut loose: Vec<usize> = groups.of_pads.iter().copied().filter(|g| *g != groups.main).collect();
        loose.sort_unstable();
        loose.dedup();
        if loose.is_empty() {
            return None;
        }
        let (to, vias) = (self.ground_ends(net, areas, &groups, groups.main), net.vias(&self.raster));
        let limit = LIMIT * pressure.min(PRESSURE);
        for g in loose {
            let from = self.ground_ends(net, areas, &groups, g);
            let e = Errand { from: &from, to: &to, vias: &vias, limit, ..net.errand(pressure) };
            let extra = if pressure < HARD { &self.marks } else { &self.calm };
            if let Some((path, _)) = self.search.quick(&self.raster, extra, &self.prices, &e) {
                return Some(path);
            }
        }
        None
    }

    /// Groups of pads of a net that is not on the board at the moment, beside the largest.
    pub fn loose_groups(&self, n: usize) -> usize {
        let mut groups = self.ground_groups(&self.nets[n], &self.areas(n)).of_pads;
        groups.sort_unstable();
        groups.dedup();
        groups.len().saturating_sub(1)
    }

    fn ground_groups(&self, net: &Net, areas: &Areas) -> Groups {
        let r = &self.raster;
        let (pieces, pads) = (areas.size.len(), net.pads.len());
        let mut sets = Sets::new(pieces + pads + net.chains.len() + net.links.len());
        let mut nodes: Vec<(u32, usize)> = net.at.iter().map(|(node, pad)| (*node, pieces + *pad as usize)).collect();
        for (i, p) in net.paths().enumerate() {
            nodes.extend(p.nodes.iter().map(|node| (*node, pieces + pads + i)));
            let holes = p.nodes.windows(2).filter(|w| r.direction(w[0] as usize, w[1] as usize).is_none());
            nodes.extend(holes.flat_map(|w| r.column(w[0] as usize)).map(|node| (node as u32, pieces + pads + i)));
        }
        nodes.sort_unstable();
        nodes.windows(2).filter(|w| w[0].0 == w[1].0).for_each(|w| sets.join(w[0].1, w[1].1));
        for (node, item) in nodes {
            // A pad with a hole keeps a gap all around.
            let through = item < pieces + pads && self.scene.has_spokes(&self.scene.pads[net.pads[item - pieces]]);
            if !through {
                areas.at(r, node as usize).for_each(|p| sets.join(p, item));
            }
        }
        for (i, pad) in net.pads.iter().enumerate() {
            for end in self.spoke_ends(net, *pad) {
                areas.at(r, end).for_each(|p| sets.join(p, pieces + i));
            }
        }
        let (mut of_pieces, count) = sets.numbers();
        let of_paths = of_pieces.split_off(pieces + pads);
        let of_pads = of_pieces.split_off(pieces);
        let mut members = vec![0; count];
        of_pads.iter().for_each(|g| members[*g] += 1);
        let main = (0..count).max_by_key(|g| (members[*g], Reverse(*g))).unwrap_or(0);
        Groups { of_pieces, of_pads, of_paths, main }
    }

    /// Nodes at the outer ends of the spokes that there is room for.
    fn spoke_ends(&self, net: &Net, pad: usize) -> Vec<usize> {
        let (r, rules, p) = (&self.raster, &self.scene.board.rules, &self.scene.pads[pad]);
        if !self.scene.has_spokes(p) {
            return Vec::new();
        }
        let who = owner(Some(net.id));
        let free = |side: usize, at: Point| {
            let s = r.nearest(at).map(|k| r.tracks[Raster::class(r.level(who), true)][side * r.side() + k]);
            s.is_some_and(|s| s.busy == 0 && (s.owner == FREE || s.owner == who))
        };
        let mut ends = Vec::new();
        for side in (0..r.layers).filter(|layer| self.scene.is_poured(*layer)) {
            let clear = |to: &Point| (0..=20).all(|i| free(side, along(p.at, *to, f64::from(i) / 20.0)));
            let star = |ends: [Point; 4]| ends.into_iter().filter(clear).collect::<Vec<_>>();
            let [straight, diagonal] = p.spokes(rules.clearance_mm, rules.track_mm).map(star);
            let star = if straight.len() < 2 && diagonal.len() > straight.len() { diagonal } else { straight };
            ends.extend(star.into_iter().filter_map(|to| r.nearest(to)).map(|k| side * r.side() + k));
        }
        ends
    }

    /// All nodes of a group, as beginnings or ends of a way.
    fn ground_ends(&self, net: &Net, areas: &Areas, groups: &Groups, g: usize) -> Vec<End> {
        let r = &self.raster;
        let mut nodes: Vec<u32> = Vec::new();
        let paths = net.paths().zip(&groups.of_paths);
        paths.filter(|(_, group)| **group == g).for_each(|(p, _)| nodes.extend(&p.nodes));
        net.inner.iter().zip(&groups.of_pads).filter(|(_, group)| **group == g).for_each(|(inner, _)| nodes.extend(inner));
        for (k, _) in areas.piece.iter().enumerate().filter(|(_, p)| **p != BARE && groups.of_pieces[**p as usize] == g) {
            nodes.extend([k as u32, k as u32 + 1, (k + r.nx) as u32, (k + r.nx) as u32 + 1]);
        }
        nodes.sort_unstable();
        nodes.dedup();
        nodes.retain(|node| !r.shut[*node as usize / r.side()]);
        nodes.into_iter().map(|node| End { node, ways: 0xff }).collect()
    }

    /// Adds vias between the areas of both sides, until it is nowhere far to one:
    /// return currents change sides next to their signals. To be called when all
    /// other copper is in its place.
    pub fn stitch(&mut self) {
        let Some(n) = self.ground else { return };
        self.lift(n);
        let layers = (0..self.raster.layers).filter(|layer| self.scene.is_poured(*layer)).collect();
        let mut s = Stitcher::new(self, n, &self.bare, layers);
        // None of these may cut into the room for another area.
        let by = |net: NetId| self.scene.via_reach() + self.scene.apart.at_via(Some(net), self.scene.poured);
        let side = self.raster.side();
        let others = self.scene.rooms.iter().filter(|room| self.scene.poured != Some(room.net));
        let rooms = others.flat_map(|room| room.nodes(&self.raster, by(room.net)));
        rooms.for_each(|k| s.taken[k as usize % side] = true);
        for pad in self.nets[n].pads.iter().map(|p| &self.scene.pads[*p]).filter(|p| p.hot && p.kind == Kind::Surface) {
            s.spread_heat(&pad.shape);
        }
        s.fill(TIDY_MM, 0.0);
        s.fill(0.0, 1.5 * STITCH_MM);
        let new = s.new;
        self.pierce(n, new);
        self.lay(n);
    }

    /// Joins the areas of nets that carry much on both sides, with as many vias as the current
    /// needs wherever it changes the side.
    pub fn bundle(&mut self) {
        for room in &self.scene.rooms {
            let Some(n) = self.nets.iter().position(|net| net.id == room.net) else { continue };
            self.lift(n);
            let mut bare = vec![true; self.raster.nodes()];
            room.nodes(&self.raster, 0.0).iter().for_each(|k| bare[*k as usize] = false);
            spare(self.scene, &self.raster, room.net, &mut bare);
            let mut s = Stitcher::new(self, n, &bare, vec![0, self.raster.layers - 1]);
            let apart = self.scene.vias_apart();
            room.changes.iter().for_each(|place| s.bundle(place, room.vias, apart));
            let new = s.new;
            self.pierce(n, new);
            self.lay(n);
        }
    }

    /// Adds vias at these nodes of the first layer.
    fn pierce(&mut self, n: usize, new: Vec<usize>) {
        let column = |k: usize| self.raster.column(k).map(|k| k as u32).collect::<Vec<u32>>();
        let hole = |k: usize| Path { nodes: column(k), wide: vec![false; self.raster.layers - 1] };
        self.nets[n].links.extend(new.into_iter().map(hole));
    }
}

fn along(a: Point, b: Point, t: f64) -> Point {
    (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
}

struct Stitcher<'a> {
    r: &'a Raster,
    /// The first node of every layer that has areas.
    layers: Vec<usize>,
    who: u16,
    areas: Areas,
    /// Pieces that are connected with the pads of the net.
    live: Vec<bool>,
    /// Steps over the copper from each cell to the nearest connection.
    far: Vec<u32>,
    /// Nodes of the upper side that are too close to a via of the net itself.
    taken: Vec<bool>,
    new: Vec<usize>,
}

impl<'a> Stitcher<'a> {
    /// `bare`: where the net has no areas; `layers`: where it has some.
    fn new(router: &'a Router, n: usize, bare: &[bool], layers: Vec<usize>) -> Stitcher<'a> {
        let (r, net) = (&router.raster, &router.nets[n]);
        let areas = Areas::new(r, bare, owner(Some(net.id)));
        let groups = router.ground_groups(net, &areas);
        let mut s = Stitcher {
            r,
            layers: layers.into_iter().map(|layer| layer * r.side()).collect(),
            who: owner(Some(net.id)),
            live: groups.of_pieces.iter().map(|g| *g == groups.main).collect(),
            far: vec![u32::MAX; areas.piece.len()],
            taken: vec![false; r.side()],
            areas,
            new: Vec::new(),
        };
        let vias = net.vias(r);
        let mut starts: Vec<usize> = vias.iter().flat_map(|k| r.column(*k as usize)).collect();
        starts.extend(net.pads.iter().flat_map(|pad| router.spoke_ends(net, *pad)));
        let thermal = net.pads.iter().zip(&net.inner).filter(|(pad, _)| matches!(router.scene.pads[**pad].kind, Kind::Via | Kind::Barrel));
        starts.extend(thermal.flat_map(|(_, inner)| inner.iter().map(|k| *k as usize)));
        s.reach(&starts);
        vias.into_iter().for_each(|k| s.take(k as usize));
        // Solder would run from a pad with a hole into a via beside it.
        for pad in net.pads.iter().map(|p| &router.scene.pads[*p]).filter(|p| p.kind == Kind::Hole && !router.scene.has_spokes(p)) {
            let by = router.scene.board.rules.via_mm / 2.0 + VIA_TO_OWN_PAD;
            r.around(&pad.shape, by).filter(|k| pad.shape.distance_to(r.point(*k)) < by).for_each(|k| s.taken[k] = true);
        }
        s
    }

    fn take(&mut self, via: usize) {
        let around = self.r.around(&Shape::disc(self.r.point(via), 0.0), self.r.via_apart);
        around.filter(|k| self.r.too_close(via, *k)).for_each(|k| self.taken[k] = true);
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
        self.layers.iter().any(|layer| self.live[self.areas.piece[layer + k] as usize])
    }

    /// Whether a via fits here with copper around it in every layer that has areas.
    fn fits(&self, k: usize) -> bool {
        let r = self.r;
        let v = r.vias[r.level(self.who)][k];
        let around = |k: usize| [k, k - 1, k - r.nx, k - r.nx - 1].iter().all(|c| self.areas.piece[*c] != BARE);
        v.busy == 0 && (v.owner == FREE || v.owner == self.who) && self.layers.iter().all(|layer| around(layer + k)) && !self.taken[k]
    }

    /// Puts a via here; tells whether that connected a further piece.
    fn add(&mut self, k: usize) -> bool {
        let mut woke = false;
        for layer in &self.layers {
            woke |= !std::mem::replace(&mut self.live[self.areas.piece[layer + k] as usize], true);
        }
        self.take(k);
        self.new.push(k);
        self.reach(&self.layers.iter().map(|layer| layer + k).collect::<Vec<usize>>());
        woke
    }

    /// Puts a via where the way to the next one is longest, again and again.
    /// `raster`: only at multiples of this; `at_least`: beyond the usual distance.
    fn fill(&mut self, raster: f64, at_least: f64) {
        let r = self.r;
        let every = ((raster / r.pitch).round() as usize).max(1);
        let limit = (STITCH_MM.max(at_least) / r.pitch) as u32;
        let rows = (1..r.ny - 1).step_by(every).flat_map(|j| (1..r.nx - 1).step_by(every).map(move |i| j * r.nx + i));
        // Every via only shortens ways, so an old score is never too low.
        let mut sites: BinaryHeap<(u32, Reverse<usize>)> = rows.filter(|k| self.fits(*k)).map(|k| (self.score(k), Reverse(k))).collect();
        let mut asleep = Vec::new();
        while let Some((before, Reverse(k))) = sites.pop() {
            let score = self.score(k);
            if score <= limit || !self.fits(k) {
                continue;
            }
            if score < before {
                sites.push((score, Reverse(k)));
            } else if !self.lives(k) {
                asleep.push((score, Reverse(k)));
            } else if self.add(k) {
                sites.extend(asleep.drain(..));
            }
        }
    }

    /// The longest way in any layer from a node to the next connection.
    fn score(&self, k: usize) -> u32 {
        let worth = (WORTH_MM2 / self.r.pitch.powi_(2)) as usize;
        let side = |k: usize| match self.far[k] {
            u32::MAX if self.areas.size[self.areas.piece[k] as usize] < worth => 0,
            far => far,
        };
        self.layers.iter().map(|layer| side(layer + k)).max().unwrap_or(0)
    }

    /// Puts so many vias around a place, as far as there is room, not closer to each other
    /// than `apart`.
    fn bundle(&mut self, place: &Shape, count: usize, apart: f64) {
        let r = self.r;
        let gap = |k: usize| place.distance_to(r.point(k));
        let mut sites: Vec<usize> = r.around(place, BUNDLE_MM).filter(|k| gap(*k) <= BUNDLE_MM && self.fits(*k)).collect();
        sites.sort_by(|a, b| gap(*a).total_cmp(&gap(*b)).then(a.cmp(b)));
        let mut left = count;
        for k in sites {
            let at = r.point(k);
            // Those of an earlier place count here as well.
            let far = self.new.iter().map(|v| r.point(*v)).all(|v| nihilo_geom::length((v.0 - at.0, v.1 - at.1)) >= apart);
            if left > 0 && far && self.fits(k) && self.lives(k) {
                self.add(k);
                left -= 1;
            }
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
