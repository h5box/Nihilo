//! Where a part may stand and how well a layout follows the source. The placer,
//! the design rule check and `nihilo check` all ask here, so they agree.

use crate::plug::{self, Way};
use crate::{Point, Rect, Shape, edge, surface};
use nihilo_ir::*;
use std::fmt;

/// Room between pads or body and the courtyard around them: half of what two parts leave
/// between each other.
pub fn excess_mm(b: &BoardSpec) -> f64 {
    b.rules.part_gap_mm / 2.0
}
/// Air between a raised body and what stands below it, and beside each other between
/// bodies of the same height: parts are up to this much larger than their drawing says.
pub const AIR_MM: f64 = 0.3;
/// Thinnest wall of a printed case, also between two openings of its lid.
pub const WALL_MM: f64 = 0.8;
/// Courtyards may touch, so less than this is rounding.
const SLACK_MM: f64 = 0.0005;
/// Shapes with sides on one line are sometimes this far apart when they overlap.
const ROUNDING_MM: f64 = 1e-9;

/// Copper of a pad.
pub fn pad(p: &Placement, pad: &Pad) -> Shape {
    Shape::rect(p.apply((pad.x, pad.y)), (pad.w, pad.h), p.rot_deg, corner(pad))
}

/// Radius of a pad's corners.
pub fn corner(pad: &Pad) -> f64 {
    let short = pad.w.min(pad.h);
    match pad.shape {
        PadShape::Rect => 0.0,
        PadShape::RoundRect => 0.25 * short,
        PadShape::Oval | PadShape::Circle => 0.5 * short,
    }
}

/// The drilled or milled hole of a pad.
pub fn hole(p: &Placement, pad: &Pad) -> Option<Shape> {
    pad.drill.map(|(w, h)| Shape::rect(p.apply((pad.x, pad.y)), (w, h), p.rot_deg, 0.5 * w.min(h)))
}

/// A rectangle of the footprint on the board.
pub fn rect(p: &Placement, r: &RectMm) -> Shape {
    Shape::rect(p.apply(((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)), (r.width(), r.height()), p.rot_deg, 0.0)
}

/// So far from the edge of the board and from screws stands a ceramic capacitor that would
/// crack when the board bends. An estimate: a distributor's forum quotes Kyocera AVX with 0.2
/// inches from the edge, without a word on sizes; we have not seen their own paper. No maker's
/// number is known for screws, where Murata only says as far as possible.
pub const BEND_MM: f64 = 5.0;

/// So far a spark may run through copper from a contact to the part that takes it. An estimate:
/// a track has about 1 nH per millimetre, and with 30 A within a nanosecond (IEC 61000-4-2, 8 kV)
/// each of them adds 30 V, 300 V in all. The papers of the makers say as close as possible and name
/// no number.
pub const SPARK_MM: f64 = 10.0;

/// A net on which sparks come in, with the plugs on it and the parts that take them.
pub struct Struck {
    pub net: NetId,
    pub plugs: Vec<PartId>,
    pub clamps: Vec<PartId>,
}

/// Every net that has both, in the order of the nets.
pub fn struck(d: &Design) -> Vec<Struck> {
    let one = |net: NetId| {
        let of = |is: &dyn Fn(PartId) -> bool| {
            let mut all: Vec<PartId> = d.pins_on(net).map(|(r, _)| r.part).filter(|p| d.def(*p).on_board() && is(*p)).collect();
            all.sort_unstable();
            all.dedup();
            all
        };
        let plug = |p: PartId| d.def(p).class == PartClass::Connector;
        Struck { net, plugs: of(&plug), clamps: of(&|p| !plug(p) && takes_sparks(d, p)) }
    };
    let signals = (0..d.nets.len()).filter(|n| d.nets[*n].kind != NetKind::Ground).map(one);
    signals.filter(|s| !s.plugs.is_empty() && !s.clamps.is_empty()).collect()
}

/// A part to ground whose datasheet names the spark that it takes, or a diode for pulses alone:
/// one that rectifies has a current for ever as well.
fn takes_sparks(d: &Design, part: PartId) -> bool {
    let def = d.def(part);
    let pulses = def.class == PartClass::Diode && def.ratings.peak_amps.is_some() && def.ratings.amps.is_none();
    let grounded = d.parts[part].pins.iter().flatten().any(|n| d.nets[*n].kind == NetKind::Ground);
    grounded && (pulses || def.ratings.esd_contact_volts.is_some())
}

/// Whether a part cracks when the board bends: a capacitor of a ceramic that loses capacitance
/// under voltage, as long as a 1206 or longer. Shorter ones bend with the board.
pub fn is_brittle(d: &Design, part: PartId) -> bool {
    /// A 1206 is 3.2 mm long, less what the makers allow.
    const LONG_MM: f64 = 3.0;
    let ceramic = |e: &Element| e.kind == ElementKind::Capacitor && e.params.get("v_half").is_some_and(|v| *v > 0.0);
    let (x, y, _) = d.body(part).size_mm;
    d.def(part).class == PartClass::Capacitor && d.parts[part].elements.iter().any(ceramic) && x.max(y) >= LONG_MM
}

/// How far the body of a part is from where the board bends: its edge, and what the heads of
/// screws press on.
pub fn from_bend(d: &Design, p: &Placement) -> f64 {
    let body = d.body(p.part);
    let ((w, h, _), (x, y, _)) = (body.size_mm, body.offset_mm);
    let area = rect(p, &RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 });
    let edge = area.polygon(1e-3).into_iter().map(|q| d.board.depth_mm(q.0, q.1)).fold(f64::INFINITY, f64::min);
    let head = |s: &BoardHole| area.distance(&Shape::disc((s.x_mm, s.y_mm), s.keepout_mm));
    d.board.holes.iter().map(head).fold(edge, f64::min)
}

