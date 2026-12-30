//! Temperatures of board and parts.

use nihilo_ir::math::Exact as _;
mod later;

pub use later::{endurance, heat_after};

use crate::air::{self, Cuboid, EMISSIVITY};
use crate::copper::{CopperHeat, PLATING_MM, warmer};
use crate::judge::against;
use crate::load::Growing;
use crate::network::Network;
use crate::pulse::MELTS_C;
use crate::sheet::{Lattice, Piece, Sheet};
use crate::stack::{Foil, foils};
use nihilo_geom::{Point, Rect, Shape, TOLERANCE_MM, copper, intersect, place, share, subtract, union};
use nihilo_ir::*;
use std::f64::consts::PI;

/// Watts per metre and kelvin.
pub(crate) const COPPER: f64 = 385.0;
/// Laminate along its glass fibres and across them: Azar and Graebner,
/// "Experimental determination of thermal conductivity of printed wiring boards",
/// SEMI-THERM 1996.
pub(crate) const LAMINATE_ALONG: f64 = 0.81;
pub(crate) const LAMINATE_ACROSS: f64 = 0.29;
/// What fills a hole with a lead in it; the lead itself conducts better.
const SOLDER: f64 = 50.0;
const BRASS: f64 = 110.0;
/// Between a spacer and what it is pressed to, m2K/W. An estimate: textbooks give 5e-6 to 5e-4 for metals in air.
const TOUCHING: f64 = 1e-4;

const CELL_MM: f64 = 1.0;
/// Cells grow on large boards so that there are no more than this many. The field
/// is solved on four times as many of half the size.
const MOST_CELLS: f64 = 15_000.0;
/// Bodies this far above the board give their heat to the air instead.
const RAISED_MM: f64 = 0.5;

/// Copper that covers its cell is as warm as the laminate below. This many times
/// better than a layer of laminate is as good as perfect.
const FIRM: f64 = 100.0;

const KELVIN: f64 = 273.15;
const SQUARE_MM: f64 = 1e-6;

/// Steady state. `watts` per part, by id.
pub fn heat(d: &Design, l: &Layout, watts: &[f64], ambient_c: f64) -> ThermalReport {
    heat_with(d, l, &Heats { watts, ..Heats::default() }, ambient_c)
}

/// What makes heat on a board.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heats<'a> {
    /// Per part, by id, as the simulation has them: with its models at 25 C.
    pub watts: &'a [f64],
    /// What of that grows with the temperature of the part, see [`crate::growing`]. None: nothing.
    pub growing: &'a [Growing],
    /// Of currents in the copper itself, as warm as the warmest room. It grows, too.
    pub copper: &'a [CopperHeat],
    /// How fast the air goes along the board meanwhile, m/s. 0: it stands still.
    pub air: f64,
}

/// The same with all that is known about the heat.
pub fn heat_with(d: &Design, l: &Layout, heats: &Heats, ambient_c: f64) -> ThermalReport {
    solved(d, l, heats, ambient_c, cell(d))
}

/// Kelvin above the room of the warmest place at which each of these makes heat, when nothing else
/// on the board does.
pub(crate) fn by_currents(d: &Design, l: &Layout, copper: &[Vec<CopperHeat>]) -> Vec<f64> {
    let mut model = Model::new(d, l, &[], d.limits.ambient_c.max + KELVIN, cell(d) / 2.0);
    model.load(&Heats { copper: &copper.concat(), ..Heats::default() });
    model.settle();
    let warmest = |all: &Vec<CopperHeat>| {
        let nodes = all.iter().filter_map(|h| model.copper_at(h));
        nodes.map(|n| model.rise[n]).fold(0.0, f64::max)
    };
    copper.iter().map(warmest).collect()
}

/// The same for a board that is asked about many currents, one after the other: it is looked at
/// only once.
pub struct Warmer<'a>(Model<'a>);

impl<'a> Warmer<'a> {
    pub fn new(d: &'a Design, l: &'a Layout) -> Warmer<'a> {
        Warmer(Model::new(d, l, &[], d.limits.ambient_c.max + KELVIN, cell(d) / 2.0))
    }

    /// Kelvin above the room of the warmest copper that makes heat, when nothing else does.
    pub fn by(&self, copper: &[CopperHeat]) -> f64 {
        let mut m = self.0.clone();
        m.load(&Heats { copper, ..Heats::default() });
        m.settle();
        copper.iter().filter_map(|h| m.copper_at(h)).map(|n| m.rise[n]).fold(0.0, f64::max)
    }
}

/// Millimetres of a cell of the report.
fn cell(d: &Design) -> f64 {
    let size = d.board.width_mm * d.board.height_mm;
    let coarser = (4.0 * (size / MOST_CELLS).sqrt()).ceil() / 4.0;
    CELL_MM.max(coarser)
}

/// [`heat`] with cells of another size, to see what they do to the result.
pub fn heat_at(d: &Design, l: &Layout, watts: &[f64], ambient_c: f64, cell_mm: f64) -> ThermalReport {
    solved(d, l, &Heats { watts, ..Heats::default() }, ambient_c, cell_mm)
}

fn solved(d: &Design, l: &Layout, heats: &Heats, ambient_c: f64, cell_mm: f64) -> ThermalReport {
    let mut model = Model::new(d, l, heats.watts, ambient_c + KELVIN, cell_mm / 2.0);
    model.load(heats);
    let imbalance = model.settle();
    let mut out = model.report(ambient_c, cell_mm, imbalance);
    model.without_own(&mut out, |m| _ = m.settle());
    out
}

/// Kelvin per watt between the inside of a part and the board under its pads.
///
/// Some packages state it. Most state only the resistance to the air, measured on a board. In
/// datasheets that state both, 0.2 to 0.7 of it lie between chip and board; we
/// take 0.6. Where nothing is stated, resistance falls with the size of the body:
/// 68 K/W for 1 mm2 of ceramic chip (Vishay, "Thermal management in surface-
/// mounted resistor applications": 90 for 0402, 63 for 0603, 38 for 0805, 32 for
/// 1206), five times as much for anything moulded.
fn to_board(def: &PartDef, body: &Body) -> f64 {
    let side = (body.size_mm.0 * body.size_mm.1).sqrt().max(0.3);
    if let Some(stated) = def.ratings.theta_jb {
        return stated;
    }
    match (def.ratings.theta_ja, def.class) {
        (Some(ja), _) => 0.6 * ja,
        (None, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor) => 68.0 / side,
        _ => 340.0 / side,
    }
}

/// Slices of laminate, `thickness` cells thick altogether, between two layers of copper. Where
/// they have this height, copper that covers whole cells ends exactly at the edge of the last one;
/// see [`Model::contact`].
fn slices(thickness: f64, least: f64) -> usize {
    (thickness / (3.0 * LAMINATE_ACROSS / LAMINATE_ALONG).sqrt()).round().clamp(least, 8.0) as usize
}

/// Conductivity of the walls of an enclosure.
fn wall_conductivity(material: &str) -> f64 {
    match material {
        // Housings that one buys, for comparison with what their makers publish.
        "PC" => 0.20,
        "ALU" => 150.0,
        _ => Plastic::named(material).map_or(0.15, |p| p.conductivity),
    }
}

/// Where heat passes on in a way that depends on the temperatures.
#[derive(Clone, Copy)]
enum Law {
    /// Into the open, by convection and radiation.
    Open(Cuboid),
    /// Up through a layer of air, metres, and by radiation across it.
    Gap(f64),
    /// Between a surface in the enclosure and the air inside.
    Film,
    /// Radiation between surfaces that face each other.
    Glow,
    /// The same at every temperature: a stated resistance, or what closed solutions want.
    Even(f64),
}

