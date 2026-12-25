//! All nets find their way at once and pay for places that others want too, a
//! little more every round, until nobody shares one. What stays in conflict in
//! the end gives way.

use super::Spot;
use super::ground;
use super::net::Net;
use super::raster::Raster;
use super::rooms::TOLL;
use super::scene::{Kind, Scene};
use super::search::{End, Errand, Field, HARD, Path, Prices, Search};
use super::zone::{Stamps, crossed};
use nihilo_geom::Shape;
use nihilo_ir::math::Exact as _;
use std::cmp::Reverse;

/// Rounds of negotiation, and of improvement afterwards. Who has found no place of its own by then is
/// helped one by one: on twelve crowded boards nine tenths of all steps went into later rounds.
const ROUNDS: usize = 10;
const PASSES: usize = 6;
/// A way that took so many steps to look for, because it has to cross the room of a large current
/// or most of the board, is not looked for again until it is laid anew: what others change in the
/// meantime gains it fractions of a millimetre.
const COSTLY: u64 = 100_000;
const NEVER: usize = usize::MAX;
/// How often missing connections and the areas of ground are looked at after an
/// improvement, and the pressure under which the others then make room.
const GROUND_ROUNDS: usize = 3;
pub const PUSH: u32 = 200;
/// The pressure grows no further: a way around all others would be the cheapest then.
const DEAREST: u32 = 300;
/// The same for whoever goes on together.
const LONG: usize = 40;
const HIGH: u32 = 4000;
/// Price of a step over or under a track of another net: its slot in the area of
/// ground parts the return path.
const SLOT: u16 = 8;
/// Price of a via from a ground pad to the other side; it is wanted anyway.
const GROUND_VIA: u32 = 20;
/// Others keep so far away from a place that got hot, or pay so much for every step.
const SPOT_MM: f64 = 2.0;
const SPOT_TOLL: u16 = 1500;

/// States that searches may look at before nobody is asked to move any more: so
/// many, and so many for each node. Most boards need a small part of it.
const EFFORT: u64 = 36_000_000;
const EFFORT_PER_NODE: u64 = 24;

/// How nets that got no way are helped. Neither is better on every board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// All fight for a short while, and then those that are missing are helped one after the other.
    OneByOne,
    /// All fight for long, at prices without mercy.
    Together,
}

pub struct Router<'a> {
    pub scene: &'a Scene<'a>,
    pub raster: Raster,
    pub nets: Vec<Net>,
    pub prices: Prices,
    /// The net that is poured, by its place in `nets`, and the nodes that its
    /// areas do not reach.
    pub ground: Option<usize>,
    pub bare: Vec<bool>,
    /// What a node costs beyond its length, because it was fought over.
    pub marks: Vec<u16>,
    /// What it costs because of tracks on the other side.
    pub calm: Vec<u16>,
    pub search: Search,
    /// Nodes by net where others would cut into the room for its area. They pay for these.
    tolls: Vec<Vec<(u32, u16)>>,
    /// The effort up to which others are moved and ways improved.
    pub patience: u64,
    /// What the pressure is divided by for the price of a place that was fought over.
    pub slowness: u32,
    pub way: Way,
    stamps: Stamps,
    /// Where copper has come or gone, one after the other.
    changes: Vec<Field>,
}

/// Nodes around a hot place, in all layers if it is a via, with what they cost others.
fn around(r: &Raster, spot: &Spot) -> Vec<(u32, u16)> {
    let near = |k: &usize| {
        let p = r.point(*k);
        (p.0 - spot.at.0).powi_(2) + (p.1 - spot.at.1).powi_(2) <= SPOT_MM * SPOT_MM
    };
    let there: Vec<usize> = r.around(&Shape::disc(spot.at, 0.0), SPOT_MM).filter(near).collect();
    let layers = (0..r.layers).filter(|layer| spot.layer.is_none_or(|l| l.index() == *layer));
    layers.flat_map(|layer| there.iter().map(move |k| ((layer * r.side() + k) as u32, SPOT_TOLL))).collect()
}

