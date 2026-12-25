//! The finished board as the rules see it: every piece of copper and every hole
//! with its shape, its net and a name.

use super::fault::Owner;
use nihilo_geom::copper::{self, Hole, Origin};
use nihilo_geom::{Grid, Point, Rect, Shape, TOLERANCE_MM, edges, point_segment, union};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Shortfalls up to this are rounding.
pub const EPS_MM: f64 = 0.0005;
/// Outlines of shapes, where a polygon has to stand for them, are this exact.
const FINE_MM: f64 = 1e-5;
/// Rims have many short edges, and between them long ones.
const CELL_MM: f64 = 0.5;

/// Finds the boxes near a place, by their number.
pub fn grid(boxes: impl Iterator<Item = Rect>) -> Grid {
    let mut grid = Grid::new(CELL_MM);
    for b in boxes {
        grid.insert(b);
    }
    grid
}

/// What a piece of copper is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    Pad(PartId, usize),
    /// Index in the layout.
    Track(usize),
    Via(usize),
    Spot(usize),
    /// Index of the pour, and of the polygon in it.
    Area(usize, usize),
}

pub enum Form<'a> {
    Solid(Shape),
    Area(Area<'a>),
}

pub struct Copper<'a> {
    pub net: Option<NetId>,
    pub what: What,
    pub form: Form<'a>,
    pub bounds: Rect,
}

/// A polygon that finds quickly what of it is near.
pub struct Area<'a> {
    pub polygon: &'a Polygon,
    pub edges: Vec<(Point, Point)>,
    grid: Grid,
    /// Beyond this nothing of it is.
    right: f64,
}

pub struct Scene<'a> {
    pub d: &'a Design,
    pub l: &'a Layout,
    /// By [`nihilo_ir::Copper::index`]: pads, tracks, vias, areas.
    pub copper: Vec<Vec<Copper<'a>>>,
    pub holes: Vec<Hole>,
}