#[derive(Clone, Copy)]
struct Exchange {
    from: usize,
    /// None: the room.
    to: Option<usize>,
    /// Square metres.
    area: f64,
    law: Law,
}

/// Air inside an enclosure and the two faces of its lid and sides.
#[derive(Clone, Copy)]
struct Inside {
    air: usize,
    inner: usize,
    outer: usize,
    /// Metres of air between board and lid, and between its edge and the wall.
    height: f64,
    gap: f64,
}

#[derive(Clone)]
struct PartNode {
    part: PartId,
    node: usize,
    /// At 25 C.
    watts: f64,
    growing: Growing,
    /// Copper nodes under its pads and the share of its pads on them.
    lands: Vec<(usize, f64)>,
    /// Watts per kelvin from its inside to all of them.
    down: f64,
}

#[derive(Clone)]
struct SinkNode {
    node: usize,
    sink: HeatSink,
    /// Nodes of the board that it touches, watts per kelvin to each.
    touches: Vec<(usize, f64)>,
}

/// Part of a cell that lies below a raised body.
#[derive(Clone, Copy)]
struct Cover {
    share: f64,
    body: usize,
    gap: f64,
}

/// Nodes: the laminate plane by plane from the solder side up, the copper of every layer in
/// the same order, parts, and the enclosure.
#[derive(Clone)]
struct Model<'a> {
    d: &'a Design,
    l: &'a Layout,
    /// Kelvin.
    room: f64,
    /// Speed of the air along a board in the open, m/s.
    air: f64,
    lattice: Lattice,
    laminate: Sheet,
    /// Metres of laminate between a plane and the one above it.
    slices: Vec<f64>,
    foils: Vec<Foil>,
    /// By [`Copper::index`], and the plane of laminate that each lies on.
    copper: Vec<Sheet>,
    planes: Vec<usize>,
    nodes: usize,
    parts: Vec<PartNode>,
    sinks: Vec<SinkNode>,
    inside: Option<Inside>,
    /// Conductances that do not depend on the temperatures.
    links: Vec<(usize, usize, f64)>,
    exchanges: Vec<Exchange>,
    /// Watts of currents per node, with copper as warm as the warmest room.
    currents: Vec<(usize, f64)>,
    /// Makes no heat, to see how warm the others make it.
    silent: Option<PartId>,
    /// Kelvin above the room per node.
    rise: Vec<f64>,
}

