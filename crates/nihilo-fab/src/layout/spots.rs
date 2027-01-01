//! Bare copper for the contacts of a jig, on the side that the source says: a test finds only what it can touch.
//! Nothing that is laid moves for them. A spot stands beside a via or on a track of its net or, where
//! no room is there, at the end of a short track of its own. One that breaks any rule goes again.

use super::route::apart::Apart;
use super::route::scene::{CLEAR_OF_KEEPOUT, Scene};
use crate::drc::Judge;
use crate::drc::width::{NECK_MM, cuts};
use nihilo_geom::place::{self, Footing};
use nihilo_geom::surface::ink;
use nihilo_geom::{Grid, Point, Rect, Shape, contains, copper, grow, intersect, share, subtract, union};
use nihilo_ir::*;
use nihilo_mech::Reach;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// As wide as a [`PartClass::TestPoint`] of `passive`.
const SPOT_MM: f64 = 1.0;
/// Of the mask that stays between a spot and the hole of a via.
const DAM_MM: f64 = 0.15;
/// Between a spot and the pads of others: nobody shall touch both.
const PAD_MM: f64 = 0.3;
/// Beyond exact contact with what is around, for programs that compute arcs anew.
const ROUND_MM: f64 = 0.01;
/// Places on tracks are tried this far apart.
const STEP_MM: f64 = 0.4;
/// How far a spot may stand from its via or track, in the order in which it is tried.
const AWAY_MM: [f64; 5] = [0.9, 1.2, 1.6, 2.2, 3.0];
const WAYS: usize = 16;
const CELL_MM: f64 = 2.0;
/// Where nothing is free so near, a track as long as this may lead to a spot, in steps of the raster. An estimate: longer
/// ones cut the ground below into pieces and carry what the jig picks up into a net.
const LEAD_MM: f64 = 8.0;
const RASTER_MM: f64 = 0.2;
/// A hole more is worth so many micrometres of a way.
const HOLE_UM: u32 = 2000;
/// What a spot spoils lies so close to it or to what leads there.
const BESIDE_MM: f64 = 2.0;
/// How often threads are looked for beside a spot: the rule check tells what is left.
const ROUNDS: usize = 4;

/// Copper that is added to a finished board: a spot with what leads to it, or a via alone.
#[derive(Clone)]
pub(super) struct Place {
    pub net: NetId,
    pub spot: Option<Spot>,
    pub tracks: Vec<Track>,
    pub via: Option<Via>,
}

/// Gives every net a spot that has no place for a contact, wants one and has room for it.
pub fn add(d: &Design, judge: &mut Judge, l: &mut Layout) {
    let Some(side) = d.board.spots.filter(|_| l.unrouted.is_empty()) else { return };
    let known: BTreeSet<String> = judge.drc(d, l).0.into_iter().map(|x| x.message).collect();
    let mut found: Vec<Place> = Vec::new();
    let mut finder = Finder::new(d, l, side);
    let mut hard = Vec::new();
    for net in wanted(d, l, &Reach::new(d, l), side) {
        match finder.place(net) {
            Some(place) => {
                finder.take(&place);
                found.push(place);
            }
            None => hard.push(net),
        }
    }
    // Longer ways only when all others have their places: they would be in the way.
    for net in hard {
        if let Some(place) = finder.lead(net) {
            finder.take(&place);
            found.push(place);
        }
    }
    *l = kept(d, l, judge, &known, found).1;
}

/// Those of `all` that together break no rule which was kept before, and the layout with them. The rules say where something is
/// wrong: the places beside it are put aside, and of these as many come back as halving finds.
pub(super) fn kept(d: &Design, l: &Layout, judge: &mut Judge, known: &BTreeSet<String>, all: Vec<Place>) -> (Vec<Place>, Layout) {
    /// A layout, and what is wrong with it.
    type Judged = (Layout, Vec<Diag>);
    struct Trial<'a> {
        good: Vec<Place>,
        /// With those that are good.
        done: Option<Layout>,
        new: &'a mut dyn FnMut(&[Place]) -> Judged,
    }
    fn go(t: &mut Trial, some: &[Place]) {
        if some.is_empty() {
            return;
        }
        let before = t.good.len();
        t.good.extend_from_slice(some);
        let (done, found) = (t.new)(&t.good);
        if found.is_empty() {
            t.done = Some(done);
            return;
        }
        t.good.truncate(before);
        if some.len() > 1 {
            let (one, other) = some.split_at(some.len() / 2);
            go(t, one);
            go(t, other);
        }
    }
    let mut new = |some: &[Place]| {
        let done = with(d, l, some);
        let mut found = judge.drc(d, &done).0;
        found.retain(|x| !known.contains(&x.message));
        (done, found)
    };
    let (done, found) = new(&all);
    if found.is_empty() {
        return (all, done);
    }
    let wrong: Vec<Point> = found.iter().flat_map(spoken_of).collect();
    let (suspects, others): (Vec<Place>, Vec<Place>) = all.into_iter().partition(|p| wrong.iter().any(|at| p.reaches(*at)));
    let mut trial = Trial { good: Vec::new(), done: None, new: &mut new };
    go(&mut trial, &others);
    go(&mut trial, &suspects);
    let Trial { good, done, .. } = trial;
    (good, done.unwrap_or_else(|| with(d, l, &[])))
}