/// The board without a rim of `inset`, or the rectangle around it if its outline is another.
pub fn outline(b: &BoardSpec, inset: f64) -> Shape {
    let size = (b.width_mm - 2.0 * inset, b.height_mm - 2.0 * inset);
    Shape::rect((b.width_mm / 2.0, b.height_mm / 2.0), size, 0.0, b.corner_mm - inset)
}

/// What a cut-out takes from the board.
pub fn cutout(c: &Cutout) -> Shape {
    Shape::rect((c.x_mm, c.y_mm), (c.w_mm, c.h_mm), c.rot_deg, c.corner_mm)
}

/// What lies over the board, in plan.
pub fn loose(b: &LooseBody) -> Shape {
    Shape::rect((b.x_mm, b.y_mm), (b.size_mm.0, b.size_mm.1), b.rot_deg, 0.0)
}

/// Where there is no board within the rectangle around it: what is cut out, and what lies
/// beyond the outline.
pub fn gone(b: &BoardSpec) -> Vec<Shape> {
    b.cutouts.iter().map(cutout).chain(edge::missing(b)).collect()
}

/// The same without an end on one side.
fn outline_open_at(b: &BoardSpec, inset: f64, open: Option<Side>) -> Shape {
    /// Beyond every part.
    const FAR: f64 = 1000.0;
    let more = |side: Side| if open == Some(side) { FAR } else { 0.0 };
    let (x0, x1) = (inset - more(Side::Left), b.width_mm - inset + more(Side::Right));
    let (y0, y1) = (inset - more(Side::Bottom), b.height_mm - inset + more(Side::Top));
    Shape::rect(((x0 + x1) / 2.0, (y0 + y1) / 2.0), (x1 - x0, y1 - y0), 0.0, b.corner_mm - inset)
}

pub fn face(d: &Design, part: PartId) -> Face {
    if d.is_below(part) { Face::Bottom } else { Face::Top }
}

/// The place that the source fixes for a part, if it does.
pub fn fixed(d: &Design, part: PartId) -> Option<Placement> {
    d.parts[part].hints.iter().find_map(|h| match *h {
        PlacementHint::At { x_mm, y_mm, rot_deg } => Some(Placement { part, x_mm, y_mm, rot_deg, face: face(d, part) }),
        PlacementHint::Edge { side, at_mm: Some(along) } => Some(at_edge(d, part, side, along)),
        _ => None,
    })
}

/// The chip that reads the end of a shaft, and the middle of a round board, where that shaft ends:
/// its magnet turns above the chip, and a tenth of a millimetre beside the axis is an error of the
/// angle. None if the source puts the chip somewhere, if there is another that might be meant, and
/// if the shaft goes through the board.
pub fn axis(d: &Design) -> Option<(PartId, Point)> {
    let b = &d.board;
    let middle = (b.width_mm / 2.0, b.height_mm / 2.0);
    let is_round = b.outline.is_empty() && (b.width_mm - b.height_mm).abs() < 1e-9 && b.corner_mm >= middle.0 - 1e-9;
    let reads = |p: &PartId| {
        let def = d.def(*p);
        def.class == PartClass::Sensor && def.ports.iter().any(|x| x.interface == Interface::Shaft)
    };
    let mut all = d.real_parts().map(|(p, _)| p).filter(reads);
    let (part, other) = (all.next()?, all.next());
    let is_given = |h: &PlacementHint| !matches!(h, PlacementHint::Bottom);
    let open = b.cutouts.iter().map(cutout).any(|c| c.distance_to(middle) == 0.0)
        || b.holes.iter().any(|h| Shape::disc((h.x_mm, h.y_mm), h.drill_mm).distance_to(middle) == 0.0);
    (is_round && other.is_none() && !open && !d.parts[part].hints.iter().any(is_given)).then_some((part, middle))
}

