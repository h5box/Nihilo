//! Fills what is left with ground, and layers for supplies with these; the rule is under
//! "Pours" in docs/FAB.md.

use super::route::scene::{CLEAR_OF_KEEPOUT, Role, Scene, Terminal};
use crate::drc::width::{NECK_MM, cuts};
use nihilo_geom::{Point, Rect, Shape, contains, copper, distance, edges, grow, intersect, place, subtract, union};
use nihilo_ir::{Copper, Design, Layout, NetId, Polygon, Track};
use std::collections::BTreeMap;

/// How far the rim of an area may be from the ideal curve, always inwards.
const ERROR_MM: f64 = 0.005;

/// Narrower than this the gap between a spoke and a track beside it cannot be made.
const HAIR_MM: f64 = 0.12;

/// How far the area of a supply reaches from its own copper while others want room in the
/// same layer.
const REACH_MM: f64 = 2.5;

/// How often threads are looked for: a bar may leave another beside it. The rule check tells what is left.
const ROUNDS: usize = 8;

/// The area of one net in one layer, and what every connected piece of it touches.
pub struct Fill {
    pub net: NetId,
    pub layer: Copper,
    pub polygons: Vec<Polygon>,
    pub pieces: Vec<Vec<Anchor>>,
}

/// Something that connects an area with the rest of its net: a pad of the scene,
/// a via or a track of the layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Pad(usize),
    Via(usize),
    Track(usize),
}

/// The areas of all layers for the tracks and vias of `l`.
pub fn fill(d: &Design, scene: &Scene, l: &Layout) -> Vec<Fill> {
    let mut out = Vec::new();
    for layer in d.board.coppers() {
        let board = square(place::outline(&d.board, 0.0).bounds().grown(1.0));
        // What the areas before leave to one of this net.
        let gap = |a: NetId, b: NetId| scene.apart.between(Some(a), Some(b), layer.index());
        let taken = |before: &[Fill], net: NetId| -> Vec<Polygon> {
            before
                .iter()
                .filter(|f| f.layer == layer)
                .fold(Vec::new(), |all, f| union(&all, &grow(&f.polygons, gap(f.net, net) + ERROR_MM)))
        };
        if let Some(net) = scene.poured.filter(|_| scene.is_poured(layer.index())) {
            let aside: Vec<(NetId, &Shape)> = scene.set_aside().filter(|(_, on, _)| *on == layer).map(|(net, _, s)| (net, s)).collect();
            let mut others: Vec<NetId> = Vec::new();
            aside.iter().for_each(|(net, _)| {
                if !others.contains(net) {
                    others.push(*net)
                }
            });
            for other in others {
                let mut own: Vec<Polygon> =
                    aside.iter().filter(|(net, _)| *net == other).map(|(_, s)| s.polygon(ERROR_MM).into()).collect();
                // Between the room and tracks of the net beside it no hair of a gap is left.
                own.extend(copper::of_net(d, l, layer, other));
                let close = d.board.rules.clearance_mm;
                let own = grow(&grow(&union(&own, &[]), close), -close);
                let taken_by_others = union(&taken(&out, other), &subtract(std::slice::from_ref(&board), &own));
                out.push(Filler { d, l, scene, net: other, layer, taken: taken_by_others }.fill());
            }
            let taken = taken(&out, net);
            out.push(Filler { d, l, scene, net, layer, taken }.fill());
        } else if scene.roles[layer.index()] == Role::Supplies {
            for (i, net) in scene.supplies.iter().enumerate() {
                let mut closed = taken(&out, *net);
                if i + 1 < scene.supplies.len() {
                    closed = union(&closed, &subtract(std::slice::from_ref(&board), &grow(&copper::of_net(d, l, layer, *net), REACH_MM)));
                }
                let area = Filler { d, l, scene, net: *net, layer, taken: closed }.fill();
                out.push(area);
            }
        }
    }
    out
}

/// What a polygon of an area is connected with. Parts of it that only a thread joins are listed
/// apart.
pub fn held_by(d: &Design, scene: &Scene, l: &Layout, net: NetId, layer: Copper, polygon: &Polygon) -> Vec<Vec<Anchor>> {
    let f = Filler { d, l, scene, net, layer, taken: Vec::new() };
    let anchors = f.anchors(&[]);
    grow(std::slice::from_ref(polygon), -f.thin()).iter().map(|piece| f.held(piece, &anchors)).collect()
}

