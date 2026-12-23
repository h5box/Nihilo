//! The board as the search sees it: things that need room, wires between their
//! contacts, wishes.

use super::room::{Block, blocks};
use nihilo_geom::Point;
use nihilo_geom::place::{self, Claim, EXCESS_MM};
use nihilo_ir::*;

/// Where an item stands: its origin and how many quarter turns it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub turn: usize,
}

/// A pad, seen from the origin of its part.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub at: Point,
    /// Direction in which a track leaves it. A target behind the pad costs a way
    /// around the part, `depth` at most.
    pub out: Point,
    pub depth: f64,
}

/// An item in one of its four orientations, seen from its origin.
#[derive(Clone, Debug)]
pub struct Stance {
    /// Needed surface, per layer.
    pub floor: [Vec<Block>; 2],
    pub body: Vec<Block>,
    /// Openings in the lid, and the height each starts at.
    pub open: Vec<(Block, f64)>,
    pub yard: Vec<Block>,
    pub copper: Vec<Block>,
    pub contacts: Vec<Contact>,
    /// Around all of them.
    pub hull: Block,
}

#[derive(Clone, Debug)]
pub enum Freedom {
    /// The source says where.
    Fixed(Placement),
    /// It slides along one of these edges.
    Edge(Vec<Rail>),
    Free,
}

/// Places at an edge: `start`, moved along it.
#[derive(Clone, Copy, Debug)]
pub struct Rail {
    pub start: Pose,
    pub upright: bool,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub part: PartId,
    pub freedom: Freedom,
    pub layer: Layer,
    pub stances: [Stance; 4],
    /// Lower and upper face of the body.
    pub body: (f64, f64),
    /// It reaches over the edge of the board on purpose.
    pub reaches_out: bool,
    /// Small enough to stand in a row with others.
    pub small: bool,
    /// Room that routing wants around it.
    pub apron: f64,
}

/// What two items have to do with each other.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pair {
    /// Both need the surface of this layer.
    pub floor: [bool; 2],
    pub bodies: bool,
    /// The first may hide an opening of the second, and the other way round.
    pub covers: [bool; 2],
    /// Wished gap between the two.
    pub apart: f64,
    /// They look good in line.
    pub row: bool,
}

#[derive(Clone, Debug)]
pub struct Net {
    /// Item and contact.
    pub ends: Vec<(usize, usize)>,
}

/// What ties two items together besides wires.
#[derive(Clone, Debug)]
pub struct Tie {
    pub a: usize,
    pub b: usize,
    pub kind: TieKind,
}

#[derive(Clone, Debug)]
pub enum TieKind {
    /// At most so far from the closest of these contacts of `a` to that of `b`.
    Reach {
        from: Vec<usize>,
        to: Vec<usize>,
        limit: f64,
    },
    /// Gap between the courtyards.
    Close {
        limit: f64,
    },
    Away {
        limit: f64,
    },
    /// The way of a current from `b` through `a` and back.
    Loop {
        out: (Vec<usize>, Vec<usize>),
        back: (Vec<usize>, Vec<usize>),
        weight: f64,
    },
}

pub struct Board {
    pub width: f64,
    pub height: f64,
    corner: f64,
    edge: f64,
    screws: Vec<(Point, f64)>,
    /// Nothing may stick out, not even above the board.
    enclosed: bool,
}

pub struct Model<'a> {
    pub d: &'a Design,
    pub items: Vec<Item>,
    pub board: Board,
    pub nets: Vec<Net>,
    pub nets_of: Vec<Vec<usize>>,
    pub ties: Vec<Tie>,
    pub ties_of: Vec<Vec<usize>>,
    pairs: Vec<Pair>,
}