impl<'a> Router<'a> {
    pub fn new(scene: &'a Scene<'a>, prices: Prices, hot: &[Spot]) -> Router<'a> {
        let raster = Raster::new(scene);
        let n = raster.nodes();
        let mut nets = Vec::new();
        for id in 0..scene.kinds.len() {
            let pads: Vec<usize> = (0..scene.pads.len()).filter(|p| scene.pads[*p].net == Some(id)).collect();
            if pads.len() > 1 {
                nets.push(Net::new(scene, &raster, id, pads));
            }
        }
        let patience = EFFORT + EFFORT_PER_NODE * n as u64;
        let cut = scene.board.rules.clearance_mm + scene.board.rules.track_mm / 2.0;
        let room = |net: &Net| {
            let room = scene.rooms.iter().find(|room| room.net == net.id);
            let whole = room.map_or_else(Vec::new, |room| room.guarded(scene, &raster, cut)).into_iter().map(|k| (k, TOLL));
            let spots = hot.iter().filter(|spot| spot.net == net.id).flat_map(|spot| around(&raster, spot));
            // Each place once, for the highest price.
            let mut all: Vec<(u32, u16)> = whole.chain(spots).collect();
            all.sort_unstable_by_key(|(k, price)| (*k, Reverse(*price)));
            all.dedup_by_key(|(k, _)| *k);
            all
        };
        let tolls: Vec<Vec<(u32, u16)>> = nets.iter().map(room).collect();
        let mut toll = vec![0; n];
        tolls.iter().flatten().for_each(|(k, price)| toll[*k as usize] += price);
        Router {
            scene,
            prices,
            patience,
            ground: nets.iter().position(|net| net.plane),
            bare: ground::bare(scene, &raster),
            nets,
            marks: toll.clone(),
            calm: toll,
            tolls,
            // Whatever is missing after this much more stays so.
            search: Search::new(&raster, 2 * patience),
            way: Way::OneByOne,
            slowness: super::QUICK_TO_LEARN,
            stamps: Stamps::new(scene, &raster),
            changes: Vec::new(),
            raster,
        }
    }

    /// Routes everything. `order` lists the nets by their place in `nets`.
    pub fn run(&mut self, order: &[usize]) {
        self.settle(order, 6);
        if self.way == Way::OneByOne {
            self.mend(order);
        }
        self.improve_all(order);
        for _ in 0..GROUND_ROUNDS {
            let gained = match self.way {
                Way::OneByOne => self.mend(order),
                Way::Together => self.insist(order),
            };
            if !gained & !self.join_ground(order) {
                break;
            }
            self.improve_all(order);
        }
        self.prune_links();
        self.bundle();
        self.stitch();
    }

    /// Finds a place for everybody, as far as there is one.
    pub fn settle(&mut self, order: &[usize], pressure: u32) {
        let before: Vec<Vec<Path>> = self.nets.iter().map(|net| net.paths().cloned().collect()).collect();
        self.negotiate(order, pressure);
        self.decide(order);
        for (n, before) in before.iter().enumerate() {
            let after: Vec<Path> = self.nets[n].paths().cloned().collect();
            before.iter().filter(|p| !after.contains(p)).for_each(|p| self.note(p));
            after.iter().filter(|p| !before.contains(p)).for_each(|p| self.note(p));
        }
    }

    /// Remembers that something has come or gone.
    pub fn note(&mut self, path: &Path) {
        self.changes.push(Field::around(&self.raster, path.nodes.iter().copied()));
    }

    /// Nets with missing connections ask the others once more to move. Tells
    /// whether there are any.
    fn insist(&mut self, order: &[usize]) -> bool {
        let short = |net: &&mut Net| !net.plane && !net.missing.is_empty();
        if self.search.effort > self.patience || self.nets.iter_mut().filter(short).map(|net| net.tried = false).count() == 0 {
            return false;
        }
        self.settle(order, PUSH);
        true
    }

    fn improve_all(&mut self, order: &[usize]) {
        for _ in 0..PASSES {
            let mut better = false;
            for &n in order {
                better |= self.improve(n);
            }
            if !better || self.search.effort > self.patience {
                break;
            }
        }
    }

    fn negotiate(&mut self, order: &[usize], mut pressure: u32) {
        let (rounds, dearest) = match self.way {
            Way::OneByOne => (ROUNDS, DEAREST),
            Way::Together => (LONG, HIGH),
        };
        for _ in 0..rounds {
            let mut quiet = true;
            for &n in order {
                let fought = self.conflicts(n);
                if self.nets[n].tried && fought.is_empty() {
                    continue;
                }
                quiet = false;
                self.learn(&fought, pressure);
                self.lift(n);
                let links = self.nets[n].links.len();
                self.give_up(n, &fought);
                self.connect(n, pressure);
                if self.nets[n].links.len() < links {
                    self.link(n, pressure);
                }
                self.lay(n);
            }
            if quiet || self.search.effort > self.patience {
                break;
            }
            pressure = (pressure * 3 / 2).min(dearest);
        }
    }

    /// Whoever still shares a place gives way to those before.
    fn decide(&mut self, order: &[usize]) {
        for &n in order {
            let fought = self.conflicts(n);
            if !fought.is_empty() {
                self.lift(n);
                self.give_up(n, &fought);
                self.lay(n);
            }
        }
        for &n in order {
            self.lift(n);
            self.connect(n, HARD);
            self.lay(n);
        }
    }

    /// Chains, and after them links, of a net that are too close to somebody else,
    /// with the nodes where this is so.
    pub fn conflicts(&self, n: usize) -> Vec<(usize, Vec<usize>)> {
        let (r, side) = (&self.raster, self.raster.side());
        let level = usize::from(r.levels[self.nets[n].id]);
        let shared = |p: &Path| -> Vec<usize> {
            let steps = p.nodes.windows(2).zip(&p.wide);
            let hit = steps.filter(|(step, wide)| {
                let (a, b) = (step[0] as usize, step[1] as usize);
                if a % side == b % side {
                    return r.vias[level][a % side].busy > 1;
                }
                let spots = &r.tracks[Raster::class(level, **wide)];
                spots[a].busy > 1 || spots[b].busy > 1 || crossed(a, b, r.nx).is_some_and(|c| spots[c].cell_busy > 1)
            });
            hit.map(|(step, _)| step[1] as usize).collect()
        };
        let all = self.nets[n].paths().map(shared).enumerate();
        all.filter(|(_, nodes)| !nodes.is_empty()).collect()
    }

    pub fn learn(&mut self, fought: &[(usize, Vec<usize>)], pressure: u32) {
        for node in fought.iter().flat_map(|(_, nodes)| nodes) {
            self.marks[*node] = (self.marks[*node] + 3 + (pressure / self.slowness) as u16).min(20_000);
        }
    }

    pub fn give_up(&mut self, n: usize, fought: &[(usize, Vec<usize>)]) {
        let net = &mut self.nets[n];
        let chains = net.chains.len();
        for (i, _) in fought.iter().rev() {
            if *i < chains {
                net.chains.remove(*i);
            } else {
                net.links.remove(*i - chains);
            }
        }
        if net.plane {
            // Every pad is free to look for the nearest via again.
            net.chains.clear();
        } else {
            net.tidy(&self.raster);
        }
    }

    /// Takes the copper of a net off the board.
    pub fn lift(&mut self, n: usize) {
        let zone = std::mem::take(&mut self.nets[n].zone);
        zone.take(&mut self.raster);
        for (k, price) in &self.tolls[n] {
            self.marks[*k as usize] -= price;
            self.calm[*k as usize] -= price;
        }
        if !self.nets[n].plane {
            zone.across(&self.raster).for_each(|node| self.calm[node] -= SLOT);
        }
    }

    /// Puts it on.
    pub fn lay(&mut self, n: usize) {
        let zone = self.stamps.zone(&self.raster, usize::from(self.raster.levels[self.nets[n].id]), self.nets[n].paths());
        zone.put(&mut self.raster);
        for (k, price) in &self.tolls[n] {
            self.marks[*k as usize] += price;
            self.calm[*k as usize] += price;
        }
        if !self.nets[n].plane {
            zone.across(&self.raster).for_each(|node| self.calm[node] += SLOT);
        }
        self.nets[n].zone = zone;
    }

    /// Finds ways between all pads of a net that are not connected yet.
    pub fn connect(&mut self, n: usize, pressure: u32) {
        self.nets[n].tried = true;
        if self.nets[n].plane {
            return self.connect_to_plane(n, pressure);
        }
        self.nets[n].missing.clear();
        loop {
            let net = &self.nets[n];
            let (groups, count) = net.groups();
            // Groups that no way was found between count as one from then on.
            let mut same: Vec<usize> = (0..count).collect();
            for (a, b) in &net.missing {
                let (from, to) = (same[groups[*a]], same[groups[*b]]);
                same.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
            }
            let Some((a, b)) = self.closest(net, &groups, &same) else { return };
            let from = net.ends(&self.raster, &groups, |g| g == groups[a]);
            let mut to = net.ends(&self.raster, &groups, |g| g == groups[b]);
            let aim = to.len();
            to.extend(net.ends(&self.raster, &groups, |g| g != groups[a] && g != groups[b]));
            let vias = net.vias(&self.raster);
            let e = Errand { from: &from, to: &to, aim, vias: &vias, ..net.errand(pressure) };
            let extra = if pressure < HARD { &self.marks } else { &self.calm };
            let found = if from.is_empty() || aim == 0 { None } else { self.search.quick(&self.raster, extra, &self.prices, &e) };
            let net = &mut self.nets[n];
            match found {
                Some((path, _)) => net.add(path, &self.raster),
                None => net.missing.push((a, b)),
            }
        }
    }

    /// The two pads, one in each of two groups, with the shortest gap between
    /// their groups.
    fn closest(&self, net: &Net, groups: &[usize], same: &[usize]) -> Option<(usize, usize)> {
        let pads = net.pads.len();
        let place = |node: u32| self.raster.point(node as usize);
        // Every group as a few points.
        let mut points: Vec<(usize, (f64, f64))> = (0..pads).map(|i| (groups[i], self.scene.pads[net.pads[i]].at)).collect();
        for (i, c) in net.chains.iter().enumerate() {
            points.extend(c.nodes.iter().step_by(5).map(|node| (groups[pads + i], place(*node))));
        }
        let mut best: Option<(f64, usize, usize)> = None;
        for (i, (a, p)) in points.iter().enumerate() {
            for (b, q) in &points[i + 1..] {
                let gap = nihilo_geom::length((p.0 - q.0, p.1 - q.1));
                if same[*a] != same[*b] && best.is_none_or(|(least, ..)| gap < least) {
                    best = Some((gap, *a, *b));
                }
            }
        }
        let member = |g: usize| (0..pads).find(|i| groups[*i] == g);
        best.and_then(|(_, a, b)| Some((member(a)?, member(b)?)))
    }

    /// Gives every surface pad a way to a via, or to something that has one.
    fn connect_to_plane(&mut self, n: usize, pressure: u32) {
        self.nets[n].chains.clear();
        self.nets[n].missing.clear();
        let mut ends = Vec::new();
        let any = |node: &u32| End { node: *node, ways: 0xff };
        let (surface, through): (Vec<usize>, Vec<usize>) = {
            let net = &self.nets[n];
            (0..net.pads.len()).partition(|i| self.scene.pads[net.pads[*i]].kind == Kind::Surface)
        };
        for i in through {
            ends.extend(self.nets[n].inner[i].iter().map(any));
        }
        for i in surface {
            let net = &self.nets[n];
            // Holes in the pad itself lead to the area already.
            if net.inner[i].iter().any(|node| net.pads_at(*node).any(|p| self.scene.pads[net.pads[p]].kind != Kind::Surface)) {
                ends.extend(net.inner[i].iter().map(any));
                continue;
            }
            let from: Vec<End> = net.inner[i].iter().map(any).collect();
            let vias = net.vias(&self.raster);
            let limit = 3000 + 40 * pressure.min(100);
            let e = Errand { from: &from, to: &ends, to_plane: Some(GROUND_VIA), vias: &vias, limit, ..net.errand(pressure) };
            let extra = if pressure < HARD { &self.marks } else { &self.calm };
            let Some((path, _)) = self.search.quick(&self.raster, extra, &self.prices, &e) else {
                self.nets[n].missing.push((i, i));
                continue;
            };
            if let [.., a, b] = path.nodes[..]
                && a as usize % self.raster.side() == b as usize % self.raster.side()
            {
                let open = self.raster.column(a as usize).filter(|k| !self.raster.shut[k / self.raster.side()]);
                ends.extend(open.map(|k| any(&(k as u32))));
            }
            self.nets[n].chains.push(path);
        }
        self.nets[n].tidy(&self.raster);
    }

    /// Looks for a cheaper way for every chain of a net while all others stay.
    fn improve(&mut self, n: usize) -> bool {
        let chains: Vec<Path> = if self.nets[n].plane { Vec::new() } else { self.nets[n].chains.clone() };
        if self.nets[n].missing.is_empty() && chains.iter().all(|c| self.is_settled(n, c)) {
            return false;
        }
        self.lift(n);
        let mut better = false;
        if !self.nets[n].missing.is_empty() {
            let before = self.nets[n].missing.len();
            self.connect(n, HARD);
            better = self.nets[n].missing.len() < before;
        }
        for chain in chains {
            better |= !self.is_settled(n, &chain) && self.improve_chain(n, &chain);
        }
        self.lay(n);
        better
    }

    fn is_settled(&self, n: usize, chain: &Path) -> bool {
        // Wide tracks and vias of others reach this far.
        let reach = (1.5 / self.raster.pitch) as i32;
        let Some((_, seen, since)) = self.nets[n].settled.iter().find(|s| s.0 == chain.nodes) else { return false };
        *since == NEVER || !self.changes[*since..].iter().any(|c| c.near(seen, reach))
    }

    fn improve_chain(&mut self, n: usize, chain: &Path) -> bool {
        let Some(i) = self.nets[n].chains.iter().position(|c| c.nodes == chain.nodes) else { return false };
        self.nets[n].chains.remove(i);
        // Whatever the chain connected falls apart now.
        let net = &self.nets[n];
        let old = self.search.again(&self.raster, &self.calm, &self.prices, &net.errand(HARD), &chain.nodes);
        let (groups, _) = net.groups();
        let (a, b) = (net.group_at(&groups, chain.nodes[0]), net.group_at(&groups, chain.nodes[chain.nodes.len() - 1]));
        if a == b {
            self.nets[n].tidy(&self.raster);
            self.note(chain);
            return true;
        }
        let (from, to) = (net.ends(&self.raster, &groups, |g| Some(g) == a), net.ends(&self.raster, &groups, |g| Some(g) == b));
        let vias = net.vias(&self.raster);
        let limit = old.as_ref().map_or(u32::MAX, |(_, price)| *price);
        let e = Errand { from: &from, to: &to, aim: to.len(), vias: &vias, limit, ..net.errand(HARD) };
        let before = self.search.effort;
        let found = self.search.exact(&self.raster, &self.calm, &self.prices, &e);
        let costly = self.search.effort - before > COSTLY;
        let better = found.is_some();
        let path = found.or(old).map_or_else(|| chain.clone(), |(path, _)| path);
        if better {
            self.note(chain);
            self.note(&path);
        }
        let net = &mut self.nets[n];
        net.settled.retain(|s| s.0 != chain.nodes);
        net.settled.push((path.nodes.clone(), self.search.seen, if costly { NEVER } else { self.changes.len() }));
        net.add(path, &self.raster);
        better
    }
}

