//! Bare copper on the solder side for the contacts of a jig: a test finds only what it can touch.
//! Nothing that is laid moves for them. A spot stands beside a via or on a track of its net, where
//! there is room, and one that breaks any rule goes again.

use super::route::Care;
use super::route::apart::Apart;
use super::route::scene::{CLEAR_OF_KEEPOUT, Scene};
use crate::drc::drc;
use nihilo_geom::place::{self, Footing};
use nihilo_geom::surface::ink;
use nihilo_geom::{Grid, Point, Rect, Shape, copper, grow, subtract};
use nihilo_ir::*;
use nihilo_mech::obstacle;
use std::collections::BTreeSet;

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

/// A spot with what leads to it.
#[derive(Clone)]
struct Place {
    spot: Spot,
    track: Option<Track>,
    via: Option<Via>,
}

/// Gives every net a spot that has no place for a contact, wants one and has room for it.
pub fn add(d: &Design, l: &mut Layout) {
    if !d.board.spots || !l.unrouted.is_empty() {
        return;
    }
    let known: BTreeSet<String> = drc(d, l).0.into_iter().map(|x| x.message).collect();
    let mut found: Vec<Place> = Vec::new();
    let mut finder = Finder::new(d, l);
    for net in wanted(d, l) {
        if let Some(place) = finder.place(net) {
            finder.take(&place);
            found.push(place);
        }
    }
    let all = kept(d, l, &known, &found);
    *l = with(d, l, &all);
}

/// Those of `all` that together break no rule which was kept before: as many as halving finds.
fn kept(d: &Design, l: &Layout, known: &BTreeSet<String>, all: &[Place]) -> Vec<Place> {
    fn go(good: &mut Vec<Place>, some: &[Place], is_fine: &dyn Fn(&[Place]) -> bool) {
        if some.is_empty() {
            return;
        }
        let before = good.len();
        good.extend_from_slice(some);
        if is_fine(good) {
            return;
        }
        good.truncate(before);
        if some.len() > 1 {
            let (one, other) = some.split_at(some.len() / 2);
            go(good, one, is_fine);
            go(good, other, is_fine);
        }
    }
    let mut good = Vec::new();
    go(&mut good, all, &|some| drc(d, &with(d, l, some)).0.iter().all(|x| known.contains(&x.message)));
    good
}

/// The layout with these spots. Areas of other nets make room for them.
fn with(d: &Design, l: &Layout, places: &[Place]) -> Layout {
    let mut l = l.clone();
    let apart = Apart::new(d);
    for p in places {
        l.spots.push(p.spot);
        l.tracks.extend(p.track);
        l.vias.extend(p.via);
    }
    for pour in &mut l.pours {
        let layer = pour.layer;
        let mut gone: Vec<Polygon> = Vec::new();
        for p in places.iter().filter(|p| p.spot.net != pour.net) {
            let gap = apart.between(Some(p.spot.net), Some(pour.net), layer.index()) + ROUND_MM;
            gone.extend(p.on(d, layer).into_iter().map(|s| Polygon::from(s.grown(gap).polygon(nihilo_geom::TOLERANCE_MM))));
        }
        if !gone.is_empty() {
            pour.polygons = subtract(&pour.polygons, &gone);
            // What is left between two gaps is no thinner than the area may be elsewhere.
            let half = d.board.rules.track_mm / 2.0;
            let whole = grow(&grow(&pour.polygons, -half), half);
            pour.polygons = nihilo_geom::intersect(&pour.polygons, &whole);
        }
    }
    l.pours.retain(|p| !p.polygons.is_empty());
    l
}

impl Place {
    fn on(&self, d: &Design, layer: Copper) -> Vec<Shape> {
        let mut out: Vec<Shape> = self.via.iter().map(|v| Shape::disc((v.x_mm, v.y_mm), v.diameter_mm)).collect();
        out.extend(self.track.iter().filter(|t| t.layer == layer).map(|t| Shape::stroke(t.from, t.to, t.width_mm)));
        if d.board.copper(self.spot.face) == layer {
            out.push(Shape::disc((self.spot.x_mm, self.spot.y_mm), self.spot.diameter_mm));
        }
        out
    }
}