/// What parts leave free along the edge of the board: their pads end [`excess_mm`] inside
/// of what they need and have to keep `edge`.
pub fn rim(d: &Design) -> f64 {
    let excess = excess_mm(&d.board);
    (d.board.rules.edge_mm - excess).max(excess)
}

/// Outlines are milled as exactly as this, so nobody can ask more of what stands at one.
pub const MILLED_MM: f64 = 0.2;

/// Why no plug goes into a socket that stands there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shut {
    /// So many millimetres inside the edge it should reach through.
    Inside(f64),
    /// It looks at no edge.
    Away,
}

impl fmt::Display for Shut {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Shut::Inside(mm) => write!(f, "ends {} mm inside", (mm * 1000.0).round() / 1000.0),
            Shut::Away => write!(f, "faces none"),
        }
    }
}

/// Whether a part that has to reach through an edge of the board does not. None if it does, or need not.
pub fn shut(d: &Design, p: &Placement) -> Option<Shut> {
    /// Cosine of one degree.
    const STRAIGHT: f64 = 0.99985;
    /// Places this close are the same.
    const SAME_MM: f64 = 0.001;
    let (b, e) = (&d.board, d.footprint(p.part).edge?);
    let out = match e.faces {
        Side::Left => (-1.0, 0.0),
        Side::Right => (1.0, 0.0),
        Side::Top => (0.0, 1.0),
        Side::Bottom => (0.0, -1.0),
    };
    let at = |mm: f64| p.apply((mm * out.0, mm * out.1));
    let (end, next) = (at(e.offset_mm), at(e.offset_mm + 1.0));
    let sides = [
        ((-1.0, 0.0), Side::Left, end.0, p.y_mm),
        ((1.0, 0.0), Side::Right, b.width_mm - end.0, p.y_mm),
        ((0.0, -1.0), Side::Bottom, end.1, p.x_mm),
        ((0.0, 1.0), Side::Top, b.height_mm - end.1, p.x_mm),
    ];
    let faced = sides.into_iter().find(|((x, y), ..)| (next.0 - end.0) * x + (next.1 - end.1) * y > STRAIGHT);
    let Some((_, side, inside, along)) = faced else { return Some(Shut::Away) };
    // The end of a socket is straight. A round edge counts where the two meet.
    let inside = inside - Dock::new(d, p.part, side).bow(along);
    (inside >= MILLED_MM + SAME_MM).then_some(Shut::Inside(inside))
}

/// How a part stands at a side of the board.
#[derive(Clone, Debug)]
pub struct Dock {
    pub side: Side,
    pub rot_deg: f64,
    /// From its origin to the side, where that is straight.
    reach: f64,
    /// Corners of what has to keep `inset` from the edge: along the side, and towards it.
    corners: Vec<Point>,
    inset: f64,
    /// Of a socket: from where to where it reaches through the edge.
    mouth: Option<(f64, f64)>,
    /// Radius of the board's corners, and the length of the side.
    corner: f64,
    length: f64,
}