#[cfg(test)]
mod tests {
    use super::super::Care;
    use super::super::scene::{Closed, Sheets};
    use super::super::trial::{device, pad};
    use super::*;
    use nihilo_geom::Shape;
    use nihilo_ir::Copper;

    /// A link of the ground lies across the only way out of a pocket, and has to
    /// make room like every other copper.
    #[test]
    fn links_make_room() {
        let d = device();
        let signal = d.nets.iter().position(|n| n.kind == nihilo_ir::NetKind::Signal).expect("a signal");
        let mut scene = Scene::new(&d, &[], &Care::default());
        scene.poured = Some(d.ground);
        let small = |net, at| pad(net, at, (0.3, 0.6));
        scene.pads =
            vec![small(signal, (13.0, 10.0)), small(signal, (13.0, 15.0)), small(d.ground, (6.0, 10.0)), small(d.ground, (20.0, 10.0))];
        // Too narrow for a via.
        let wall = |at, size| {
            let area = Shape::rect(at, size, 0.0, 0.0);
            Closed { area, on: Sheets::one(Copper::TOP), tracks: true, vias: true, pour: true, part: None }
        };
        scene.closed.extend([wall((12.6, 10.0), (0.2, 1.6)), wall((13.4, 10.0), (0.2, 1.6)), wall((13.0, 9.1), (1.0, 0.2))]);

        let mut router = Router::new(&scene, super::super::prices(1, &scene.roles), &[]);
        let order: Vec<usize> = (0..router.nets.len()).collect();
        let ground = router.ground.expect("a ground");
        let from = router.raster.nearest((9.0, 11.3)).expect("a place on the board") as u32;
        router.lift(ground);
        router.nets[ground].links.push(Path { nodes: (from..from + 80).collect(), wide: vec![false; 79] });
        router.lay(ground);
        router.settle(&order, PUSH);
        assert!(router.nets.iter().all(|n| n.missing.is_empty() && !n.chains.is_empty()));
    }

    /// A via of a net goes through the layer of the ground, too, but no track begins there.
    #[test]
    fn nothing_begins_inside_the_ground() {
        let mut d = device();
        d.board.layers = 4;
        let signal = d.nets.iter().position(|n| n.kind == nihilo_ir::NetKind::Signal).expect("a signal");
        let mut scene = Scene::new(&d, &[], &Care::default());
        let small = |at| pad(signal, at, (0.3, 0.6));
        scene.pads = vec![small((13.0, 10.0)), small((13.0, 15.0))];
        let mut router = Router::new(&scene, super::super::prices(4, &scene.roles), &[]);
        let r = &router.raster;
        assert!(r.shut.iter().any(|shut| *shut));
        let via = r.nearest((9.0, 11.3)).expect("a place on the board");
        let net = &mut router.nets[0];
        net.chains = vec![Path { nodes: r.column(via).map(|k| k as u32).collect(), wide: vec![false; 3] }];
        let ends = net.ends(r, &[0, 1, 2], |group| group == 2);
        assert_eq!(ends.iter().map(|e| e.node as usize / r.side()).collect::<Vec<_>>(), [0, 2, 3]);
    }
}
