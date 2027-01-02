//! The board as the router sees it: pads, holes, places without copper.

use super::Care;
use super::apart::Apart;
use super::lines::Lines;
use super::rooms::{Room, rooms};
use super::sparks::{self, Struck};
use crate::layout::pairs::Laid;
use nihilo_geom::{Point, Shape, classes, place};
use nihilo_ir::*;

/// How far copper on the other side reaches beyond a pad that leads its heat there: about as far as a board is thick. More would take
/// more away from the ground, and vias of the ground have to stay outside.
const ISLAND_MM: f64 = 1.5;
/// Between a via and a pad of its own net: solder must not run into the hole.
pub const VIA_TO_OWN_PAD: f64 = 0.1;
/// Beyond exact contact with a keep-out, where touching would count as inside.
pub const CLEAR_OF_KEEPOUT: f64 = 0.002;
/// Round corners reach the factory and other programs as arcs that they compute
/// anew, or as polygons.
const ROUND_EDGE: f64 = 0.002;
/// Between vias in the pad below a chip; closer ones hardly lead more heat (TI, SLOA122).
const THERMAL_PITCH_MM: f64 = 1.0;
/// What is shorter than this has no direction.
const FLAT: f64 = 1e-6;
/// How far a spoke reaches into the area, so that the two surely become one.
const SPOKE_OVERLAP: f64 = 0.03;

/// Layers of copper, one bit for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheets(pub u8);

impl Sheets {
    pub const ALL: Sheets = Sheets(!0);

    pub fn one(c: Copper) -> Sheets {
        Sheets(1 << c.0)
    }
    pub fn and(self, other: Sheets) -> Sheets {
        Sheets(self.0 | other.0)
    }
    pub fn has(self, layer: usize) -> bool {
        self.0 >> layer & 1 == 1
    }
}

/// What a layer of copper is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Tracks of everybody, and ground where they leave room.
    Signals,
    /// Ground and nothing else: the way back below every signal.
    Ground,
    /// Areas of the supplies. Signals only where there is no other way.
    Supplies,
}

impl Role {
    /// From the component side downwards. Every layer of signals outside has one of ground
    /// or supply below it.
    pub fn of_board(b: &BoardSpec) -> Vec<Role> {
        use Role::{Ground, Signals, Supplies};
        match b.layers {
            4 => vec![Signals, Ground, Supplies, Signals],
            6 => vec![Signals, Ground, Signals, Supplies, Ground, Signals],
            n => vec![Signals; usize::from(n)],
        }
    }
}

pub struct Scene<'a> {
    pub board: &'a BoardSpec,
    /// One for each layer of copper.
    pub roles: Vec<Role>,
    pub pads: Vec<Terminal>,
    pub holes: Vec<Drill>,
    pub closed: Vec<Closed>,
    /// Narrow gaps between neighbouring pads of one part. A track across would
    /// look like a solder bridge, also where the net is the same.
    pub gaps: Vec<(Copper, Shape)>,
    /// As they are laid: a signal with a large current like a supply.
    pub kinds: Vec<NetKind>,
    /// What nets keep between them.
    pub apart: Apart,
    /// By net, whether its areas are joined solidly with pads that have a hole.
    pub solid: Vec<bool>,
    /// The net that fills what is left.
    pub poured: Option<NetId>,
    /// Supplies with an area of their own in the layers for supplies: those with fewer pads
    /// first, the last one gets what the others leave.
    pub supplies: Vec<NetId>,
    /// Set aside on the layers outside for the areas of nets that carry much.
    pub rooms: Vec<Room>,
    /// Around vias that lead the heat of a chip to the other side: what the net has there, if nothing else of it is there.
    pub islands: Vec<(NetId, Copper, Shape)>,
    /// Where sparks come in and what takes them.
    pub sparks: Vec<Struck>,
    /// Where the raster lies.
    pub lines: Lines,
}

/// What holds a terminal in the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Surface,
    /// Areas are joined to it by spokes.
    Hole,
    /// A via in the pad below a chip, there before anything is routed. Areas are joined to
    /// it solidly.
    Via,
    /// A track that was laid before.
    Track,
    /// The same, but drawn by the footprint: nobody has to add it to the vias of the layout.
    Barrel,
}