impl Dock {
    /// With an [`EdgeMount`] a part reaches through the edge. Without one it stands inside, its
    /// longer side along the edge and unturned if it can be, as close as the rules
    /// let its pads come.
    pub fn new(d: &Design, part: PartId, side: Side) -> Dock {
        let (fp, b) = (d.footprint(part), &d.board);
        let mut p = Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: face(d, part) };
        let upright = matches!(side, Side::Left | Side::Right);
        if let Some(e) = fp.edge {
            let faces = match (e.faces, p.face) {
                (Side::Left, Face::Bottom) => Side::Right,
                (Side::Right, Face::Bottom) => Side::Left,
                (side, _) => side,
            };
            p.rot_deg = (direction(side) - direction(faces)).rem_euclid(360.0);
        } else {
            let c = &fp.courtyard;
            let (across, along) = if upright { (c.width(), c.height()) } else { (c.height(), c.width()) };
            p.rot_deg = if along >= across { 0.0 } else { 90.0 };
        }
        let seen = |(x, y): Point| match side {
            Side::Left => (y, -x),
            Side::Right => (y, x),
            Side::Bottom => (x, -y),
            Side::Top => (x, y),
        };
        let corners_of = |s: &Shape| {
            let b = s.bounds();
            [(b.min.0, b.min.1), (b.min.0, b.max.1), (b.max.0, b.min.1), (b.max.0, b.max.1)].map(seen)
        };
        let body = &d.body(part);
        let ((w, h, _), (x, y, _)) = (body.size_mm, body.offset_mm);
        let body = corners_of(&rect(&p, &RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 }));
        let ends = body.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, c| (m.0.min(c.0), m.1.max(c.0)));
        let (corners, inset): (Vec<Point>, f64) = match fp.edge {
            Some(_) => (fp.pads.iter().flat_map(|x| corners_of(&pad(&p, x))).collect(), b.rules.edge_mm),
            None => (corners_of(&rect(&p, &fp.courtyard)).to_vec(), rim(d)),
        };
        let reach = fp.edge.map_or_else(|| corners.iter().map(|c| c.1).fold(f64::NEG_INFINITY, f64::max) + rim(d), |e| e.offset_mm);
        let length = if upright { b.height_mm } else { b.width_mm };
        Dock { side, rot_deg: p.rot_deg, reach, corners, inset, mouth: fp.edge.map(|_| ends), corner: b.corner_mm, length }
    }

    pub fn is_upright(&self) -> bool {
        matches!(self.side, Side::Left | Side::Right)
    }

    /// From the rectangle around the board to its edge less `inset`, at this place along the side.
    fn arc(&self, at: f64, inset: f64) -> f64 {
        let past = (self.corner - at).max(at - (self.length - self.corner)).max(0.0);
        let within = self.corner - inset;
        if past == 0.0 || within <= 0.0 { inset } else { self.corner - (within * within - past * past).max(0.0).sqrt() }
    }

    /// How far a round side rises above the chord on which a socket ends. Where a side has a straight
    /// piece that is long enough the socket belongs there, and nothing is allowed for a corner.
    pub fn bow(&self, along: f64) -> f64 {
        let Some((from, to)) = self.mouth else { return 0.0 };
        if self.is_straight(to - from) { 0.0 } else { self.arc(along + from, 0.0).max(self.arc(along + to, 0.0)) }
    }

    fn is_straight(&self, wide: f64) -> bool {
        self.length - 2.0 * self.corner >= wide
    }

    /// From the side to the origin of the part, which is `along` from the lower left corner.
    pub fn depth(&self, along: f64) -> f64 {
        let (from, to) = self.corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, c| (m.0.min(c.0), m.1.max(c.0)));
        let (from, to) = self.mouth.map_or((from, to), |m| (from.min(m.0), to.max(m.1)));
        if self.is_straight(to - from) {
            return self.reach;
        }
        let needs = self.corners.iter().map(|c| self.arc(along + c.0, self.inset) + c.1).fold(self.reach, f64::max);
        if self.mouth.is_none() {
            return needs;
        }
        let chord = self.reach + self.bow(along);
        // Its copper has to stay on the board; how far a socket may step back for that is little.
        if needs > chord + MILLED_MM { chord } else { needs.max(chord) }
    }

    /// Where the origin is on a board of this size.
    pub fn at(&self, along: f64, (width, height): (f64, f64)) -> Point {
        let depth = self.depth(along);
        match self.side {
            Side::Left => (depth, along),
            Side::Right => (width - depth, along),
            Side::Bottom => (along, depth),
            Side::Top => (along, height - depth),
        }
    }
}

/// A part at an edge, its origin `along` from the lower left corner.
pub fn at_edge(d: &Design, part: PartId, side: Side, along: f64) -> Placement {
    let dock = Dock::new(d, part, side);
    let (x_mm, y_mm) = dock.at(along, (d.board.width_mm, d.board.height_mm));
    Placement { part, x_mm, y_mm, rot_deg: dock.rot_deg, face: face(d, part) }
}

fn direction(s: Side) -> f64 {
    match s {
        Side::Right => 0.0,
        Side::Top => 90.0,
        Side::Left => 180.0,
        Side::Bottom => 270.0,
    }
}

/// How far inside the edge the pads of a socket end that reaches over it, if that is less
/// than `edge`: then it can stand nowhere.
pub fn short_of_edge(d: &Design, part: PartId) -> Option<f64> {
    let fp = d.footprint(part);
    fp.edge?;
    let at = at_edge(d, part, Side::Bottom, d.board.width_mm / 2.0);
    let inside = fp.pads.iter().map(|p| pad(&at, p).bounds().min.1).fold(f64::INFINITY, f64::min);
    // What can be written, a hundredth at a time.
    let inside = (inside * 100.0 + 1e-6).floor() / 100.0;
    (inside < d.board.rules.edge_mm - SLACK_MM && inside > 0.0).then_some(inside)
}

/// Between a plug and the bodies beside its socket. The case asks for as much.
pub const PLUG_AIR_MM: f64 = 0.2;

