//! What keeps copper away: pads, holes, places without tracks, and what is laid already.

use super::super::route::scene::{CLEAR_OF_KEEPOUT, Kind, Scene, Sheets, VIA_TO_OWN_PAD};
use super::Laid;
use nihilo_geom::{Grid, Point, Rect, Shape};
use nihilo_ir::{Copper, NetId};

/// Size of a cell of the grid.
const CELL_MM: f64 = 1.0;
/// Distances that are exactly kept must not fail by rounding.
const ROUNDING: f64 = 1e-7;

struct Thing {
    shape: Shape,
    on: Sheets,
    /// Nothing of this net keeps away.
    net: Option<NetId>,
    /// How far others stay away; `None` where they may be.
    tracks: Option<f64>,
    vias: Option<f64>,
    /// How far the hole of a via stays away from this hole.
    drills: Option<f64>,
    /// A pad with solder: vias of its own net stay away as well.
    soldered: bool,
    /// Its number in the scene.
    pad: Option<usize>,
    /// Only the middle of a track may not cross it: between pads its rim touches both sides.
    is_gap: bool,
}

pub struct Field<'a> {
    pub s: &'a Scene<'a>,
    things: Vec<Thing>,
    near: Grid,
    /// More than any of them asks for.
    most: f64,
}