/// A pad with copper.
pub struct Terminal {
    /// None: connected to nothing.
    pub net: Option<NetId>,
    pub part: PartId,
    /// None: no pin, or its part does not say which.
    pub pin: Option<usize>,
    pub shape: Shape,
    pub at: Point,
    /// In the pad's own frame, which is turned by `rot_deg`.
    pub size: (f64, f64),
    pub rot_deg: f64,
    pub corner: f64,
    pub on: Sheets,
    pub kind: Kind,
    /// Belongs to a part that is made to give off heat.
    pub hot: bool,
    /// Vias of its net may lie in it.
    pub open: bool,
    /// Its copper is a track that comes from here and ends in the middle.
    pub arm: Option<Point>,
}

/// Whether the package itself puts holes into a pad.
fn has_holes(fp: &Footprint, pad: &Pad) -> bool {
    fp.pads.iter().any(|p| p.kind == PadKind::Via && p.num == pad.num)
}

/// Parts rated for more than this want copper to spread their heat.
const HOT_WATTS: f64 = 0.5;

pub struct Drill {
    pub shape: Shape,
    pub plated: bool,
    pub net: Option<NetId>,
    /// How far copper of other nets stays away from it; `None` where the pad around it
    /// keeps them farther away already.
    pub keep: Option<f64>,
}

/// A place without tracks, vias or areas. The pads of `part` are not meant.
pub struct Closed {
    pub area: Shape,
    pub on: Sheets,
    pub tracks: bool,
    pub vias: bool,
    pub pour: bool,
    pub part: Option<PartId>,
}

/// Places from one end of a length to the other, around its middle, about as far apart as
/// vias in a pad should be; none where the length is negative.
fn steps(length: f64) -> Vec<f64> {
    if length < 0.0 {
        return Vec::new();
    }
    let gaps = (length / THERMAL_PITCH_MM + 1e-9).floor();
    (0..=gaps as usize).map(|i| if gaps == 0.0 { 0.0 } else { length * (i as f64 / gaps - 0.5) }).collect()
}

impl Terminal {
    /// Whether it is copper of [`Scene::take`], which nobody moves.
    pub fn is_laid(&self) -> bool {
        self.part == PartId::MAX
    }

    /// The pad without a rim: where the middle of a track may end so that the
    /// track joins the pad in its full width.
    pub fn core(&self, rim: f64) -> Shape {
        let rim = rim.min(0.3 * self.size.0.min(self.size.1));
        let size = (self.size.0 - 2.0 * rim, self.size.1 - 2.0 * rim);
        Shape::rect(self.at, size, self.rot_deg, (self.corner - rim).max(0.0))
    }

    /// Where the way from the middle to a point outside leaves the copper.
    pub fn rim(&self, to: Point) -> Point {
        let at = |t: f64| (self.at.0 + t * (to.0 - self.at.0), self.at.1 + t * (to.1 - self.at.1));
        let (mut near, mut far) = (0.0, 1.0);
        while far - near > 1e-4 {
            let t = (near + far) / 2.0;
            if self.shape.distance_to(at(t)) == 0.0 { near = t } else { far = t }
        }
        at(near)
    }

    /// Where spokes from a pad with a hole meet the area around it: straight
    /// ones, then diagonal ones. The area keeps `clearance` from the pad and is
    /// nowhere narrower than `width`.
    pub fn spokes(&self, clearance: f64, width: f64) -> [[Point; 4]; 2] {
        [0.0, 45.0].map(|turn| {
            std::array::from_fn(|k| {
                let (s, c) = sin_cos_deg(self.rot_deg + turn + 90.0 * k as f64);
                let at = |t: f64| (self.at.0 + t * c, self.at.1 + t * s);
                let (mut near, mut far) = (0.0, self.size.0 + self.size.1 + clearance + width);
                while far - near > 1e-4 {
                    let t = (near + far) / 2.0;
                    if self.shape.distance_to(at(t)) < clearance + width / 2.0 { near = t } else { far = t }
                }
                at(far + SPOKE_OVERLAP)
            })
        })
    }
}

