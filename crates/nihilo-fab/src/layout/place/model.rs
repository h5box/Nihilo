//! The board as the search sees it: things that need room, wires between their
//! contacts, wishes.

use super::alike::{Alike, alike};
use super::cost::{BENT, CRAMPED, Cost, DEEP, HIDDEN, INSIDE, LOST, OVERHANG, SIDEWAYS, TIGHT, TOUCH_MM, unreadable};
use super::lanes::Lanes;
use super::manners::{Society, is_dense, weight};
use super::near::Set;
use super::rings::rings;
use super::room::{Block, COARSE_MM, SLICE_MM, blocks, sliced};
use super::support::{Shade, Supports};
use crate::layout::letters::names_pin;
use crate::layout::letters::spots::{self, Area, Spot};
use nihilo_geom::classes::{Between, spacing_mm, volts_between};
use nihilo_geom::place::{self, Claim};
use nihilo_geom::plug::{self, Way};
use nihilo_geom::plunger::Plunger;
use nihilo_geom::surface::{self, INK_GAP_MM};
use nihilo_geom::{Point, Shape, font};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Width and height.
type Size = (f64, f64);

/// What a contact of the jig needs around its test point: half the sides of two squares,
/// and the height from which on nothing may stand in them, mm. The first is for the tip,
/// the second for what holds it.
const CONTACT_ROOM: [(f64, f64); 2] = [(1.1, 0.0), (1.9, 2.5)];

/// Where an item stands: its origin, and which of its stances it takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    /// Quarter turns. Letters count in fours: the place they have beside their
    /// part, and the quarter turns of the part.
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

/// An item in one of its orientations, seen from its origin.
#[derive(Clone, Debug, Default)]
pub struct Stance {
    /// Where the test jig cannot hold the board because of it.
    pub shade: Shade,
    /// Needed surface, per layer.
    pub floor: [Vec<Block>; 2],
    pub body: Vec<Block>,
    /// What of it keeps so far away from which of the bodies that lie over the board.
    pub beside: Vec<(usize, Block, f64)>,
    /// Openings in the lid, and the height each starts at. For a test point the room of
    /// the contact that touches it.
    pub open: Vec<(Block, f64)>,
    /// The same as holes in a case; none without one.
    pub holes: Vec<(Block, OpeningKind)>,
    /// The middle of every button that is pressed through a plunger.
    pub plungers: Vec<(Point, Plunger)>,
    /// Of the plugs that come over the edge.
    pub ways: Vec<Way>,
    /// The edge that it reaches over.
    pub faces: Option<Side>,
    pub yard: Vec<Block>,
    /// Where letters cannot be read, per layer. For letters: the room they need for it.
    pub dark: [Vec<Block>; 2],
    /// Letters themselves.
    pub ink: Vec<Block>,
    /// Of the solder mask, per layer.
    pub openings: [Vec<Block>; 2],
    /// Pads that want a track.
    pub wants: Vec<Point>,
    /// Pads and their nets, per layer, if any net of the board has a voltage that asks for more
    /// room than parts leave each other.
    pub live: [Vec<(Block, NetId)>; 2],
    /// The dot beside pin 1, with the room it needs to be printed whole.
    pub dot: Option<Block>,
    pub contacts: Vec<Contact>,
    /// Around all of them.
    pub hull: Block,
    /// Millimetres that this stance is worse than others.
    pub cost: f64,
}

#[derive(Clone, Debug)]
pub enum Freedom {
    /// The source says where.
    Fixed,
    /// It slides along one of these edges.
    Edge(Vec<Rail>),
    Free,
    /// On the axis of a round board; it may turn there.
    Axis(f64, f64),
    /// Letters beside this item.
    Beside(usize),
}

/// Places at an edge: `start`, moved along it, and inwards where the edge is round.
#[derive(Clone, Debug)]
pub struct Rail {
    pub start: Pose,
    pub upright: bool,
    dock: place::Dock,
    board: (f64, f64),
}

impl Rail {
    pub fn at(&self, along: f64) -> Pose {
        let (x, y) = self.dock.at(along, self.board);
        Pose { x, y, ..self.start }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    /// `None` for letters.
    pub part: Option<PartId>,
    pub freedom: Freedom,
    pub layer: Face,
    pub stances: Vec<Stance>,
    /// How far its first stance is turned from the one of its package.
    pub lean_deg: f64,
    /// Where it stands if that is fixed.
    pub home: Pose,
    /// Lower and upper face of the body.
    pub body: (f64, f64),
    /// How far its leads stand out on the other side of the board.
    pub leads: f64,
    /// It reaches over the edge of the board on purpose.
    pub reaches_out: bool,
    /// Cables come to it, so it had better stand along an edge.
    pub plugged: bool,
    /// Small enough to stand in a row with others.
    pub small: bool,
    /// Letters that the source asks for.
    pub asked: bool,
    pub is_test_point: bool,
    /// It cracks when the board bends.
    pub is_brittle: bool,
    /// Room that routing wants around it.
    pub apron: f64,
}

/// What two items have to do with each other.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pair {
    /// Farther apart than this they do not matter to each other.
    pub reach: f64,
    /// Both need the surface of this layer.
    pub floor: [bool; 2],
    /// So far apart have the bodies to stand, if they can meet at all.
    pub bodies: Option<f64>,
    /// The first may hide an opening of the second, and the other way round.
    pub covers: [bool; 2],
    /// Both need holes in the same half of the case, and not just one for their lights.
    pub holes: bool,
    /// The first may stand beside a plunger of the second, and the other way round.
    pub crowds: [bool; 2],
    /// Both have plungers in the same half of the case.
    pub plungers: bool,
    /// Both have plugs. Whether it is wrong or only unwise if these do not fit side by side.
    pub plugs: Option<bool>,
    /// The way of a plug to the first may come close to an opening of the second, and the
    /// other way round.
    pub mouths: [bool; 2],
    /// The second may stand in the way of a plug to the first, and the other way round.
    pub barred: [bool; 2],
    /// Face of the dot beside pin 1 of the first, and of the second.
    pub dots: [Option<usize>; 2],
    /// Letters, and something that would make them unreadable on this layer.
    pub letters: Option<usize>,
    /// These letters can stand nowhere else.
    pub given: bool,
    /// The source asks for these letters.
    pub asked: bool,
    /// Wished gap between the two.
    pub apart: f64,
    /// So far had one better stand from the other, which it disturbs.
    pub aloof: f64,
    /// So much room the pins of one of them need.
    pub escape: f64,
    /// They look good in line.
    pub row: bool,
    /// The most that the volts between a pad of one and a pad of the other ask for.
    pub volts: f64,
}

#[derive(Clone, Debug)]
pub struct Net {
    /// Item and contact.
    pub ends: Vec<(usize, usize)>,
    /// What a millimetre of it counts.
    pub weight: f64,
}