/// Whether two pieces of copper that overlap are connected as well as by a track
/// of twice this width.
pub fn are_one(a: &[Polygon], b: &[Polygon], half: f64) -> bool {
    let within = |all: &[Polygon]| grow(all, 0.002 - half);
    let (a, b, both) = (within(a), within(b), within(&union(a, b)));
    let holds = |one: &Polygon, some: &[Polygon]| !intersect(std::slice::from_ref(one), some).is_empty();
    both.iter().any(|one| holds(one, &a) && holds(one, &b))
}

/// The first and the last side of the rim to which side `i` belongs; `rims` ascends.
fn first_of(rims: &[usize], i: usize) -> usize {
    rims.partition_point(|r| *r < rims[i])
}

fn last_of(rims: &[usize], i: usize) -> usize {
    rims.partition_point(|r| *r <= rims[i]) - 1
}

struct Filler<'a> {
    d: &'a Design,
    l: &'a Layout,
    scene: &'a Scene<'a>,
    net: NetId,
    layer: Copper,
    /// Places that are left to the areas of others.
    taken: Vec<Polygon>,
}

/// A bar from the rim of a pad with a hole to the copper around it.
struct Spoke {
    pad: usize,
    from: Point,
    to: Point,
}

fn bars(spokes: &[Spoke], width: f64) -> Vec<Polygon> {
    spokes.iter().map(|s| Shape::stroke(s.from, s.to, width).polygon(ERROR_MM).into()).collect()
}

fn square(r: Rect) -> Polygon {
    vec![r.min, (r.max.0, r.min.1), r.max, (r.min.0, r.max.1)].into()
}

impl<'a> Filler<'a> {
    /// Between two places that are left to others, or beside a bar, the area may still reach into a
    /// passage from both sides and leave a thread. Such a place is closed, and the area made anew.
    fn fill(&self) -> Fill {
        let mut foreign = self.foreign();
        foreign.extend(self.barriers(&foreign));
        let mut out = self.within(&foreign);
        for _ in 0..ROUNDS {
            let threads = self.threads(&out);
            if threads.is_empty() {
                break;
            }
            foreign.extend(threads);
            out = self.within(&foreign);
        }
        out
    }

    /// Bars across the necks that the rule check would find in the area with the copper of its net.
    fn threads(&self, area: &Fill) -> Vec<Shape> {
        let r = &self.d.board.rules;
        let whole = union(&area.polygons, &copper::of_net(self.d, self.l, self.layer, self.net));
        let pieces = copper::pieces(self.d, self.l, self.layer);
        let own: Vec<&Shape> = pieces.iter().filter(|p| p.net == Some(self.net)).map(|p| &p.shape).collect();
        let necks = whole.iter().flat_map(|p| cuts(p, r.track_mm - 2.0 * NECK_MM));
        // Where the net has copper of its own the neck is not the area's.
        let of_area = necks.filter(|n| own.iter().all(|s| s.distance_to_segment(n.rims.0, n.rims.1) > 0.0));
        of_area.map(|n| Shape::stroke(n.rims.0, n.rims.1, r.clearance_mm)).collect()
    }

    /// The area that `foreign` leaves.
    fn within(&self, foreign: &[Shape]) -> Fill {
        let r = &self.d.board.rules;
        let (thin, wide) = (self.thin(), r.power_track_mm.max(r.track_mm));
        let core = self.free(foreign, thin);
        let through = self.own().filter(|(_, p)| self.scene.has_spokes(p));
        let spokes: Vec<Spoke> = through.flat_map(|(i, p)| self.spokes(i, p, foreign, &core, wide)).collect();
        // Spokes may be as narrow as a neck: without a rim a thread is left of them.
        let core = union(&core, &bars(&spokes, (wide - 2.0 * thin).max(0.0) + 1e-4));
        let anchors = self.anchors(&spokes);
        let mut out = Fill { net: self.net, layer: self.layer, polygons: Vec::new(), pieces: Vec::new() };
        let mut kept = Vec::new();
        for piece in core {
            let held = self.held(&piece, &anchors);
            // A track alone would only make a wide end of it.
            if held.iter().any(|a| !matches!(a, Anchor::Track(_))) {
                kept.push(piece);
                out.pieces.push(held);
            }
        }
        out.polygons = intersect(&grow(&kept, thin), &union(&self.free(foreign, 0.0), &bars(&spokes, wide)));
        out
    }