impl<'a> Scene<'a> {
    pub fn new(d: &'a Design, l: &'a Layout) -> Scene<'a> {
        let layer = |layer: nihilo_ir::Copper| -> Vec<Copper<'a>> {
            let solid = copper::pieces(d, l, layer).into_iter().map(|p| {
                let what = match p.origin {
                    Origin::Pad(part, i) => What::Pad(part, i),
                    Origin::Track(i) => What::Track(i),
                    Origin::Via(i) => What::Via(i),
                    Origin::Spot(i) => What::Spot(i),
                    Origin::Screw(_) | Origin::Cutout(_) | Origin::Beyond(_) | Origin::Window(..) => {
                        unreachable!("neither holes nor paste are copper")
                    }
                };
                Copper { net: p.net, what, bounds: p.shape.bounds(), form: Form::Solid(p.shape) }
            });
            let pours = l.pours.iter().enumerate().filter(|(_, p)| p.layer == layer);
            let areas = pours.flat_map(|(i, p)| p.polygons.iter().enumerate().map(move |(k, x)| (i, k, p.net, x)));
            let areas = areas.map(|(i, k, net, polygon)| {
                let area = Area::new(polygon);
                let bounds = Rect::around(polygon.outer.iter().copied()).expect("areas without points are left out");
                Copper { net: Some(net), what: What::Area(i, k), bounds, form: Form::Area(area) }
            });
            solid.chain(areas).collect()
        };
        Scene { d, l, copper: d.board.coppers().map(layer).collect(), holes: copper::holes(d, l) }
    }

    /// All copper of one net on one layer, as areas that do not overlap.
    pub fn of_net(&self, layer: nihilo_ir::Copper, net: NetId) -> Vec<Polygon> {
        let (mut solid, mut poured): (Vec<Polygon>, Vec<Polygon>) = (Vec::new(), Vec::new());
        for c in self.copper[layer.index()].iter().filter(|c| c.net == Some(net)) {
            match &c.form {
                Form::Solid(s) => solid.push(s.polygon(TOLERANCE_MM).into()),
                Form::Area(a) => poured.push(a.polygon.clone()),
            }
        }
        union(&solid, &poured)
    }

    /// Pads of one pin are one thing, connected or not.
    fn pin(&self, w: What) -> Option<PinRef> {
        match w {
            What::Pad(part, i) => self.d.pad_pin(part, &self.d.footprint(part).pads[i]),
            _ => None,
        }
    }

    /// Whether the two may touch: they are the same net, or pads of one pin.
    pub fn related(&self, a: &Copper, b: &Copper) -> bool {
        (a.net.is_some() && a.net == b.net) || a.what == b.what || (self.pin(a.what).is_some() && self.pin(a.what) == self.pin(b.what))
    }

    pub fn owner(&self, c: &Copper) -> Owner {
        match (c.what, c.net) {
            (What::Pad(part, _), _) => Owner::Part(part),
            (What::Area(..), Some(net)) => Owner::Area(net),
            (_, Some(net)) => Owner::Wires(net),
            (_, None) => unreachable!("only pads have no net"),
        }
    }

    pub fn hole_owner(&self, h: &Hole) -> Owner {
        match (h.origin, h.net) {
            (Origin::Pad(part, _), _) => Owner::Part(part),
            (Origin::Screw(i), _) => Owner::Screw(i),
            (Origin::Cutout(_) | Origin::Beyond(_), _) => Owner::Edge,
            (_, Some(net)) => Owner::Wires(net),
            (_, None) => unreachable!("vias have a net"),
        }
    }

    fn net_name(&self, net: Option<NetId>) -> &str {
        net.map_or("no net", |n| &self.d.nets[n].name)
    }

    /// `a track of VBUS`, `pad mcu.PD4 (STATUS)`
    pub fn name(&self, c: &Copper) -> String {
        let net = self.net_name(c.net);
        match c.what {
            What::Pad(part, i) => format!("{} ({net})", pad_name(self.d, part, i)),
            What::Track(_) => format!("a track of {net}"),
            What::Via(_) => format!("a via of {net}"),
            What::Spot(_) => format!("the contact of {net}"),
            What::Area(..) => format!("the area of {net}"),
        }
    }

    pub fn hole_name(&self, h: &Hole) -> String {
        match h.origin {
            Origin::Pad(part, _) if !h.plated => format!("an unplated hole of {}", self.d.parts[part].path),
            Origin::Pad(part, i) => format!("the hole of {}", pad_name(self.d, part, i)),
            Origin::Screw(_) => "a screw hole".into(),
            Origin::Cutout(_) => "a cut-out".into(),
            Origin::Beyond(_) => "the edge of the board".into(),
            _ => format!("the hole of a via of {}", self.net_name(h.net)),
        }
    }

    pub fn subject(&self, c: &Copper) -> Vec<String> {
        let pad = match c.what {
            What::Pad(part, i) => Some(pad_path(self.d, part, i)),
            _ => None,
        };
        pad.into_iter().chain(c.net.map(|n| self.d.nets[n].name.clone())).collect()
    }

    pub fn hole_subject(&self, h: &Hole) -> Vec<String> {
        let pad = match h.origin {
            Origin::Pad(part, i) => Some(pad_path(self.d, part, i)),
            _ => None,
        };
        pad.into_iter().chain(h.net.map(|n| self.d.nets[n].name.clone())).collect()
    }
}

/// `mcu.PD4`, or the part alone for a pad without a pin.
pub fn pad_path(d: &Design, part: PartId, i: usize) -> String {
    d.pad_pin(part, &d.footprint(part).pads[i]).map_or_else(|| d.parts[part].path.clone(), |pin| d.pin_path(pin))
}

/// `pad mcu.PD4`, `pad A4 of usb.j.VBUS`, `pad 7 of usb.j`
pub fn pad_name(d: &Design, part: PartId, i: usize) -> String {
    let (path, num) = (pad_path(d, part, i), &d.footprint(part).pads[i].num);
    let alone = d.pad_pin(part, &d.footprint(part).pads[i]).is_some_and(|pin| {
        let pads = &d.def(pin.part).pins[pin.pin].pads;
        d.footprint(part).pads.iter().filter(|x| pads.contains(&x.num)).count() == 1
    });
    if alone { format!("pad {path}") } else { format!("pad {num} of {path}") }
}