/// What ties two items together besides wires.
#[derive(Clone, Debug)]
pub struct Tie {
    pub a: usize,
    pub b: usize,
    /// More items that it ties, for a [`TieKind::Ring`].
    pub others: Vec<usize>,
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
    /// The way of a current through several items, one after the other and around: every
    /// item with the contacts where it comes in and where it leaves.
    Ring {
        stops: Vec<(usize, Vec<usize>, Vec<usize>)>,
        weight: f64,
    },
}

pub struct Board {
    pub supports: Supports,
    pub width: f64,
    pub height: f64,
    thickness: f64,
    corner: f64,
    edge: f64,
    /// What parts leave free along the edge.
    rim: f64,
    screws: Vec<(Point, f64)>,
    cutouts: Vec<Block>,
    /// What lies over it: in plan, and from and to where, counted from the upper side of the board.
    loose: Vec<(Vec<Block>, (f64, f64))>,
    /// Nothing may stick out of it, not even above the board.
    case: Option<Case>,
}

/// How far from the board holes in lid and floor can be.
struct Case {
    /// Up to the wall.
    gap: f64,
    /// Up to what has to stay of the wall.
    rim: f64,
}

/// What the search does about boards whose pins stand too close together for their tracks. It makes
/// tracks longer and takes time, so only boards on which connections are missing get it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    Usual,
    /// Pins of both sides together keep away from each other (`crowd.rs`).
    Spread,
    /// Beside that, chips with many fine pins stand on their corner: more tracks get away from
    /// them than from one that is parallel to the board.
    Askew,
}

pub struct Model<'a> {
    pub d: &'a Design,
    pub manner: Manner,
    pub items: Vec<Item>,
    pub board: Board,
    pub nets: Vec<Net>,
    /// Net and index of the end, for every end at an item.
    pub ends_of: Vec<Vec<(usize, usize)>>,
    pub ties: Vec<Tie>,
    pub ties_of: Vec<Vec<usize>>,
    /// Letters that go with an item.
    pub letters_of: Vec<Vec<usize>>,
    pub alike: Vec<Alike>,
    pub lanes: Lanes,
    /// What a millimetre counts that is missing of the wished gap between two parts.
    pub tight: f64,
    /// Room around the pads of every part.
    pub excess: f64,
    pairs: Vec<Pair>,
    /// Of every pair, for a quick look.
    reaches: Vec<f64>,
    /// For every item: those that matter to it wherever they are, itself among them.
    everywhere: Vec<Set>,
    /// For every item: how far away others can matter to it.
    farthest: Vec<f64>,
}

/// Small parts closer than this are seen as neighbours.
pub const ROW_REACH_MM: f64 = 2.0;
/// Between a text and the part it stands at.
const LETTER_GAP_MM: f64 = 0.15;

impl<'a> Model<'a> {
    pub fn new(d: &'a Design) -> Model<'a> {
        Model::of(d, &d.real_parts().map(|(part, _)| part).collect::<Vec<PartId>>())
    }

    /// The same in another manner. What was given up stays so.
    pub fn in_manner(&self, manner: Manner) -> Model<'a> {
        let parts: Vec<PartId> = self.items.iter().filter_map(|i| i.part).collect();
        let mut m = Model::with(self.d, &parts, manner);
        // Letters of a turned part have costs of their own.
        for (i, was) in m.items.iter_mut().zip(&self.items).filter(|(i, _)| i.part.is_some()) {
            i.stances.iter_mut().zip(&was.stances).for_each(|(s, was)| s.cost = was.cost);
        }
        m
    }

    /// With some of the parts only, as if the others did not exist.
    pub fn of(d: &'a Design, parts: &[PartId]) -> Model<'a> {
        Model::with(d, parts, Manner::Usual)
    }

    fn with(d: &'a Design, parts: &[PartId], manner: Manner) -> Model<'a> {
        let mut items: Vec<Item> = parts.iter().map(|part| Item::of_part(d, *part, manner == Manner::Askew)).collect();
        let index = |part: PartId| items.iter().position(|i| i.part == Some(part));
        let ties = ties(d, parts, &index);
        let nets = nets(d, &index, &ties);
        let letters = letters(d, &items, &index);
        items.extend(letters);
        let mut ends_of = vec![Vec::new(); items.len()];
        for (n, net) in nets.iter().enumerate() {
            for (k, (item, _)) in net.ends.iter().enumerate() {
                ends_of[*item].push((n, k));
            }
        }
        let mut ties_of = vec![Vec::new(); items.len()];
        for (i, t) in ties.iter().enumerate() {
            ties_of[t.a].push(i);
            ties_of[t.b].push(i);
            t.others.iter().for_each(|k| ties_of[*k].push(i));
        }
        let mut letters_of = vec![Vec::new(); items.len()];
        for (i, item) in items.iter().enumerate() {
            if let Freedom::Beside(part) = item.freedom {
                letters_of[part].push(i);
            }
        }
        let mut m = Model {
            d,
            manner,
            board: Board::new(d),
            nets,
            ends_of,
            ties,
            ties_of,
            letters_of,
            alike: alike(d, &items),
            lanes: Lanes::new(d, &items),
            tight: TIGHT,
            excess: place::excess_mm(&d.board),
            pairs: Vec::new(),
            reaches: Vec::new(),
            everywhere: Vec::new(),
            farthest: Vec::new(),
            items,
        };
        m.relate(parts);
        m
    }

    /// Finds out what every two items have to do with each other.
    fn relate(&mut self, parts: &[PartId]) {
        let m = self;
        let n = m.items.len();
        let society = Society::new(m.d, parts);
        m.everywhere = vec![Set::new(n); n];
        m.farthest = vec![0.0; n];
        m.pairs = (0..n * n).map(|k| m.relation(k / n, k % n, &society)).collect();
        m.reaches = m.pairs.iter().map(|p| p.reach).collect();
        for i in 0..n {
            // The board itself is never out of reach.
            m.reaches[i * n + i] = f64::INFINITY;
            for (j, reach) in m.reaches[i * n..(i + 1) * n].iter().enumerate() {
                if *reach == f64::INFINITY {
                    m.everywhere[i].put(j, true);
                } else {
                    m.farthest[i] = m.farthest[i].max(*reach);
                }
            }
        }
    }

    /// The same with so many times the room for tracks around every part.
    pub fn with_room(&self, times: f64) -> Model<'a> {
        let mut m = self.in_manner(self.manner);
        m.items.iter_mut().for_each(|i| i.apron *= times);
        m.tight = TIGHT * times;
        let parts: Vec<PartId> = m.items.iter().filter_map(|i| i.part).collect();
        m.relate(&parts);
        m
    }

    /// As if it did not matter which way displays stand; `None` if it does not anyway.
    pub fn with_any_picture(&self) -> Option<Model<'a>> {
        let mut m = self.in_manner(self.manner);
        let turnable = |i: &Item| i.part.is_some_and(|p| self.d.def(p).class == PartClass::Display) && matches!(i.freedom, Freedom::Free);
        let mut displays = m.items.iter_mut().filter(|i| turnable(i)).peekable();
        displays.peek()?;
        displays.flat_map(|i| &mut i.stances).for_each(|s| s.cost = 0.0);
        Some(m)
    }