    /// Pads of the net on this side, by their number in the scene.
    fn own(&self) -> impl Iterator<Item = (usize, &'a Terminal)> + '_ {
        let pads = self.scene.pads.iter().enumerate();
        pads.filter(|(_, p)| p.net == Some(self.net) && p.on.has(self.layer.index()))
    }

    /// Tracks of the net on this side, by their number in the layout.
    fn tracks(&self) -> impl Iterator<Item = (usize, &'a Track)> + '_ {
        self.l.tracks.iter().enumerate().filter(|(_, t)| t.net == self.net && t.layer == self.layer)
    }

    /// A track without a rim of `thin`.
    fn slim(&self, t: &Track) -> Shape {
        Shape::stroke(t.from, t.to, (t.width_mm - 2.0 * self.thin()).max(0.0))
    }

    /// Half the width of the narrowest neck that an area may have. Curves that err
    /// inwards on both sides must not make it too narrow.
    fn thin(&self) -> f64 {
        self.d.board.rules.track_mm / 2.0 + ERROR_MM
    }

    /// The free area, seen from as far away as the middle of a track must stay.
    fn free(&self, foreign: &[Shape], by: f64) -> Vec<Polygon> {
        let r = &self.d.board.rules;
        let board = place::outline(&self.d.board, r.edge_mm + by + ERROR_MM).polygon(ERROR_MM);
        let around = foreign.iter().cloned().chain(self.rings());
        let mut around: Vec<Polygon> = around.map(|s| s.grown(by).polygon(ERROR_MM).into()).collect();
        if !self.taken.is_empty() {
            around.extend(grow(&self.taken, by));
        }
        subtract(&[board.into()], &around)
    }

    /// Gaps around the pads with holes, for spokes to cross.
    fn rings(&self) -> impl Iterator<Item = Shape> + '_ {
        let clearance = self.d.board.rules.clearance_mm;
        self.own().filter(|(_, p)| self.scene.has_spokes(p)).map(move |(_, p)| p.shape.grown(clearance))
    }

    /// Bars across passages that are too narrow for the area. It would reach into
    /// them from both sides and leave a thread of copper there or a hair of a gap.
    fn barriers(&self, foreign: &[Shape]) -> Vec<Shape> {
        let r = &self.d.board.rules;
        // The rims of other areas follow the same curves and err once more.
        let errors = if self.taken.is_empty() { ERROR_MM } else { 2.0 * ERROR_MM };
        let too_narrow = 2.0 * (self.thin() + errors);
        let rim = place::outline(&self.d.board, r.edge_mm).polygon(ERROR_MM);
        let sides = (0..rim.len()).map(|i| Shape::stroke(rim[i], rim[(i + 1) % rim.len()], 0.0));
        let mut around: Vec<Shape> = foreign.iter().cloned().chain(self.rings()).collect();
        // There is no passage between two sides of the board itself.
        let first_side = around.len();
        around.extend(sides);
        // Nor between two of a place that is left to others.
        // Which rim each of them belongs to.
        let mut rims = vec![0; around.len() - first_side];
        let rims_of_others = around.len();
        let mut end = None;
        for (p, q) in edges(&self.taken) {
            rims.push(rims[rims.len() - 1] + usize::from(end != Some(p)));
            end = Some(q);
            around.push(Shape::stroke(p, q, 0.0));
        }
        let bounds: Vec<Rect> = around.iter().map(Shape::bounds).collect();
        let pieces = copper::pieces(self.d, self.l, self.layer);
        let own: Vec<&Shape> = pieces.iter().filter(|p| p.net == Some(self.net)).map(|p| &p.shape).collect();
        let mut out: Vec<(Shape, [usize; 2])> = Vec::new();
        let across = |a: &Shape, b: &Shape| {
            let (p, q) = a.closest(b)?;
            // Where a track or a via of the net itself lies there is no gap.
            let open = nihilo_geom::length((q.0 - p.0, q.1 - p.1)) < too_narrow && own.iter().all(|s| s.distance_to_segment(p, q) > 0.0);
            open.then(|| Shape::stroke(p, q, r.clearance_mm))
        };
        // A rim is many short sides. A passage along it has one bar where it is narrowest.
        let ring = |j: usize| rims[j - first_side];
        let beside = |j: usize| {
            let first = if j > rims_of_others && ring(j - 1) == ring(j) { j - 1 } else { last_of(&rims, j - first_side) + first_side };
            let next = if j + 1 < around.len() && ring(j + 1) == ring(j) { j + 1 } else { first_of(&rims, j - first_side) + first_side };
            (first, next)
        };
        for (i, a) in around[..first_side].iter().enumerate() {
            let near = bounds[i].grown(too_narrow);
            let sides = (i + 1..around.len()).filter(|j| near.touches(&bounds[*j]));
            let open: BTreeMap<usize, (f64, Shape)> =
                sides.filter_map(|j| Some((j, (a.distance(&around[j]), across(a, &around[j])?)))).collect();
            let narrower = |j: &usize, than: (f64, usize)| open.get(j).is_some_and(|(gap, _)| (*gap, *j) < than);
            for (j, (gap, bar)) in &open {
                // A pad or track in the area of another net has the same rim as that area: what is
                // open between them is only what their curves err by.
                if *j >= rims_of_others && *gap < 4.0 * ERROR_MM {
                    continue;
                }
                if *j >= rims_of_others {
                    let (before, after) = beside(*j);
                    if [before, after].iter().any(|k| k != j && narrower(k, (*gap, *j))) {
                        continue;
                    }
                }
                out.push((bar.clone(), [i, *j]));
            }
        }
        // A bar may leave a narrow passage between itself and a third thing, not between
        // itself and what goes on where it ends.
        let mut more = Vec::new();
        for (bar, ends) in &out {
            let near = bar.bounds().grown(too_narrow);
            let goes_on = |j: usize, end: usize| {
                let one_rim = j >= first_side && end >= first_side && rims[j - first_side] == rims[end - first_side];
                one_rim || around[j].distance(&around[end]) == 0.0
            };
            for j in (0..around.len()).filter(|j| near.touches(&bounds[*j])) {
                if ends.iter().all(|end| !goes_on(j, *end)) && around[j].distance(bar) > 0.0 {
                    more.extend(across(bar, &around[j]));
                }
            }
        }
        out.into_iter().map(|(bar, _)| bar).chain(more).collect()
    }

    /// What an area can be connected with, without a rim of `thin`.
    fn anchors(&self, spokes: &[Spoke]) -> Vec<(Anchor, Shape)> {
        let thin = self.thin();
        let surface = self.own().filter(|(_, p)| !self.scene.has_spokes(p)).map(|(i, p)| (Anchor::Pad(i), p.core(thin)));
        let spokes = spokes.iter().map(|s| (Anchor::Pad(s.pad), Shape::disc(s.from, 0.0)));
        let vias = self.l.vias.iter().enumerate().filter(|(_, v)| v.net == self.net);
        let vias = vias.map(|(i, v)| (Anchor::Via(i), Shape::disc((v.x_mm, v.y_mm), v.diameter_mm - 2.0 * thin)));
        let tracks = self.tracks().map(|(i, t)| (Anchor::Track(i), self.slim(t)));
        surface.chain(spokes).chain(vias).chain(tracks).collect()
    }

    /// The anchors that a piece of the area, still without its rim, is connected
    /// with.
    fn held(&self, piece: &Polygon, anchors: &[(Anchor, Shape)]) -> Vec<Anchor> {
        // A track may lie on the rim of what the area reaches with its own rim. The
        // curves around it err inwards twice.
        let rounding = |a: &Anchor| if matches!(a, Anchor::Track(_)) { 2.0 * ERROR_MM + 1e-4 } else { 0.0 };
        let touches = |(a, s): &&(Anchor, Shape)| distance(std::slice::from_ref(piece), s) <= rounding(a);
        let mut held: Vec<Anchor> = anchors.iter().filter(touches).map(|(a, _)| *a).collect();
        if held.iter().any(|a| !matches!(a, Anchor::Track(_))) {
            let rest = self.own().filter(|(i, p)| !self.scene.has_spokes(p) && !held.contains(&Anchor::Pad(*i)));
            let more: Vec<Anchor> = rest.filter(|(_, p)| self.overlaps(piece, p)).map(|(i, _)| Anchor::Pad(i)).collect();
            held.extend(more);
        }
        held
    }

    /// Whether the rim of an area covers enough of a pad to connect it, although
    /// a track along the rim would not end in the pad. `piece` is the area
    /// without its rim.
    fn overlaps(&self, piece: &Polygon, pad: &Terminal) -> bool {
        let half = self.d.board.rules.track_mm / 2.0;
        let piece = std::slice::from_ref(piece);
        if distance(piece, &pad.shape.grown(half)) > 0.0 {
            return false;
        }
        let local = intersect(piece, &[square(pad.shape.bounds().grown(4.0 * half))]);
        are_one(&grow(&local, half), &[pad.shape.polygon(ERROR_MM).into()], half)
    }

    /// What the area keeps away from, grown by the distance it keeps.
    fn foreign(&self) -> Vec<Shape> {
        let r = &self.d.board.rules;
        let pieces = copper::pieces(self.d, self.l, self.layer);
        let far = |net: Option<NetId>| self.scene.apart.between(net, Some(self.net), self.layer.index());
        let mut out: Vec<Shape> = pieces.iter().filter(|p| p.net != Some(self.net)).map(|p| p.shape.grown(far(p.net))).collect();
        let holes = self.scene.holes.iter().filter(|h| !h.plated || h.net != Some(self.net));
        out.extend(holes.filter_map(|h| Some(h.shape.grown(h.keep?))));
        let vias =
            self.l.vias.iter().filter(|v| v.net != self.net && r.hole_clearance_mm > r.clearance_mm + (v.diameter_mm - v.drill_mm) / 2.0);
        out.extend(vias.map(|v| Shape::disc((v.x_mm, v.y_mm), v.drill_mm).grown(r.hole_clearance_mm)));
        let closed = self.scene.closed.iter().filter(|k| k.pour && k.on.has(self.layer.index()));
        out.extend(closed.map(|k| k.area.grown(CLEAR_OF_KEEPOUT)));
        out
    }

    fn spokes(&self, pad: usize, p: &Terminal, foreign: &[Shape], core: &[Polygon], width: f64) -> Vec<Spoke> {
        let r = &self.d.board.rules;
        let bar = |to: Point| Spoke { pad, from: p.rim(to), to };
        let clear = |to: &Point| {
            let from = bar(*to).from;
            let bar = Shape::stroke(from, *to, width);
            let inside = |q: Point| self.scene.inside(q, width / 2.0);
            contains(core, *to)
                && inside(from)
                && inside(*to)
                && foreign.iter().all(|f| f.distance(&bar) > 0.0)
                && distance(&self.taken, &bar) > 0.0
        };
        // A track that leads from the pad into the area is as good as a spoke, and beside
        // it only a hair of the gap would be left.
        let own = self.tracks().map(|(_, t)| t).filter(|t| {
            let slim = self.slim(t);
            p.shape.distance(&slim) == 0.0 && distance(core, &slim) == 0.0
        });
        let own = own.map(|t| Shape::stroke(t.from, t.to, t.width_mm + 2.0 * HAIR_MM));
        // A via of the net that nearly touches the pad gets a spoke of its own.
        let vias = self.l.vias.iter().filter(|v| v.net == self.net);
        let beside: Vec<Point> = vias
            .filter(|v| (1e-6..HAIR_MM).contains(&p.shape.distance(&Shape::disc((v.x_mm, v.y_mm), v.diameter_mm))))
            .map(|v| (v.x_mm, v.y_mm))
            .filter(clear)
            .collect();
        let own: Vec<Shape> = own.chain(beside.iter().map(|to| Shape::stroke(bar(*to).from, *to, width + 2.0 * HAIR_MM))).collect();
        let needed = |to: &Point| {
            let bar = Shape::stroke(bar(*to).from, *to, width);
            own.iter().all(|t| t.distance(&bar) > 0.0)
        };
        let star = |ends: [Point; 4]| ends.into_iter().filter(clear).filter(needed).collect::<Vec<_>>();
        let [straight, diagonal] = p.spokes(r.clearance_mm + ERROR_MM, r.track_mm).map(star);
        let ends = if straight.len() < 2 && diagonal.len() > straight.len() { diagonal } else { straight };
        ends.into_iter().chain(beside).map(bar).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::route::scene::Kind;
    use super::super::route::trial::{Random, device, lawful, pad, scattered, spread};
    use super::*;
    use crate::layout::route::Care;
    use nihilo_ir::Via;

    /// What leads into an area is connected with it, also a track that is no wider
    /// than the narrowest neck an area may have.
    #[test]
    fn areas_hold_the_thinnest_tracks() {
        let d = device();
        let mut l = Layout { placements: scattered(&d, &mut Random(1)), ..Layout::default() };
        let scene = Scene::new(&d, &l.placements, &Care::default());
        let net = scene.poured.expect("the device has a ground");
        for before in fill(&d, &scene, &l) {
            for polygon in &before.polygons {
                let within = grow(std::slice::from_ref(polygon), -0.5);
                // From outside the board to somewhere in the area.
                let Some(to) = within.first().map(|p| p.outer[0]) else { continue };
                l.tracks.push(Track { net, layer: before.layer, width_mm: d.board.rules.track_mm, from: (-3.0, to.1), to });
            }
        }
        assert!(l.tracks.len() > 1);
        let fills = fill(&d, &scene, &l);
        for (i, t) in l.tracks.iter().enumerate() {
            assert!(fills[t.layer.index()].pieces.iter().any(|p| p.contains(&Anchor::Track(i))), "{t:?}");
        }
    }

    /// The router lays tracks as close to others as an area may come. One that runs
    /// along the rim of an area there belongs to it.
    #[test]
    fn areas_hold_tracks_on_their_rim() {
        let mut d = device();
        d.board.holes.clear();
        let mut scene = Scene::new(&d, &[], &Care::default());
        scene.poured = Some(d.ground);
        let r = &d.board.rules;
        let other = (0..d.nets.len()).find(|n| *n != d.ground).expect("more than one net");
        let apart = (r.power_track_mm + r.track_mm) / 2.0 + r.clearance_mm;
        for turn in 0..24 {
            let (s, c) = nihilo_ir::sin_cos_deg(15.0 * f64::from(turn));
            let at = |x: f64, y: f64| (13.0 + c * x - s * y, 10.5 + s * x + c * y);
            let track = |net, width_mm, from, to| Track { net, layer: Copper(1), width_mm, from, to };
            let along = track(d.ground, r.track_mm, at(-1.0, apart), at(1.0, apart));
            // Around the end of the other track the rim is round.
            let end = track(d.ground, r.track_mm, at(3.0 + apart, 0.0), at(3.0 + apart, 0.0));
            let tracks = vec![track(other, r.power_track_mm, at(-3.0, 0.0), at(3.0, 0.0)), along, end];
            let far = Via { net: d.ground, x_mm: 3.0, y_mm: 3.0, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
            let below = &fill(&d, &scene, &Layout { tracks, vias: vec![far], ..Layout::default() })[1];
            assert_eq!(below.pieces, [[Anchor::Via(0), Anchor::Track(1), Anchor::Track(2)]], "{turn}");
        }
    }

    /// Spokes cross the gap around a pad, but not into what belongs to the area of another net.
    #[test]
    fn spokes_keep_out_of_the_areas_of_others() {
        let mut d = device();
        d.board.holes.clear();
        let mut scene = Scene::new(&d, &[], &Care::default());
        let at = (13.0, 10.5);
        let mut pad = pad(d.ground, at, (1.7, 1.7));
        (pad.kind, pad.on) = (Kind::Hole, crate::layout::route::scene::Sheets::ALL);
        scene.pads = vec![pad];
        let l = Layout::default();
        for i in 0..40 {
            // Its rim comes closer and closer to where the spoke to the right ends.
            let left = at.0 + 0.85 + 0.02 * f64::from(i);
            let taken = vec![square(Rect { min: (left, 4.0), max: (left + 4.0, 17.0) })];
            let f = Filler { d: &d, l: &l, scene: &scene, net: d.ground, layer: Copper::TOP, taken: taken.clone() };
            let area = f.fill();
            assert!(!area.polygons.is_empty());
            let both = nihilo_geom::area(&intersect(&area.polygons, &taken));
            assert!(both < 1e-6, "{both} mm2 at {left}");
        }
    }

    /// On an empty board the area follows the outline, also around the corners.
    #[test]
    fn follows_the_outline() {
        let mut d = device();
        d.board.holes.clear();
        for corner in [0.0, 0.7, 1.0, 1.5, 2.0, 5.0] {
            d.board.corner_mm = corner;
            let mut scene = Scene::new(&d, &[], &Care::default());
            scene.poured = Some(d.ground);
            let r = &d.board.rules;
            let centre = Via { net: d.ground, x_mm: 9.0, y_mm: 9.0, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
            let l = Layout { vias: vec![centre], ..Layout::default() };
            // A disc as wide as a track does not reach into sharp corners.
            let half = r.track_mm / 2.0;
            let ideal = place::outline(&d.board, r.edge_mm + half + 0.02).polygon(1e-4);
            let reached = grow(&[ideal.into()], half);
            for f in fill(&d, &scene, &l) {
                let bare = subtract(&reached, &f.polygons);
                assert!(bare.is_empty(), "corners of {corner} mm: {bare:?}");
            }
        }
    }

    /// The copper of the net does not come so close to itself that it nearly
    /// touches, and is nowhere thinner than a track.
    #[test]
    fn no_threads_and_no_hairs() {
        let d = device();
        let mut rng = Random(4);
        let mut holes = 0;
        for round in 0..36 {
            let placements = if round < 12 { spread(&d, &mut rng) } else { lawful(&d, &mut rng) };
            let mut l = Layout { placements, ..Layout::default() };
            let scene = Scene::new(&d, &l.placements, &Care::default());
            let net = scene.poured.expect("the device has a ground");
            let r = &d.board.rules;
            let mut lay = |tracks: Vec<Track>| {
                let clear = |t: &Track| {
                    let pads = scene.pads.iter().filter(|p| p.on.has(t.layer.index()) && p.net != Some(t.net)).map(|p| p.shape.clone());
                    let others = l.tracks.iter().filter(|o| o.layer == t.layer && o.net != t.net);
                    let mut around = pads.chain(others.map(|o| Shape::stroke(o.from, o.to, o.width_mm)));
                    around.all(|s| s.distance_to_segment(t.from, t.to) >= t.width_mm / 2.0 + r.clearance_mm)
                };
                if tracks.iter().all(clear) {
                    l.tracks.extend(tracks);
                }
            };
            // Tracks of another net side by side, about as far apart as an area needs.
            let other = d.nets.iter().position(|n| n.kind != d.nets[net].kind).expect("a net that is not ground");
            for i in 0..30 {
                let (x, y) = (rng.within(4.0, 20.0), 3.0 + 0.5 * i as f64);
                let gap = 2.0 * r.clearance_mm + r.track_mm + rng.within(-0.03, 0.05) + r.track_mm;
                let track = |x: f64| Track { net: other, layer: Copper(1), width_mm: r.track_mm, from: (x, y), to: (x, y + 0.2) };
                lay(vec![track(x), track(x + gap)]);
            }
            // Tracks of the net itself that cross the gaps around its pads.
            for pad in scene.pads.iter().filter(|p| p.net == Some(net) && p.kind == Kind::Hole) {
                let (dx, dy) = [(1.0, 0.0), (0.0, 1.0), (-0.7, 0.7)][rng.below(3)];
                let from = (pad.at.0 + rng.within(-0.4, 0.4), pad.at.1 + rng.within(-0.4, 0.4));
                let to = (from.0 + 2.0 * dx, from.1 + 2.0 * dy);
                let width_mm = [r.track_mm, r.power_track_mm][rng.below(2)];
                lay(vec![Track { net, layer: Copper(rng.below(2) as u8), width_mm, from, to }]);
            }
            for f in fill(&d, &scene, &l) {
                let copper = union(&f.polygons, &copper::of_net(&d, &l, f.layer, net));
                let shape = |all: &[Polygon]| (all.len(), all.iter().map(|p| p.holes.len()).sum::<usize>());
                let half = r.track_mm / 2.0 - 0.003;
                assert_eq!(shape(&copper), shape(&grow(&copper, -half)), "a thread");
                assert_eq!(shape(&copper), shape(&grow(&copper, 0.05)), "a hair");
                holes += copper.iter().map(|p| p.holes.len()).sum::<usize>();
            }
        }
        assert!(holes > 50, "{holes} holes only");
    }

    /// A strong net goes down through many vias, and ground runs between them.
    #[test]
    fn no_threads_in_a_field_of_vias() {
        let mut d = device();
        d.board.holes.clear();
        let (mut bad, mut webs) = (Vec::new(), 0);
        for seed in 0..200 {
            let mut rng = Random(seed);
            d.board.rules.track_mm = [0.15, 0.2][rng.below(2)];
            d.board.rules.clearance_mm = rng.within(0.13, 0.25);
            let mut l = Layout::default();
            let placements = spread(&d, &mut rng);
            let mut scene = Scene::new(&d, &placements, &Care::default());
            scene.pads.clear();
            scene.holes.clear();
            let net = scene.poured.expect("the device has a ground");
            let other = d.nets.iter().position(|n| n.kind != d.nets[net].kind).expect("a net that is not ground");
            let r = d.board.rules;
            let across = rng.within(0.4, 0.6);
            for _ in 0..400 {
                let (x, y) = (rng.within(6.0, 9.0), rng.within(6.0, 9.0));
                let far = |v: &nihilo_ir::Via| nihilo_geom::length((v.x_mm - x, v.y_mm - y)) >= across + 0.05;
                if l.vias.iter().all(far) {
                    l.vias.push(nihilo_ir::Via { net: other, x_mm: x, y_mm: y, drill_mm: across / 2.0, diameter_mm: across });
                }
            }
            // The strong net and ground run between them as well.
            for i in 0..8 {
                let (from, to) = ((rng.within(5.0, 10.0), rng.within(5.0, 10.0)), (rng.within(5.0, 10.0), rng.within(5.0, 10.0)));
                let (net, width_mm) = if i % 2 == 0 { (other, rng.within(r.track_mm, 0.8)) } else { (net, r.track_mm) };
                let layer = Copper(rng.below(2) as u8);
                let clear = |shape: Shape, of: NetId| of == net || shape.distance_to_segment(from, to) >= width_mm / 2.0 + r.clearance_mm;
                let vias = l.vias.iter().all(|v| clear(Shape::disc((v.x_mm, v.y_mm), v.diameter_mm), v.net));
                if vias && l.tracks.iter().filter(|t| t.layer == layer).all(|t| clear(Shape::stroke(t.from, t.to, t.width_mm), t.net)) {
                    l.tracks.push(Track { net, layer, width_mm, from, to });
                }
            }
            l.vias.push(nihilo_ir::Via { net, x_mm: 15.0, y_mm: 15.0, drill_mm: 0.3, diameter_mm: 0.6 });
            // Beside them stands what is left to the area of another net.
            let blob = |rng: &mut Random| Shape::disc((rng.within(5.0, 10.0), rng.within(5.0, 10.0)), rng.within(0.6, 1.6));
            let blobs: Vec<Polygon> = (0..12).map(|_| blob(&mut rng).polygon(ERROR_MM).into()).collect();
            let own = copper::of_net(&d, &l, Copper(0), net);
            let taken = subtract(&union(&blobs, &[]), &grow(&own, r.clearance_mm + 0.3));
            let beside = Filler { d: &d, l: &l, scene: &scene, net, layer: Copper(0), taken }.fill();
            for f in fill(&d, &scene, &l).iter().filter(|f| f.net == net).chain([&beside]) {
                let copper = union(&f.polygons, &copper::of_net(&d, &l, f.layer, net));
                webs += copper.iter().map(|p| p.holes.len()).sum::<usize>();
                let limit = r.track_mm - 2.0 * NECK_MM;
                let necks = copper.iter().flat_map(|p| cuts(p, limit));
                bad.extend(necks.map(|n| (seed, f.layer, n.mm, n.at())));
            }
        }
        assert!(webs > 300, "{webs} webs only");
        assert!(bad.is_empty(), "{} threads: {bad:?}", bad.len());
    }
}