/// Where a finding of the rule check says that something is wrong.
fn spoken_of(x: &Diag) -> Vec<Point> {
    let point = |v: &serde_json::Value| Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?));
    let places = x.data["places"].as_array().into_iter().flatten().filter_map(|p| point(&p["at"]));
    places.chain(point(&x.data["at"])).collect()
}

/// The layout with these spots. Areas of other nets make room for them.
pub(super) fn with(d: &Design, l: &Layout, places: &[Place]) -> Layout {
    let mut l = l.clone();
    let apart = Apart::new(d);
    for p in places {
        l.spots.extend(p.spot);
        l.tracks.extend(&p.tracks);
        l.vias.extend(p.via);
        l.filling.late += usize::from(p.via.is_some());
    }
    // What was as thin as an area may be stays, and what the rule check calls a neck goes.
    let half = (d.board.rules.track_mm - NECK_MM) / 2.0;
    let cut = |pour: &Pour| -> Option<Vec<Polygon>> {
        let (net, layer) = (pour.net, pour.layer);
        let mut gone: Vec<Polygon> = Vec::new();
        for p in places.iter().filter(|p| p.net != net) {
            let gap = apart.between(Some(p.net), Some(net), layer.index()) + ROUND_MM;
            gone.extend(p.on(d, layer).into_iter().map(|s| Polygon::from(s.grown(gap).polygon(nihilo_geom::TOLERANCE_MM))));
        }
        if gone.is_empty() {
            return None;
        }
        let own: Vec<Shape> = {
            let pieces = copper::pieces(d, &l, layer).into_iter().filter(|p| p.net == Some(net));
            pieces.map(|p| p.shape).collect()
        };
        let mut left = opened_beside(&subtract(&pour.polygons, &gone), &gone, half);
        for _ in 0..ROUNDS {
            let bars = threads(&left, &own, &gone, &d.board.rules);
            if bars.is_empty() {
                break;
            }
            left = opened_beside(&subtract(&left, &bars), &bars, half);
            gone.extend(bars);
        }
        Some(held(d, &l, net, layer, left))
    };
    let cut = share::each(&l.pours, cut);
    for (pour, left) in l.pours.iter_mut().zip(cut) {
        if let Some(left) = left {
            pour.polygons = left;
        }
    }
    l.pours.retain(|p| !p.polygons.is_empty());
    super::route::drawn_once(&mut l.tracks);
    l
}

/// Boxes around some areas, so much larger.
fn boxes(some: &[Polygon], by: f64) -> Vec<Polygon> {
    let boxes = some.iter().filter_map(|p| nihilo_geom::bounds(std::slice::from_ref(p))).map(|b| b.grown(by));
    let rects = boxes.map(|b| vec![b.min, (b.max.0, b.min.1), b.max, (b.min.0, b.max.1)].into());
    union(&rects.collect::<Vec<Polygon>>(), &[])
}

/// An area without what is thinner than twice `half` beside the places that were taken out of it. Farther away nothing
/// has changed, and to look at all of a large area takes seconds.
fn opened_beside(area: &[Polygon], gone: &[Polygon], half: f64) -> Vec<Polygon> {
    // A strip between two gaps begins no farther from one of them than it is wide. Whether it is thin is decided by what
    // lies within its width again.
    let (near, all) = (boxes(gone, 4.0 * half), boxes(gone, 8.0 * half));
    let wide = grow(&grow(&intersect(area, &all), -half), half);
    // Only to cut out what is thin would leave a splinter at every corner.
    union(&subtract(area, &near), &intersect(&wide, &near))
}

/// Bars across the necks that the rule check would find beside these places in the area with the copper of its net.
fn threads(area: &[Polygon], own: &[Shape], gone: &[Polygon], r: &DesignRules) -> Vec<Polygon> {
    let (near, all) = (boxes(gone, 2.0 * r.track_mm), boxes(gone, 8.0 * r.track_mm));
    let rooms: Vec<Rect> = all.iter().filter_map(|p| nihilo_geom::bounds(std::slice::from_ref(p))).collect();
    let own: Vec<&Shape> = own.iter().filter(|s| rooms.iter().any(|b| s.bounds().touches(b))).collect();
    let solid: Vec<Polygon> = own.iter().map(|s| s.polygon(nihilo_geom::TOLERANCE_MM).into()).collect();
    let whole = union(&solid, &intersect(area, &all));
    let necks = whole.iter().flat_map(|p| cuts(p, r.track_mm - 2.0 * NECK_MM)).filter(|n| contains(&near, n.at()));
    // Where the net has copper of its own the neck is not the area's.
    let of_area = necks.filter(|n| own.iter().all(|s| s.distance_to_segment(n.rims.0, n.rims.1) > 0.0));
    of_area.map(|n| Shape::stroke(n.rims.0, n.rims.1, r.clearance_mm).polygon(nihilo_geom::TOLERANCE_MM).into()).collect()
}