/// Nets without a contact, those with more pins first. What a needle and a stub would disturb is left
/// alone: pairs, crystals, and the nodes between a switch and its coil. So is what has to keep more than the
/// usual distance from ground: nobody shall find bare copper with a high voltage there.
fn wanted(d: &Design, l: &Layout) -> Vec<NetId> {
    let class = |r: &PinRef| d.def(r.part).class;
    let paired: BTreeSet<NetId> = d.pairs.iter().flat_map(|p| p.nets).collect();
    let apart = Apart::new(d);
    let mut all: Vec<(usize, NetId)> = Vec::new();
    for net in 0..d.nets.len() {
        let pins: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(|r| !d.def(r.part).is_virtual()).collect();
        let has = |c: PartClass| pins.iter().any(|r| class(r) == c);
        let coil_end = d.nets[net].kind == NetKind::Signal && has(PartClass::Inductor);
        let touched = d.nets[net].kind == NetKind::Ground || contact(d, l, net).next().is_some();
        if pins.len() > 1 && !apart.is_high(net) && !touched && !paired.contains(&net) && !has(PartClass::Crystal) && !coil_end {
            all.push((pins.len(), net));
        }
    }
    all.sort_by_key(|(pins, net)| (std::cmp::Reverse(*pins), *net));
    all.into_iter().map(|(_, net)| net).collect()
}

/// Where a jig touches this net already.
fn contact<'a>(d: &'a Design, l: &'a Layout, net: NetId) -> impl Iterator<Item = Point> + 'a {
    let below = |p: &Placement, pad: &Pad| match pad.kind {
        PadKind::Smd => d.def(p.part).class == PartClass::TestPoint && p.face == Face::Bottom,
        PadKind::Tht => p.face == Face::Top && pad.drill.is_some_and(|(w, h)| w == h),
        PadKind::Via | PadKind::Npth => false,
    };
    let places = l.placements.iter().flat_map(move |p| {
        let pads = d.footprint(p.part).pads.iter();
        pads.filter(move |pad| d.pad_net(p.part, pad) == Some(net) && below(p, pad)).map(|pad| p.apply((pad.x, pad.y)))
    });
    places.filter(move |at| obstacle(d, l, &probe(net, *at)).is_none())
}

fn probe(net: NetId, at_mm: Point) -> Probe {
    Probe { name: "the contact".into(), net, at_mm, from_below: true }
}

