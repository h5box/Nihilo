//! Temperatures of board and parts.

use crate::air::{self, Cuboid, EMISSIVITY};
use crate::copper::PLATING_MM;
use crate::network::Network;
use crate::sheet::{Lattice, Sheet};
use nihilo_geom::{Point, Rect, Shape, TOLERANCE_MM, copper, intersect, place, subtract, union};
use nihilo_ir::*;

/// Watts per metre and kelvin.
const COPPER: f64 = 385.0;
/// Laminate along its glass fibres and across them: Azar and Graebner,
/// "Experimental determination of thermal conductivity of printed wiring boards",
/// SEMI-THERM 1996.
const LAMINATE_ALONG: f64 = 0.81;
const LAMINATE_ACROSS: f64 = 0.29;
/// What fills a hole with a lead in it; the lead itself conducts better.
const SOLDER: f64 = 50.0;
const BRASS: f64 = 110.0;

const CELL_MM: f64 = 1.0;
/// Cells grow on large boards so that there are no more than this many.
const MOST_CELLS: f64 = 15_000.0;
/// The field is solved on cells of half that size, and the laminate in layers of
/// about this thickness.
const LAYER_MM: f64 = 0.4;
/// Bodies this far above the board give their heat to the air instead.
const RAISED_MM: f64 = 0.5;

const KELVIN: f64 = 273.15;
const SQUARE_MM: f64 = 1e-6;

/// Steady state. `watts` per part, by id.
pub fn heat(d: &Design, l: &Layout, watts: &[f64], ambient_c: f64) -> ThermalReport {
    let size = d.board.width_mm * d.board.height_mm;
    let coarser = (4.0 * (size / MOST_CELLS).sqrt()).ceil() / 4.0;
    heat_at(d, l, watts, ambient_c, CELL_MM.max(coarser))
}

/// [`heat`] with cells of another size, to see what they do to the result.
pub fn heat_at(d: &Design, l: &Layout, watts: &[f64], ambient_c: f64, cell_mm: f64) -> ThermalReport {
    let mut model = Model::new(d, l, watts, ambient_c + KELVIN, cell_mm / 2.0);
    let imbalance = model.settle();
    model.report(ambient_c, cell_mm, imbalance)
}

/// Kelvin per watt between the inside of a part and the board under its pads.
///
/// Packages state only the resistance to the air, measured on a board. In
/// datasheets that state both, 0.2 to 0.7 of it lie between chip and board; we
/// take 0.6. Where nothing is stated, resistance falls with the size of the body:
/// 68 K/W for 1 mm2 of ceramic chip (Vishay, "Thermal management in surface-
/// mounted resistor applications": 90 for 0402, 63 for 0603, 38 for 0805, 32 for
/// 1206), five times as much for anything moulded.
fn to_board(def: &PartDef, body: &Body) -> f64 {
    let side = (body.size_mm.0 * body.size_mm.1).sqrt().max(0.3);
    match (def.ratings.theta_ja, def.class) {
        (Some(ja), _) => 0.6 * ja,
        (None, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor) => 68.0 / side,
        _ => 340.0 / side,
    }
}

/// Conductivity of the walls of an enclosure, printed solid.
fn wall_conductivity(material: &str) -> f64 {
    let m = material.to_ascii_uppercase();
    let known = [("PLA", 0.13), ("PETG", 0.20), ("ABS", 0.17), ("ASA", 0.17), ("PC", 0.20), ("PA", 0.25), ("NYLON", 0.25), ("ALU", 150.0)];
    known.iter().find(|(name, _)| m.starts_with(name)).map_or(0.15, |k| k.1)
}

/// Where heat passes on in a way that depends on the temperatures.
#[derive(Clone, Copy)]
enum Law {
    /// Into the open, by convection and radiation.
    Open(Cuboid),
    /// Through a layer of still air, metres, and by radiation across it.
    Gap(f64),
    /// Between a surface in the enclosure and the air inside.
    Film,
    /// Radiation between surfaces that face each other.
    Glow,
}

