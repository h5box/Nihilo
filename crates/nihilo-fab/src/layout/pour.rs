//! Fills what is left with ground; the rule is under "Pours" in docs/FAB.md.

use super::route::scene::{CLEAR_OF_KEEPOUT, Scene, Terminal};
use nihilo_geom::{Point, Rect, Shape, contains, copper, distance, grow, intersect, place, subtract, union};
use nihilo_ir::{Copper, Design, DesignRules, Face, Layout, NetId, Polygon, Track};

/// How far the rim of an area may be from the ideal curve, always inwards.
const ERROR_MM: f64 = 0.005;

/// Narrower than this the gap between a spoke and a track beside it cannot be made.
const HAIR_MM: f64 = 0.12;

/// The copper of one layer, and what every connected piece of it touches.
pub struct Fill {
    pub net: Option<NetId>,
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

/// The areas of every layer for the tracks and vias of `l`, from the component side
/// downwards.
pub fn fill(d: &Design, scene: &Scene, l: &Layout) -> Vec<Fill> {
    let one = |layer| match scene.poured {
        Some(net) => Filler { d, l, scene, net, face: d.board.face(layer), layer }.fill(),
        None => Fill { net: None, layer, polygons: Vec::new(), pieces: Vec::new() },
    };
    d.board.coppers().map(one).collect()
}

/// Whether two pieces of copper that overlap are connected as well as by a track
/// of twice this width.
pub fn are_one(a: &[Polygon], b: &[Polygon], half: f64) -> bool {
    let within = |all: &[Polygon]| grow(all, 0.002 - half);
    let (a, b, both) = (within(a), within(b), within(&union(a, b)));
    let holds = |one: &Polygon, some: &[Polygon]| !intersect(std::slice::from_ref(one), some).is_empty();
    both.iter().any(|one| holds(one, &a) && holds(one, &b))
}

struct Filler<'a> {
    d: &'a Design,
    l: &'a Layout,
    scene: &'a Scene<'a>,
    net: NetId,
    /// None inside of the board, where only what goes through it has copper.
    face: Option<Face>,
    layer: Copper,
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
    fn fill(&self) -> Fill {
        let r = &self.d.board.rules;
        let (thin, wide) = (self.thin(), r.power_track_mm.max(r.track_mm));
        let mut foreign = self.foreign();
        foreign.extend(self.barriers(&foreign));
        let core = self.free(&foreign, thin);
        let through = self.own().filter(|(_, p)| p.through);
        let spokes: Vec<Spoke> = through.flat_map(|(i, p)| self.spokes(i, p, &foreign, &core, wide)).collect();
        // Spokes may be as narrow as a neck: without a rim a thread is left of them.
        let core = union(&core, &bars(&spokes, (wide - 2.0 * thin).max(0.0) + 1e-4));
        let anchors = self.anchors(&spokes);
        let mut out = Fill { net: Some(self.net), layer: self.layer, polygons: Vec::new(), pieces: Vec::new() };
        let mut kept = Vec::new();
        for piece in core {
            let held = self.held(&piece, &anchors);
            // A track alone would only make a wide end of it.
            if held.iter().any(|a| !matches!(a, Anchor::Track(_))) {
                kept.push(piece);
                out.pieces.push(held);
            }
        }
        out.polygons = intersect(&grow(&kept, thin), &union(&self.free(&foreign, 0.0), &bars(&spokes, wide)));
        out
    }

    /// Pads of the net on this layer, by their number in the scene.
    fn own(&self) -> impl Iterator<Item = (usize, &'a Terminal)> + '_ {
        let pads = self.scene.pads.iter().enumerate();
        pads.filter(|(_, p)| p.net == Some(self.net) && p.is_on(self.face))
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
        subtract(&[board.into()], &around.map(|s| s.grown(by).polygon(ERROR_MM).into()).collect::<Vec<_>>())
    }

    /// Gaps around the pads with holes, for spokes to cross.
    fn rings(&self) -> impl Iterator<Item = Shape> + '_ {
        let clearance = self.d.board.rules.clearance_mm;
        self.own().filter(|(_, p)| p.through).map(move |(_, p)| p.shape.grown(clearance))
    }

    /// Bars across passages that are too narrow for the area. It would reach into
    /// them from both sides and leave a thread of copper there or a hair of a gap.
    fn barriers(&self, foreign: &[Shape]) -> Vec<Shape> {
        let r = &self.d.board.rules;
        let too_narrow = 2.0 * (self.thin() + ERROR_MM);
        let rim = place::outline(&self.d.board, r.edge_mm).polygon(ERROR_MM);
        let sides = (0..rim.len()).map(|i| Shape::stroke(rim[i], rim[(i + 1) % rim.len()], 0.0));
        let mut around: Vec<Shape> = foreign.iter().cloned().chain(self.rings()).collect();
        // There is no passage between two sides of the board itself.
        let first_side = around.len();
        around.extend(sides);
        let bounds: Vec<Rect> = around.iter().map(Shape::bounds).collect();
        let pieces = copper::pieces(self.d, self.l, self.layer);
        let own: Vec<&Shape> = pieces.iter().filter(|p| p.net == Some(self.net)).map(|p| &p.shape).collect();
        let mut out = Vec::new();
        for (i, a) in around[..first_side].iter().enumerate() {
            let near = bounds[i].grown(too_narrow);
            for b in (i + 1..around.len()).filter(|j| near.touches(&bounds[*j])).map(|j| &around[j]) {
                let Some((p, q)) = a.closest(b) else { continue };
                // Where a track or a via of the net itself lies there is no gap.
                if (q.0 - p.0).hypot(q.1 - p.1) < too_narrow && own.iter().all(|s| s.distance_to_segment(p, q) > 0.0) {
                    out.push(Shape::stroke(p, q, r.clearance_mm));
                }
            }
        }
        out
    }