    /// So far apart have bare pads of two nets to be, for the volts between them.
    pub fn volts_mm(&self, a: NetId, b: NetId) -> f64 {
        if a == b { 0.0 } else { spacing_mm(volts_between(self.d, a, b), Between::Bare) }
    }

    pub fn pair(&self, a: usize, b: usize) -> &Pair {
        &self.pairs[a * self.items.len() + b]
    }

    /// How close other items have to be to matter to this one.
    pub fn reach(&self, a: usize) -> &[f64] {
        &self.reaches[a * self.items.len()..(a + 1) * self.items.len()]
    }

    /// Those that matter to an item wherever they are, and how far away others can.
    pub fn around(&self, a: usize) -> (&Set, f64) {
        (&self.everywhere[a], self.farthest[a])
    }

    fn relation(&self, a: usize, b: usize, society: &Society) -> Pair {
        let (i, j) = (&self.items[a], &self.items[b]);
        if a == b || (i.is_fixed() && j.is_fixed()) {
            return Pair::default();
        }
        let (Some(one), Some(other)) = (i.part, j.part) else { return self.relation_of_letters(a, b) };
        let same_side = i.layer == j.layer;
        let (s, t) = (&i.stances[0], &j.stances[0]);
        let near = |k: usize| !s.floor[k].is_empty() && !t.floor[k].is_empty();
        let hides = |over: &Item, under: &Item| {
            same_side && !over.stances[0].body.is_empty() && under.stances[0].open.iter().any(|(_, z)| over.body.1 > *z)
        };
        let air = Some(place::air_beside(i.body, j.body)).filter(|a| *a >= 0.0 && same_side && !s.body.is_empty() && !t.body.is_empty());
        let tied = self.ties_of[a].iter().any(|t| {
            let t = &self.ties[*t];
            (t.a == b || t.b == b) && matches!(t.kind, TieKind::Reach { .. })
        });
        let dot = |i: &Item, s: &Stance| s.dot.map(|_| i.layer.index());
        let apart = if !same_side || tied { 0.0 } else { i.apron + j.apron };
        let (aloof, escape) = if tied { (0.0, 0.0) } else { (society.distance(one, other), society.escape(one, other)) };
        let row = same_side && i.small && j.small && !tied;
        let lamps = |s: &Stance| s.holes.iter().all(|(_, kind)| *kind == OpeningKind::Light);
        let holes = same_side && !s.holes.is_empty() && !t.holes.is_empty() && !(lamps(s) && lamps(t));
        let crowds = |over: &Item, under: &Item| {
            let beside = !over.beside(under.layer, 0).is_empty();
            beside && under.stances[0].plungers.iter().any(|(_, p)| over.height(under.layer) > p.clear_below())
        };
        let plungers = same_side && !s.plungers.is_empty() && !t.plungers.is_empty();
        // The hulls hold the room of each, but the smaller one gets as much as the larger.
        let rooms = s.plungers.iter().flat_map(|a| t.plungers.iter().map(move |b| (a.1.room() - b.1.room()).abs())).fold(0.0, f64::max);
        // Plugs are wider than their sockets.
        let plugs = (!s.ways.is_empty() && !t.ways.is_empty()).then_some(self.d.enclosure.is_some());
        let mouths = [(s, t), (t, s)].map(|(s, t)| self.d.enclosure.is_some() && !s.ways.is_empty() && !t.holes.is_empty());
        let bars = |(i, s): (&Item, &Stance), (j, t): (&Item, &Stance)| {
            let stands = place::standing(j.layer, self.board.thickness, j.body);
            self.d.enclosure.is_some() && i.part != j.part && !t.body.is_empty() && s.ways.iter().any(|w| w.meets(stands))
        };
        let barred = [bars((i, s), (j, t)), bars((j, t), (i, s))];
        let live = |s: &Stance| s.live.iter().flatten().map(|(_, n)| *n).collect::<BTreeSet<NetId>>();
        let (own, others) = (live(s), live(t));
        let volts = own.iter().flat_map(|a| others.iter().map(|b| self.volts_mm(*a, *b))).fold(0.0, f64::max);
        let volts = if volts > 2.0 * self.excess { volts } else { 0.0 };
        let widest = s.ways.iter().chain(&t.ways).map(|w| w.along.1 - w.along.0 + w.mouth.abs()).fold(0.0, f64::max);
        let beside = air.unwrap_or(0.0);
        let reaches = [
            (row, ROW_REACH_MM),
            (holes, place::WALL_MM),
            (plungers, rooms),
            (true, beside),
            (true, aloof.max(escape)),
            (true, volts),
            (barred != [false; 2], widest + place::PLUG_AIR_MM),
            (plugs.is_some() || mouths != [false; 2], f64::INFINITY),
        ];
        Pair {
            reach: reaches.iter().filter(|r| r.0).fold(apart, |most, r| most.max(r.1)),
            floor: [near(0), near(1)],
            bodies: air,
            covers: [hides(i, j), hides(j, i)],
            holes,
            crowds: [crowds(i, j), crowds(j, i)],
            plungers,
            plugs,
            mouths,
            barred,
            dots: [dot(i, s), dot(j, t)],
            letters: None,
            given: false,
            asked: false,
            apart,
            aloof,
            escape,
            row,
            volts,
        }
    }

    fn relation_of_letters(&self, a: usize, b: usize) -> Pair {
        let (i, j) = (&self.items[a], &self.items[b]);
        let belongs = |i: &Item, b: usize| matches!(i.freedom, Freedom::Beside(part) if part == b);
        let layer = if i.part.is_none() { i.layer } else { j.layer };
        let dark = |i: &Item| i.stances.iter().any(|s| !s.dark[layer.index()].is_empty());
        let apart = !belongs(i, b) && !belongs(j, a) && dark(i) && dark(j);
        let given = [i, j].iter().any(|x| x.part.is_none() && x.is_fixed());
        Pair { letters: apart.then_some(layer.index()), given, asked: i.asked || j.asked, ..Pair::default() }
    }
}