/// `area` in square metres. `behind` is what the heat has to pass between the
/// node and the surface, in square metres and kelvin per watt.
struct Exchange {
    from: usize,
    /// None: the room.
    to: Option<usize>,
    area: f64,
    behind: f64,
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

struct PartNode {
    part: PartId,
    node: usize,
    watts: f64,
    /// Copper nodes under its pads and the share of its pads on them.
    lands: Vec<(usize, f64)>,
}

/// Part of a cell that lies below a raised body.
#[derive(Clone, Copy)]
struct Cover {
    share: f64,
    body: usize,
    gap: f64,
}

/// Nodes: the laminate layer by layer from the solder side up, the copper of both
/// sides, parts, and the enclosure.
struct Model<'a> {
    d: &'a Design,
    l: &'a Layout,
    /// Kelvin.
    room: f64,
    lattice: Lattice,
    laminate: Sheet,
    layers: usize,
    /// By [`Layer::index`].
    copper: [Sheet; 2],
    nodes: usize,
    parts: Vec<PartNode>,
    inside: Option<Inside>,
    /// Conductances that do not depend on the temperatures.
    links: Vec<(usize, usize, f64)>,
    exchanges: Vec<Exchange>,
    /// Kelvin above the room per node.
    rise: Vec<f64>,
}

