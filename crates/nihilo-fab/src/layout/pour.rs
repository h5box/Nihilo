//! Fills what is left with ground; the rule is under "Pours" in docs/FAB.md.

use super::route::scene::{CLEAR_OF_KEEPOUT, Scene, Terminal};
use nihilo_geom::{Shape, contains, copper, distance, grow, intersect, place, subtract, union};
use nihilo_ir::{Design, Layer, Layout, Polygon, Pour, sin_cos_deg};

/// How far the rim of an area may be from the ideal curve, always inwards.
const ERROR_MM: f64 = 0.005;

/// The areas of both sides for the tracks and vias of `l`.
pub fn pour(d: &Design, l: &Layout) -> Vec<Pour> {
    let scene = Scene::new(d, &l.placements);
    let Some(net) = scene.poured else { return Vec::new() };
    let fill = |layer: Layer| Pour { net, layer, polygons: Filler { d, l, scene: &scene, net, layer }.fill() };
    Layer::ALL.map(fill).into_iter().filter(|p| !p.polygons.is_empty()).collect()
}

struct Filler<'a> {
    d: &'a Design,
    l: &'a Layout,
    scene: &'a Scene<'a>,
    net: usize,
    layer: Layer,
}

impl Filler<'_> {
    fn fill(&self) -> Vec<Polygon> {
        let r = &self.d.board.rules;
        let (thin, wide) = (r.track_mm / 2.0, r.power_track_mm.max(r.track_mm));
        let foreign = self.foreign();
        let own = || self.scene.pads.iter().filter(|p| p.net == Some(self.net) && p.on[self.layer.index()]);
        let rings: Vec<Shape> = own().filter(|p| p.through).map(|p| p.shape.grown(r.clearance_mm)).collect();
        let around = |by: f64| -> Vec<Polygon> {
            let shape = |s: &Shape| Polygon::from(s.grown(by).polygon(ERROR_MM));
            let board = place::outline(&self.d.board, r.edge_mm + by + ERROR_MM).polygon(ERROR_MM);
            subtract(&[board.into()], &foreign.iter().chain(&rings).map(shape).collect::<Vec<_>>())
        };
        // Where the middle of the thinnest allowed copper may be.
        let core = around(thin);
        let spokes: Vec<(Shape, (f64, f64), (f64, f64))> =
            own().filter(|p| p.through).flat_map(|p| self.spokes(p, &foreign, &core, wide)).collect();
        let strokes =
            |width: f64| -> Vec<Polygon> { spokes.iter().map(|(_, a, b)| Shape::stroke(*a, *b, width).polygon(ERROR_MM).into()).collect() };
        let core = union(&core, &strokes(wide - 2.0 * thin + 1e-4));
        let mut anchors: Vec<Shape> = own().filter(|p| !p.through).map(|p| p.core(thin)).collect();
        anchors.extend(spokes.iter().map(|(_, a, _)| Shape::disc(*a, 0.0)));
        let vias = self.l.vias.iter().filter(|v| v.net == self.net);
        anchors.extend(vias.map(|v| Shape::disc((v.x_mm, v.y_mm), v.diameter_mm - 2.0 * thin)));
        let kept: Vec<Polygon> = core.into_iter().filter(|p| anchors.iter().any(|a| distance(std::slice::from_ref(p), a) == 0.0)).collect();
        intersect(&grow(&kept, thin), &union(&around(0.0), &strokes(wide)))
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

    /// Bars from a pad with a hole to the copper around it.
    fn spokes(&self, p: &Terminal, foreign: &[Shape], core: &[Polygon], width: f64) -> Vec<(Shape, (f64, f64), (f64, f64))> {
        let r = &self.d.board.rules;
        let star = |turn: f64| {
            let arm = |k: i32| {
                let (s, c) = sin_cos_deg(p.rot_deg + turn + 90.0 * f64::from(k));
                let at = |t: f64| (p.at.0 + t * c, p.at.1 + t * s);
                let longest = p.size.0.max(p.size.1) + r.clearance_mm + width;
                // First point beyond the gap at which the area can begin.
                let (mut near, mut far) = (0.0, longest);
                while far - near > 1e-4 {
                    let t = (near + far) / 2.0;
                    if p.shape.distance_to(at(t)) < r.clearance_mm + r.track_mm / 2.0 + ERROR_MM { near = t } else { far = t }
                }
                let end = at(far + 0.02);
                let bar = Shape::stroke(p.at, end, width);
                let clear = foreign.iter().all(|f| f.distance(&bar) > 0.0)
                    && self.scene.inside(p.at, width / 2.0)
                    && self.scene.inside(end, width / 2.0);
                (clear && contains(core, end)).then_some((bar, p.at, end))
            };
            (0..4).filter_map(arm).collect::<Vec<_>>()
        };
        let straight = star(0.0);
        if straight.len() >= 2 {
            return straight;
        }
        let diagonal = star(45.0);
        if diagonal.len() > straight.len() { diagonal } else { straight }
    }
}