impl Area<'_> {
    pub fn new(polygon: &Polygon) -> Area<'_> {
        let edges: Vec<(Point, Point)> = edges(std::slice::from_ref(polygon)).collect();
        let grid = grid(edges.iter().map(|(a, b)| Rect::around([*a, *b]).expect("two points")));
        let right = polygon.outer.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        Area { polygon, edges, grid, right }
    }

    /// Whether the point is inside or on the rim.
    pub fn contains(&self, p: Point) -> bool {
        // On its way to the right a ray from inside crosses the rim an odd number of times.
        let ray = Rect { min: p, max: (self.right.max(p.0), p.1) };
        let mut inside = false;
        for (s, t) in self.near(&ray) {
            if point_segment(p, s, t) < 1e-9 {
                return true;
            }
            if (s.1 > p.1) != (t.1 > p.1) {
                let left = (t.0 - s.0) * (p.1 - s.1) - (t.1 - s.1) * (p.0 - s.0) > 0.0;
                inside ^= left == (t.1 > s.1);
            }
        }
        inside
    }

    /// Edges that come near a box.
    pub fn near(&self, r: &Rect) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.grid.near(r).into_iter().map(|i| self.edges[i])
    }
}

/// Where two things are closest to each other, and how close: 0 if they touch.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    pub mm: f64,
    pub at: Point,
}

impl Copper<'_> {
    /// The gap to another piece if it is smaller than `limit`.
    pub fn gap(&self, other: &Copper, limit: f64) -> Option<Gap> {
        if !self.bounds.grown(limit).touches(&other.bounds) {
            return None;
        }
        match (&self.form, &other.form) {
            (Form::Solid(a), Form::Solid(b)) => shape_gap(a, b, limit),
            (Form::Area(a), Form::Solid(s)) | (Form::Solid(s), Form::Area(a)) => a.gap(s, limit),
            (Form::Area(a), Form::Area(b)) => area_gap(a, b, limit),
        }
    }

    /// The gap to a hole or to a forbidden place.
    pub fn gap_to(&self, s: &Shape, limit: f64) -> Option<Gap> {
        match &self.form {
            Form::Solid(own) => shape_gap(own, s, limit),
            Form::Area(a) => a.gap(s, limit),
        }
    }

    /// Points whose hull is, or covers, the piece.
    pub fn corners(&self) -> Vec<Point> {
        match &self.form {
            Form::Solid(s) => s.polygon(FINE_MM),
            Form::Area(a) => a.polygon.outer.clone(),
        }
    }
}

impl Area<'_> {
    fn gap(&self, s: &Shape, limit: f64) -> Option<Gap> {
        let near: Vec<(Point, Point)> = self.near(&s.bounds().grown(limit)).collect();
        let mm = near.iter().map(|(a, b)| s.distance_to_segment(*a, *b)).fold(f64::INFINITY, f64::min);
        let middle = middle(s);
        if mm > 0.0 && self.contains(middle) {
            return Some(Gap { mm: 0.0, at: middle });
        }
        (mm < limit).then(|| Gap { mm, at: between(&near, &outline(s)) })
    }
}

/// The middle of a shape. All shapes are symmetric to it, so it is that of the box.
pub fn middle(s: &Shape) -> Point {
    let b = s.bounds();
    ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0)
}

pub fn shape_gap(a: &Shape, b: &Shape, limit: f64) -> Option<Gap> {
    if !a.bounds().grown(limit).touches(&b.bounds()) {
        return None;
    }
    let mm = a.distance(b);
    (mm < limit).then(|| Gap { mm, at: between(&outline(a), &outline(b)) })
}