impl<'a> Model<'a> {
    pub fn new(d: &'a Design) -> Model<'a> {
        let items: Vec<Item> = d.real_parts().map(|(part, _)| Item::new(d, part)).collect();
        let index = |part: PartId| items.iter().position(|i| i.part == part);
        let nets = nets(d, &index);
        let ties = ties(d, &index);
        let mut nets_of = vec![Vec::new(); items.len()];
        for (n, net) in nets.iter().enumerate() {
            for (item, _) in &net.ends {
                if nets_of[*item].last() != Some(&n) {
                    nets_of[*item].push(n);
                }
            }
        }
        let mut ties_of = vec![Vec::new(); items.len()];
        for (i, t) in ties.iter().enumerate() {
            ties_of[t.a].push(i);
            ties_of[t.b].push(i);
        }
        let mut m = Model { d, board: Board::new(d), nets, nets_of, ties, ties_of, pairs: Vec::new(), items };
        let n = m.items.len();
        m.pairs = (0..n * n).map(|k| m.relation(k / n, k % n)).collect();
        m
    }

    pub fn pair(&self, a: usize, b: usize) -> &Pair {
        &self.pairs[a * self.items.len() + b]
    }

    fn relation(&self, a: usize, b: usize) -> Pair {
        let (i, j) = (&self.items[a], &self.items[b]);
        let fixed = |i: &Item| matches!(i.freedom, Freedom::Fixed(_));
        if a == b || (fixed(i) && fixed(j)) {
            return Pair::default();
        }
        let same_side = i.layer == j.layer;
        let (s, t) = (&i.stances[0], &j.stances[0]);
        let near = |k: usize| !s.floor[k].is_empty() && !t.floor[k].is_empty();
        let hides = |over: &Item, under: &Item| {
            same_side && !over.stances[0].body.is_empty() && under.stances[0].open.iter().any(|(_, z)| over.body.1 > *z)
        };
        let air = (j.body.0 - i.body.1).max(i.body.0 - j.body.1);
        let tied = self.ties_of[a].iter().any(|t| {
            let t = &self.ties[*t];
            (t.a == b || t.b == b) && matches!(t.kind, TieKind::Reach { .. })
        });
        Pair {
            floor: [near(0), near(1)],
            bodies: same_side && !s.body.is_empty() && !t.body.is_empty() && air < place::AIR_MM - 0.0005,
            covers: [hides(i, j), hides(j, i)],
            apart: if !same_side || tied { 0.0 } else { i.apron + j.apron },
            row: same_side && i.small && j.small && !tied,
        }
    }
}

impl Item {
    fn new(d: &Design, part: PartId) -> Item {
        let (fp, needs) = (d.footprint(part), place::needs(d, part));
        let freedom = Freedom::of(d, part);
        let base = match &freedom {
            Freedom::Fixed(p) => p.rot_deg,
            _ => 0.0,
        };
        let layer = place::layer(d, part);
        let stances = [0.0, 90.0, 180.0, 270.0].map(|turn| {
            let at = Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: (base + turn).rem_euclid(360.0), layer };
            Stance::new(d, &at, &needs)
        });
        let c = &fp.courtyard;
        let pads = fp.pads.len();
        let small = c.width().max(c.height()) < 6.0 && pads <= 3;
        let apron = match pads {
            0..=2 => 0.15,
            3..=6 => 0.3,
            _ => 0.6,
        };
        let body = needs.body.map_or((0.0, 0.0), |(_, low, top)| (low, top));
        Item { part, freedom, layer, stances, body, reaches_out: fp.edge.is_some(), small, apron }
    }

    pub fn is_fixed(&self) -> bool {
        matches!(self.freedom, Freedom::Fixed(_))
    }

    pub fn placement(&self, p: &Pose) -> Placement {
        match self.freedom {
            Freedom::Fixed(at) => at,
            _ => Placement { part: self.part, x_mm: p.x, y_mm: p.y, rot_deg: 90.0 * p.turn as f64, layer: self.layer },
        }
    }
}

impl Freedom {
    fn of(d: &Design, part: PartId) -> Freedom {
        if let Some(p) = place::fixed(d, part) {
            return Freedom::Fixed(p);
        }
        let rail = |side: Side| {
            let p = place::at_edge(d, part, side, 0.0);
            let start = Pose { x: p.x_mm, y: p.y_mm, turn: (p.rot_deg / 90.0) as usize % 4 };
            Rail { start, upright: matches!(side, Side::Left | Side::Right) }
        };
        let wished = d.parts[part].hints.iter().find_map(|h| match h {
            PlacementHint::Edge { side, .. } => Some(*side),
            _ => None,
        });
        match wished {
            Some(side) => Freedom::Edge(vec![rail(side)]),
            // A socket belongs to an edge, also when nobody says so.
            None if d.footprint(part).edge.is_some() => {
                Freedom::Edge([Side::Bottom, Side::Right, Side::Top, Side::Left].map(rail).to_vec())
            }
            None => Freedom::Free,
        }
    }
}