impl Item {
    fn of_part(d: &Design, part: PartId, is_askew: bool) -> Item {
        let (fp, needs) = (d.footprint(part), place::needs(d, part));
        let layer = place::face(d, part);
        let fixed = place::fixed(d, part);
        let freedom = if fixed.is_some() { Freedom::Fixed } else { Freedom::of(d, part) };
        let home = fixed.map_or(Pose { x: 0.0, y: 0.0, turn: 0 }, |p| Pose { x: p.x_mm, y: p.y_mm, turn: 0 });
        let leans = is_askew && matches!(freedom, Freedom::Free) && is_dense(fp);
        let lean_deg = if leans { 45.0 } else { 0.0 };
        let stance = |turn: usize| {
            let at = at_origin(d, part, lean_deg, turn);
            let cost = if d.def(part).class == PartClass::Display && at.rot_deg != 0.0 { SIDEWAYS } else { 0.0 };
            Stance { shade: Shade::of(d, &at), cost, ..Stance::of_part(d, &at, &needs, if leans { COARSE_MM } else { SLICE_MM }) }
        };
        let c = &fp.courtyard;
        let pads = fp.pads.len();
        let small = c.width().max(c.height()) < 6.0 && pads <= 3;
        let apron = match pads {
            // The needles of a test jig are a tenth of an inch apart.
            _ if d.def(part).class == PartClass::TestPoint => 0.3,
            0..=2 => 0.15,
            3..=6 => 0.3,
            _ => 0.6,
        };
        Item {
            part: Some(part),
            plugged: d.def(part).class == PartClass::Connector && matches!(freedom, Freedom::Free),
            freedom,
            layer,
            stances: [0, 1, 2, 3].map(stance).to_vec(),
            lean_deg,
            home,
            body: needs.body.map_or((0.0, 0.0), |(_, low, top)| (low, top)),
            leads: d.body(part).leads_mm - d.board.thickness_mm,
            reaches_out: fp.edge.is_some(),
            small,
            asked: false,
            is_test_point: d.def(part).class == PartClass::TestPoint,
            is_brittle: place::is_brittle(d, part),
            apron,
        }
    }

    /// What stands off the board on this side: the body, or the leads with the room
    /// around their pads.
    pub fn beside(&self, layer: Face, turn: usize) -> &[Block] {
        let s = &self.stances[turn];
        if layer == self.layer { &s.body } else { &s.floor[layer.index()] }
    }

    /// How high that is.
    pub fn height(&self, layer: Face) -> f64 {
        if layer == self.layer { self.body.1 } else { self.leads }
    }

    pub fn is_fixed(&self) -> bool {
        matches!(self.freedom, Freedom::Fixed)
    }

    /// Square millimetres that it takes of the board's surface, never too many.
    pub fn surface(&self, layer: Face) -> f64 {
        let floor = &self.stances[0].floor[layer.index()];
        let shared = |a: &Block, b: &Block| {
            let (a, b) = (a.hull(), b.hull());
            (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0) * (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0)
        };
        let twice: f64 = floor.iter().enumerate().flat_map(|(i, a)| floor[..i].iter().map(move |b| shared(a, b))).sum();
        floor.iter().map(Block::surface).sum::<f64>() - twice
    }
}

/// A part at the origin of the board, after so many quarter turns.
pub fn at_origin(d: &Design, part: PartId, lean_deg: f64, turn: usize) -> Placement {
    let base = place::fixed(d, part).map_or(lean_deg, |p| p.rot_deg);
    Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg: (base + 90.0 * turn as f64).rem_euclid(360.0), face: place::face(d, part) }
}

impl Freedom {
    fn of(d: &Design, part: PartId) -> Freedom {
        let rail = |side: Side| {
            let (dock, board) = (place::Dock::new(d, part, side), (d.board.width_mm, d.board.height_mm));
            let (x, y) = dock.at(0.0, board);
            let start = Pose { x, y, turn: (dock.rot_deg / 90.0) as usize % 4 };
            Rail { start, upright: dock.is_upright(), dock, board }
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
            None => match place::axis(d).filter(|(p, _)| *p == part) {
                Some((_, (x, y))) => Freedom::Axis(x, y),
                None => Freedom::Free,
            },
        }
    }
}

impl Stance {
    /// Around the courtyard.
    pub fn whole_yard(&self) -> Block {
        self.yard.iter().copied().reduce(Block::around).expect("a part has a courtyard")
    }