    /// What an area can be connected with, without a rim of `thin`.
    fn anchors(&self, spokes: &[Spoke]) -> Vec<(Anchor, Shape)> {
        let thin = self.thin();
        let surface = self.own().filter(|(_, p)| !p.through).map(|(i, p)| (Anchor::Pad(i), p.core(thin)));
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
            let rest = self.own().filter(|(i, p)| !p.through && !held.contains(&Anchor::Pad(*i)));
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
        let mut out: Vec<Shape> = pieces.iter().filter(|p| p.net != Some(self.net)).map(|p| p.shape.grown(r.clearance_mm)).collect();
        let holes = self.scene.holes.iter().filter(|h| !h.plated || h.net != Some(self.net));
        out.extend(holes.filter_map(|h| Some(h.shape.grown(h.keep?))));
        let vias =
            self.l.vias.iter().filter(|v| v.net != self.net && r.hole_clearance_mm > r.clearance_mm + (v.diameter_mm - v.drill_mm) / 2.0);
        out.extend(vias.map(|v| Shape::disc((v.x_mm, v.y_mm), v.drill_mm).grown(r.hole_clearance_mm)));
        if self.face.is_none() {
            let pads = self.scene.holes.iter().filter(|h| h.plated && h.net != Some(self.net));
            out.extend(pads.map(|h| h.shape.grown(r.hole_clearance_mm.max(DesignRules::INNER_TO_PAD_HOLE_MM))));
        }
        // Where no copper at all may be under a part, none is inside of the board either.
        let closed = self.scene.closed.iter().filter(|k| k.pour && self.face.map_or(k.tracks && k.vias, |f| k.on[f.index()]));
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
            contains(core, *to) && inside(from) && inside(*to) && foreign.iter().all(|f| f.distance(&bar) > 0.0)
        };
        // A track that leads from the pad into the area is as good as a spoke, and beside
        // it only a hair of the gap would be left.
        let own = self.tracks().map(|(_, t)| t).filter(|t| {
            let slim = self.slim(t);
            p.shape.distance(&slim) == 0.0 && distance(core, &slim) == 0.0
        });
        let own: Vec<Shape> = own.map(|t| Shape::stroke(t.from, t.to, t.width_mm + 2.0 * HAIR_MM)).collect();
        let needed = |to: &Point| {
            let bar = Shape::stroke(bar(*to).from, *to, width);
            own.iter().all(|t| t.distance(&bar) > 0.0)
        };
        let star = |ends: [Point; 4]| ends.into_iter().filter(clear).filter(needed).collect::<Vec<_>>();
        let [straight, diagonal] = p.spokes(r.clearance_mm + ERROR_MM, r.track_mm).map(star);
        let ends = if straight.len() < 2 && diagonal.len() > straight.len() { diagonal } else { straight };
        ends.into_iter().map(bar).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::route::trial::{Random, device, lawful, scattered, spread};
    use super::*;
    use nihilo_ir::Via;

    /// What leads into an area is connected with it, also a track that is no wider
    /// than the narrowest neck an area may have.
    #[test]
    fn areas_hold_the_thinnest_tracks() {
        let d = device();
        let mut l = Layout { placements: scattered(&d, &mut Random(1)), ..Layout::default() };
        let scene = Scene::new(&d, &l.placements);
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
        let mut scene = Scene::new(&d, &[]);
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
            let fills = fill(&d, &scene, &Layout { tracks, vias: vec![far], ..Layout::default() });
            let below = &fills[1];
            assert_eq!(below.pieces, [[Anchor::Via(0), Anchor::Track(1), Anchor::Track(2)]], "{turn}");
        }
    }

    /// On an empty board the area follows the outline, also around the corners.
    #[test]
    fn follows_the_outline() {
        let mut d = device();
        d.board.holes.clear();
        for corner in [0.0, 0.7, 1.0, 1.5, 2.0, 5.0] {
            d.board.corner_mm = corner;
            let mut scene = Scene::new(&d, &[]);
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
            let scene = Scene::new(&d, &l.placements);
            let net = scene.poured.expect("the device has a ground");
            let r = &d.board.rules;
            let mut lay = |tracks: Vec<Track>| {
                let clear = |t: &Track| {
                    let pads = scene.pads.iter().filter(|p| p.on[t.layer.index()] && p.net != Some(t.net)).map(|p| p.shape.clone());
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
            for pad in scene.pads.iter().filter(|p| p.net == Some(net) && p.through) {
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
}