/// Why something cannot stand where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clash {
    /// Two parts need the same piece of the board's surface.
    Floor,
    /// They stand on two sides of the board, and one of them needs its place on both.
    Through,
    /// Two bodies meet above the board.
    Body,
    /// One part hides what must be seen, pressed or reached on the other.
    Covered,
    /// Two cables cannot be plugged in at the same time.
    Plugs,
    /// One part stands where the plug of the other passes.
    Barred,
    /// A part is where a screw presses on the board.
    Screw,
    /// A part is too close to the edge of the board, or beyond it.
    Outline,
    /// A part needs room where something lies over the board.
    Loose,
    /// A part reaches over a cut-out, or its pads are too close to one.
    Cutout,
}

impl fmt::Display for Clash {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Clash::Floor => "need the same place on the board",
            Clash::Through => {
                "stand on two sides of the board, and one of them needs its place on both, for its holes or to keep copper away"
            }
            Clash::Body => "run into each other above the board",
            Clash::Covered => "stand one above the other, and the lower one needs an opening in the lid",
            Clash::Plugs => "stand so close at the edge that their plugs do not fit side by side",
            Clash::Barred => "stand so close at the edge that one is in the way of the other's plug",
            Clash::Screw => "is in the way of a screw",
            Clash::Outline => "does not fit inside the edge of the board",
            Clash::Loose => "needs room where something lies over the board",
            Clash::Cutout => "is where a piece is cut out of the board",
        })
    }
}

/// A rectangle of a footprint, its corners rounded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Claim {
    pub area: RectMm,
    pub corner_mm: f64,
}

/// What a part takes up, in the frame of its footprint. That of two parts may
/// touch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Needs {
    /// Of the surface on its own side of the board.
    pub own: Vec<Claim>,
    /// Of the surface on the other side: where its holes come out, and where it bears no copper.
    pub other: Vec<Claim>,
    /// Body in plan, its lower and its upper face, counted from the board.
    pub body: Option<(RectMm, f64, f64)>,
    /// Openings of the lid, and the height each starts at.
    pub open: Vec<(RectMm, f64)>,
}

pub fn needs(d: &Design, part: PartId) -> Needs {
    let (fp, body) = (d.footprint(part), d.body(part));
    let around = |(x, y): Point, (w, h): (f64, f64)| RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
    let (c, excess) = (&fp.courtyard, excess_mm(&d.board));
    let mut n = Needs { own: vec![Claim { area: *c, corner_mm: 0.0 }], ..Needs::default() };
    for x in &fp.pads {
        let area = around((x.x, x.y), (x.w + 2.0 * excess, x.h + 2.0 * excess));
        let room = Claim { area, corner_mm: corner(x) + excess };
        let inside = area.x0 >= c.x0 && area.x1 <= c.x1 && area.y0 >= c.y0 && area.y1 <= c.y1;
        n.own.extend((!inside).then_some(room));
        n.other.extend((x.kind != PadKind::Smd).then_some(room));
    }
    // Where no copper may be on the other side, no part has a pad.
    n.other.extend(fp.keepouts.iter().filter(|k| k.through).map(|k| Claim { area: k.area, corner_mm: 0.0 }));
    // Nothing may hide the mark, wherever it went.
    if let Some(dot) = surface::pin1_dot(d, part) {
        let area = around(dot, (PIN1_DOT_MM, PIN1_DOT_MM));
        let inside = area.x0 >= c.x0 - ROUNDING_MM
            && area.x1 <= c.x1 + ROUNDING_MM
            && area.y0 >= c.y0 - ROUNDING_MM
            && area.y1 <= c.y1 + ROUNDING_MM;
        n.own.extend((d.board.rules.mask_margin_mm > 0.0 && !inside).then_some(Claim { area, corner_mm: PIN1_DOT_MM / 2.0 }));
    }
    let ((bx, by, low), (w, h, height)) = (body.offset_mm, body.size_mm);
    n.body = (height > 0.0).then(|| (around((bx, by), (w, h)), low, low + height));
    let upwards = body.openings.iter().filter(|o| o.kind != OpeningKind::Plug);
    // Of a shaft z is the tip: beside it others may be as high as the body that it comes out of.
    let below = |o: &Opening| if o.kind == OpeningKind::Shaft { body.top_mm() } else { o.at_mm.2 };
    n.open = upwards.map(|o| (around((o.at_mm.0, o.at_mm.1), o.size_mm), below(o))).collect();
    n
}