    fn of_part(d: &Design, at: &Placement, needs: &place::Needs, slice_mm: f64) -> Stance {
        let blocks = |at: &Placement, c: &Claim| sliced(at, c, slice_mm);
        let fp = d.footprint(at.part);
        let sharp = |area: &RectMm| blocks(at, &Claim { area: *area, corner_mm: 0.0 });
        let claimed = |all: &[Claim]| all.iter().flat_map(|c| blocks(at, c)).collect::<Vec<Block>>();
        let mut floor = [claimed(&needs.own), claimed(&needs.other)];
        if at.face == Face::Bottom {
            floor.reverse();
        }
        let body: Vec<Block> = needs.body.iter().flat_map(|(plan, ..)| sharp(plan)).collect();
        let mut open: Vec<(Block, f64)> = needs.open.iter().flat_map(|(plan, z)| sharp(plan).into_iter().map(|b| (b, *z))).collect();
        if d.def(at.part).class == PartClass::TestPoint {
            open.extend(CONTACT_ROOM.map(|(half, z)| (Block::new((-half, -half), (half, half), 0.0), z)));
        }
        let opening = |layer: Face| {
            let open = fp.pads.iter().filter(|p| p.kind != PadKind::Via && (layer == at.face || p.kind != PadKind::Smd));
            let margin = d.board.rules.mask_margin_mm;
            let blocks = open.flat_map(|p| {
                // Around holes without copper the mask stays away a little.
                let more = if p.kind == PadKind::Npth { 0.1 } else { margin };
                let (w, h) = (p.w / 2.0 + more, p.h / 2.0 + more);
                let area = RectMm { x0: p.x - w, y0: p.y - h, x1: p.x + w, y1: p.y + h };
                blocks(at, &Claim { area, corner_mm: place::corner(p) + more })
            });
            blocks.collect::<Vec<Block>>()
        };
        let openings = Face::ALL.map(opening);
        let live = |layer: Face| {
            let of = |p: &Pad| {
                let area = RectMm { x0: p.x - p.w / 2.0, y0: p.y - p.h / 2.0, x1: p.x + p.w / 2.0, y1: p.y + p.h / 2.0 };
                blocks(at, &Claim { area, corner_mm: place::corner(p) })
            };
            let seen = fp.pads.iter().filter(|p| layer == at.face || p.kind != PadKind::Smd);
            let of_nets = seen.filter_map(|p| Some((p, d.pad_net(at.part, p)?)));
            of_nets.flat_map(|(p, n)| of(p).into_iter().map(move |b| (b, n))).collect::<Vec<_>>()
        };
        let is_wired = |p: &&Pad| d.pad_net(at.part, p).is_some_and(|n| n != d.ground && d.nets[n].pins.len() > 1);
        let wants = fp.pads.iter().filter(is_wired).map(|p| at.apply((p.x, p.y))).collect();
        let is_high = |n: &nihilo_ir::Net| spacing_mm(n.reaches_volts().unwrap_or(0.0).abs(), Between::Bare) > 0.0;
        let live = if d.nets.iter().any(is_high) { Face::ALL.map(live) } else { Default::default() };
        let hole = |o: &Opening| {
            let ((x, y, _), (w, h)) = (o.at_mm, o.size_mm);
            let is_round = matches!(o.kind, OpeningKind::Button | OpeningKind::Light | OpeningKind::Sound);
            // What is round has the smaller of the two as its diameter.
            let (w, h) = if is_round { (w.min(h), w.min(h)) } else { (w, h) };
            let area = RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
            let kind = o.kind;
            blocks(at, &Claim { area, corner_mm: if is_round { w / 2.0 } else { 0.0 } }).into_iter().map(move |b| (b, kind))
        };
        let through = d.body(at.part).openings.iter().filter(|o| o.kind != OpeningKind::Plug && d.enclosure.is_some());
        let holes = through.flat_map(hole).collect();
        let buttons = d.body(at.part).openings.iter();
        let plungers = buttons.filter_map(|o| Some((at.apply((o.at_mm.0, o.at_mm.1)), Plunger::of(d, at.part, o)?))).collect();
        let dot = surface::pin1_dot(d, at.part).map(|m| at.apply(m)).map(|p| Block::new(p, p, PIN1_DOT_MM / 2.0 + INK_GAP_MM));
        let turned = |v: Point| {
            let (o, p) = (at.apply((0.0, 0.0)), at.apply(v));
            (p.0 - o.0, p.1 - o.1)
        };
        let ways = ways_out(fp);
        let contact = |(p, (out, depth)): (&Pad, &(Point, f64))| Contact { at: at.apply((p.x, p.y)), out: turned(*out), depth: *depth };
        let contacts = fp.pads.iter().zip(&ways).map(contact).collect();
        let mut dark = floor.clone();
        dark[at.face.index()].extend(&body);
        dark[at.face.index()].extend(&dot);
        let mut beside = Vec::new();
        for (n, l) in d.board.bodies.iter().enumerate() {
            let reaches = (l.above_mm, l.top_mm());
            let mut keep = |all: &[Block], air: f64| {
                if air.is_finite() {
                    beside.extend(all.iter().map(|b| (n, *b, air)));
                }
            };
            if l.side != at.face {
                let leads = d.body(at.part).leads_mm - d.board.thickness_mm;
                if leads > 0.0 {
                    keep(&floor[l.side.index()], place::air_beside((0.0, leads), reaches));
                }
                continue;
            }
            if let Some((_, low, top)) = &needs.body {
                keep(&body, place::air_beside((*low, *top), reaches));
            }
            for (plan, _) in needs.open.iter().filter(|(_, z)| reaches.1 > *z) {
                keep(&sharp(plan), 0.0);
            }
        }
        let mut s = Stance {
            floor,
            body,
            beside,
            open,
            live,
            wants,
            holes,
            plungers,
            ways: plug::ways(d, at).collect(),
            faces: plug::faces(d, at),
            yard: sharp(&fp.courtyard),
            dark,
            openings,
            dot,
            contacts,
            ..Stance::default()
        };
        s.hull = s.around();
        s
    }

    fn of_letters(ink: Vec<Block>, rooms: Vec<Block>, layer: Face, cost: f64) -> Stance {
        let mut dark = [Vec::new(), Vec::new()];
        dark[layer.index()] = rooms;
        let mut s = Stance { dark, ink, cost, ..Stance::default() };
        s.hull = s.around();
        s
    }

    fn around(&self) -> Block {
        let all = self.dark.iter().flatten().chain(&self.body).chain(self.open.iter().map(|(b, _)| b)).chain(&self.dot);
        let rooms = self.plungers.iter().map(|(at, p)| Block::new(*at, *at, p.room()));
        all.copied().chain(rooms).reduce(Block::around).expect("an item takes up room")
    }
}

/// Letters that have to find room: texts of the source, and the designators of
/// connectors and of what is soldered by hand. The others are too many for a search.
fn letters(d: &Design, parts: &[Item], index: &dyn Fn(PartId) -> Option<usize>) -> Vec<Item> {
    let mut out = Vec::new();
    let mut add = |freedom: Freedom, layer: Face, home: Pose, stances: Vec<Stance>, asked: bool| {
        let item = Item {
            part: None,
            freedom,
            layer,
            stances,
            lean_deg: 0.0,
            home,
            body: (0.0, 0.0),
            leads: 0.0,
            reaches_out: false,
            plugged: false,
            small: false,
            asked,
            is_test_point: false,
            is_brittle: false,
            apron: 0.0,
        };
        out.push(item)
    };
    let nowhere = Pose { x: 0.0, y: 0.0, turn: 0 };
    let size = |text: &str| {
        let r = &d.board.rules;
        (font::width(text) * r.silk_text_mm + r.silk_width_mm, r.silk_text_mm + r.silk_width_mm)
    };
    // Names of pins, by item and side.
    let mut pins: BTreeMap<(usize, Face), Vec<PinName>> = BTreeMap::new();
    for t in &d.board.texts {
        match t.place {
            TextPlace::At { x_mm, y_mm, rot_deg } => {
                let home = Pose { x: x_mm, y: y_mm, turn: 0 };
                let (w, h) = size(&t.text);
                let area = RectMm { x0: -w / 2.0, y0: -h / 2.0, x1: w / 2.0, y1: h / 2.0 };
                let at = Placement { part: 0, x_mm: 0.0, y_mm: 0.0, rot_deg, face: Face::Top };
                let text = blocks(&at, &Claim { area, corner_mm: 0.0 });
                add(Freedom::Fixed, Face::Top, home, vec![Stance::of_letters(text.clone(), text, Face::Top, 0.0); 4], true);
            }
            TextPlace::Near { part, pin } => {
                let Some(i) = index(part) else { continue };
                let pads = pin.map_or(Vec::new(), |pin| pads_of(d, part, pin));
                let layer = pin.map_or(parts[i].layer, |pin| surface::pin_face(d, PinRef { part, pin }, parts[i].layer));
                if pads.is_empty() {
                    add(Freedom::Beside(i), layer, nowhere, name(&parts[i], size(&t.text), layer), true);
                } else {
                    pins.entry((i, layer)).or_default().push(PinName { text: &t.text, pads, size: size(&t.text) });
                }
            }
        }
    }
    for ((i, layer), texts) in pins {
        add(Freedom::Beside(i), layer, nowhere, names_of_pins(d, &parts[i], &texts, layer), true);
    }
    for (i, item) in parts.iter().enumerate() {
        let part = &d.parts[item.part.expect("only parts so far")];
        let is_sought = part.source.by_hand || d.def(item.part.expect("only parts so far")).class == PartClass::Connector;
        if is_sought {
            add(Freedom::Beside(i), item.layer, nowhere, name(item, size(&part.refdes), item.layer), false);
        }
    }
    out
}