/// The pieces of an area that hang on a pad or a via of their net. A track alone would only make a wide end of it.
fn held(d: &Design, l: &Layout, net: NetId, layer: Copper, area: Vec<Polygon>) -> Vec<Polygon> {
    let anchors = copper::pieces(d, l, layer).into_iter().filter(|p| p.net == Some(net) && !matches!(p.origin, copper::Origin::Track(_)));
    let own: Vec<Shape> = anchors.map(|p| p.shape).collect();
    let hangs = |p: &Polygon| {
        let p = std::slice::from_ref(p);
        let Some(room) = nihilo_geom::bounds(p) else { return false };
        own.iter().any(|s| s.bounds().touches(&room) && nihilo_geom::distance(p, s) == 0.0)
    };
    area.into_iter().filter(hangs).collect()
}

impl Place {
    /// Whether what is wrong there may come from this one.
    fn reaches(&self, at: Point) -> bool {
        let spot = self.spot.map(|s| (s.x_mm, s.y_mm)).into_iter().chain(self.via.map(|v| (v.x_mm, v.y_mm)));
        self.tracks
            .iter()
            .map(|t| (t.from, t.to))
            .chain(spot.map(|p| (p, p)))
            .any(|(a, b)| nihilo_geom::point_segment(at, a, b) < BESIDE_MM)
    }

    fn on(&self, d: &Design, layer: Copper) -> Vec<Shape> {
        let mut out: Vec<Shape> = self.via.iter().map(|v| Shape::disc((v.x_mm, v.y_mm), v.diameter_mm)).collect();
        out.extend(self.tracks.iter().filter(|t| t.layer == layer).map(|t| Shape::stroke(t.from, t.to, t.width_mm)));
        if let Some(s) = self.spot.filter(|s| d.board.copper(s.face) == layer) {
            out.push(Shape::disc((s.x_mm, s.y_mm), s.diameter_mm));
        }
        out
    }
}

/// Nets without a contact, those with more pins first. What a needle and a stub would disturb is left
/// alone: pairs, crystals, and the nodes between a switch and its coil. So is what has to keep more than the
/// usual distance from ground: nobody shall find bare copper with a high voltage there.
fn wanted(d: &Design, l: &Layout, reach: &Reach, side: Face) -> Vec<NetId> {
    let class = |r: &PinRef| d.def(r.part).class;
    let paired: BTreeSet<NetId> = d.pairs.iter().flat_map(|p| p.nets).collect();
    let apart = Apart::new(d);
    let mut all: Vec<(usize, NetId)> = Vec::new();
    for net in 0..d.nets.len() {
        let pins: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(|r| !d.def(r.part).is_virtual()).collect();
        let has = |c: PartClass| pins.iter().any(|r| class(r) == c);
        let coil_end = d.nets[net].kind == NetKind::Signal && has(PartClass::Inductor);
        let touched = d.nets[net].kind == NetKind::Ground || contact(d, l, reach, net, side).next().is_some();
        if pins.len() > 1 && !apart.is_high(net) && !touched && !paired.contains(&net) && !has(PartClass::Crystal) && !coil_end {
            all.push((pins.len(), net));
        }
    }
    all.sort_by_key(|(pins, net)| (std::cmp::Reverse(*pins), *net));
    all.into_iter().map(|(_, net)| net).collect()
}

/// Where a jig touches this net already, from this side.
fn contact<'a>(d: &'a Design, l: &'a Layout, reach: &'a Reach, net: NetId, side: Face) -> impl Iterator<Item = Point> + 'a {
    let shows = move |p: &Placement, pad: &Pad| match pad.kind {
        PadKind::Smd => d.def(p.part).class == PartClass::TestPoint && p.face == side,
        PadKind::Tht => p.face != side && pad.drill.is_some_and(|(w, h)| w == h),
        PadKind::Via | PadKind::Npth => false,
    };
    let places = l.placements.iter().flat_map(move |p| {
        let pads = d.footprint(p.part).pads.iter();
        pads.filter(move |pad| d.pad_net(p.part, pad) == Some(net) && shows(p, pad)).map(|pad| p.apply((pad.x, pad.y)))
    });
    places.filter(move |at| reach.is_free(&probe(net, *at, side)))
}