impl Stance {
    fn new(d: &Design, at: &Placement, needs: &place::Needs) -> Stance {
        let fp = d.footprint(at.part);
        let sharp = |area: &RectMm| blocks(at, &Claim { area: *area, corner_mm: 0.0 });
        let claimed = |all: &[Claim]| all.iter().flat_map(|c| blocks(at, c)).collect::<Vec<Block>>();
        let mut floor = [claimed(&needs.own), claimed(&needs.other)];
        if at.layer == Layer::Bottom {
            floor.reverse();
        }
        let body: Vec<Block> = needs.body.iter().flat_map(|(plan, ..)| sharp(plan)).collect();
        let open: Vec<(Block, f64)> = needs.open.iter().flat_map(|(plan, z)| sharp(plan).into_iter().map(|b| (b, *z))).collect();
        let copper = fp.pads.iter().flat_map(|p| {
            let area = RectMm { x0: p.x - p.w / 2.0, y0: p.y - p.h / 2.0, x1: p.x + p.w / 2.0, y1: p.y + p.h / 2.0 };
            blocks(at, &Claim { area, corner_mm: if p.shape == PadShape::Rect { 0.0 } else { p.w.min(p.h) / 2.0 } })
        });
        let all = floor.iter().flatten().chain(&body).chain(open.iter().map(|(b, _)| b));
        let hull = all.copied().reduce(Block::around).expect("every part has a courtyard");
        let turned = |v: Point| {
            let (o, p) = (at.apply((0.0, 0.0)), at.apply(v));
            (p.0 - o.0, p.1 - o.1)
        };
        let ways = ways_out(fp);
        let contact = |(p, (out, depth)): (&Pad, &(Point, f64))| Contact { at: at.apply((p.x, p.y)), out: turned(*out), depth: *depth };
        let contacts = fp.pads.iter().zip(&ways).map(contact).collect();
        Stance { floor, body, open, yard: sharp(&fp.courtyard), copper: copper.collect(), contacts, hull }
    }
}

/// For every pad the direction in which tracks leave it, and how far it is
/// across the part the other way.
fn ways_out(fp: &Footprint) -> Vec<(Point, f64)> {
    const FLUSH: f64 = 0.1;
    let copper = fp.pads.iter().filter(|p| p.kind != PadKind::Npth);
    let around = copper.map(|p| Block::new((p.x - p.w / 2.0, p.y - p.h / 2.0), (p.x + p.w / 2.0, p.y + p.h / 2.0), 0.0));
    let Some(all) = around.reduce(Block::around) else { return vec![((0.0, 0.0), 0.0); fp.pads.len()] };
    let way = |p: &Pad| {
        let (left, right) = (p.x - p.w / 2.0 - all.x0 < FLUSH, all.x1 - p.x - p.w / 2.0 < FLUSH);
        let (low, high) = (p.y - p.h / 2.0 - all.y0 < FLUSH, all.y1 - p.y - p.h / 2.0 < FLUSH);
        let mut x = f64::from(right) - f64::from(left);
        let mut y = f64::from(high) - f64::from(low);
        // A long pad in a corner belongs to the row it stands across.
        if x != 0.0 && y != 0.0 && p.w != p.h {
            if p.w > p.h { y = 0.0 } else { x = 0.0 }
        }
        let l = (x * x + y * y).sqrt().max(1.0);
        ((x / l, y / l), if x != 0.0 { all.width() } else { all.height() })
    };
    fp.pads.iter().map(way).collect()
}

/// Indices of the pads that carry a pin.
fn pads_of(d: &Design, part: PartId, pin: usize) -> Vec<usize> {
    let names = &d.def(part).pins[pin].pads;
    let fp = d.footprint(part);
    (0..fp.pads.len()).filter(|i| names.contains(&fp.pads[*i].num)).collect()
}

/// Pads of a part on a net.
fn pads_on(d: &Design, part: PartId, net: Option<NetId>) -> Vec<usize> {
    let pins = d.parts[part].pins.iter().enumerate().filter(|(_, n)| n.is_some() && **n == net);
    pins.flat_map(|(pin, _)| pads_of(d, part, pin)).collect()
}

/// Ground is left out: it becomes an area that is close to everything.
fn nets(d: &Design, index: &dyn Fn(PartId) -> Option<usize>) -> Vec<Net> {
    let ends = |net: &nihilo_ir::Net| -> Vec<(usize, usize)> {
        let pins = net.pins.iter().filter_map(|r| Some((index(r.part)?, *r)));
        let mut ends: Vec<(usize, usize)> =
            pins.flat_map(|(item, r)| pads_of(d, r.part, r.pin).into_iter().map(move |p| (item, p))).collect();
        ends.sort_unstable();
        ends.dedup();
        ends
    };
    let wired = d.nets.iter().enumerate().filter(|(id, _)| *id != d.ground);
    wired.map(|(_, n)| Net { ends: ends(n) }).filter(|n| n.ends.len() > 1).collect()
}