/// Everything of a part that letters cannot stand on.
fn visible(s: &Stance) -> Area {
    let b = s.dark.iter().flatten().copied().reduce(Block::around).expect("a part takes up room");
    ((b.x0, b.y0), (b.x1, b.y1))
}

/// Where a text of this size is that stands there.
fn letters_at(s: &Spot, size: Size) -> Block {
    let (w, h) = spots::turned(size, s.upright);
    Block::new((s.at.0 - w / 2.0, s.at.1 - h / 2.0), (s.at.0 + w / 2.0, s.at.1 + h / 2.0), 0.0)
}

/// All places for a text at a part: four stances each, for the quarter turns of
/// the part.
fn name(item: &Item, size: Size, layer: Face) -> Vec<Stance> {
    let spots = [0, 1, 2, 3].map(|turn| spots::around(visible(&item.stances[turn]), size, LETTER_GAP_MM));
    let stance = |k: usize| {
        let s = &spots[k % 4][k / 4];
        let text = vec![letters_at(s, size)];
        Stance::of_letters(text.clone(), text, layer, s.cost)
    };
    (0..4 * spots[0].len()).map(stance).collect()
}

struct PinName<'a> {
    text: &'a str,
    /// Those of the pin, at least one.
    pads: Vec<usize>,
    size: Size,
}