impl<'a> Scene<'a> {
    /// What is there, without what only who looks for ways has to know: that takes longer than all the rest.
    pub fn standing(d: &'a Design, placements: &[Placement]) -> Scene<'a> {
        let mut s = Scene {
            board: &d.board,
            roles: Role::of_board(&d.board),
            pads: Vec::new(),
            holes: Vec::new(),
            closed: Vec::new(),
            gaps: Vec::new(),
            kinds: d
                .nets
                .iter()
                .map(|n| if n.kind == NetKind::Signal && classes::is_heavy(&d.board, &n.class) { NetKind::Power } else { n.kind })
                .collect(),
            apart: Apart::new(d),
            solid: d.nets.iter().map(|n| classes::is_solid(&d.board, &n.class)).collect(),
            poured: None,
            supplies: Vec::new(),
            rooms: Vec::new(),
            islands: Vec::new(),
            sparks: Vec::new(),
            lines: Lines { pitch: 0.0, first: [0.0; 2] },
        };
        for p in placements.iter().filter(|p| p.x_mm.is_finite() && p.y_mm.is_finite() && p.rot_deg.is_finite()) {
            s.part(d, p);
        }
        for h in &d.board.holes {
            let at = (h.x_mm, h.y_mm);
            s.holes.push(Drill {
                shape: Shape::disc(at, h.drill_mm),
                plated: false,
                net: None,
                keep: Some(d.board.rules.hole_clearance_mm),
            });
            let area = Shape::disc(at, h.keepout_mm);
            s.closed.push(Closed { area, on: Sheets::ALL, tracks: true, vias: true, pour: true, part: None });
        }
        for p in placements {
            s.thermal_vias(d, p);
        }
        for shape in place::gone(&d.board) {
            s.holes.push(Drill { shape, plated: false, net: None, keep: Some(d.board.rules.edge_mm) });
        }
        s
    }

    /// `care` says for what room is planned.
    pub fn new(d: &'a Design, placements: &[Placement], care: &Care) -> Scene<'a> {
        let mut s = Scene::standing(d, placements);
        s.poured = s.most_pads(NetKind::Ground);
        if s.roles.contains(&Role::Supplies) {
            let count = s.pad_counts();
            s.supplies = (0..d.nets.len()).filter(|n| d.nets[*n].kind == NetKind::Power && count[*n] > 1).collect();
            s.supplies.sort_by_key(|n| (count[*n], *n));
        }
        // Ground lies there anyway, and an area for supplies on the way takes the heat as well.
        s.islands =
            std::mem::take(&mut s.islands).into_iter().filter(|(net, ..)| s.poured != Some(*net) && !s.supplies.contains(net)).collect();
        s.rooms = rooms(d, &s, care);
        s.sparks = sparks::of(d, &s);
        s.lines = Lines::new(&s);
        s
    }

    /// Copper that was laid before, as pads that are there already.
    pub fn take(&mut self, laid: &Laid) {
        let part = PartId::MAX;
        for t in &laid.tracks {
            let (dx, dy) = (t.to.0 - t.from.0, t.to.1 - t.from.1);
            self.pads.push(Terminal {
                net: Some(t.net),
                part,
                pin: None,
                shape: Shape::stroke(t.from, t.to, t.width_mm),
                at: ((t.from.0 + t.to.0) / 2.0, (t.from.1 + t.to.1) / 2.0),
                size: ((dx * dx + dy * dy).sqrt() + t.width_mm, t.width_mm),
                // Pairs run straight and at 45 degrees.
                rot_deg: match (dx.abs() < FLAT, dy.abs() < FLAT) {
                    (_, true) => 0.0,
                    (true, _) => 90.0,
                    _ if dx * dy > 0.0 => 45.0,
                    _ => 135.0,
                },
                corner: t.width_mm / 2.0,
                on: Sheets::one(t.layer),
                kind: Kind::Track,
                hot: false,
                open: false,
                arm: None,
            });
        }
        for v in &laid.vias {
            let at = (v.x_mm, v.y_mm);
            self.pads.push(Terminal {
                net: Some(v.net),
                part,
                pin: None,
                shape: Shape::disc(at, v.diameter_mm),
                at,
                size: (v.diameter_mm, v.diameter_mm),
                rot_deg: 0.0,
                corner: v.diameter_mm / 2.0,
                on: Sheets::ALL,
                kind: Kind::Via,
                hot: false,
                open: false,
                arm: None,
            });
            let keep = Some(self.board.rules.hole_clearance_mm);
            self.holes.push(Drill { shape: Shape::disc(at, v.drill_mm), plated: true, net: Some(v.net), keep });
        }
    }

    /// What is set aside for areas of other nets than the one that fills what is left.
    pub fn set_aside(&self) -> impl Iterator<Item = (NetId, Copper, &Shape)> {
        let rooms = self.rooms.iter().flat_map(|room| room.areas.iter().map(|(layer, s)| (room.net, *layer, s)));
        rooms.chain(self.islands.iter().map(|(net, layer, s)| (*net, *layer, s))).filter(|(net, ..)| self.poured != Some(*net))
    }

    /// Whether the net that fills what is left does so in this layer.
    pub fn is_poured(&self, layer: usize) -> bool {
        self.poured.is_some() && (self.roles[layer] != Role::Supplies || self.supplies.is_empty())
    }

    /// Whether areas keep a gap around this pad and are joined to it by spokes, so that it can
    /// be soldered. Where much flows they do not: spokes would be the narrowest place.
    pub fn has_spokes(&self, p: &Terminal) -> bool {
        p.kind == Kind::Hole && !p.net.is_some_and(|net| self.solid[net])
    }

    fn part(&mut self, d: &Design, p: &Placement) {
        let fp = d.footprint(p.part);
        let first = self.pads.len();
        for (pad, at, rot_deg) in p.pads(fp) {
            if pad.kind != PadKind::Npth {
                let short = pad.w.min(pad.h);
                self.pads.push(Terminal {
                    net: d.pad_net(p.part, pad),
                    part: p.part,
                    pin: d.pad_pin(p.part, pad).map(|r| r.pin),
                    shape: place::pad(p, pad),
                    at,
                    size: (pad.w, pad.h),
                    rot_deg,
                    corner: match pad.shape {
                        PadShape::Rect => 0.0,
                        PadShape::RoundRect => 0.25 * short,
                        PadShape::Oval | PadShape::Circle => 0.5 * short,
                    },
                    on: if pad.kind.is_plated() { Sheets::ALL } else { Sheets::one(d.board.copper(p.face)) },
                    kind: match pad.kind {
                        PadKind::Tht => Kind::Hole,
                        PadKind::Via => Kind::Barrel,
                        PadKind::Smd | PadKind::Npth => Kind::Surface,
                    },
                    hot: d.def(p.part).ratings.watts.is_some_and(|w| w >= HOT_WATTS),
                    open: self.board.rules.via_drill_mm <= THERMAL_DRILL_MM
                        && classes::takes_vias(d, p.part, pad)
                        && !fp.is_thermal(pad)
                        && !has_holes(fp, pad),
                    arm: None,
                });
            }
            if let Some(shape) = place::hole(p, pad) {
                let r = &self.board.rules;
                let ring = place::pad(p, pad).grown(r.clearance_mm);
                let plated = pad.kind.is_plated();
                let inside = plated && self.board.layers > 2;
                let far = if inside { r.hole_clearance_mm.max(DesignRules::INNER_TO_PAD_HOLE_MM) } else { r.hole_clearance_mm };
                let wide = shape.grown(far).polygon(1e-4).iter().all(|q| ring.distance_to(*q) < 1e-4);
                let net = d.pad_net(p.part, pad).filter(|_| plated);
                self.holes.push(Drill { shape, plated, net, keep: (!plated || !wide).then_some(far) });
            }
        }
        for k in &fp.keepouts {
            let Keepout { tracks, vias, pour, .. } = *k;
            let mut on = Sheets::one(d.board.copper(p.face));
            for layer in d.board.coppers().filter(|c| k.means(p.face, d.board.face(*c))) {
                on = on.and(Sheets::one(layer));
            }
            self.closed.push(Closed { area: place::rect(p, &k.area), on, tracks, vias, pour, part: Some(p.part) });
        }
        self.find_gaps(first, d.board.copper(p.face));
    }

    /// A grid of vias in every pad that leads the heat of a chip into the ground or a supply,
    /// where nothing on the other side is in the way.
    fn thermal_vias(&mut self, d: &Design, p: &Placement) {
        let (fp, r) = (d.footprint(p.part), &self.board.rules);
        if r.via_drill_mm > THERMAL_DRILL_MM {
            return;
        }
        for (pad, at, rot_deg) in p.pads(fp).filter(|(pad, ..)| fp.is_thermal(pad) && fp.is_whole(pad) && !has_holes(fp, pad)) {
            let Some(net) = d.pad_net(p.part, pad).filter(|n| self.kinds[*n] != NetKind::Signal) else { continue };
            let own = place::pad(p, pad);
            let (s, c) = sin_cos_deg(rot_deg);
            let (across, along) = (steps(pad.w - r.via_mm), steps(pad.h - r.via_mm));
            let before = self.pads.len();
            // Pins of their own that touch the pad need their solder; its windows are a part of it.
            let pins: Vec<Shape> = p
                .pads(fp)
                .filter(|(other, ..)| other.num != pad.num && other.kind == PadKind::Smd)
                .map(|(other, ..)| place::pad(p, other))
                .filter(|other| other.distance(&own) < VIA_TO_OWN_PAD)
                .collect();
            for (x, y) in along.iter().flat_map(|y| across.iter().map(move |x| (*x, *y))) {
                // A via beside such a pin moves towards the middle of the pad.
                let spot = |by: f64| (at.0 + by * (c * x - s * y), at.1 + by * (s * x + c * y));
                let spares = |to: &Point| {
                    let hole = Shape::disc(*to, r.via_drill_mm);
                    pins.iter().all(|pin| pin.distance(&hole) >= VIA_TO_OWN_PAD)
                };
                let Some(to) = [1.0, 0.95, 0.9, 0.85, 0.8].map(spot).into_iter().find(spares) else { continue };
                let shape = Shape::disc(to, r.via_mm);
                let clear = |t: &Terminal| {
                    let gap = t.shape.distance(&shape);
                    match t.net == Some(net) {
                        true => t.kind != Kind::Surface || t.part == p.part && t.shape.distance(&own) == 0.0 || gap >= VIA_TO_OWN_PAD,
                        false => gap >= self.apart.at_via(t.net, Some(net)),
                    }
                };
                let drill = Shape::disc(to, r.via_drill_mm);
                let apart = |h: &Drill| {
                    let copper = if h.plated && h.net == Some(net) { None } else { h.keep };
                    h.shape.distance(&drill) >= r.hole_to_hole_mm - 1e-9 && copper.is_none_or(|keep| h.shape.distance(&shape) >= keep)
                };
                let open = |k: &Closed| !k.vias || k.area.distance(&shape) > CLEAR_OF_KEEPOUT;
                if !self.inside(to, r.via_mm / 2.0)
                    || !self.pads.iter().all(clear)
                    || !self.holes.iter().all(apart)
                    || !self.closed.iter().all(open)
                {
                    continue;
                }
                self.pads.push(Terminal {
                    net: Some(net),
                    part: p.part,
                    pin: None,
                    shape,
                    at: to,
                    size: (r.via_mm, r.via_mm),
                    rot_deg: 0.0,
                    corner: r.via_mm / 2.0,
                    on: Sheets::ALL,
                    kind: Kind::Via,
                    hot: false,
                    open: false,
                    arm: None,
                });
                self.holes.push(Drill { shape: drill, plated: true, net: Some(net), keep: Some(r.hole_clearance_mm) });
            }
            if self.pads.len() > before {
                let other = if p.face == Face::Top { Face::Bottom } else { Face::Top };
                self.islands.push((net, d.board.copper(other), own.grown(ISLAND_MM)));
            }
        }
    }

    /// Gaps that no track of another net fits through.
    fn find_gaps(&mut self, first: usize, layer: Copper) {
        let r = &self.board.rules;
        // Where a track just fits it is not for the last digit of a coordinate to shut it out.
        let widest = r.track_mm + 2.0 * r.clearance_mm - 1e-6;
        for i in first..self.pads.len() {
            for j in i + 1..self.pads.len() {
                let (a, b) = (&self.pads[i], &self.pads[j]);
                if a.kind != Kind::Surface || b.kind != Kind::Surface || a.shape.distance(&b.shape) >= widest {
                    continue;
                }
                // Both are parallel: in the frame of the first the gap is a rectangle.
                let (s, c) = sin_cos_deg(a.rot_deg);
                let (dx, dy) = (b.at.0 - a.at.0, b.at.1 - a.at.1);
                let (u, v) = (c * dx + s * dy, c * dy - s * dx);
                let side = |at: f64, size: (f64, f64)| {
                    let (low, high) = ((-size.0 / 2.0).max(at - size.1 / 2.0), (size.0 / 2.0).min(at + size.1 / 2.0));
                    (high > low).then_some(((low + high) / 2.0, high - low))
                };
                let between = |at: f64, own: f64, other: f64| (at.signum() * (own + at.abs() - other) / 2.0, at.abs() - own - other);
                let (across, along) = if u.abs() > v.abs() {
                    (between(u, a.size.0 / 2.0, b.size.0 / 2.0), side(v, (a.size.1, b.size.1)))
                } else {
                    (between(v, a.size.1 / 2.0, b.size.1 / 2.0), side(u, (a.size.0, b.size.0)))
                };
                let Some(along) = along.filter(|_| across.1 > 0.0) else { continue };
                let ((x, y), size) =
                    if u.abs() > v.abs() { ((across.0, along.0), (across.1, along.1)) } else { ((along.0, across.0), (along.1, across.1)) };
                let at = (a.at.0 + c * x - s * y, a.at.1 + s * x + c * y);
                self.gaps.push((layer, Shape::rect(at, size, a.rot_deg, 0.0)));
            }
        }
    }

    fn pad_counts(&self) -> Vec<usize> {
        let mut count = vec![0; self.kinds.len()];
        for n in self.pads.iter().filter_map(|p| p.net) {
            count[n] += 1;
        }
        count
    }

    fn most_pads(&self, kind: NetKind) -> Option<NetId> {
        let count = self.pad_counts();
        let nets = (0..count.len()).filter(|n| self.kinds[*n] == kind && count[*n] > 0);
        nets.max_by_key(|n| (count[*n], std::cmp::Reverse(*n)))
    }

    /// Half the diameter of a via as others see it who keep `clearance` from it: more than
    /// that of its copper where the ring is too thin to keep them off the hole.
    pub fn via_reach(&self) -> f64 {
        let r = &self.board.rules;
        (r.via_mm / 2.0).max(r.via_drill_mm / 2.0 + r.hole_clearance_mm - r.clearance_mm)
    }

    /// Between the middles of vias that share a current: ground inside stays in one piece
    /// between their holes.
    pub fn vias_apart(&self) -> f64 {
        let r = &self.board.rules;
        2.0 * (self.via_reach() + r.clearance_mm) + r.power_track_mm.max(r.track_mm)
    }

    /// Whether a disc of this radius at `p` stays far enough from the edge.
    pub fn inside(&self, p: Point, radius: f64) -> bool {
        let b = self.board;
        let corner = |x: f64, size: f64| x.min(size - x) < b.corner_mm + ROUND_EDGE;
        let curved = b.corner_mm > 0.0 && corner(p.0, b.width_mm) && corner(p.1, b.height_mm);
        let inset = b.rules.edge_mm + radius + if curved { ROUND_EDGE } else { 0.0 };
        let corner = (b.corner_mm - inset).max(0.0);
        let half = (b.width_mm / 2.0 - inset, b.height_mm / 2.0 - inset);
        if half.0 < 0.0 || half.1 < 0.0 {
            return false;
        }
        let corner = corner.min(half.0).min(half.1);
        let dx = ((p.0 - b.width_mm / 2.0).abs() - (half.0 - corner)).max(0.0);
        let dy = ((p.1 - b.height_mm / 2.0).abs() - (half.1 - corner)).max(0.0);
        nihilo_geom::length((dx, dy)) <= corner + 1e-7
    }
}

#[cfg(test)]
mod tests {
    use super::super::trial::{device, pad};
    use super::*;

    /// Between the first and the third of three pins there is room for just the one track that leaves
    /// the second, wherever on the board they stand.
    #[test]
    fn no_gap_lies_across_the_pin_between() {
        let d = device();
        let r = d.board.rules;
        let (wide, pitch) = (0.2, r.track_mm / 2.0 + r.clearance_mm + 0.1);
        for i in 0..200 {
            let mut s = Scene::new(&d, &[], &Care::default());
            let x = 5.0 + 0.1 * f64::from(i);
            s.pads = (0..3).map(|k| pad(k, (x + pitch * k as f64, 5.0), (wide, 0.8))).collect();
            s.gaps.clear();
            s.find_gaps(0, Copper::TOP);
            assert!(s.gaps.iter().all(|(_, gap)| gap.distance_to(s.pads[1].at) > 0.0), "at {x}");
            assert_eq!(s.gaps.len(), 2, "at {x}");
        }
    }
}