fn ties(d: &Design, index: &dyn Fn(PartId) -> Option<usize>) -> Vec<Tie> {
    let mut out = Vec::new();
    for (a, (part, p)) in d.real_parts().enumerate() {
        for h in &p.hints {
            match *h {
                PlacementHint::Near { part: other, pin: Some(pin), within_mm } => {
                    let Some(b) = index(other) else { continue };
                    let net = d.parts[other].pins[pin];
                    let to = pads_of(d, other, pin);
                    let mut from = pads_on(d, part, net);
                    if from.is_empty() {
                        from = (0..d.footprint(part).pads.len()).collect();
                    }
                    out.extend(current_loop(d, part, other, net).map(|kind| Tie { a, b, kind }));
                    out.push(Tie { a, b, kind: TieKind::Reach { from, to, limit: within_mm } });
                }
                PlacementHint::Near { part: other, pin: None, within_mm } => {
                    out.extend(index(other).map(|b| Tie { a, b, kind: TieKind::Close { limit: within_mm } }));
                }
                PlacementHint::Away { part: other, at_least_mm } => {
                    out.extend(index(other).map(|b| Tie { a, b, kind: TieKind::Away { limit: at_least_mm } }));
                }
                _ => {}
            }
        }
    }
    out
}

/// A capacitor or a clamp from a pin to ground: what counts is the whole way of
/// its current, there and back.
fn current_loop(d: &Design, part: PartId, chip: PartId, net: Option<NetId>) -> Option<TieKind> {
    let weight = match d.def(part).class {
        PartClass::Capacitor => 1.5,
        PartClass::Diode => 0.75,
        _ => return None,
    };
    let ground = Some(d.ground);
    let ends = (pads_on(d, part, net), pads_on(d, part, ground));
    let there = (pads_on(d, chip, net), pads_on(d, chip, ground));
    if net == ground || ends.0.is_empty() || ends.1.is_empty() || there.0.is_empty() || there.1.is_empty() {
        return None;
    }
    Some(TieKind::Loop { out: (ends.0, there.0), back: (ends.1, there.1), weight })
}

impl Board {
    fn new(d: &Design) -> Board {
        let b = &d.board;
        Board {
            width: b.width_mm,
            height: b.height_mm,
            corner: b.corner_mm,
            edge: b.rules.edge_mm,
            screws: b.holes.iter().map(|h| ((h.x_mm, h.y_mm), h.keepout_mm / 2.0)).collect(),
            enclosed: d.enclosure.is_some(),
        }
    }

    /// By how much a block reaches beyond the board without a rim of `inset`.
    fn beyond(&self, b: &Block, inset: f64) -> f64 {
        let inset = inset + b.round;
        let (cx, cy) = (self.width / 2.0, self.height / 2.0);
        let corner = (self.corner - inset).max(0.0);
        // The corner farthest from the middle of the board.
        let x = (b.x1 - cx).max(cx - b.x0) - (cx - inset - corner);
        let y = (b.y1 - cy).max(cy - b.y0) - (cy - inset - corner);
        let out = if x > 0.0 && y > 0.0 { (x * x + y * y).sqrt() } else { x.max(y) };
        out - corner
    }

    /// How deep an item stands in screws and beyond the edge, millimetres.
    pub fn clash(&self, item: &Item, s: &Stance, p: &Pose) -> f64 {
        const ROUNDING: f64 = 1e-6;
        let mut sum = 0.0;
        let mut add = |deep: f64| sum += if deep > ROUNDING { deep + super::cost::TOUCH_MM } else { 0.0 };
        let hull = s.hull.shifted(p.x, p.y);
        for (centre, radius) in &self.screws {
            if hull.gap_to(*centre) < *radius {
                let taken = s.floor.iter().flatten().chain(&s.body);
                let deepest = taken.map(|b| radius - b.shifted(p.x, p.y).gap_to(*centre)).fold(0.0, f64::max);
                add(deepest);
            }
        }
        if item.reaches_out {
            add(s.copper.iter().map(|b| self.beyond(&b.shifted(p.x, p.y), self.edge)).fold(0.0, f64::max));
        } else if self.beyond(&hull, EXCESS_MM) > 0.0 {
            add(s.floor.iter().flatten().map(|b| self.beyond(&b.shifted(p.x, p.y), EXCESS_MM)).fold(0.0, f64::max));
            if self.enclosed {
                add(s.body.iter().map(|b| self.beyond(&b.shifted(p.x, p.y), 0.0)).fold(0.0, f64::max));
            }
        }
        sum
    }
}