/// The names of pins stand all on the same side of their part.
fn names_of_pins(d: &Design, item: &Item, texts: &[PinName], layer: Face) -> Vec<Stance> {
    /// They run into each other, or name another pin: worse than any detour.
    const ENTANGLED: f64 = 100.0;
    /// By how much what stands on their other side has to be farther away from
    /// them than their pins.
    const ALOOF_MM: f64 = 0.1;
    let part = item.part.expect("pins belong to a part");
    let beside = |turn: usize, t: &PinName, size: Size| {
        let s = &item.stances[turn];
        spots::beside(s.contacts[t.pads[0]].at, visible(s), size, LETTER_GAP_MM)
    };
    let ways = [0, 1, 2, 3].map(|turn| {
        let at = at_origin(d, part, item.lean_deg, turn);
        let way = |t: &PinName| (beside(turn, t, t.size), names_pin(d, &at, layer, &t.pads, t.text, |size| beside(turn, t, size)));
        texts.iter().map(way).collect::<Vec<(Vec<Spot>, Vec<bool>)>>()
    });
    let stance = |k: usize| {
        let (turn, way) = (k % 4, k / 4);
        let blocks: Vec<Block> = ways[turn].iter().zip(texts).map(|((s, _), t)| letters_at(&s[way], t.size)).collect();
        let crowded = blocks.iter().enumerate().any(|(i, a)| blocks[..i].iter().any(|b| a.gap(b) < LETTER_GAP_MM));
        let entangled = crowded || ways[turn].iter().any(|(_, clear)| !clear[way]);
        let cost = if entangled { ENTANGLED } else { ways[turn].iter().map(|(s, _)| s[way].cost).fold(0.0, f64::max) };
        let aloof = |(b, t): (&Block, &PinName)| {
            let copper = &d.footprint(part).pads[t.pads[0]];
            let pin = b.gap_to(item.stances[turn].contacts[t.pads[0]].at) - copper.w.min(copper.h) / 2.0;
            Block { round: pin.max(0.0) + ALOOF_MM, ..*b }
        };
        let rooms = blocks.iter().zip(texts).map(aloof).collect();
        Stance::of_letters(blocks, rooms, layer, cost)
    };
    (0..4 * ways[0][0].0.len()).map(stance).collect()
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
pub fn pads_on(d: &Design, part: PartId, net: Option<NetId>) -> Vec<usize> {
    let pins = d.parts[part].pins.iter().enumerate().filter(|(_, n)| n.is_some() && **n == net);
    pins.flat_map(|(pin, _)| pads_of(d, part, pin)).collect()
}

/// Ground is left out: it becomes an area that is close to everything. So are
/// capacitors at a pin, whose way to it is a [`TieKind::Loop`].
fn nets(d: &Design, index: &dyn Fn(PartId) -> Option<usize>, ties: &[Tie]) -> Vec<Net> {
    let tied =
        |item: usize, pad: usize| ties.iter().any(|t| t.a == item && matches!(&t.kind, TieKind::Loop { out, .. } if out.0.contains(&pad)));
    let ends = |net: &nihilo_ir::Net| -> Vec<(usize, usize)> {
        let pins = net.pins.iter().filter_map(|r| Some((index(r.part)?, *r)));
        let mut ends: Vec<(usize, usize)> = pins
            .flat_map(|(item, r)| pads_of(d, r.part, r.pin).into_iter().map(move |p| (item, p)))
            .filter(|(item, pad)| !tied(*item, *pad))
            .collect();
        ends.sort_unstable();
        ends.dedup();
        ends
    };
    let wired = d.nets.iter().enumerate().filter(|(id, _)| *id != d.ground);
    wired.map(|(id, n)| Net { ends: ends(n), weight: weight(d, id) }).filter(|n| n.ends.len() > 1).collect()
}

fn ties(d: &Design, parts: &[PartId], index: &dyn Fn(PartId) -> Option<usize>) -> Vec<Tie> {
    let mut out = Vec::new();
    for (a, part) in parts.iter().copied().enumerate() {
        for h in &d.parts[part].hints {
            match *h {
                PlacementHint::Near { part: other, pin: Some(pin), within_mm } => {
                    let Some(b) = index(other) else { continue };
                    let net = d.parts[other].pins[pin];
                    let to = pads_of(d, other, pin);
                    let mut from = pads_on(d, part, net);
                    if from.is_empty() {
                        from = (0..d.footprint(part).pads.len()).collect();
                    }
                    out.extend(current_loop(d, part, other, net).map(|kind| Tie { a, b, others: Vec::new(), kind }));
                    out.push(Tie { a, b, others: Vec::new(), kind: TieKind::Reach { from, to, limit: within_mm } });
                }
                PlacementHint::Near { part: other, pin: None, within_mm } => {
                    out.extend(index(other).map(|b| Tie { a, b, others: Vec::new(), kind: TieKind::Close { limit: within_mm } }));
                }
                PlacementHint::Away { part: other, at_least_mm } => {
                    out.extend(index(other).map(|b| Tie { a, b, others: Vec::new(), kind: TieKind::Away { limit: at_least_mm } }));
                }
                _ => {}
            }
        }
    }
    out.extend(clamps(d, index));
    /// Of the way around, against a millimetre of any other track.
    const RINGS: f64 = 2.0;
    for ring in rings(d, parts) {
        let stops: Option<Vec<_>> = ring.into_iter().map(|s| Some((index(s.part)?, s.enter, s.leave))).collect();
        let Some(stops) = stops else { continue };
        // The upper switch leads the others.
        let (a, b) = (stops[0].0, stops[1].0);
        out.push(Tie { a, b, others: stops[2..].iter().map(|s| s.0).collect(), kind: TieKind::Ring { stops, weight: RINGS } });
    }
    out
}

/// What takes sparks, each tied to a plug. Where several plugs share one, it is tied to all; where
/// there are more of them than plugs, all are used.
fn clamps(d: &Design, index: &dyn Fn(PartId) -> Option<usize>) -> Vec<Tie> {
    /// Of the way there and back, against a millimetre of any other track.
    const SPARKS: f64 = 3.0;
    let mut out = Vec::new();
    for s in place::struck(d) {
        for k in 0..s.plugs.len().max(s.clamps.len()) {
            let (clamp, plug) = (s.clamps[k % s.clamps.len()], s.plugs[k % s.plugs.len()]);
            let said = |h: &PlacementHint| matches!(h, PlacementHint::Near { part, pin: Some(pin), .. } if *part == plug && d.parts[plug].pins[*pin] == Some(s.net));
            if d.parts[clamp].hints.iter().any(said) {
                continue;
            }
            let (Some(a), Some(b)) = (index(clamp), index(plug)) else { continue };
            let ends = |net: NetId| (pads_on(d, clamp, Some(net)), pads_on(d, plug, Some(net)));
            let (there, home) = (ends(s.net), ends(d.ground));
            // Some plugs have no ground of their own.
            let back = if home.0.is_empty() || home.1.is_empty() { there.clone() } else { home };
            out.push(Tie { a, b, others: Vec::new(), kind: TieKind::Loop { out: there, back, weight: SPARKS } });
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

/// What a cut-out takes from the board, as blocks.
fn cut(c: &Cutout) -> Vec<Block> {
    let at = Placement { part: 0, x_mm: c.x_mm, y_mm: c.y_mm, rot_deg: c.rot_deg, face: Face::Top };
    let (w, h) = (c.w_mm / 2.0, c.h_mm / 2.0);
    blocks(&at, &Claim { area: RectMm { x0: -w, y0: -h, x1: w, y1: h }, corner_mm: c.corner_mm })
}

/// A convex piece beyond the outline, as blocks that cover it and hardly more.
fn stairs(s: &Shape) -> Vec<Block> {
    const STEP_MM: f64 = 0.25;
    let (corners, b) = (s.polygon(0.0), s.bounds());
    let upright = corners.iter().all(|p| (p.0 == b.min.0 || p.0 == b.max.0) && (p.1 == b.min.1 || p.1 == b.max.1));
    if corners.len() == 4 && upright {
        return vec![Block::new(b.min, b.max, 0.0)];
    }
    let steps = ((b.max.1 - b.min.1) / STEP_MM).ceil().max(1.0);
    let y = |k: f64| b.min.1 + (b.max.1 - b.min.1) * k / steps;
    let one = |k: usize| {
        let (y0, y1) = (y(k as f64), y(k as f64 + 1.0));
        let ends = (0..corners.len()).flat_map(|i| {
            let (p, q) = (corners[i], corners[(i + 1) % corners.len()]);
            let at = |y: f64| (p.0 + (q.0 - p.0) * (y - p.1) / (q.1 - p.1)).clamp(p.0.min(q.0), p.0.max(q.0));
            let crosses = move |y: f64| (p.1 - y) * (q.1 - y) < 0.0;
            let own = (y0..=y1).contains(&p.1).then_some(p.0);
            [own, crosses(y0).then(|| at(y0)), crosses(y1).then(|| at(y1))]
        });
        let (x0, x1) = ends.flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
        (x0 <= x1).then(|| Block::new((x0, y0), (x1, y1), 0.0))
    };
    (0..steps as usize).filter_map(one).collect()
}

impl Board {
    fn new(d: &Design) -> Board {
        let b = &d.board;
        Board {
            supports: Supports::new(d),
            width: b.width_mm,
            height: b.height_mm,
            thickness: b.thickness_mm,
            corner: b.corner_mm,
            edge: b.rules.edge_mm,
            rim: place::rim(d),
            screws: b.holes.iter().map(|h| ((h.x_mm, h.y_mm), h.keepout_mm / 2.0)).collect(),
            cutouts: b.cutouts.iter().flat_map(cut).chain(nihilo_geom::edge::missing(b).iter().flat_map(stairs)).collect(),
            loose: b
                .bodies
                .iter()
                .map(|l| (stairs(&place::loose(l)), place::standing(l.side, b.thickness_mm, (l.above_mm, l.top_mm()))))
                .collect(),
            case: d.enclosure.as_ref().map(|e| Case { gap: e.gap_mm, rim: e.gap_mm + e.wall_mm - place::WALL_MM }),
        }
    }

    /// Square millimetres on which parts can stand.
    pub fn surface(&self) -> f64 {
        const STEP: f64 = 0.2;
        let rows = |length: f64| (0..(length / STEP) as usize).map(|k| (k as f64 + 0.5) * STEP);
        let free = |p: Point| {
            self.beyond(&Block::new(p, p, 0.0), self.rim) <= 0.0
                && self.screws.iter().all(|(c, r)| Block::new(p, p, 0.0).gap_to(*c) > *r)
                && self.cutouts.iter().all(|c| c.gap_to(p) > self.rim)
        };
        let count = rows(self.height).map(|y| rows(self.width).filter(|x| free((*x, y))).count()).sum::<usize>();
        count as f64 * STEP * STEP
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

    /// The same with no end on the side that a part reaches over.
    fn beyond_others(&self, b: &Block, open: Side, inset: f64) -> f64 {
        let (cx, cy) = (self.width / 2.0, self.height / 2.0);
        let b = match open {
            Side::Left => Block { x0: b.x0.max(cx), x1: b.x1.max(cx), ..*b },
            Side::Right => Block { x0: b.x0.min(cx), x1: b.x1.min(cx), ..*b },
            Side::Bottom => Block { y0: b.y0.max(cy), y1: b.y1.max(cy), ..*b },
            Side::Top => Block { y0: b.y0.min(cy), y1: b.y1.min(cy), ..*b },
        };
        self.beyond(&b, inset)
    }

    /// What it costs a connector to stand away from the edge, or not along it.
    fn reach(&self, s: &Stance, p: &Pose) -> f64 {
        let y = s.whole_yard().shifted(p.x, p.y);
        let least = |of: [f64; 4]| of.into_iter().fold(f64::INFINITY, f64::min);
        let near = least([y.x0, self.width - y.x1, y.y0, self.height - y.y1]).max(0.0);
        let far = least([y.x1, self.width - y.x0, y.y1, self.height - y.y0]) - y.width().min(y.height());
        INSIDE * near + DEEP * far
    }

    /// How much of its holes in the case a wall or a screw post takes from an item, in
    /// millimetres.
    fn hidden(&self, s: &Stance, p: &Pose) -> f64 {
        let Some(case) = &self.case else { return 0.0 };
        let hidden = |(b, kind): &(Block, OpeningKind)| {
            let b = b.shifted(p.x, p.y);
            // Light, air and sound find a way beside the wall, what is reached for or
            // read goes through a part of it.
            let is_soft = matches!(kind, OpeningKind::Light | OpeningKind::Vent | OpeningKind::Sound);
            let wall = self.beyond(&b, -if is_soft { case.gap } else { case.rim });
            self.screws.iter().map(|(centre, radius)| radius - b.gap_to(*centre)).fold(wall, f64::max).max(0.0)
        };
        s.holes.iter().map(hidden).fold(0.0, f64::max)
    }

    /// What a plug passes outside of the board.
    fn before(&self, w: &Way) -> Block {
        let (from, to) = w.before((self.width, self.height));
        Block::new(from, to, 0.0)
    }

    /// How deep a body stands in the way of a plug, which is wider than its socket.
    pub fn in_the_way(&self, w: &Way, s: &Stance, p: &Pose) -> f64 {
        let before = self.before(w);
        s.body.iter().map(|b| place::PLUG_AIR_MM - b.shifted(p.x, p.y).gap(&before)).fold(0.0, f64::max)
    }

    /// By how much the web is too thin between the openings of an item on `layer` and the one
    /// that a plug has in the wall. That one may reach into floor and lid.
    pub fn beside_mouth(&self, w: &Way, layer: Face, s: &Stance, p: &Pose) -> f64 {
        let reaches = if layer == Face::Bottom { w.z.0 < -self.thickness } else { w.z.1 > 0.0 };
        if !reaches {
            return 0.0;
        }
        let mouth = self.before(w);
        s.holes.iter().map(|(b, _)| place::WALL_MM - b.shifted(p.x, p.y).gap(&mouth)).fold(0.0, f64::max)
    }

    /// What walls and screw posts take from the room beside its plungers, in millimetres.
    fn cramped(&self, s: &Stance, p: &Pose) -> f64 {
        let Some(case) = &self.case else { return 0.0 };
        let cramped = |(at, plunger): &(Point, Plunger)| {
            let room = Block::new(*at, *at, plunger.room()).shifted(p.x, p.y);
            let posts = self.screws.iter().map(|(centre, radius)| (radius - room.gap_to(*centre)).max(0.0));
            self.beyond(&room, -case.gap).max(0.0) + posts.sum::<f64>()
        };
        s.plungers.iter().map(cramped).sum()
    }

    /// How much closer a body is to where the board bends than it should be.
    fn bent(&self, s: &Stance, p: &Pose) -> f64 {
        let short = |b: &Block| {
            let b = b.shifted(p.x, p.y);
            let screws = self.screws.iter().map(|(centre, radius)| place::BEND_MM + radius - b.gap_to(*centre));
            screws.fold(self.beyond(&b, place::BEND_MM), f64::max)
        };
        s.body.iter().map(short).fold(0.0, f64::max)
    }

    /// What it costs that an item stands in screws, beyond the edge, or in the
    /// middle of the board although cables come to it.
    pub fn cost(&self, item: &Item, s: &Stance, p: &Pose) -> Cost {
        const ROUNDING: f64 = 1e-6;
        let deepest = |blocks: &mut dyn Iterator<Item = &Block>, depth: &dyn Fn(&Block) -> f64| {
            let most = blocks.map(|b| depth(&b.shifted(p.x, p.y))).fold(0.0, f64::max);
            if most > ROUNDING { most + TOUCH_MM } else { 0.0 }
        };
        let floor = if item.part.is_none() { std::slice::from_ref(&s.ink) } else { &s.floor[..] };
        let hull = s.hull.shifted(p.x, p.y);
        let (mut sum, mut overhang) = (0.0, 0.0);
        for (centre, radius) in &self.screws {
            if hull.gap_to(*centre) < *radius {
                sum += deepest(&mut floor.iter().flatten().chain(&s.body).chain(&s.dot), &|b| radius - b.gap_to(*centre));
            }
        }
        for hole in &self.cutouts {
            if hull.gap(hole) < self.rim {
                sum += deepest(&mut floor.iter().flatten().chain(&s.dot), &|b| self.rim - b.gap(hole));
                sum += deepest(&mut s.body.iter(), &|b| -b.gap(hole));
            }
        }
        for (n, area, air) in &s.beside {
            let area = area.shifted(p.x, p.y);
            let short = self.loose[*n].0.iter().map(|l| air - area.gap(l)).fold(0.0, f64::max);
            sum += if short > ROUNDING { short + TOUCH_MM } else { 0.0 };
        }
        for (blocks, z) in self.loose.iter().filter(|_| self.case.is_some()) {
            for w in s.ways.iter().map(|w| w.shifted(p.x, p.y)).filter(|w| w.meets(*z)) {
                let before = self.before(&w);
                let short = blocks.iter().map(|l| place::PLUG_AIR_MM - l.gap(&before)).fold(0.0, f64::max);
                sum += if short > ROUNDING { short + TOUCH_MM } else { 0.0 };
            }
        }
        if item.reaches_out {
            sum += deepest(&mut s.openings.iter().flatten(), &|b| self.beyond(b, self.edge));
            if let Some(side) = s.faces {
                sum += deepest(&mut floor.iter().flatten(), &|b| self.beyond_others(b, side, self.rim));
                let out = deepest(&mut s.body.iter(), &|b| self.beyond_others(b, side, 0.0));
                if self.case.is_some() { sum += out } else { overhang = out }
            }
        } else if self.beyond(&hull, self.rim) > 0.0 {
            sum += deepest(&mut floor.iter().flatten(), &|b| self.beyond(b, self.rim));
            let out = deepest(&mut s.body.iter(), &|b| self.beyond(b, 0.0));
            if self.case.is_some() { sum += out } else { overhang = out }
        }
        sum += deepest(&mut s.dot.iter(), &|b| self.beyond(b, 0.0));
        let cables = if item.plugged { self.reach(s, p) } else { 0.0 };
        match item.part {
            Some(_) => {
                let case = HIDDEN * self.hidden(s, p) + CRAMPED * self.cramped(s, p);
                let bent = if item.is_brittle { BENT * self.bent(s, p) } else { 0.0 };
                Cost { hard: sum, soft: s.cost + OVERHANG * overhang + cables + case + bent }
            }
            None if sum > 0.0 => Cost { hard: 0.0, soft: s.cost + LOST + unreadable(item.asked) * sum },
            None => Cost { hard: 0.0, soft: s.cost },
        }
    }
}