impl<'a> Model<'a> {
    fn new(d: &'a Design, l: &'a Layout, watts: &[f64], room: f64, cell: f64) -> Model<'a> {
        Model::over(d, l, watts, room, cell, foils(&d.board))
    }

    fn over(d: &'a Design, l: &'a Layout, watts: &[f64], room: f64, cell: f64, foils: Vec<Foil>) -> Model<'a> {
        let polygon = |s: &Shape| Polygon::from(s.polygon(TOLERANCE_MM));
        let holes: Vec<Polygon> = copper::holes(d, l).iter().filter(|h| !h.plated).map(|h| polygon(&h.shape)).collect();
        let board = subtract(&[polygon(&place::outline(&d.board, 0.0))], &holes);
        let lattice = Lattice::over(Rect { min: (0.0, 0.0), max: (d.board.width_mm, d.board.height_mm) }, cell);
        let cut = |layer: Copper| {
            let own: Vec<Polygon> = copper::pieces(d, l, layer).iter().map(|p| polygon(&p.shape)).collect();
            let poured: Vec<Polygon> = l.pours.iter().filter(|p| p.layer == layer).flat_map(|p| p.polygons.clone()).collect();
            Sheet::cut(&intersect(&union(&own, &poured), &board), &lattice)
        };
        let copper: Vec<Sheet> = d.board.coppers().map(cut).collect();
        // From the solder side up, as the planes are counted.
        let (mut slices, mut planes) = (Vec::new(), vec![0]);
        for two in foils.windows(2).rev() {
            let gap = two[1].depth_mm - two[0].depth_mm;
            let many = self::slices(gap / lattice.cell, if foils.len() == 2 { 2.0 } else { 1.0 });
            slices.extend(std::iter::repeat_n(gap * 1e-3 / many as f64, many));
            planes.push(slices.len());
        }
        planes.reverse();
        let mut m = Model {
            d,
            l,
            room,
            air: 0.0,
            laminate: Sheet::cut(&board, &lattice),
            slices,
            foils,
            lattice,
            copper,
            planes,
            nodes: 0,
            parts: Vec::new(),
            sinks: Vec::new(),
            inside: None,
            links: Vec::new(),
            exchanges: Vec::new(),
            currents: Vec::new(),
            silent: None,
            rise: Vec::new(),
        };
        m.nodes = m.copper_node(0, m.copper[0].pieces.len());
        m.add_board();
        m.enclose();
        let covers = m.add_parts(watts);
        let taken = m.add_sinks();
        let body = Cuboid::new(d.board.width_mm * 1e-3, d.board.height_mm * 1e-3, d.board.thickness_mm * 1e-3);
        Face::ALL.into_iter().for_each(|side| m.add_surface(side, &covers[side.index()], &taken[side.index()], body));
        m.add_rim(body);
        m
    }

    fn load(&mut self, heats: &Heats) {
        for p in &mut self.parts {
            p.watts = heats.watts.get(p.part).copied().filter(|w| w.is_finite()).unwrap_or(0.0);
            p.growing = heats.growing.get(p.part).copied().unwrap_or_default();
        }
        self.add_currents(heats.copper);
        // Nobody computes how air goes through an enclosure, or along the outside of one.
        self.air = if self.inside.is_none() { heats.air } else { 0.0 };
    }

    /// Each into the copper at its place, or into the laminate where a cell holds none of it.
    fn add_currents(&mut self, all: &[CopperHeat]) {
        let mut sums = vec![0.0; self.nodes];
        for h in all {
            if let Some(node) = self.copper_at(h) {
                sums[node] += h.watts;
            } else if let Some(cell) = self.lattice.cell_at(h.at) {
                let plane = self.planes[h.layer.index()];
                self.shares(cell).for_each(|(p, share)| sums[self.laminate_node(plane, p)] += share * h.watts);
            }
        }
        self.currents = sums.into_iter().enumerate().filter(|(_, w)| *w > 0.0).collect();
    }

    fn copper_at(&self, h: &CopperHeat) -> Option<usize> {
        let (layer, cell) = (h.layer.index(), self.lattice.cell_at(h.at)?);
        let sheet = &self.copper[layer];
        let piece = sheet.piece_at(h.at).or_else(|| sheet.pieces_of(cell).next())?;
        Some(self.copper_node(layer, piece))
    }

    /// Watts per node that currents make at the present temperatures. Copper that melts gets no
    /// warmer: the numbers stay finite, and far above every limit.
    fn heated(&self) -> Vec<(usize, f64)> {
        let at = |node: usize| warmer(self.celsius(node)) / warmer(self.d.limits.ambient_c.max);
        self.currents.iter().map(|(node, watts)| (*node, watts * at(*node))).collect()
    }

    fn celsius(&self, node: usize) -> f64 {
        (self.room - KELVIN + self.rise[node]).min(MELTS_C)
    }

    /// Of a part at its present temperature.
    fn watts(&self, p: &PartNode) -> f64 {
        if self.silent == Some(p.part) { 0.0 } else { p.watts + p.growing.more(self.celsius(p.node)) }
    }

    /// Watts per node of everything at the present temperatures.
    fn fed(&self) -> Vec<(usize, f64)> {
        let parts = self.parts.iter().map(|p| (p.node, self.watts(p)));
        parts.chain(self.sinks.iter().map(|s| (s.node, s.sink.watts))).chain(self.heated()).collect()
    }

    /// Planes are counted from 0, the solder side.
    fn laminate_node(&self, plane: usize, piece: usize) -> usize {
        plane * self.laminate.pieces.len() + piece
    }

    fn copper_node(&self, layer: usize, piece: usize) -> usize {
        let below: usize = self.copper[layer + 1..].iter().map(|s| s.pieces.len()).sum();
        self.laminate_node(self.slices.len() + 1, 0) + below + piece
    }

    fn outer(&self, side: Face) -> usize {
        self.d.board.copper(side).index()
    }

    /// The plane of laminate at the surface of a side.
    fn face(&self, side: Face) -> usize {
        self.planes[self.outer(side)]
    }

    /// The slices that touch a plane.
    fn beside(&self, plane: usize) -> &[f64] {
        &self.slices[plane.saturating_sub(1)..(plane + 1).min(self.slices.len())]
    }

    /// Metres of laminate that belong to a plane.
    fn thickness(&self, plane: usize) -> f64 {
        self.beside(plane).iter().sum::<f64>() / 2.0
    }

    /// Watts per kelvin between a piece of copper and the laminate of its cell on one side of it,
    /// of which the first slice is `slice` metres high. Heat crowds at the rim of copper within less
    /// than a cell; this makes up for it, so that the field further away has its exact size. `wide`:
    /// it touches a piece without rim.
    fn contact(&self, piece: &Piece, slice: f64, wide: bool) -> f64 {
        let cell = self.lattice.cell;
        let firm = FIRM * LAMINATE_ACROSS * piece.area * SQUARE_MM / slice;
        let spread = if piece.rim == 0.0 {
            return firm;
        } else if wide {
            // The edge of a plane. Without a resistance it acts on this grid as if it lay
            // 1/4 + decay / (2 (1 - decay)) cells beyond the last node, by Wiener's and Hopf's solution
            // for the equations of the grid: half a cell with a ratio of 3. This moves it to its place.
            let ratio = LAMINATE_ALONG / LAMINATE_ACROSS * (slice * 1e3 / cell).powi_(2);
            let decay = 1.0 + 2.0 / ratio - ((1.0 + 2.0 / ratio).powi_(2) - 1.0).sqrt();
            let rim = piece.rim / cell;
            let covered = piece.area / (cell * cell) + rim * (0.25 - decay / (2.0 * (1.0 - decay)));
            LAMINATE_ALONG * slice / (2.0 * decay.sqrt()) * rim * covered.max(0.0) / (1.0 - covered)
        } else {
            // A strip of width w is as good as a wire of radius w / 4, a node of a grid
            // as one of 0.14 times the diagonal of its mesh (Peaceman 1983), in lengths
            // scaled to the conductivities.
            let mesh = cell.hypot_(slice * 1e3 * (LAMINATE_ALONG / LAMINATE_ACROSS).sqrt());
            let narrowing = (4.0 * 0.1403 * mesh * cell / piece.area).ln_();
            PI * (LAMINATE_ALONG * LAMINATE_ACROSS).sqrt() * piece.rim / 2.0 * 1e-3 / narrowing
        };
        // Neither formula has anything to correct where it turns negative.
        if spread < 0.0 { firm } else { spread.min(firm) }
    }

    /// Laminate of a cell and how it shares what lies on it.
    fn shares(&self, cell: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let pieces = self.laminate.pieces_of(cell);
        let total: f64 = self.laminate.pieces[pieces.clone()].iter().map(|p| p.area).sum();
        pieces.filter(move |_| total > 0.0).map(move |p| (p, self.laminate.pieces[p].area / total))
    }

    /// Conduction in the laminate, in the copper, between them and through plated
    /// holes.
    fn add_board(&mut self) {
        let cell = self.lattice.cell;
        let mut links = Vec::new();
        for plane in 0..=self.slices.len() {
            let node = |p: usize| self.laminate_node(plane, p);
            for j in &self.laminate.joints {
                links.push((node(j.from), node(j.to), LAMINATE_ALONG * self.thickness(plane) * j.open / cell));
            }
            for (p, piece) in self.laminate.pieces.iter().enumerate().filter(|_| plane > 0) {
                links.push((self.laminate_node(plane - 1, p), node(p), LAMINATE_ACROSS * piece.area * SQUARE_MM / self.slices[plane - 1]));
            }
        }
        for (layer, sheet) in self.copper.iter().enumerate() {
            for j in &sheet.joints {
                let conductance = COPPER * self.foils[layer].um * 1e-6 * j.open / cell;
                links.push((self.copper_node(layer, j.from), self.copper_node(layer, j.to), conductance));
            }
            let adjacent = sheet.adjacent();
            for (c, piece) in sheet.pieces.iter().enumerate() {
                let wide = adjacent.of(c).iter().any(|other| sheet.pieces[*other as usize].rim == 0.0);
                // Laminate above and below copper inside the board take their heat side by side.
                let contact: f64 = self.beside(self.planes[layer]).iter().map(|slice| self.contact(piece, *slice, wide)).sum();
                for (p, share) in self.shares(piece.cell) {
                    links.push((self.copper_node(layer, c), self.laminate_node(self.planes[layer], p), contact * share));
                }
            }
        }
        for hole in copper::holes(self.d, self.l).iter().filter(|h| h.plated) {
            let middle = middle(&hole.shape);
            let ends = self.copper.iter().enumerate().filter_map(|(layer, s)| Some((layer, self.copper_node(layer, s.piece_at(middle)?))));
            let area = |s: &Shape| nihilo_geom::area(&[s.polygon(TOLERANCE_MM / 10.0).into()]);
            let (hollow, whole) = (area(&hole.shape), area(&hole.shape.grown(PLATING_MM)));
            let soldered = matches!(hole.origin, copper::Origin::Pad(part, i) if self.d.footprint(part).pads[i].kind == PadKind::Tht);
            let filling = if soldered { SOLDER * hollow } else { 0.0 };
            for two in ends.collect::<Vec<_>>().windows(2) {
                let [(upper, from), (lower, to)] = [two[0], two[1]];
                let long = (self.foils[lower].depth_mm - self.foils[upper].depth_mm) * 1e-3;
                links.push((from, to, (COPPER * (whole - hollow) + filling) * SQUARE_MM / long));
            }
        }
        self.links = links;
    }

    /// Air and walls. The bottom stands on something and passes nothing on, so
    /// what the solder side gives off comes back to it.
    fn enclose(&mut self) {
        let (Some(e), Some((x, y, z))) = (&self.d.enclosure, self.d.outer_mm()) else { return };
        let height = (self.d.stack().above_mm + e.above_mm).max(0.1);
        let node = self.nodes;
        self.nodes += 3;
        let inside = Inside { air: node, inner: node + 1, outer: node + 2, height: height * 1e-3, gap: e.gap_mm.max(0.1) * 1e-3 };
        let (w, h) = (x - 2.0 * e.wall_mm, y - 2.0 * e.wall_mm);
        let within = (w * h + 2.0 * (w + h) * height) * SQUARE_MM;
        let outside = (x * y + 2.0 * (x + y) * z) * SQUARE_MM;
        let open = Law::Open(Cuboid::new(x * 1e-3, y * 1e-3, z * 1e-3));
        self.links.push((inside.inner, inside.outer, wall_conductivity(&e.material) * outside / (e.wall_mm.max(0.1) * 1e-3)));
        self.exchanges.push(Exchange { from: inside.air, to: Some(inside.inner), area: within, law: Law::Film });
        self.exchanges.push(Exchange { from: inside.outer, to: None, area: outside, law: open });
        self.inside = Some(inside);
    }

    /// What a surface that looks into the air gives off.
    fn give_off(&mut self, side: Face, from: usize, area: f64, body: Cuboid) {
        match self.inside {
            None => self.exchanges.push(Exchange { from, to: None, area, law: Law::Open(body) }),
            Some(inside) if side == Face::Top => {
                self.exchanges.push(Exchange { from, to: Some(inside.air), area, law: Law::Film });
                self.exchanges.push(Exchange { from, to: Some(inside.inner), area, law: Law::Glow });
            }
            Some(_) => {}
        }
    }

    /// Returns what raised bodies cover, per side and cell.
    fn add_parts(&mut self, watts: &[f64]) -> [Vec<Option<Cover>>; 2] {
        let mut covers = [vec![None; self.lattice.cells()], vec![None; self.lattice.cells()]];
        for at in &self.l.placements {
            let (def, body, node) = (self.d.def(at.part), self.d.body(at.part), self.nodes);
            self.nodes += 1;
            let lands = self.lands(at, def.ratings.theta_jb.is_some());
            let leads: f64 =
                self.d.footprint(at.part).pads.iter().filter(|p| p.kind == PadKind::Tht).filter_map(|p| p.drill).map(|(w, h)| w * h).sum();
            let (w, h, tall) = body.size_mm;
            let gap = body.offset_mm.2;
            let raised = gap >= RAISED_MM && !lands.is_empty();
            let total = if raised && leads > 0.0 {
                // Leads take up about half of their holes.
                BRASS * 0.5 * leads * 1e-3 / gap
            } else {
                1.0 / to_board(def, body)
            };
            for (land, share) in &lands {
                self.links.push((node, *land, total * share));
            }
            if raised || lands.is_empty() {
                let area = (w * h + 2.0 * (w + h) * tall).max(1.0) * SQUARE_MM;
                let shape = Cuboid::new(w.max(0.5) * 1e-3, h.max(0.5) * 1e-3, tall.max(0.5) * 1e-3);
                // Nothing else would take the heat of a part without pads.
                self.give_off(if lands.is_empty() { Face::Top } else { at.face }, node, area, shape);
            }
            if raised {
                let (x, y) = (body.offset_mm.0, body.offset_mm.1);
                let shadow = place::rect(at, &RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 });
                for (cell, area) in self.lattice.overlaps(&shadow.polygon(TOLERANCE_MM)) {
                    let share = (area.0 / (self.lattice.cell * self.lattice.cell)).min(1.0);
                    covers[at.face.index()][cell].get_or_insert(Cover { share, body: node, gap: gap * 1e-3 });
                }
            }
            let watts = watts.get(at.part).copied().filter(|w| w.is_finite()).unwrap_or(0.0);
            self.parts.push(PartNode { part: at.part, node, watts, growing: Growing::default(), lands, down: total });
        }
        covers
    }

    /// Returns the share of every cell that lies under a heat sink, per side.
    fn add_sinks(&mut self) -> [Vec<f64>; 2] {
        let mut taken = [vec![0.0; self.lattice.cells()], vec![0.0; self.lattice.cells()]];
        for sink in &self.d.board.heatsinks {
            let (node, r) = (self.nodes, sink.area());
            self.nodes += 1;
            self.exchanges.push(Exchange { from: node, to: None, area: 1.0, law: Law::Even(1.0 / sink.to_air) });
            let mut own = vec![0.0; self.lattice.cells()];
            for (cell, (area, _)) in self.lattice.overlaps(&[(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]) {
                own[cell] = (area / (self.lattice.cell * self.lattice.cell)).min(1.0);
                taken[sink.side.index()][cell] += own[cell];
            }
            if let Some(gap) = sink.gap {
                self.stand_off(node, sink, gap, &own);
                self.sinks.push(SinkNode { node, sink: *sink, touches: Vec::new() });
                continue;
            }
            // Per square millimetre.
            let through = 1.0 / (sink.through * sink.width_mm * sink.height_mm);
            let surface = self.surface(sink.side).into_iter().filter(|(cell, ..)| own[*cell] > 0.0);
            let touches: Vec<(usize, f64)> = surface.map(|(cell, from, area)| (from, through * area * own[cell])).collect();
            self.links.extend(touches.iter().map(|(from, g)| (*from, node, *g)));
            self.sinks.push(SinkNode { node, sink: *sink, touches });
        }
        taken
    }

    /// Air, and the spacers around the screws. The screws themselves are left out: they touch the board with their heads alone.
    fn stand_off(&mut self, node: usize, sink: &HeatSink, gap: Gap, own: &[f64]) {
        let surface = self.surface(sink.side);
        for (cell, from, area) in surface.iter().filter(|(cell, ..)| own[*cell] > 0.0) {
            // From below to above.
            let (from, to) = if sink.side == Face::Bottom { (node, *from) } else { (*from, node) };
            self.exchanges.push(Exchange { from, to: Some(to), area: area * SQUARE_MM * own[*cell], law: Law::Gap(gap.mm * 1e-3) });
        }
        let Some(spacers) = gap.spacers else { return };
        let ends = 2.0 * TOUCHING + gap.mm * 1e-3 / spacers.conductivity;
        for hole in self.d.board.holes.iter().filter(|h| sink.reaches(h)) {
            let ring = Shape::disc((hole.x_mm, hole.y_mm), spacers.across_mm).polygon(TOLERANCE_MM);
            let mut shares = vec![0.0; self.lattice.cells()];
            for (cell, (area, _)) in self.lattice.overlaps(&ring) {
                let there: f64 = self.laminate.pieces[self.laminate.pieces_of(cell)].iter().map(|p| p.area).sum();
                shares[cell] = if there > 0.0 { (area / there).min(1.0) } else { 0.0 };
            }
            for (cell, from, area) in surface.iter().filter(|(cell, ..)| shares[*cell] > 0.0) {
                let area = area * SQUARE_MM * shares[*cell];
                self.exchanges.push(Exchange { from: *from, to: Some(node), area, law: Law::Even(1.0 / ends) });
            }
        }
    }

    /// What crosses a gap to a heat sink, watts.
    fn across(&self, node: usize) -> f64 {
        let film = self.film();
        let into = |e: &Exchange| {
            let watts = |to: usize| self.conductance(e, film) * (self.rise[e.from] - self.rise[to]);
            match e.to {
                Some(to) if to == node => watts(to),
                Some(to) if e.from == node => -watts(to),
                _ => 0.0,
            }
        };
        self.exchanges.iter().map(into).sum()
    }

    /// Parts with a body on the side of the heat sink, or with leads that come out there.
    fn in_the_way(&self, s: &HeatSink) -> Vec<PartId> {
        let area = [Polygon::from(
            [(s.area().x0, s.area().y0), (s.area().x1, s.area().y0), (s.area().x1, s.area().y1), (s.area().x0, s.area().y1)].to_vec(),
        )];
        let meets = |shape: &Shape| nihilo_geom::area(&intersect(&area, &[shape.polygon(TOLERANCE_MM).into()])) > 1e-6;
        let blocks = |at: &&Placement| {
            let (w, h, tall) = self.d.body(at.part).size_mm;
            let (x, y, raised) = self.d.body(at.part).offset_mm;
            if let Some(gap) = s.gap {
                let body = RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
                return at.face == s.side && raised + tall > gap.mm && meets(&place::rect(at, &body));
            }
            let body = RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
            let leads = self.d.footprint(at.part).pads.iter().filter(|p| p.kind == PadKind::Tht);
            (at.face == s.side && meets(&place::rect(at, &body))) || leads.into_iter().any(|p| meets(&place::pad(at, p)))
        };
        let mut all: Vec<PartId> = self.l.placements.iter().filter(blocks).map(|at| at.part).collect();
        all.sort_unstable();
        all
    }

    /// Copper under the pads of a part. A `stated` resistance ends at the die pad: the leads hang on
    /// thin wires and take no part, unless all pads are of about the same size.
    fn lands(&self, at: &Placement, stated: bool) -> Vec<(usize, f64)> {
        let mut lands: Vec<(usize, f64)> = Vec::new();
        let pads: Vec<&Pad> = self.d.footprint(at.part).pads.iter().filter(|p| p.kind.is_land()).collect();
        let largest = pads.iter().map(|p| p.w * p.h).fold(0.0, f64::max);
        for pad in pads.into_iter().filter(|p| !stated || p.w * p.h >= largest / 2.0) {
            let ring = place::pad(at, pad).polygon(TOLERANCE_MM);
            for side in at.pad_faces(pad) {
                for (_, (area, middle)) in self.lattice.overlaps(&ring) {
                    let layer = self.outer(*side);
                    if let Some(piece) = self.copper[layer].piece_at(middle) {
                        lands.push((self.copper_node(layer, piece), area));
                    }
                }
            }
        }
        let total: f64 = lands.iter().map(|l| l.1).sum();
        lands.iter_mut().for_each(|l| l.1 /= total);
        lands
    }

    /// Temperature nodes on the face of a side with their cells and square
    /// millimetres: copper, and the laminate that it leaves bare.
    fn surface(&self, side: Face) -> Vec<(usize, usize, f64)> {
        let mut bare: Vec<f64> = self.laminate.pieces.iter().map(|p| p.area).collect();
        let mut out = Vec::new();
        let layer = self.outer(side);
        for (c, piece) in self.copper[layer].pieces.iter().enumerate() {
            out.push((piece.cell, self.copper_node(layer, c), piece.area));
            self.shares(piece.cell).for_each(|(p, share)| bare[p] -= share * piece.area);
        }
        for (p, area) in bare.into_iter().enumerate().filter(|(_, a)| *a > 0.0) {
            out.push((self.laminate.pieces[p].cell, self.laminate_node(self.face(side), p), area));
        }
        out
    }

    fn add_surface(&mut self, side: Face, covers: &[Option<Cover>], taken: &[f64], board: Cuboid) {
        for (cell, from, area) in self.surface(side) {
            let area = area * SQUARE_MM;
            let mut free = 1.0 - taken[cell].min(1.0);
            if let Some(cover) = covers[cell] {
                let share = cover.share.min(free);
                free -= share;
                let (from, to) = if side == Face::Top { (from, cover.body) } else { (cover.body, from) };
                self.exchanges.push(Exchange { from, to: Some(to), area: area * share, law: Law::Gap(cover.gap) });
            }
            if free > 0.0 {
                self.give_off(side, from, area * free, board);
            }
        }
    }

    /// The narrow sides of the board and the walls of its holes.
    fn add_rim(&mut self, board: Cuboid) {
        let (to, law) = self.inside.map_or((None, Law::Open(board)), |i| (Some(i.inner), Law::Gap(i.gap)));
        for plane in 0..=self.slices.len() {
            for (p, piece) in self.laminate.pieces.iter().enumerate().filter(|(_, p)| p.rim > 0.0) {
                let area = piece.rim * 1e-3 * self.thickness(plane);
                self.exchanges.push(Exchange { from: self.laminate_node(plane, p), to, area, law });
            }
        }
    }

    /// Watts per kelvin at the present temperatures. `film` is the coefficient
    /// between any surface inside the enclosure and the air there.
    fn conductance(&self, e: &Exchange, film: f64) -> f64 {
        let (from, to) = (self.room + self.rise[e.from], self.room + e.to.map_or(0.0, |to| self.rise[to]));
        let coefficient = match e.law {
            Law::Open(body) => body.in_wind(from, to, self.air) + air::glow(EMISSIVITY, from, to),
            Law::Gap(thickness) => air::layer(thickness, from, to) + air::glow_across(from, to),
            Law::Film => film,
            Law::Glow => air::glow_across(from, to),
            Law::Even(coefficient) => coefficient,
        };
        e.area * coefficient
    }

    /// The air between board and lid as one layer, each surface with its half.
    fn film(&self) -> f64 {
        let Some(inside) = self.inside else { return 0.0 };
        let top = self.face(Face::Top);
        let mean = self
            .laminate
            .pieces
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(sum, area), (p, piece)| (sum + piece.area * self.rise[self.laminate_node(top, p)], area + piece.area));
        let board = if mean.1 > 0.0 { mean.0 / mean.1 } else { 0.0 };
        2.0 * air::layer(inside.height, self.room + board, self.room + self.rise[inside.inner])
    }

    /// Everything that conducts and feeds at the present temperatures, and the conductances of the
    /// exchanges in it.
    fn network(&self) -> (Network, Vec<f64>) {
        let film = self.film();
        let mut net = Network::new(self.nodes);
        self.links.iter().for_each(|(a, b, g)| net.link(*a, *b, *g));
        let through: Vec<f64> = self.exchanges.iter().map(|e| self.conductance(e, film)).collect();
        for (e, g) in self.exchanges.iter().zip(&through) {
            match e.to {
                Some(to) => net.link(e.from, to, *g),
                None => net.hold(e.from, *g, 0.0),
            }
        }
        self.fed().iter().for_each(|(node, watts)| net.feed(*node, *watts));
        (net, through)
    }

    /// Finds the temperatures at which everything gives off what it takes in, and
    /// returns the share of the heat for which that is not so.
    fn settle(&mut self) -> f64 {
        self.rise = vec![10.0; self.nodes];
        let produced: f64 = self.fed().iter().map(|f| f.1.abs()).sum();
        if produced == 0.0 {
            self.rise = vec![0.0; self.nodes];
            return 0.0;
        }
        let mut off = 1.0f64;
        for _ in 0..MOST_ROUNDS {
            let (net, before) = self.network();
            let fed = self.fed();
            net.solve(&mut self.rise, (0.01 * off).clamp(1e-6, 1e-3) * produced);
            // What flows at the new temperatures, against what was assumed.
            let film = self.film();
            let wrong = |(e, g): (&Exchange, &f64)| {
                ((self.conductance(e, film) - g) * (self.rise[e.from] - e.to.map_or(0.0, |to| self.rise[to]))).abs()
            };
            off = self.exchanges.iter().zip(&before).map(wrong).sum::<f64>() / produced;
            off += fed.iter().zip(self.fed()).map(|(a, b)| (a.1 - b.1).abs()).sum::<f64>() / produced;
            if off < 1e-4 {
                break;
            }
        }
        let film = self.film();
        let lost: f64 = self.exchanges.iter().filter(|e| e.to.is_none()).map(|e| self.conductance(e, film) * self.rise[e.from]).sum();
        let total: f64 = self.fed().iter().map(|f| f.1).sum();
        (lost - total).abs() / produced
    }

    /// Looks again, without its own heat, at each part that comes near a limit which is one of the air around it.
    fn without_own(&self, t: &mut ThermalReport, again: impl Fn(&mut Self) + Sync) {
        let room = t.ambient_c;
        let near = |p: &PartHeat| {
            let def = self.d.def(p.part);
            let of_the_air = def.ratings.junction_c.is_none() && !def.class.range_is_of_the_body();
            of_the_air && p.watts > 0.0 && p.limit_c.is_some_and(|limit| against(p.junction_c, room, limit).1)
        };
        let which: Vec<usize> = (0..t.parts.len()).filter(|i| near(&t.parts[*i])).collect();
        let alone = |i: &usize| {
            let part = t.parts[*i].part;
            let mut m = Model { silent: Some(part), ..self.clone() };
            again(&mut m);
            m.parts.iter().find(|x| x.part == part).map(|x| room + m.rise[x.node])
        };
        let found = share::each(&which, alone);
        which.iter().zip(found).for_each(|(i, c)| t.parts[*i].without_own_c = c);
    }

    fn report(&self, ambient_c: f64, cell_mm: f64, imbalance: f64) -> ThermalReport {
        let inside_c = ambient_c + self.inside.map_or(0.0, |i| self.rise[i.air]);
        let (columns, rows) = (self.lattice.columns.div_ceil(2), self.lattice.rows.div_ceil(2));
        let mut board_c = vec![inside_c as f32; columns * rows];
        let mut hottest = vec![f64::NEG_INFINITY; columns * rows];
        for side in Face::ALL {
            for (at, mean) in self.means(side, columns, rows).into_iter().enumerate() {
                if let Some(mean) = mean.filter(|m| *m > hottest[at]) {
                    hottest[at] = mean;
                    board_c[at] = (ambient_c + mean) as f32;
                }
            }
        }
        let part = |p: &PartNode| {
            let board: f64 = p.lands.iter().map(|(land, share)| self.rise[*land] * share).sum();
            let ratings = &self.d.def(p.part).ratings;
            PartHeat {
                part: p.part,
                watts: self.watts(p),
                board_c: if p.lands.is_empty() { inside_c } else { ambient_c + board },
                junction_c: ambient_c + self.rise[p.node],
                limit_c: ratings.junction_c.or(ratings.ambient_c).map(|r| r.max),
                without_own_c: None,
            }
        };
        let parts = self.parts.iter().map(part).collect();
        let sink = |s: &SinkNode| SinkHeat {
            sink_c: ambient_c + self.rise[s.node],
            watts: match s.sink.gap {
                Some(_) => self.across(s.node),
                None => s.touches.iter().map(|(from, g)| g * (self.rise[*from] - self.rise[s.node])).sum(),
            },
            in_the_way: self.in_the_way(&s.sink),
        };
        let sinks = self.sinks.iter().map(sink).collect();
        let copper_watts = self.heated().iter().map(|c| c.1).sum();
        ThermalReport { ambient_c, inside_c, air: self.air, copper_watts, cell_mm, columns, rows, board_c, parts, sinks, imbalance }
    }

    /// Mean rise of one side per cell of the report, which has two by two of ours;
    /// none where there is no board.
    fn means(&self, side: Face, columns: usize, rows: usize) -> Vec<Option<f64>> {
        let mut sums = vec![(0.0, 0.0); columns * rows];
        for (cell, node, area) in self.surface(side) {
            let (column, row) = (cell % self.lattice.columns, cell / self.lattice.columns);
            let sum = &mut sums[row / 2 * columns + column / 2];
            *sum = (sum.0 + area * self.rise[node], sum.1 + area);
        }
        sums.into_iter().map(|(sum, area)| (area > 1e-6).then(|| sum / area)).collect()
    }
}