fn probe(net: NetId, at_mm: Point, side: Face) -> Probe {
    Probe { name: "the contact".into(), net, at_mm, from_below: side == Face::Bottom }
}

/// A place on the raster on which ways are looked for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Node {
    layer: Copper,
    x: i32,
    y: i32,
}

impl Node {
    fn near(layer: Copper, p: Point) -> Node {
        Node { layer, x: (p.0 / RASTER_MM).round() as i32, y: (p.1 / RASTER_MM).round() as i32 }
    }

    fn at(self) -> Point {
        (f64::from(self.x) * RASTER_MM, f64::from(self.y) * RASTER_MM)
    }
}

/// Where a way comes from: another node, in another layer through a hole, or copper that was there, with a hole beside it or not.
#[derive(Clone, Copy)]
enum Before {
    Node(Node),
    Copper(Point, bool),
}

pub(super) struct Finder<'a> {
    d: &'a Design,
    l: &'a Layout,
    /// Where the spots go, their layer of copper, and the one on the other side.
    side: Face,
    here: Copper,
    there: Copper,
    scene: Scene<'a>,
    reach: Reach<'a>,
    /// By layer what is laid, with its net; the pads are in the scene.
    laid: Vec<Vec<(NetId, Shape)>>,
    near: Vec<Grid>,
    holes: Vec<Shape>,
    ink: Vec<Shape>,
    /// What parts take on the side of the spots, their legs too.
    floor: Vec<Shape>,
    /// Contacts, taken or possible, and all test points.
    contacts: Vec<Point>,
}