/// The room a placed part takes: its [`Needs`] on the board.
#[derive(Clone, Debug)]
pub struct Footing {
    pub at: Placement,
    floor: [Vec<Shape>; 2],
    body: Option<(Shape, f64, f64)>,
    open: Vec<(Shape, f64)>,
    /// Of plugs, only with an enclosure: that is open as wide as the package says.
    ways: Vec<(Way, Shape)>,
    /// Lower and upper face of the body, counted from the upper side of the board.
    stands: (f64, f64),
    /// How far its leads come out of the other side.
    leads: f64,
    bounds: Rect,
}

impl Footing {
    pub fn new(d: &Design, at: &Placement) -> Footing {
        let shape = |r: &RectMm, corner: f64| {
            let centre = at.apply(((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0));
            Shape::rect(centre, (r.width() - 2.0 * SLACK_MM, r.height() - 2.0 * SLACK_MM), at.rot_deg, corner - SLACK_MM)
        };
        let n = needs(d, at.part);
        let claimed = |all: &[Claim]| all.iter().map(|c| shape(&c.area, c.corner_mm)).collect();
        let mut floor = [claimed(&n.own), claimed(&n.other)];
        if at.face == Face::Bottom {
            floor.reverse();
        }
        let body = n.body.map(|(plan, low, top)| (shape(&plan, 0.0), low, top));
        let open: Vec<(Shape, f64)> = n.open.iter().map(|(plan, z)| (shape(plan, 0.0), *z)).collect();
        let shapes = floor.iter().flatten().chain(body.iter().map(|b| &b.0)).chain(open.iter().map(|o| &o.0));
        let corners = shapes.map(Shape::bounds).flat_map(|b| [b.min, b.max]);
        let bounds = Rect::around(corners).expect("every part has a courtyard");
        let ways = plug::ways(d, at).filter(|_| d.enclosure.is_some()).map(|w| {
            let (from, to) = w.before((d.board.width_mm, d.board.height_mm));
            let size = (to.0 - from.0 - 2.0 * SLACK_MM, to.1 - from.1 - 2.0 * SLACK_MM);
            (w, Shape::rect(((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0), size, 0.0, 0.0))
        });
        let ways = ways.collect();
        let stands = body.as_ref().map_or((0.0, 0.0), |(_, low, top)| standing(at.face, d.board.thickness_mm, (*low, *top)));
        Footing { at: *at, floor, body, open, ways, stands, leads: d.body(at.part).leads_mm - d.board.thickness_mm, bounds }
    }

    /// The smallest rectangle around everything the part takes up.
    pub fn room(&self) -> Rect {
        self.bounds
    }

    /// What nobody else may stand on, on this side of the board: courtyards, and the room around legs that come through.
    pub fn floor(&self, face: Face) -> &[Shape] {
        &self.floor[face.index()]
    }

    /// How two parts get in each other's way, if they do.
    pub fn clash(&self, other: &Footing) -> Option<Clash> {
        let plugs = self.ways.iter().any(|a| other.ways.iter().any(|b| a.0.shared(&b.0) > 2.0 * SLACK_MM));
        let bars = |of: &Footing, body: &Footing| {
            let Some((plan, ..)) = &body.body else { return false };
            of.ways.iter().any(|(w, before)| w.meets(body.stands) && before.distance(plan) < PLUG_AIR_MM + ROUNDING_MM)
        };
        let barred = bars(self, other) || bars(other, self);
        self.clash_of_bodies(other).or(plugs.then_some(Clash::Plugs)).or(barred.then_some(Clash::Barred))
    }

    fn clash_of_bodies(&self, other: &Footing) -> Option<Clash> {
        if !self.bounds.grown(AIR_MM).touches(&other.bounds) {
            return None;
        }
        if self.floor.iter().zip(&other.floor).any(|(a, b)| a.iter().any(|a| b.iter().any(|b| meet(a, b)))) {
            return Some(if self.at.face == other.at.face { Clash::Floor } else { Clash::Through });
        }
        if self.at.face != other.at.face {
            return None;
        }
        if let (Some((a, a0, a1)), Some((b, b0, b1))) = (&self.body, &other.body)
            && a.distance(b) < air_beside((*a0, *a1), (*b0, *b1)) + ROUNDING_MM
        {
            return Some(Clash::Body);
        }
        let covers = |over: &Footing, under: &Footing| {
            let Some((plan, _, top)) = &over.body else { return false };
            under.open.iter().any(|(opening, z)| top > z && meet(plan, opening))
        };
        (covers(self, other) || covers(other, self)).then_some(Clash::Covered)
    }

    /// Whether it is in the way of something that lies over the board.
    fn meets_loose(&self, l: &LooseBody, thickness_mm: f64) -> bool {
        let (plan, reaches) = (loose(l), (l.above_mm, l.top_mm()));
        let near = |s: &Shape, z: (f64, f64)| s.distance(&plan) < air_beside(z, reaches) + ROUNDING_MM;
        let own = if self.at.face == l.side {
            let hidden = self.open.iter().any(|(s, z)| reaches.1 > *z && meet(s, &plan));
            hidden || self.body.iter().any(|(s, low, top)| near(s, (*low, *top)))
        } else {
            self.leads > 0.0 && self.floor(l.side).iter().any(|s| near(s, (0.0, self.leads)))
        };
        let z = standing(l.side, thickness_mm, reaches);
        own || self.ways.iter().any(|(w, before)| w.meets(z) && before.distance(&plan) < PLUG_AIR_MM + ROUNDING_MM)
    }

    /// Whether the board itself, its edge or its screws, is in the way, or what lies over it.
    pub fn clash_with_board(&self, d: &Design) -> Option<Clash> {
        let b = &d.board;
        let body = self.body.iter().map(|x| &x.0);
        for h in &b.holes {
            let screw = Shape::disc((h.x_mm, h.y_mm), h.keepout_mm);
            if self.floor.iter().flatten().chain(body.clone()).any(|s| meet(s, &screw)) {
                return Some(Clash::Screw);
            }
        }
        let meets = |hole: &Shape| {
            let wide = hole.grown(rim(d));
            self.floor.iter().flatten().any(|s| meet(s, &wide)) || body.clone().any(|s| meet(s, hole))
        };
        if b.cutouts.iter().map(cutout).any(|c| meets(&c)) {
            return Some(Clash::Cutout);
        }
        if b.bodies.iter().any(|l| self.meets_loose(l, b.thickness_mm)) {
            return Some(Clash::Loose);
        }
        // A receptacle may look out over any edge.
        let overhang = d.footprint(self.at.part).edge.is_some() && d.enclosure.is_none();
        let beyond = |hole: &Shape| {
            let wide = hole.grown(rim(d));
            self.floor.iter().flatten().any(|s| meet(s, &wide)) || (!overhang && body.clone().any(|s| meet(s, hole)))
        };
        if edge::missing(b).iter().any(beyond) {
            return Some(Clash::Outline);
        }
        // The outline is convex: what has all its corners inside is inside.
        let within = |s: &Shape, inset: f64| {
            let area = outline(b, inset);
            s.polygon(SLACK_MM).into_iter().all(|p| area.distance_to(p) <= 2.0 * SLACK_MM)
        };
        let fp = d.footprint(self.at.part);
        let room = |out: Option<Side>| {
            let within = |s: &Shape, inset: f64| {
                let area = outline_open_at(b, inset, out);
                s.polygon(SLACK_MM).into_iter().all(|p| area.distance_to(p) <= 2.0 * SLACK_MM)
            };
            // In an enclosure nothing may stick out, not even above the board.
            self.floor.iter().flatten().all(|s| within(s, rim(d))) && (d.enclosure.is_none() || body.clone().all(|s| within(s, 0.0)))
        };
        let fits = if fp.edge.is_some() {
            // It reaches out over one edge on purpose, but copper has to stay on the board.
            // At a slant it faces none, which is a missed wish.
            fp.pads.iter().all(|x| within(&pad(&self.at, x), b.rules.edge_mm))
                && plug::faces(d, &self.at).is_none_or(|side| room(Some(side)))
        } else {
            room(None)
        };
        (!fits).then_some(Clash::Outline)
    }
}

/// Whether a courtyard for which there is no part yet may lie here, as far as edges, cut-outs and screws go: the
/// same as `Footing::clash_with_board` asks of a flat part that belongs to no edge.
pub fn takes_yard(d: &Design, yard: &Shape) -> bool {
    let b = &d.board;
    let area = outline(b, rim(d));
    let wide = yard.grown(rim(d));
    b.holes.iter().all(|h| !meet(yard, &Shape::disc((h.x_mm, h.y_mm), h.keepout_mm)))
        && b.cutouts.iter().map(cutout).chain(edge::missing(b)).all(|gone| !meet(&wide, &gone))
        && yard.polygon(SLACK_MM).into_iter().all(|p| area.distance_to(p) <= 2.0 * SLACK_MM)
}

/// From and to where a body reaches, counted from the upper side of the board. `body` counts
/// from the side it stands on.
pub fn standing(face: Face, thickness_mm: f64, body: (f64, f64)) -> (f64, f64) {
    if face == Face::Bottom { (-thickness_mm - body.1, -thickness_mm - body.0) } else { body }
}

/// How far apart two bodies have to stand that reach from and to these heights: not at all
/// where one is above the other. Less than zero if they never meet.
pub fn air_beside(a: (f64, f64), b: (f64, f64)) -> f64 {
    let above = (b.0 - a.1).max(a.0 - b.1);
    if above >= AIR_MM - SLACK_MM {
        f64::NEG_INFINITY
    } else if above >= 0.0 {
        0.0
    } else {
        AIR_MM
    }
}

fn meet(a: &Shape, b: &Shape) -> bool {
    a.distance(b) < ROUNDING_MM
}

/// All pairs of parts that are in each other's way, and all parts, with `None`,
/// that the board does not leave room for.
pub fn clashes(d: &Design, placements: &[Placement]) -> Vec<(PartId, Option<PartId>, Clash)> {
    let all: Vec<Footing> = placements.iter().map(|p| Footing::new(d, p)).collect();
    let mut out = Vec::new();
    for (i, a) in all.iter().enumerate() {
        out.extend(a.clash_with_board(d).map(|c| (a.at.part, None, c)));
        out.extend(all[i + 1..].iter().filter_map(|b| Some((a.at.part, Some(b.at.part), a.clash(b)?))));
    }
    out
}

/// By how many millimetres a placement misses one of its hints; 0 when it is
/// kept. `other` finds the parts that hints refer to.
pub fn miss(d: &Design, p: &Placement, hint: &PlacementHint, other: impl Fn(PartId) -> Option<Placement>) -> f64 {
    // The corner that is farthest from where it ought to be.
    let off = |to: Placement| {
        let c = &d.footprint(p.part).courtyard;
        let corners = [(c.x0, c.y0), (c.x1, c.y0), (c.x1, c.y1), (c.x0, c.y1)];
        let far = corners.map(|q| (p.apply(q), to.apply(q))).map(|(a, b)| crate::length((a.0 - b.0, a.1 - b.1)));
        far.into_iter().fold(0.0, f64::max)
    };
    let yard = |p: &Placement| rect(p, &d.footprint(p.part).courtyard);
    match *hint {
        PlacementHint::At { x_mm, y_mm, rot_deg } => off(Placement { x_mm, y_mm, rot_deg, ..*p }),
        PlacementHint::Edge { side, at_mm } => {
            let along = if matches!(side, Side::Left | Side::Right) { p.y_mm } else { p.x_mm };
            off(at_edge(d, p.part, side, at_mm.unwrap_or(along)))
        }
        PlacementHint::Near { part, pin, within_mm } => {
            let Some(o) = other(part) else { return 0.0 };
            let gap = match pin {
                Some(pin) => pin_distance(d, p, PinRef { part, pin }, &o),
                None => yard(p).distance(&yard(&o)),
            };
            (gap - within_mm).max(0.0)
        }
        PlacementHint::Away { part, at_least_mm } => match other(part) {
            Some(o) => (at_least_mm - yard(p).distance(&yard(&o))).max(0.0),
            None => 0.0,
        },
        PlacementHint::Feels { .. } => 0.0,
        PlacementHint::Bottom => match p.face {
            Face::Bottom => 0.0,
            Face::Top => d.board.thickness_mm,
        },
    }
}

/// Between the centres of the closest two pads: one of `pin`, and one of the
/// part at `p` that is on the same net.
fn pin_distance(d: &Design, p: &Placement, pin: PinRef, there: &Placement) -> f64 {
    let net = d.parts[pin.part].pins[pin.pin];
    let centres = |at: &Placement, wanted: &dyn Fn(usize) -> bool| -> Vec<Point> {
        let (def, fp) = (d.def(at.part), d.footprint(at.part));
        let pins = def.pins.iter().enumerate().filter(|(i, _)| wanted(*i)).flat_map(|(_, x)| &x.pads);
        pins.flat_map(|n| fp.pads.iter().filter(move |x| x.num == *n)).map(|x| at.apply((x.x, x.y))).collect()
    };
    let to = centres(there, &|i| i == pin.pin);
    let mut from = centres(p, &|i| net.is_some() && d.parts[p.part].pins[i] == net);
    if from.is_empty() {
        from = centres(p, &|_| true);
    }
    let pairs = from.iter().flat_map(|a| to.iter().map(move |b| crate::length((a.0 - b.0, a.1 - b.1))));
    pairs.reduce(f64::min).unwrap_or(0.0)
}

/// Hints a layout does not keep: `(part, index of the hint, millimetres)`.
pub fn misses(d: &Design, layout: &Layout) -> Vec<(PartId, usize, f64)> {
    let mut out = Vec::new();
    for p in &layout.placements {
        for (i, h) in d.parts[p.part].hints.iter().enumerate() {
            let by = miss(d, p, h, |part| layout.placement(part).copied());
            if by > 2.0 * SLACK_MM {
                out.push((p.part, i, by));
            }
        }
    }
    out
}