/// Rounds until the coefficients fit the temperatures; five or six are usual.
const MOST_ROUNDS: usize = 40;

fn middle(s: &Shape) -> Point {
    let b = s.bounds();
    ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{design, lug, net, part, put, rectangle};

    /// What a square of a board conducts that is copper on both sides.
    const SHEETS: f64 = 2.0 * COPPER * 35e-6 + LAMINATE_ALONG * 1.6e-3;
    const EVEN: f64 = 12.0;

    /// A board of nothing but copper with two lands on top of each other: with half
    /// of the heat in each, the field has two dimensions and not three.
    fn board(size: (f64, f64), corner: f64, land: (f64, f64), at: (f64, f64)) -> (Design, Layout) {
        let mut d = design(&format!(
            "{}device T {{ net V 3.3V; net GND ground; a: Lug; b: Lug {{ bottom }}; a.P -- V; b.P -- GND }}",
            lug("Lug", land.0, land.1)
        ));
        (d.board.width_mm, d.board.height_mm, d.board.corner_mm) = (size.0, size.1, corner);
        let mut l = Layout::default();
        put(&d, &mut l, &[("a", at.0, at.1, 0.0), ("b", at.0, at.1, 0.0)]);
        l.placements.iter_mut().find(|p| p.part == part(&d, "b")).unwrap().face = Face::Bottom;
        let whole = vec![rectangle(0.0, 0.0, size.0, size.1)];
        l.pours = Face::ALL.map(|layer| Pour { net: 0, layer: d.board.copper(layer), polygons: whole.clone() }).to_vec();
        (d, l)
    }

    /// 1 W into such a board, all surfaces cooled alike. Rise per cell and the
    /// number of columns.
    fn rise(d: &Design, l: &Layout, cell: f64) -> (Vec<f64>, usize) {
        let mut m = Model::new(d, l, &vec![0.5; d.parts.len()], 293.0, cell / 2.0);
        m.exchanges.iter_mut().for_each(|e| e.law = Law::Even(EVEN));
        assert!(m.settle() < 1e-3);
        let (columns, rows) = (m.lattice.columns.div_ceil(2), m.lattice.rows.div_ceil(2));
        (m.means(Face::Top, columns, rows).into_iter().map(|t| t.unwrap_or(f64::NAN)).collect(), columns)
    }

    /// 1 W into the first millimetre of a strip: a fin.
    #[test]
    fn strip_heated_at_its_end() {
        let (d, l) = board((100.0, 4.0), 0.0, (1.0, 4.0), (0.5, 2.0));
        for cell in [1.0, 0.5] {
            let (rise, columns) = rise(&d, &l, cell);
            let across = 4e-3 * SHEETS;
            let m = (EVEN * 2.0 * (4e-3 + 1.6e-3) / across).sqrt();
            // The ends give off heat, too: as a strip longer by A / P would.
            let (end, land) = (4.0 * 1.6e-6 / (2.0 * 5.6e-3), 1e-3f64);
            let length = 0.1 + 2.0 * end;
            let source = ((m * (end + land)).sinh_() - (m * end).sinh_()) / (m * land);
            let far = source / (m * across * (m * length).sinh_());
            for x in [10.0, 30.0, 60.0, 95.0] {
                let column = (x / cell) as usize;
                let exact = far * (m * (length - end - (column as f64 + 0.5) * 1e-3 * cell)).cosh_();
                let found = rise[columns + column];
                println!("{cell} {x}: {found:.3} {exact:.3}");
                assert!((found / exact - 1.0).abs() < 0.007, "{cell} {x}: {found} {exact}");
            }
        }
    }

    /// 1 W into one end of a strip, the other between two heat sinks: a bar and then a fin that
    /// gives its heat to the pads, and no air anywhere. Two, so that both sides are equally warm.
    #[test]
    fn strip_with_heat_sinks() {
        let (mut d, l) = board((100.0, 4.0), 0.0, (1.0, 4.0), (0.5, 2.0));
        let (size, at) = ((60.0, 4.0), (70.0, 2.0));
        d.board.heatsinks = Face::ALL
            .map(|side| HeatSink {
                side,
                x_mm: at.0,
                y_mm: at.1,
                width_mm: size.0,
                height_mm: size.1,
                to_air: 7.0,
                through: 40.0,
                gap: None,
                watts: 0.25,
                stores: 0.0,
            })
            .to_vec();
        let mut m = Model::new(&d, &l, &vec![0.5; d.parts.len()], 293.0, 0.5);
        m.exchanges.iter_mut().filter(|e| !matches!(e.law, Law::Even(_))).for_each(|e| e.law = Law::Even(0.0));
        assert!(m.settle() < 1e-3);
        let r = m.report(20.0, 1.0, 0.0);
        for s in &r.sinks {
            assert!((s.sink_c - 20.0 - 0.75 * 7.0).abs() < 0.02 && (s.watts - 0.5).abs() < 2e-3, "{s:?}");
        }
        let across = 4e-3 * SHEETS;
        let k = (2.0 / 40.0 / 60e-3 / across).sqrt();
        for x in [10.5f64, 30.5, 45.5, 60.5, 95.5] {
            let at = |x: f64| (k * (0.1 - x)).cosh_() / (across * k * (k * 0.06).sinh_());
            let exact = if x > 40.0 { at(x * 1e-3) } else { at(0.04) + (0.04 - x * 1e-3) / across };
            let found = f64::from(r.board_c[r.columns + x as usize]) - r.sinks[0].sink_c;
            println!("{x}: {found:.3} {exact:.3}");
            assert!((found / exact - 1.0).abs() < 0.01, "{x}: {found} {exact}");
        }
    }

    /// Modified Bessel functions of order 0 and 1, by their integrals.
    fn bessel(x: f64) -> [f64; 4] {
        let sum = |f: &dyn Fn(f64) -> f64, to: f64, n: usize| {
            let step = to / n as f64;
            (0..=n).map(|i| f(i as f64 * step) * if i % n == 0 { 0.5 } else { 1.0 }).sum::<f64>() * step
        };
        [
            sum(&|t| (x * t.cos_()).exp_(), PI, 200) / PI,
            sum(&|t| (x * t.cos_()).exp_() * t.cos_(), PI, 200) / PI,
            sum(&|t| (-x * t.cosh_()).exp_(), 12.0, 4000),
            sum(&|t| (-x * t.cosh_()).exp_() * t.cosh_(), 12.0, 4000),
        ]
    }

    /// 1 W into the middle of a round board.
    #[test]
    fn disc_heated_in_its_middle() {
        let (mut d, l) = board((40.0, 40.0), 20.0, (4.0, 4.0), (20.0, 20.0));
        let pads = d.defs.iter_mut().flat_map(|d| &mut d.footprints).flat_map(|f| &mut f.pads);
        pads.for_each(|p| p.shape = PadShape::Circle);
        for cell in [1.0, 0.5] {
            let (rise, columns) = rise(&d, &l, cell);
            let m = (2.0 * EVEN / SHEETS).sqrt();
            let (land, edge) = (2e-3, 20e-3);
            let flat = 1.0 / (PI * land * land) / (2.0 * EVEN);
            // Outside the land A I0 + B K0, where the edge gives off what arrives.
            let [i0, i1, k0, k1] = bessel(m * edge);
            let rim = EVEN * 1.6e-3 / (SHEETS * m);
            let ratio = (i1 + rim * i0) / (k1 - rim * k0);
            // Inside flat + C I0; both sides and their slopes agree at the rim.
            let [li0, li1, lk0, lk1] = bessel(m * land);
            let a = flat * li1 / (li1 * (li0 + ratio * lk0) - li0 * (li1 - ratio * lk1));
            for r in [5.0, 10.0, 15.0, 18.0] {
                let (column, row) = (((20.0 + r) / cell) as usize, columns / 2);
                let at = |i: usize| (i as f64 + 0.5) * cell - 20.0;
                let [i0, _, k0, _] = bessel(m * at(column).hypot_(at(row)) * 1e-3);
                let exact = a * (i0 + ratio * k0);
                let found = rise[row * columns + column];
                println!("{cell} {r}: {found:.3} {exact:.3}");
                assert!((found / exact - 1.0).abs() < 0.002, "{cell} {r}: {found} {exact}");
            }
        }
    }

    /// A strip above the first plane inside the board, 0.2104 mm away: half of a strip midway
    /// between two planes. S. B. Cohn, "Characteristic impedance of the shielded-strip
    /// transmission line", 1954, with heights stretched as the laminate conducts.
    #[test]
    fn strip_above_a_plane_inside() {
        for (width, most) in [(0.2, 0.13), (0.3, 0.13), (0.6, 0.13), (1.0, 0.02), (1.5, 0.02), (3.0, 0.02), (6.0, 0.02)] {
            let long = 10.0;
            let lug = lug("Lug", width, long);
            let mut d = design(&format!("{lug}device T {{ net V 3.3V; net GND ground; a: Lug; b: Lug; a.P -- V; b.P -- GND }}"));
            (d.board.width_mm, d.board.height_mm, d.board.corner_mm, d.board.layers) = (width + 6.0, long, 0.0, 4);
            let mut l = Layout::default();
            // Off the lines of the grid, as tracks are.
            let at = (d.board.width_mm / 2.0 + 0.13, long / 2.0);
            put(&d, &mut l, &[("a", at.0, at.1, 0.0)]);
            let plane = vec![rectangle(0.0, 0.0, d.board.width_mm, long)];
            l.pours.push(Pour { net: crate::support::net(&d, "V"), layer: Copper(1), polygons: plane });
            let mut m = Model::new(&d, &l, &[1.0], 300.0, 0.5);
            m.exchanges = (0..m.copper[1].pieces.len())
                .map(|c| Exchange { from: m.copper_node(1, c), to: None, area: 1.0, law: Law::Even(1e3) })
                .collect();
            m.settle();
            let ours = 1.0 / m.report(0.0, 1.0, 0.0).parts[0].board_c / (long * 1e-3);
            let k = (PI * width / (4.0 * 0.2104 * (LAMINATE_ALONG / LAMINATE_ACROSS).sqrt())).tanh_();
            // The complete elliptic integral by the mean of Gauss.
            let whole = |k: f64| {
                let (mut a, mut b) = (1.0f64, (1.0 - k * k).sqrt());
                (0..40).for_each(|_| (a, b) = ((a + b) / 2.0, (a * b).sqrt()));
                PI / (2.0 * a)
            };
            let exact = (LAMINATE_ALONG * LAMINATE_ACROSS).sqrt() * 2.0 * whole(k) / whole((1.0 - k * k).sqrt());
            println!("{width} mm: {ours:.3} W/mK instead of {exact:.3}, {:+.1} %", 100.0 * (ours / exact - 1.0));
            assert!((ours / exact - 1.0).abs() < most, "{width}: {ours} {exact}");
        }
    }

    /// Heat spread over the whole board: one temperature everywhere, at which
    /// convection and radiation of all six faces take away what comes in.
    #[test]
    fn plate_cooled_evenly() {
        let (d, l) = board((50.0, 38.0), 0.0, (50.0, 38.0), (25.0, 19.0));
        let r = heat(&d, &l, &vec![0.5; d.parts.len()], 20.0);
        let rise = r.board_c.iter().map(|t| *t as f64 - 20.0).sum::<f64>() / r.board_c.len() as f64;
        let spread = r.board_c.iter().map(|t| (*t as f64 - 20.0 - rise).abs()).fold(0.0, f64::max);
        let area = 2.0 * (50.0 * 38.0 + 88.0 * 1.6) * 1e-6;
        let body = Cuboid::new(0.05, 0.038, 0.0016);
        let lost = |rise: f64| area * rise * (body.coefficient(293.15 + rise, 293.15) + air::glow(EMISSIVITY, 293.15 + rise, 293.15));
        println!("{rise:.2} +- {spread:.2} K, {:.4} W, {:e}", lost(rise), r.imbalance);
        assert!((lost(rise) - 1.0).abs() < 0.003 && spread < 0.02 * rise && r.imbalance < 1e-3);
    }

    /// A chip with a die pad on the board of JESD51-7 with the vias of JESD51-5: 114.3 x 76.2 x 1.6 mm, 70 um outside, two planes
    /// of 35 um inside, vias of 0.3 mm in the pad, tracks 0.25 mm wide that go 25 mm outwards. No factory we know sells it:
    /// ours have 15.2 um inside.
    struct Chip {
        name: &'static str,
        pad: (f64, f64),
        case: f64,
        /// To air that goes along the board, m/s.
        air: &'static [(f64, f64)],
        /// Leads on each side that has some, their pitch, how far out the middle of their pads lies.
        leads: (usize, f64, f64),
        lead: (f64, f64),
        sides: usize,
        vias: (usize, usize),
        /// Between their middles, mm.
        pitch: f64,
    }

    impl Chip {
        /// Kelvin per watt between junction and air.
        fn found(&self, air: f64) -> f64 {
            let c = self;
            let mut pads = format!("pad 1 rect {}mm x {}mm at 0mm 0mm;", c.pad.0, c.pad.1);
            let mut pins = String::from("pin 1 GND ground;");
            let mut tracks = Vec::new();
            let (count, pitch, out) = c.leads;
            for side in 0..c.sides {
                let (sin, cos) = [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)][side];
                for i in 0..count {
                    let along = (i as f64 - (count - 1) as f64 / 2.0) * pitch;
                    let at = |far: f64| (cos * far - sin * along, sin * far + cos * along);
                    let ((x, y), number) = (at(out), side * count + i + 2);
                    let (w, h) = if side < 2 { c.lead } else { (c.lead.1, c.lead.0) };
                    pads += &format!("pad {number} rect {w}mm x {h}mm at {x}mm {y}mm;");
                    pins += &format!("pin {number} L{number} passive;");
                    tracks.push((number, at(out), at(out + 25.0)));
                }
            }
            let source = format!(
                "part Chip {{ class other; {pins} rating {{ theta-jb {}C/W }}; footprint \"F\" {{ {pads} }}; body 3mm x 3mm x 1mm }}
                 device T {{ net GND ground; net V 3.3V; u: Chip; u.GND -- GND; a: Lug; a.P -- V; b: Lug; b.P -- V; {}
                 board {{ layers 4 }} }}\n{}",
                c.case,
                tracks.iter().map(|t| format!("net N{0}; u.L{0} -- N{0};", t.0)).collect::<String>(),
                lug("Lug", 0.5, 0.5)
            );
            let mut d = design(&source);
            (d.board.width_mm, d.board.height_mm, d.board.corner_mm, d.board.copper_um) = (114.3, 76.2, 0.0, 70.0);
            let (x, y) = (57.15, 38.1);
            let mut l = Layout::default();
            put(&d, &mut l, &[("u", x, y, 0.0), ("a", 3.0, 3.0, 0.0), ("b", 6.0, 3.0, 0.0)]);
            let plane = |net, layer| Pour { net, layer: Copper(layer), polygons: vec![rectangle(1.0, 1.0, 112.3, 74.2)] };
            l.pours = vec![plane(net(&d, "GND"), 1), plane(net(&d, "V"), 2)];
            for (number, from, to) in &tracks {
                let at = |p: &(f64, f64)| (x + p.0, y + p.1);
                l.tracks.push(Track { net: net(&d, &format!("N{number}")), layer: Copper(0), width_mm: 0.25, from: at(from), to: at(to) });
            }
            for i in 0..c.vias.0 {
                for j in 0..c.vias.1 {
                    let off = |i: usize, n: usize| (i as f64 - (n - 1) as f64 / 2.0) * c.pitch;
                    l.vias.push(Via {
                        net: net(&d, "GND"),
                        x_mm: x + off(i, c.vias.0),
                        y_mm: y + off(j, c.vias.1),
                        drill_mm: 0.3,
                        diameter_mm: 0.6,
                    });
                }
            }
            let mut watts = vec![0.0; d.parts.len()];
            watts[part(&d, "u")] = 1.0;
            let mut planes = foils(&d.board);
            planes[1].um = 35.0;
            planes[2].um = 35.0;
            let mut m = Model::over(&d, &l, &watts, 25.0 + KELVIN, 0.5, planes);
            m.load(&Heats { watts: &watts, air, ..Heats::default() });
            assert!(m.settle() < 1e-3);
            let r = m.report(25.0, 1.0, 0.0);
            r.parts.iter().find(|p| p.part == part(&d, "u")).unwrap().junction_c - 25.0
        }
    }

    /// Texas Instruments: four chips, vias 1.2 mm apart. The datasheets state junction to the bottom of the case and junction to air.
    #[test]
    fn die_pads_over_planes() {
        let quad = |name, side, case, air, leads| {
            let vias = if side > 2.0 { (3, 3) } else { (2, 2) };
            Chip { name, pad: (side, side), case, air, leads, lead: (0.6, 0.24), sides: 4, vias, pitch: 1.2 }
        };
        for c in [
            quad("DRV8323H, WQFN-40", 4.15, 2.1, &[(0.0, 32.1)], (10, 0.5, 2.9)),
            quad("DRV8313, VQFN-36", 4.1, 1.3, &[(0.0, 31.1)], (9, 0.5, 2.9)),
            quad("TPS62130, VQFN-16", 1.68, 4.5, &[(0.0, 45.0)], (4, 0.5, 1.4)),
            Chip {
                name: "LMR16030, HSOIC-8",
                pad: (2.71, 3.4),
                case: 3.8,
                air: &[(0.0, 42.5)],
                leads: (4, 1.27, 2.7),
                lead: (1.55, 0.6),
                sides: 2,
                vias: (2, 3),
                pitch: 1.2,
            },
        ] {
            let (found, stated) = (c.found(0.0), c.air[0].1);
            println!("{}: {found:.1} K/W, {stated} in its datasheet", c.name);
            assert!((found / stated - 1.0).abs() < 0.15);
        }
    }

    /// Texas Instruments, CDCM6208, SCAS931G, tables 6.4 to 6.7: VQFN-48 of 7 x 7 mm, die pad 4.1 x 4.1 mm with 36 vias, on the same board in air of
    /// 0, 150, 250 and 500 feet a minute.
    #[test]
    fn a_die_pad_in_moving_air() {
        const FOOT_A_MINUTE: f64 = 0.3048 / 60.0;
        let c = Chip {
            name: "CDCM6208",
            pad: (4.1, 4.1),
            case: 1.06,
            air: &[(0.0, 30.27), (150.0, 21.8), (250.0, 19.5), (500.0, 17.7)],
            leads: (12, 0.5, 3.4),
            lead: (0.6, 0.24),
            sides: 4,
            vias: (6, 6),
            pitch: 0.65,
        };
        for (feet, stated) in c.air {
            let found = c.found(feet * FOOT_A_MINUTE);
            println!("{}, {feet} feet a minute: {found:.1} K/W, {stated} in its datasheet", c.name);
            // In still air makers are up to a quarter apart for the same package.
            assert!(*feet == 0.0 || (found / stated - 1.0).abs() < 0.12, "{feet}: {found}");
        }
    }
}