impl<'a> Finder<'a> {
    pub fn new(d: &'a Design, l: &'a Layout, side: Face) -> Finder<'a> {
        let laid = |layer: Copper| -> Vec<(NetId, Shape)> {
            let pieces = copper::pieces(d, l, layer).into_iter().filter(|p| !matches!(p.origin, copper::Origin::Pad(..)));
            pieces.filter_map(|p| p.net.map(|n| (n, p.shape))).collect()
        };
        let laid: Vec<Vec<(NetId, Shape)>> = d.board.coppers().map(laid).collect();
        let grid = |all: &Vec<(NetId, Shape)>| {
            let mut g = Grid::new(CELL_MM);
            all.iter().for_each(|(_, s)| {
                g.insert(s.bounds());
            });
            g
        };
        let near = laid.iter().map(grid).collect();
        let points = l.placements.iter().filter(|p| d.def(p.part).class == PartClass::TestPoint && p.face == side);
        let points = points.map(|p| (p.x_mm, p.y_mm));
        let reach = Reach::new(d, l);
        let contacts = (0..d.nets.len()).filter_map(|n| contact(d, l, &reach, n, side).next()).chain(points).collect();
        Finder {
            d,
            l,
            side,
            here: d.board.copper(side),
            there: d.board.copper(if side == Face::Bottom { Face::Top } else { Face::Bottom }),
            reach,
            scene: Scene::standing(d, &l.placements),
            near,
            laid,
            holes: copper::holes(d, l).into_iter().map(|h| h.shape).collect(),
            floor: l.placements.iter().flat_map(|p| Footing::new(d, p).floor(side).to_vec()).collect(),
            ink: ink(d, l, side).iter().map(|i| i.shape()).collect(),
            contacts,
        }
    }

    pub fn take(&mut self, p: &Place) {
        for layer in self.d.board.coppers() {
            for shape in p.on(self.d, layer) {
                self.near[layer.index()].insert(shape.bounds());
                self.laid[layer.index()].push((p.net, shape));
            }
        }
        self.holes.extend(p.via.map(|v| Shape::disc((v.x_mm, v.y_mm), v.drill_mm)));
        self.contacts.extend(p.spot.map(|s| (s.x_mm, s.y_mm)));
    }

    /// The first place that is free: on a track, beside a via or a track on the side of the spots, and last with a via
    /// of its own on a track of the other side.
    fn place(&self, net: NetId) -> Option<Place> {
        let on = |layer: Copper| {
            let own = self.l.tracks.iter().filter(move |t| t.net == net && t.layer == layer);
            own.flat_map(|t| along(t.from, t.to).map(move |at| (at, t.width_mm))).collect::<Vec<_>>()
        };
        let tracks = on(self.here);
        let vias: Vec<Point> = self.l.vias.iter().filter(|v| v.net == net).map(|v| (v.x_mm, v.y_mm)).collect();
        for (at, _) in &tracks {
            if let Some(p) = self.free(net, *at, None, None) {
                return Some(p);
            }
        }
        let width = self.d.board.rules.track_mm;
        for away in AWAY_MM {
            for from in vias.iter().chain(tracks.iter().map(|(at, _)| at)) {
                for at in around(*from, away) {
                    let track = Track { net, layer: self.here, width_mm: width, from: *from, to: at };
                    if let Some(p) = self.free(net, at, Some(track), None) {
                        return Some(p);
                    }
                }
            }
        }
        if !vias.is_empty() || !tracks.is_empty() {
            return None;
        }
        let r = &self.d.board.rules;
        for (at, _) in on(self.there) {
            let via = Via { net, x_mm: at.0, y_mm: at.1, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
            if !self.via_fits(&via) {
                continue;
            }
            for away in AWAY_MM {
                for to in around(at, away) {
                    let track = Track { net, layer: self.here, width_mm: width, from: at, to };
                    if let Some(p) = self.free(net, to, Some(track), Some(via)) {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    /// The shortest way, in steps on a raster, from the copper of a net to where a spot has room: on its side, or on the other
    /// as far as a hole.
    fn lead(&self, net: NetId) -> Option<Place> {
        let r = &self.d.board.rules;
        let (here, there) = (self.here, self.there);
        let fits = |layer: Copper, from: Point, to: Point| self.copper_fits(net, &Shape::stroke(from, to, r.track_mm), layer);
        let hole = |(x_mm, y_mm): Point| Via { net, x_mm, y_mm, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
        // Ways are counted in micrometres: whole numbers have one order on every machine.
        let mut open: BinaryHeap<Reverse<(u32, Node)>> = BinaryHeap::new();
        let mut best: BTreeMap<Node, (u32, Before)> = BTreeMap::new();
        let mut begin = |layer: Copper, from: Point, cost: u32, is_hole: bool| {
            let to = Node::near(layer, from);
            let cost = cost + um(from, to.at());
            if best.get(&to).is_none_or(|b| cost < b.0) && fits(layer, from, to.at()) {
                best.insert(to, (cost, Before::Copper(from, is_hole)));
                open.push(Reverse((cost, to)));
            }
        };
        for v in self.l.vias.iter().filter(|v| v.net == net) {
            begin(here, (v.x_mm, v.y_mm), 0, false);
            begin(there, (v.x_mm, v.y_mm), 0, false);
        }
        for t in self.l.tracks.iter().filter(|t| t.net == net) {
            for p in along(t.from, t.to) {
                if t.layer == here || t.layer == there {
                    begin(t.layer, p, 0, false);
                }
                if t.layer != here && self.via_fits(&hole(p)) {
                    begin(here, p, HOLE_UM, true);
                }
            }
        }
        while let Some(Reverse((cost, n))) = open.pop() {
            if best[&n].0 < cost {
                continue;
            }
            if n.layer == here {
                let (tracks, via) = self.drawn(net, n, &best);
                if let Some(mut place) = self.free(net, n.at(), None, via) {
                    place.tracks = tracks;
                    return Some(place);
                }
                // A hole nearer to the spot costs as little as a way on this side, so that each node has its own: from there a
                // straight track leads on.
                if let Some(v) = via.filter(|v| far((v.x_mm, v.y_mm), n.at()) < RASTER_MM) {
                    let from = (v.x_mm, v.y_mm);
                    let others = tracks.into_iter().filter(|t| t.layer != here).collect::<Vec<_>>();
                    for to in AWAY_MM.into_iter().flat_map(|away| around(from, away)) {
                        let last = Track { net, layer: here, width_mm: r.track_mm, from, to };
                        if let Some(mut place) = self.free(net, to, Some(last), Some(v)) {
                            place.tracks.extend(others);
                            return Some(place);
                        }
                    }
                }
            }
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)] {
                let next = Node { x: n.x + dx, y: n.y + dy, ..n };
                let cost = cost + um(n.at(), next.at());
                let is_shorter = f64::from(cost) <= LEAD_MM * 1000.0 && best.get(&next).is_none_or(|b| cost < b.0);
                if is_shorter && fits(n.layer, n.at(), next.at()) {
                    best.insert(next, (cost, Before::Node(n)));
                    open.push(Reverse((cost, next)));
                }
            }
            let (through, cost) = (Node { layer: here, ..n }, cost + HOLE_UM);
            if n.layer != here && best.get(&through).is_none_or(|b| cost < b.0) && self.via_fits(&hole(n.at())) {
                best.insert(through, (cost, Before::Node(n)));
                open.push(Reverse((cost, through)));
            }
        }
        None
    }

    /// The tracks that lead to a node, and the hole that they need.
    fn drawn(&self, net: NetId, last: Node, best: &BTreeMap<Node, (u32, Before)>) -> (Vec<Track>, Option<Via>) {
        let r = &self.d.board.rules;
        let mut ways: Vec<(Copper, Vec<Point>)> = vec![(last.layer, vec![last.at()])];
        let (mut n, mut hole) = (last, None);
        loop {
            match best[&n].1 {
                Before::Node(before) if before.layer == n.layer => ways.last_mut().expect("one is begun").1.push(before.at()),
                Before::Node(before) => {
                    hole = Some(n.at());
                    ways.push((before.layer, vec![before.at()]));
                }
                Before::Copper(from, is_hole) => {
                    ways.last_mut().expect("one is begun").1.push(from);
                    hole = hole.or(is_hole.then_some(from));
                    break;
                }
            }
            if let Before::Node(before) = best[&n].1 {
                n = before;
            }
        }
        let lines = |(layer, way): (Copper, Vec<Point>)| {
            let mut way = straightened(&way);
            // The step from copper that was there onto the raster is shorter than the track is wide: KiCad takes such a piece for a
            // loose end. The way leads straight to the next corner where that has room.
            if let [.., next, step, from] = way[..]
                && far(step, from) < r.track_mm
                && self.copper_fits(net, &Shape::stroke(from, next, r.track_mm), layer)
            {
                way.remove(way.len() - 2);
            }
            way.windows(2).map(|w| Track { net, layer, width_mm: r.track_mm, from: w[1], to: w[0] }).collect::<Vec<_>>()
        };
        let via = hole.map(|(x_mm, y_mm)| Via { net, x_mm, y_mm, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm });
        (ways.into_iter().flat_map(lines).collect(), via)
    }

    fn free(&self, net: NetId, at: Point, track: Option<Track>, via: Option<Via>) -> Option<Place> {
        let spot = Spot { net, face: self.side, x_mm: at.0, y_mm: at.1, diameter_mm: SPOT_MM };
        let disc = Shape::disc(at, SPOT_MM);
        let open = disc.grown(self.d.board.rules.mask_margin_mm);
        let here = self.here;
        // As squares: read back from its files a spot is a test point, whose courtyard is one.
        let far = |a: &Point| (a.0 - at.0).abs().max((a.1 - at.1).abs()) >= CONTACTS_APART_MM + ROUND_MM;
        let yard = Shape::rect(at, (CONTACTS_APART_MM, CONTACTS_APART_MM), 0.0, 0.0);
        let drilled = via.map(|v| Shape::disc((v.x_mm, v.y_mm), v.drill_mm));
        let fits = self.contacts.iter().all(far)
            && self.floor.iter().all(|f| keeps(f, &yard, ROUND_MM))
            && self.holes.iter().chain(&drilled).all(|h| keeps(h, &open, DAM_MM))
            && self.ink.iter().all(|i| keeps(i, &open, nihilo_geom::surface::INK_GAP_MM))
            && self.scene.pads.iter().filter(|p| p.on.has(here.index())).all(|p| keeps(&p.shape, &open, PAD_MM))
            && self.copper_fits(net, &disc, here)
            && track.is_none_or(|t| self.copper_fits(net, &Shape::stroke(t.from, t.to, t.width_mm), here))
            && place::takes_yard(self.d, &yard.grown(ROUND_MM))
            && self.reach.is_free(&probe(net, at, self.side));
        fits.then(|| Place { net, spot: Some(spot), tracks: track.into_iter().collect(), via })
    }

    /// Whether this copper keeps away from that of others, from holes, the edge and closed places.
    pub fn copper_fits(&self, net: NetId, shape: &Shape, layer: Copper) -> bool {
        let (i, r) = (layer.index(), &self.d.board.rules);
        let gap = |other: Option<NetId>| self.scene.apart.between(Some(net), other, i) + ROUND_MM;
        let inside = |b: Rect| {
            let (w, h, e) = (self.d.board.width_mm, self.d.board.height_mm, r.edge_mm + ROUND_MM);
            b.min.0 >= e && b.min.1 >= e && b.max.0 <= w - e && b.max.1 <= h - e
        };
        let widest = self.d.nets.iter().enumerate().map(|(n, _)| gap(Some(n))).fold(r.clearance_mm, f64::max);
        inside(shape.bounds())
            && self.near[i].near(&shape.bounds().grown(widest)).into_iter().all(|k| {
                let (other, s) = &self.laid[i][k];
                *other == net || s.distance(shape) >= gap(Some(*other))
            })
            && self.scene.pads.iter().filter(|p| p.on.has(i) && p.net != Some(net)).all(|p| keeps(&p.shape, shape, gap(p.net)))
            && self.scene.holes.iter().filter(|h| h.net != Some(net)).all(|h| keeps(&h.shape, shape, h.keep.unwrap_or(0.0) + ROUND_MM))
            && self.scene.closed.iter().filter(|c| c.tracks && c.on.has(i)).all(|c| c.area.distance(shape) > CLEAR_OF_KEEPOUT)
            && self.scene.gaps.iter().all(|(on, g)| *on != layer || g.distance(shape) > 0.0)
    }

    pub fn via_fits(&self, v: &Via) -> bool {
        let r = &self.d.board.rules;
        let (disc, hole) = (Shape::disc((v.x_mm, v.y_mm), v.diameter_mm), Shape::disc((v.x_mm, v.y_mm), v.drill_mm));
        self.d.board.coppers().all(|c| self.copper_fits(v.net, &disc, c))
            && self.holes.iter().all(|h| h.distance(&hole) >= r.hole_to_hole_mm + ROUND_MM)
            && self.scene.pads.iter().all(|p| p.shape.distance(&hole) >= DAM_MM)
            && self.scene.closed.iter().filter(|c| c.vias).all(|c| c.area.distance(&disc) > CLEAR_OF_KEEPOUT)
    }
}

/// Whether two shapes are so far apart. Most are much farther, and their boxes say so at once.
fn keeps(a: &Shape, b: &Shape, gap: f64) -> bool {
    !a.bounds().grown(gap).touches(&b.bounds()) || a.distance(b) >= gap
}

/// Places on a track, its ends among them.
fn along(from: Point, to: Point) -> impl Iterator<Item = Point> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let count = ((dx * dx + dy * dy).sqrt() / STEP_MM).ceil().max(1.0);
    (0..=count as usize).map(move |i| (from.0 + dx * i as f64 / count, from.1 + dy * i as f64 / count))
}

fn far(a: Point, b: Point) -> f64 {
    nihilo_geom::length((a.0 - b.0, a.1 - b.1))
}

fn um(a: Point, b: Point) -> u32 {
    (far(a, b) * 1000.0).round() as u32
}

/// A way without the corners at which it does not turn, and without steps of no length.
fn straightened(way: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for p in way {
        if out.last().is_some_and(|q| far(*p, *q) < 1e-6) {
            continue;
        }
        if let [.., a, b] = out[..]
            && nihilo_geom::point_segment(b, a, *p) < 1e-6
        {
            out.pop();
        }
        out.push(*p);
    }
    out
}

fn around(at: Point, away: f64) -> impl Iterator<Item = Point> {
    (0..WAYS).map(move |k| {
        let (s, c) = sin_cos_deg(360.0 * k as f64 / WAYS as f64);
        (at.0 + away * c, at.1 + away * s)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{LayoutOptions, devices, layout};
    use nihilo_geom::area;
    use nihilo_ir::math::Exact as _;

    fn spot(net: NetId, (x_mm, y_mm): Point) -> Place {
        Place { net, spot: Some(Spot { net, face: Face::Bottom, x_mm, y_mm, diameter_mm: SPOT_MM }), tracks: Vec::new(), via: None }
    }

    /// A board with nothing but one area on its solder side, which hangs on one via at (2, 2).
    fn bare() -> (Design, Layout, NetId, NetId) {
        let d = devices::recipes()[0].design();
        let mut l = layout(&d, &LayoutOptions { seed: 1, effort: 1 }).unwrap();
        let ground = l.pours[0].net;
        let other = (0..d.nets.len()).find(|n| *n != ground).unwrap();
        l.placements.clear();
        l.tracks.clear();
        l.spots.clear();
        l.vias = vec![Via { net: ground, x_mm: 2.0, y_mm: 2.0, drill_mm: 0.3, diameter_mm: 0.6 }];
        let square = vec![(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)].into();
        l.pours = vec![Pour { net: ground, layer: d.board.copper(Face::Bottom), polygons: vec![square] }];
        (d, l, ground, other)
    }

    /// Nine spots stand in a ring, `strip` mm of the area between each two of them.
    fn ring(d: &Design, ground: NetId, other: NetId, strip: f64) -> Vec<Place> {
        let gap = Apart::new(d).between(Some(other), Some(ground), d.board.copper(Face::Bottom).index()) + ROUND_MM;
        let turn = std::f64::consts::TAU / 9.0;
        let radius = (SPOT_MM + 2.0 * gap + strip) / (2.0 * (turn / 2.0).sin_());
        (0..9).map(|k| f64::from(k) * turn).map(|a| spot(other, (10.0 + radius * a.cos_(), 10.0 + radius * a.sin_()))).collect()
    }

    /// Threads between spots go, and with them what only they held.
    #[test]
    fn neither_threads_nor_islands_are_left_between_spots() {
        let (d, l, ground, other) = bare();
        let must = d.board.rules.track_mm;
        for strip in [0.02, 0.05, must - 0.01] {
            let after = with(&d, &l, &ring(&d, ground, other, strip));
            let left = &after.pours[0].polygons;
            assert_eq!(left.len(), 1, "{strip}: {left:?}");
            assert!(!contains(left, (10.0, 10.0)), "{strip}: an island is left");
            assert!(left.iter().flat_map(|p| cuts(p, must - 2.0 * NECK_MM)).next().is_none(), "{strip}: a thread is left");
        }
    }

    /// What is wide enough stays, as large as the gaps alone leave it.
    #[test]
    fn copper_that_is_wide_enough_stays_between_spots() {
        let (d, l, ground, other) = bare();
        let places = ring(&d, ground, other, d.board.rules.track_mm + 0.05);
        let after = with(&d, &l, &places);
        let left = &after.pours[0].polygons;
        assert!(left.len() == 1 && contains(left, (10.0, 10.0)), "{left:?}");
        let gap = Apart::new(&d).between(Some(other), Some(ground), after.pours[0].layer.index()) + ROUND_MM;
        let disc = std::f64::consts::PI * (SPOT_MM / 2.0 + gap) * (SPOT_MM / 2.0 + gap);
        assert!((400.0 - 9.0 * disc - area(left)).abs() < 0.05, "{} mm² of {}", area(left), 400.0 - 9.0 * disc);
    }

    /// Splinters along every arc once made a small board take minutes.
    #[test]
    fn no_splinters_stay_beside_spots() {
        let (d, l, ground, other) = bare();
        for (strip, holes) in [(0.05, 1), (0.2, 9)] {
            let left = with(&d, &l, &ring(&d, ground, other, strip)).pours.remove(0).polygons;
            assert_eq!(left.iter().map(|p| p.holes.len()).sum::<usize>(), holes, "{strip}: a hole for a spot, or one for the ring");
        }
    }

    /// A via of a net at (5, 10) below, or a track above, and around it below a passage of ground that lets a track through but
    /// no spot, and that opens `length` mm to the right.
    fn passage(length: f64, is_above: bool) -> (Design, Layout, NetId) {
        let (d, mut l, ground, other) = bare();
        let layer = d.board.copper(Face::Bottom);
        l.pours.clear();
        let end = 5.0 + length;
        for (from, to) in [((4.5, 9.55), (end, 9.55)), ((4.5, 10.45), (end, 10.45)), ((4.5, 9.55), (4.5, 10.45))] {
            l.tracks.push(Track { net: ground, layer, width_mm: 0.15, from, to });
        }
        let start =
            Track { net: other, layer: if is_above { Copper::TOP } else { layer }, width_mm: 0.15, from: (5.0, 10.0), to: (5.4, 10.0) };
        l.tracks.push(start);
        (d, l, other)
    }

    #[test]
    fn a_way_leads_out_of_a_passage_and_no_farther_than_said() {
        let (d, l, net) = passage(5.0, false);
        let finder = Finder::new(&d, &l, Face::Bottom);
        assert!(finder.place(net).is_none(), "the test is of what is hard");
        let place = finder.lead(net).expect("there is room behind the end");
        let at = place.spot.expect("it leads to a spot");
        assert!(at.x_mm > 10.0 && place.via.is_none(), "{at:?}");
        let long: f64 = place.tracks.iter().map(|t| far(t.from, t.to)).sum();
        assert!(long <= LEAD_MM && long >= at.x_mm - 5.41, "{long}");
        assert!(place.tracks.len() <= 4, "corners only where it turns: {:?}", place.tracks);
        let (last, spot) = (place.tracks.iter().map(|t| t.from).chain(place.tracks.iter().map(|t| t.to)), (at.x_mm, at.y_mm));
        assert!(last.clone().any(|p| p == spot), "it ends in the spot");
        let known: BTreeSet<String> = crate::drc(&d, &l).0.into_iter().map(|x| x.message).collect();
        assert_eq!(kept(&d, &l, &mut Judge::default(), &known, vec![place]).0.len(), 1);
        let (d, l, net) = passage(9.0, false);
        assert!(Finder::new(&d, &l, Face::Bottom).lead(net).is_none(), "9 mm are too far");
    }

    #[test]
    fn a_way_above_goes_to_where_a_hole_has_room() {
        let (d, l, net) = passage(9.0, true);
        let finder = Finder::new(&d, &l, Face::Bottom);
        assert!(finder.place(net).is_none(), "no hole fits into the passage");
        let place = finder.lead(net).expect("above nothing is in the way");
        let via = place.via.expect("it has to go down");
        assert!(via.x_mm < 4.5 || (via.y_mm - 10.0).abs() > 0.45, "{via:?} is in the passage");
        let ends = |layer: Copper| place.tracks.iter().filter(move |t| t.layer == layer).flat_map(|t| [t.from, t.to]);
        assert!(ends(Copper::TOP).any(|p| p == (via.x_mm, via.y_mm)), "{:?}", place.tracks);
        assert!(ends(d.board.copper(Face::Bottom)).any(|p| p == (via.x_mm, via.y_mm)), "{:?}", place.tracks);
        let known: BTreeSet<String> = crate::drc(&d, &l).0.into_iter().map(|x| x.message).collect();
        assert_eq!(kept(&d, &l, &mut Judge::default(), &known, vec![place]).0.len(), 1);
    }
}