impl<'a> Model<'a> {
    fn new(d: &'a Design, l: &'a Layout, watts: &[f64], room: f64, cell: f64) -> Model<'a> {
        let polygon = |s: &Shape| Polygon::from(s.polygon(TOLERANCE_MM));
        let holes: Vec<Polygon> = copper::holes(d, l).iter().filter(|h| !h.plated).map(|h| polygon(&h.shape)).collect();
        let board = subtract(&[polygon(&place::outline(&d.board, 0.0))], &holes);
        let lattice = Lattice::over(Rect { min: (0.0, 0.0), max: (d.board.width_mm, d.board.height_mm) }, cell);
        let copper = Layer::ALL.map(|layer| {
            let own: Vec<Polygon> = copper::pieces(d, l, layer).iter().map(|p| polygon(&p.shape)).collect();
            let poured: Vec<Polygon> = l.pours.iter().filter(|p| p.layer == layer).flat_map(|p| p.polygons.clone()).collect();
            Sheet::cut(&intersect(&union(&own, &poured), &board), &lattice)
        });
        let mut m = Model {
            d,
            l,
            room,
            laminate: Sheet::cut(&board, &lattice),
            lattice,
            layers: (d.board.thickness_mm / LAYER_MM).round().clamp(2.0, 8.0) as usize,
            copper,
            nodes: 0,
            parts: Vec::new(),
            inside: None,
            links: Vec::new(),
            exchanges: Vec::new(),
            rise: Vec::new(),
        };
        m.nodes = m.copper_node(Layer::Top, m.copper[0].pieces.len());
        m.add_board();
        m.enclose();
        let covers = m.add_parts(watts);
        Layer::ALL.into_iter().for_each(|side| m.add_surface(side, &covers));
        m
    }

    fn laminate_node(&self, layer: usize, piece: usize) -> usize {
        layer * self.laminate.pieces.len() + piece
    }

    fn copper_node(&self, side: Layer, piece: usize) -> usize {
        let below = self.laminate_node(self.layers, 0);
        match side {
            Layer::Bottom => below + piece,
            Layer::Top => below + self.copper[1].pieces.len() + piece,
        }
    }

    /// The outermost layer of laminate on a side.
    fn outermost(&self, side: Layer) -> usize {
        if side == Layer::Top { self.layers - 1 } else { 0 }
    }

    /// Metres of laminate per layer.
    fn slice(&self) -> f64 {
        self.d.board.thickness_mm * 1e-3 / self.layers as f64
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
        let (cell, slice) = (self.lattice.cell, self.slice());
        let mut links = Vec::new();
        for layer in 0..self.layers {
            let node = |p: usize| self.laminate_node(layer, p);
            for j in &self.laminate.joints {
                links.push((node(j.from), node(j.to), LAMINATE_ALONG * slice * j.open / cell));
            }
            for (p, piece) in self.laminate.pieces.iter().enumerate().filter(|_| layer > 0) {
                links.push((self.laminate_node(layer - 1, p), node(p), LAMINATE_ACROSS * piece.area * SQUARE_MM / slice));
            }
        }
        for side in Layer::ALL {
            let sheet = &self.copper[side.index()];
            for j in &sheet.joints {
                let conductance = COPPER * self.d.board.copper_um * 1e-6 * j.open / cell;
                links.push((self.copper_node(side, j.from), self.copper_node(side, j.to), conductance));
            }
            for (c, piece) in sheet.pieces.iter().enumerate() {
                for (p, share) in self.shares(piece.cell) {
                    let conductance = LAMINATE_ACROSS * piece.area * share * SQUARE_MM / (slice / 2.0);
                    links.push((self.copper_node(side, c), self.laminate_node(self.outermost(side), p), conductance));
                }
            }
        }
        for hole in copper::holes(self.d, self.l).iter().filter(|h| h.plated) {
            let ends = Layer::ALL.map(|side| Some(self.copper_node(side, self.copper[side.index()].piece_at(middle(&hole.shape))?)));
            if let [Some(top), Some(bottom)] = ends {
                let area = |s: &Shape| nihilo_geom::area(&[s.polygon(TOLERANCE_MM / 10.0).into()]);
                let (hollow, whole) = (area(&hole.shape), area(&hole.shape.grown(PLATING_MM)));
                let filling = if matches!(hole.origin, copper::Origin::Pad(..)) { SOLDER * hollow } else { 0.0 };
                let conductance = (COPPER * (whole - hollow) + filling) * SQUARE_MM / (self.d.board.thickness_mm * 1e-3);
                links.push((top, bottom, conductance));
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
        self.exchanges.push(Exchange { from: inside.air, to: Some(inside.inner), area: within, behind: 0.0, law: Law::Film });
        self.exchanges.push(Exchange { from: inside.outer, to: None, area: outside, behind: 0.0, law: open });
        self.inside = Some(inside);
    }

    /// What a surface that looks into the air gives off.
    fn give_off(&mut self, side: Layer, from: usize, area: f64, behind: f64, body: Cuboid) {
        match self.inside {
            None => self.exchanges.push(Exchange { from, to: None, area, behind, law: Law::Open(body) }),
            Some(inside) if side == Layer::Top => {
                self.exchanges.push(Exchange { from, to: Some(inside.air), area, behind, law: Law::Film });
                self.exchanges.push(Exchange { from, to: Some(inside.inner), area, behind, law: Law::Glow });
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
            let lands = self.lands(at);
            let leads: f64 = self.d.footprint(at.part).pads.iter().filter(|p| p.kind == PadKind::Tht).filter_map(|p| p.drill).map(|(w, h)| w * h).sum();
            let (w, h, tall) = body.size_mm;
            let gap = body.offset_mm.2;
            let raised = gap >= RAISED_MM && leads > 0.0;
            let total = if raised {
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
                self.give_off(at.layer, node, area, 0.0, shape);
            }
            if raised {
                let (x, y) = (body.offset_mm.0, body.offset_mm.1);
                let shadow = place::rect(at, &RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 });
                for (cell, area) in self.lattice.overlaps(&shadow.polygon(TOLERANCE_MM)) {
                    let share = (area.0 / (self.lattice.cell * self.lattice.cell)).min(1.0);
                    covers[at.layer.index()][cell].get_or_insert(Cover { share, body: node, gap: gap * 1e-3 });
                }
            }
            let watts = watts.get(at.part).copied().filter(|w| w.is_finite()).unwrap_or(0.0);
            self.parts.push(PartNode { part: at.part, node, watts, lands });
        }
        covers
    }

    /// Copper under the pads of a part.
    fn lands(&self, at: &Placement) -> Vec<(usize, f64)> {
        let mut lands: Vec<(usize, f64)> = Vec::new();
        for pad in &self.d.footprint(at.part).pads {
            let ring = place::pad(at, pad).polygon(TOLERANCE_MM);
            for side in at.pad_layers(pad) {
                for (_, (area, middle)) in self.lattice.overlaps(&ring) {
                    if let Some(piece) = self.copper[side.index()].piece_at(middle) {
                        lands.push((self.copper_node(*side, piece), area));
                    }
                }
            }
        }
        let total: f64 = lands.iter().map(|l| l.1).sum();
        lands.iter_mut().for_each(|l| l.1 /= total);
        lands
    }

    /// Copper and bare laminate of a side, and with the solder side, once, the
    /// board's edge.
    fn add_surface(&mut self, side: Layer, covers: &[Vec<Option<Cover>>; 2]) {
        let b = &self.d.board;
        let board = Cuboid::new(b.width_mm * 1e-3, b.height_mm * 1e-3, b.thickness_mm * 1e-3);
        let mut surfaces: Vec<(usize, usize, f64, f64)> = Vec::new();
        let mut bare: Vec<f64> = self.laminate.pieces.iter().map(|p| p.area).collect();
        for (c, piece) in self.copper[side.index()].pieces.iter().enumerate() {
            surfaces.push((piece.cell, self.copper_node(side, c), piece.area, 0.0));
            self.shares(piece.cell).for_each(|(p, share)| bare[p] -= share * piece.area);
        }
        let behind = self.slice() / 2.0 / LAMINATE_ACROSS;
        for (p, area) in bare.into_iter().enumerate().filter(|(_, a)| *a > 0.0) {
            surfaces.push((self.laminate.pieces[p].cell, self.laminate_node(self.outermost(side), p), area, behind));
        }
        for (cell, node, area, behind) in surfaces {
            let area = area * SQUARE_MM;
            let mut free = 1.0;
            if let Some(cover) = covers[side.index()][cell] {
                free -= cover.share;
                self.exchanges.push(Exchange { from: node, to: Some(cover.body), area: area * cover.share, behind, law: Law::Gap(cover.gap) });
            }
            if free > 0.0 {
                self.give_off(side, node, area * free, behind, board);
            }
        }
        if side == Layer::Bottom {
            for layer in 0..self.layers {
                for (p, piece) in self.laminate.pieces.iter().enumerate().filter(|(_, p)| p.rim > 0.0) {
                    let (from, area) = (layer * self.laminate.pieces.len() + p, piece.rim * 1e-3 * self.slice());
                    let (to, law) = self.inside.map_or((None, Law::Open(board)), |i| (Some(i.inner), Law::Gap(i.gap)));
                    self.exchanges.push(Exchange { from, to, area, behind: 0.0, law });
                }
            }
        }
    }

    /// Watts per kelvin at the present temperatures. `film` is the coefficient
    /// between any surface inside the enclosure and the air there.
    fn conductance(&self, e: &Exchange, film: f64) -> f64 {
        let (warm, cold) = (self.room + self.rise[e.from], self.room + e.to.map_or(0.0, |to| self.rise[to]));
        let coefficient = match e.law {
            Law::Open(body) => body.coefficient(warm, cold) + air::glow(EMISSIVITY, warm, cold),
            Law::Gap(thickness) => air::layer(thickness, cold, warm) + air::glow_across(warm, cold),
            Law::Film => film,
            Law::Glow => air::glow_across(warm, cold),
        };
        e.area / (1.0 / coefficient + e.behind)
    }

    /// The air between board and lid as one layer, each surface with its half.
    fn film(&self) -> f64 {
        let Some(inside) = self.inside else { return 0.0 };
        let top = self.outermost(Layer::Top);
        let mean = self.laminate.pieces.iter().enumerate().fold((0.0, 0.0), |(sum, area), (p, piece)| {
            (sum + piece.area * self.rise[self.laminate_node(top, p)], area + piece.area)
        });
        let board = if mean.1 > 0.0 { mean.0 / mean.1 } else { 0.0 };
        2.0 * air::layer(inside.height, self.room + board, self.room + self.rise[inside.inner])
    }

    /// Finds the temperatures at which everything gives off what it takes in, and
    /// returns the share of the heat for which that is not so.
    fn settle(&mut self) -> f64 {
        let total: f64 = self.parts.iter().map(|p| p.watts).sum();
        let produced: f64 = self.parts.iter().map(|p| p.watts.abs()).sum();
        if produced == 0.0 {
            self.rise = vec![0.0; self.nodes];
            return 0.0;
        }
        self.rise = vec![10.0; self.nodes];
        let mut off = 1.0f64;
        for _ in 0..MOST_ROUNDS {
            let film = self.film();
            let mut net = Network::new(self.nodes);
            self.links.iter().for_each(|(a, b, g)| net.link(*a, *b, *g));
            let before: Vec<f64> = self.exchanges.iter().map(|e| self.conductance(e, film)).collect();
            for (e, g) in self.exchanges.iter().zip(&before) {
                match e.to {
                    Some(to) => net.link(e.from, to, *g),
                    None => net.hold(e.from, *g, 0.0),
                }
            }
            self.parts.iter().for_each(|p| net.feed(p.node, p.watts));
            net.solve(&mut self.rise, (0.01 * off).clamp(1e-6, 1e-3) * produced);
            // What flows at the new temperatures, against what was assumed.
            let film = self.film();
            let wrong = |(e, g): (&Exchange, &f64)| {
                ((self.conductance(e, film) - g) * (self.rise[e.from] - e.to.map_or(0.0, |to| self.rise[to]))).abs()
            };
            off = self.exchanges.iter().zip(&before).map(wrong).sum::<f64>() / produced;
            if off < 1e-4 {
                break;
            }
        }
        let film = self.film();
        let lost: f64 = self.exchanges.iter().filter(|e| e.to.is_none()).map(|e| self.conductance(e, film) * self.rise[e.from]).sum();
        (lost - total).abs() / produced
    }

    fn report(&self, ambient_c: f64, cell_mm: f64, imbalance: f64) -> ThermalReport {
        let inside_c = ambient_c + self.inside.map_or(0.0, |i| self.rise[i.air]);
        let (columns, rows) = (self.lattice.columns.div_ceil(2), self.lattice.rows.div_ceil(2));
        let mut board_c = vec![inside_c as f32; columns * rows];
        let mut hottest = vec![f64::NEG_INFINITY; columns * rows];
        for side in Layer::ALL {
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
                watts: p.watts,
                board_c: if p.lands.is_empty() { inside_c } else { ambient_c + board },
                junction_c: ambient_c + self.rise[p.node],
                limit_c: ratings.junction_c.or(ratings.ambient_c).map(|r| r.max),
            }
        };
        let parts = self.parts.iter().map(part).collect();
        ThermalReport { ambient_c, inside_c, cell_mm, columns, rows, board_c, parts, imbalance }
    }

    /// Mean rise of one side per cell of the report, which has two by two of ours;
    /// none where there is no board.
    fn means(&self, side: Layer, columns: usize, rows: usize) -> Vec<Option<f64>> {
        let mut sums = vec![(0.0, 0.0); columns * rows];
        let mut add = |cell: usize, area: f64, rise: f64| {
            let (column, row) = (cell % self.lattice.columns, cell / self.lattice.columns);
            let sum = &mut sums[row / 2 * columns + column / 2];
            *sum = (sum.0 + area * rise, sum.1 + area);
        };
        let mut bare: Vec<f64> = self.laminate.pieces.iter().map(|p| p.area).collect();
        for (c, piece) in self.copper[side.index()].pieces.iter().enumerate() {
            add(piece.cell, piece.area, self.rise[self.copper_node(side, c)]);
            self.shares(piece.cell).for_each(|(p, share)| bare[p] -= share * piece.area);
        }
        for (p, area) in bare.into_iter().enumerate().filter(|(_, a)| *a > 0.0) {
            add(self.laminate.pieces[p].cell, area, self.rise[self.laminate_node(self.outermost(side), p)]);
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