impl<'a> Field<'a> {
    pub fn new(s: &'a Scene<'a>, laid: &Laid) -> Field<'a> {
        let r = &s.board.rules;
        let gap = Some(r.clearance_mm);
        let mut things = Vec::new();
        let copper =
            |shape, on, net| Thing { shape, on, net, tracks: gap, vias: gap, drills: None, soldered: false, pad: None, is_gap: false };
        for (i, p) in s.pads.iter().enumerate() {
            // Pairs carry few volts: what their neighbours ask for counts.
            let gap = Some(s.apart.at_via(p.net, p.net));
            let pad = copper(p.shape.clone(), p.on, p.net);
            things.push(Thing { tracks: gap, vias: gap, soldered: p.kind == Kind::Surface, pad: Some(i), ..pad });
        }
        for h in &s.holes {
            let net = h.net.filter(|_| h.plated);
            things.push(Thing {
                tracks: h.keep,
                vias: h.keep,
                drills: Some(r.hole_to_hole_mm),
                ..copper(h.shape.clone(), Sheets::ALL, net)
            });
        }
        for k in &s.closed {
            let keep = |closed: bool| closed.then_some(CLEAR_OF_KEEPOUT);
            things.push(Thing { tracks: keep(k.tracks), vias: keep(k.vias), ..copper(k.area.clone(), k.on, None) });
        }
        for (layer, area) in &s.gaps {
            things.push(Thing {
                tracks: Some(2.0 * ROUNDING),
                vias: None,
                is_gap: true,
                ..copper(area.clone(), Sheets::one(*layer), None)
            });
        }
        for t in &laid.tracks {
            things.push(copper(Shape::stroke(t.from, t.to, t.width_mm), Sheets::one(t.layer), Some(t.net)));
        }
        for v in &laid.vias {
            let at = (v.x_mm, v.y_mm);
            things.push(copper(Shape::disc(at, v.diameter_mm), Sheets::ALL, Some(v.net)));
            let hole = copper(Shape::disc(at, v.drill_mm), Sheets::ALL, Some(v.net));
            things.push(Thing {
                tracks: Some(r.hole_clearance_mm),
                vias: Some(r.hole_clearance_mm),
                drills: Some(r.hole_to_hole_mm),
                ..hole
            });
        }
        let mut near = Grid::new(CELL_MM);
        things.iter().for_each(|t| _ = near.insert(t.shape.bounds()));
        let most = r.clearance_mm.max(r.hole_clearance_mm).max(r.hole_to_hole_mm).max(r.edge_mm).max(VIA_TO_OWN_PAD);
        let most = things.iter().flat_map(|t| [t.tracks, t.vias]).flatten().fold(most, f64::max);
        Field { s, things, near, most }
    }

    fn around(&self, bounds: Rect) -> impl Iterator<Item = &Thing> {
        self.near.near(&bounds.grown(self.most)).into_iter().map(|i| &self.things[i])
    }

    /// Whether both tracks of a pair, with everything that belongs to them, find room in a disc
    /// around `p`. `but` are pads that do not count.
    pub fn takes_pair(&self, layer: usize, p: Point, radius: f64, but: &[usize]) -> bool {
        self.takes_all_but(layer, p, radius, |t| t.pad.is_some_and(|i| but.contains(&i)))
    }

    /// The same with the pads of the two and the places between pads looked at track by track: neither its own pad nor
    /// what only its rim touches keeps one away. `middles` are those of the two tracks here, each with its net.
    pub fn takes_pair_closely(&self, layer: usize, p: Point, radius: f64, middles: [(NetId, Point); 2], width: f64) -> bool {
        let of_pair = |t: &Thing| t.is_gap || t.pad.is_some() && middles.iter().any(|(net, _)| t.net == Some(*net));
        self.takes_all_but(layer, p, radius, of_pair) && middles.iter().all(|(net, at)| self.takes_track(layer, *net, (*at, *at), width))
    }

    fn takes_all_but(&self, layer: usize, p: Point, radius: f64, but: impl Fn(&Thing) -> bool) -> bool {
        let r = Rect { min: p, max: p }.grown(radius);
        self.s.inside(p, radius)
            && self
                .around(r)
                .filter(|t| t.on.has(layer) && !but(t))
                .all(|t| t.tracks.is_none_or(|gap| t.shape.distance_to(p) >= radius + gap - ROUNDING))
    }

    /// Whether a track of this net may lie here.
    pub fn takes_track(&self, layer: usize, net: NetId, (a, b): (Point, Point), width: f64) -> bool {
        let half = width / 2.0;
        let r = Rect::around([a, b]).expect("two points").grown(half);
        let least = |t: &Thing, gap: f64| if t.is_gap { gap } else { half + gap };
        let free = |t: &Thing| t.tracks.is_none_or(|gap| t.shape.distance_to_segment(a, b) >= least(t, gap) - ROUNDING);
        self.s.inside(a, half) && self.s.inside(b, half) && self.around(r).filter(|t| t.on.has(layer) && t.net != Some(net)).all(free)
    }

    /// Whether this line keeps so far from the pads of its own net.
    pub fn is_clear_of_pads(&self, layer: usize, net: NetId, (a, b): (Point, Point), gap: f64) -> bool {
        let own = |t: &&Thing| t.on.has(layer) && t.net == Some(net) && t.pad.is_some();
        self.around(Rect::around([a, b]).expect("two points").grown(gap)).filter(own).all(|t| t.shape.distance_to_segment(a, b) >= gap)
    }

    pub fn takes_via(&self, net: NetId, p: Point) -> bool {
        let r = &self.s.board.rules;
        let (half, hole) = (r.via_mm / 2.0, r.via_drill_mm / 2.0);
        // Copper of others stays away from the hole as well.
        let reach = |gap: f64| (half + gap).max(hole + r.hole_clearance_mm);
        self.s.inside(p, half)
            && self.around(Rect { min: p, max: p }.grown(half.max(hole))).all(|t| {
                let far = t.shape.distance_to(p);
                let own = if t.soldered { half + VIA_TO_OWN_PAD } else { 0.0 };
                let copper = if t.net == Some(net) { own } else { t.vias.map_or(0.0, reach) };
                far >= copper.max(t.drills.map_or(0.0, |gap| hole + gap)) - ROUNDING
            })
    }

    /// Layers of copper of the board.
    pub fn is_on(&self, pad: usize, layer: usize) -> bool {
        self.s.pads[pad].on.has(Copper(layer as u8).index())
    }
}
