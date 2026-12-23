//! Fills what is left with ground; the rule is under "Pours" in docs/FAB.md.

use super::route::scene::{CLEAR_OF_KEEPOUT, Scene, Terminal};
use nihilo_geom::{Point, Shape, contains, copper, distance, grow, intersect, place, subtract, union};
use nihilo_ir::{Design, Layer, Layout, NetId, Polygon};

/// How far the rim of an area may be from the ideal curve, always inwards.
const ERROR_MM: f64 = 0.005;

/// The copper of one side, and what every connected piece of it touches.
pub struct Fill {
    pub net: Option<NetId>,
    pub layer: Layer,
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

/// The areas of both sides for the tracks and vias of `l`.
pub fn fill(d: &Design, scene: &Scene, l: &Layout) -> [Fill; 2] {
    Layer::ALL.map(|layer| match scene.poured {
        Some(net) => Filler { d, l, scene, net, layer }.fill(),
        None => Fill { net: None, layer, polygons: Vec::new(), pieces: Vec::new() },
    })
}

struct Filler<'a> {
    d: &'a Design,
    l: &'a Layout,
    scene: &'a Scene<'a>,
    net: NetId,
    layer: Layer,
}

/// A bar from a pad with a hole to the copper around it.
struct Spoke {
    pad: usize,
    from: Point,
    to: Point,
}

impl Filler<'_> {
    fn fill(&self) -> Fill {
        let r = &self.d.board.rules;
        let wide = r.power_track_mm.max(r.track_mm);
        // Curves that err inwards on both sides must not make a neck too narrow.
        let thin = r.track_mm / 2.0 + ERROR_MM;
        let foreign = self.foreign();
        let own = || self.scene.pads.iter().enumerate().filter(|(_, p)| p.net == Some(self.net) && p.on[self.layer.index()]);
        let rings: Vec<Shape> = own().filter(|(_, p)| p.through).map(|(_, p)| p.shape.grown(r.clearance_mm)).collect();
        // The free area, seen from as far away as the middle of a track must stay.
        let free = |by: f64| -> Vec<Polygon> {
            let shape = |s: &Shape| Polygon::from(s.grown(by).polygon(ERROR_MM));
            let board = place::outline(&self.d.board, r.edge_mm + by + ERROR_MM).polygon(ERROR_MM);
            subtract(&[board.into()], &foreign.iter().chain(&rings).map(shape).collect::<Vec<_>>())
        };
        let core = free(thin);
        let spokes: Vec<Spoke> = own().filter(|(_, p)| p.through).flat_map(|(i, p)| self.spokes(i, p, &foreign, &core, wide)).collect();
        let bars =
            |width: f64| -> Vec<Polygon> { spokes.iter().map(|s| Shape::stroke(s.from, s.to, width).polygon(ERROR_MM).into()).collect() };
        let core = union(&core, &bars(wide - 2.0 * thin + 1e-4));
        let mut anchors: Vec<(Anchor, Shape)> = own().filter(|(_, p)| !p.through).map(|(i, p)| (Anchor::Pad(i), p.core(thin))).collect();
        anchors.extend(spokes.iter().map(|s| (Anchor::Pad(s.pad), Shape::disc(s.from, 0.0))));
        let vias = self.l.vias.iter().enumerate().filter(|(_, v)| v.net == self.net);
        anchors.extend(vias.map(|(i, v)| (Anchor::Via(i), Shape::disc((v.x_mm, v.y_mm), v.diameter_mm - 2.0 * thin))));
        let tracks = self.l.tracks.iter().enumerate().filter(|(_, t)| t.net == self.net && t.layer == self.layer);
        anchors.extend(tracks.map(|(i, t)| (Anchor::Track(i), Shape::stroke(t.from, t.to, t.width_mm - 2.0 * thin))));
        let mut out = Fill { net: Some(self.net), layer: self.layer, polygons: Vec::new(), pieces: Vec::new() };
        let mut kept = Vec::new();
        for piece in core {
            let held = anchors.iter().filter(|(_, s)| distance(std::slice::from_ref(&piece), s) == 0.0);
            let held: Vec<Anchor> = held.map(|(a, _)| *a).collect();
            // A track alone would only make a wide end of it.
            if held.iter().any(|a| !matches!(a, Anchor::Track(_))) {
                kept.push(piece);
                out.pieces.push(held);
            }
        }
        out.polygons = intersect(&grow(&kept, thin), &union(&free(0.0), &bars(wide)));
        out
    }

    /// What the area keeps away from, grown by the distance it keeps.
    fn foreign(&self) -> Vec<Shape> {
        let r = &self.d.board.rules;
        let pieces = copper::pieces(self.d, self.l, self.layer);
        let mut out: Vec<Shape> = pieces.iter().filter(|p| p.net != Some(self.net)).map(|p| p.shape.grown(r.clearance_mm)).collect();
        out.extend(self.scene.holes.iter().filter(|h| !h.plated).map(|h| h.shape.grown(r.hole_clearance_mm)));
        let closed = self.scene.closed.iter().filter(|k| k.pour && k.on[self.layer.index()]);
        out.extend(closed.map(|k| k.area.grown(CLEAR_OF_KEEPOUT)));
        out
    }

    fn spokes(&self, pad: usize, p: &Terminal, foreign: &[Shape], core: &[Polygon], width: f64) -> Vec<Spoke> {
        let r = &self.d.board.rules;
        let clear = |to: &Point| {
            let bar = Shape::stroke(p.at, *to, width);
            contains(core, *to) && self.scene.inside(*to, width / 2.0) && foreign.iter().all(|f| f.distance(&bar) > 0.0)
        };
        let star = |ends: [Point; 4]| ends.into_iter().filter(clear).collect::<Vec<_>>();
        let [straight, diagonal] = p.spokes(r.clearance_mm + ERROR_MM, r.track_mm).map(star);
        let ends = if straight.len() < 2 && diagonal.len() > straight.len() { diagonal } else { straight };
        ends.into_iter().map(|to| Spoke { pad, from: p.at, to }).collect()
    }
}