fn area_gap(a: &Area, b: &Area, limit: f64) -> Option<Gap> {
    let mut best: Option<Gap> = None;
    for (p, q) in &a.edges {
        let around = Rect::around([*p, *q]).expect("two points").grown(limit);
        for (s, t) in b.near(&around) {
            let (u, v) = closest(*p, *q, s, t);
            let mm = (u.0 - v.0).hypot_(u.1 - v.1);
            if mm < limit && best.is_none_or(|g| mm < g.mm) {
                best = Some(Gap { mm, at: ((u.0 + v.0) / 2.0, (u.1 + v.1) / 2.0) });
            }
        }
    }
    if best.is_none() {
        let inside = |a: &Area, b: &Area| b.polygon.outer.first().copied().filter(|p| a.contains(*p));
        best = inside(a, b).or_else(|| inside(b, a)).map(|at| Gap { mm: 0.0, at });
    }
    best
}

pub fn outline(s: &Shape) -> Vec<(Point, Point)> {
    let p = s.polygon(1e-3);
    (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect()
}

/// The point halfway between two outlines where they are closest.
fn between(a: &[(Point, Point)], b: &[(Point, Point)]) -> Point {
    let mut best = (f64::INFINITY, (0.0, 0.0));
    for (p, q) in a {
        for (s, t) in b {
            let (u, v) = closest(*p, *q, *s, *t);
            let mm = (u.0 - v.0).hypot_(u.1 - v.1);
            if mm < best.0 {
                best = (mm, ((u.0 + v.0) / 2.0, (u.1 + v.1) / 2.0));
            }
        }
    }
    best.1
}

/// The closest points of the segments `a`-`b` and `c`-`d`.
pub fn closest(a: Point, b: Point, c: Point, d: Point) -> (Point, Point) {
    let (u, v, w) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1), (c.0 - a.0, c.1 - a.1));
    let det = u.0 * v.1 - u.1 * v.0;
    if det != 0.0 {
        let (s, t) = ((w.0 * v.1 - w.1 * v.0) / det, (w.0 * u.1 - w.1 * u.0) / det);
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            let p = (a.0 + s * u.0, a.1 + s * u.1);
            return (p, p);
        }
    }
    let far = |(p, q): &(Point, Point)| (p.0 - q.0).hypot_(p.1 - q.1);
    feet(a, b, c, d).into_iter().min_by(|x, y| far(x).total_cmp(&far(y))).expect("four pairs")
}

/// The first and the last of the closest points of two segments that do not cross. They
/// differ if the segments run along each other.
pub fn side_by_side(a: Point, b: Point, c: Point, d: Point) -> [(Point, Point); 2] {
    let far = |(p, q): &(Point, Point)| (p.0 - q.0).hypot_(p.1 - q.1);
    let mut all = feet(a, b, c, d).to_vec();
    let least = all.iter().map(far).fold(f64::INFINITY, f64::min);
    all.retain(|x| far(x) <= least + EPS_MM);
    all.sort_by(|x, y| x.0.0.total_cmp(&y.0.0).then(x.0.1.total_cmp(&y.0.1)));
    [all[0], all[all.len() - 1]]
}

/// Each end of two segments with the closest point of the other one.
fn feet(a: Point, b: Point, c: Point, d: Point) -> [(Point, Point); 4] {
    [(a, foot(a, c, d)), (b, foot(b, c, d)), (foot(c, a, b), c), (foot(d, a, b), d)]
}

/// The point of a segment that is closest to `p`.
fn foot(p: Point, a: Point, b: Point) -> Point {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let t = if long > 0.0 { ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / long } else { 0.0 };
    let t = t.clamp(0.0, 1.0);
    let q = (a.0 + t * dx, a.1 + t * dy);
    debug_assert!(((p.0 - q.0).hypot_(p.1 - q.1) - point_segment(p, a, b)).abs() < 1e-9);
    q
}

/// How deep inside the board a point lies; negative outside.
pub fn depth(b: &BoardSpec, p: Point) -> f64 {
    let (w, h) = (b.width_mm / 2.0, b.height_mm / 2.0);
    let c = b.corner_mm.min(w).min(h).max(0.0);
    let (x, y) = ((p.0 - w).abs() - (w - c), (p.1 - h).abs() - (h - c));
    c - if x > 0.0 && y > 0.0 { x.hypot_(y) } else { x.max(y) }
}