struct Finder<'a> {
    d: &'a Design,
    l: &'a Layout,
    scene: Scene<'a>,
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
    fn new(d: &'a Design, l: &'a Layout) -> Finder<'a> {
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
        let points = l.placements.iter().filter(|p| d.def(p.part).class == PartClass::TestPoint && p.face == Face::Bottom);
        let points = points.map(|p| (p.x_mm, p.y_mm));
        let contacts = (0..d.nets.len()).filter_map(|n| contact(d, l, n).next()).chain(points).collect();
        Finder {
            d,
            l,
            scene: Scene::new(d, &l.placements, &Care::default()),
            near,
            laid,
            holes: copper::holes(d, l).into_iter().map(|h| h.shape).collect(),
            floor: l.placements.iter().flat_map(|p| Footing::new(d, p).floor(Face::Bottom).to_vec()).collect(),
            ink: ink(d, l, Face::Bottom).iter().map(|i| i.shape()).collect(),
            contacts,
        }
    }

    fn take(&mut self, p: &Place) {
        for layer in self.d.board.coppers() {
            for shape in p.on(self.d, layer) {
                self.near[layer.index()].insert(shape.bounds());
                self.laid[layer.index()].push((p.spot.net, shape));
            }
        }
        self.holes.extend(p.via.map(|v| Shape::disc((v.x_mm, v.y_mm), v.drill_mm)));
        self.contacts.push((p.spot.x_mm, p.spot.y_mm));
    }

    /// The first place that is free: on a track, beside a via or a track below, and last with a via
    /// of its own on a track above.
    fn place(&self, net: NetId) -> Option<Place> {
        let below = self.d.board.copper(Face::Bottom);
        let on = |layer: Copper| {
            let own = self.l.tracks.iter().filter(move |t| t.net == net && t.layer == layer);
            own.flat_map(|t| along(t.from, t.to).map(move |at| (at, t.width_mm))).collect::<Vec<_>>()
        };
        let tracks = on(below);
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
                    let track = Track { net, layer: below, width_mm: width, from: *from, to: at };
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
        for (at, _) in on(Copper::TOP) {
            let via = Via { net, x_mm: at.0, y_mm: at.1, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
            if !self.via_fits(&via) {
                continue;
            }
            for away in AWAY_MM {
                for to in around(at, away) {
                    let track = Track { net, layer: below, width_mm: width, from: at, to };
                    if let Some(p) = self.free(net, to, Some(track), Some(via)) {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    fn free(&self, net: NetId, at: Point, track: Option<Track>, via: Option<Via>) -> Option<Place> {
        let spot = Spot { net, face: Face::Bottom, x_mm: at.0, y_mm: at.1, diameter_mm: SPOT_MM };
        let disc = Shape::disc(at, SPOT_MM);
        let open = disc.grown(self.d.board.rules.mask_margin_mm);
        let below = self.d.board.copper(Face::Bottom);
        // As squares: read back from its files a spot is a test point, whose courtyard is one.
        let far = |a: &Point| (a.0 - at.0).abs().max((a.1 - at.1).abs()) >= CONTACTS_APART_MM + ROUND_MM;
        let yard = Shape::rect(at, (CONTACTS_APART_MM, CONTACTS_APART_MM), 0.0, 0.0);
        let drilled = via.map(|v| Shape::disc((v.x_mm, v.y_mm), v.drill_mm));
        let fits = self.contacts.iter().all(far)
            && self.floor.iter().all(|f| f.distance(&yard) >= ROUND_MM)
            && place::takes_yard(self.d, &yard.grown(ROUND_MM))
            && self.holes.iter().chain(&drilled).all(|h| h.distance(&open) >= DAM_MM)
            && self.ink.iter().all(|i| i.distance(&open) >= nihilo_geom::surface::INK_GAP_MM)
            && self.scene.pads.iter().filter(|p| p.on.has(below.index())).all(|p| p.shape.distance(&open) >= PAD_MM)
            && self.copper_fits(net, &disc, below)
            && track.is_none_or(|t| self.copper_fits(net, &Shape::stroke(t.from, t.to, t.width_mm), below))
            && obstacle(self.d, self.l, &probe(net, at)).is_none();
        fits.then_some(Place { spot, track, via })
    }

    /// Whether this copper keeps away from that of others, from holes, the edge and closed places.
    fn copper_fits(&self, net: NetId, shape: &Shape, layer: Copper) -> bool {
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
            && self.scene.pads.iter().filter(|p| p.on.has(i) && p.net != Some(net)).all(|p| p.shape.distance(shape) >= gap(p.net))
            && self.scene.holes.iter().filter(|h| h.net != Some(net)).all(|h| h.shape.distance(shape) >= h.keep.unwrap_or(0.0) + ROUND_MM)
            && self.scene.closed.iter().filter(|c| c.tracks && c.on.has(i)).all(|c| c.area.distance(shape) > CLEAR_OF_KEEPOUT)
            && self.scene.gaps.iter().all(|(on, g)| *on != layer || g.distance(shape) > 0.0)
    }

    fn via_fits(&self, v: &Via) -> bool {
        let r = &self.d.board.rules;
        let (disc, hole) = (Shape::disc((v.x_mm, v.y_mm), v.diameter_mm), Shape::disc((v.x_mm, v.y_mm), v.drill_mm));
        self.d.board.coppers().all(|c| self.copper_fits(v.net, &disc, c))
            && self.holes.iter().all(|h| h.distance(&hole) >= r.hole_clearance_mm.max(PAD_MM))
            && self.scene.pads.iter().all(|p| p.shape.distance(&hole) >= DAM_MM)
            && self.scene.closed.iter().filter(|c| c.vias).all(|c| c.area.distance(&disc) > CLEAR_OF_KEEPOUT)
    }
}

/// Places on a track, its ends among them.
fn along(from: Point, to: Point) -> impl Iterator<Item = Point> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let count = ((dx * dx + dy * dy).sqrt() / STEP_MM).ceil().max(1.0);
    (0..=count as usize).map(move |i| (from.0 + dx * i as f64 / count, from.1 + dy * i as f64 / count))
}

fn around(at: Point, away: f64) -> impl Iterator<Item = Point> {
    (0..WAYS).map(move |k| {
        let (s, c) = sin_cos_deg(360.0 * k as f64 / WAYS as f64);
        (at.0 + away * c, at.1 + away * s)
    })
}
