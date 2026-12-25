//! Boards to test with. The placer and the router here are crude on purpose: they
//! only have to give something that looks like a board, and they must not be the
//! ones of the product.
#![allow(dead_code)]

use nihilo_geom::copper::{Origin, holes, pieces};
use nihilo_geom::place::{Footing, face, fixed, outline};
use nihilo_geom::{Point, Shape, TOLERANCE_MM, distance, grow, intersect, subtract, surface};
use nihilo_ir::*;
use serde_json::{Value, json};
use std::collections::BinaryHeap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub fn compile(source: &str) -> Design {
    let mut project = nihilo_lang::Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = nihilo_lang::compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn sentinel() -> Design {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
    let c = nihilo_lang::compile(&nihilo_lang::Project::load(&dir).expect("the example is there"));
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// Parts on both sides, all of them one that needs the dearer assembly service.
pub fn lantern() -> Design {
    let d = compile(
        r#"
        use connector/header
        use led/ws2812b
        use led/indicator
        use switch/ts1187a
        use transistor/ao3400a

        device Lantern {
            brief "Three colour lights behind each other"
            net V5 5V
            net GND ground
            link: Header4
            link.P1 -- GND
            link.P4 -- V5
            a: Ws2812b
            b: Ws2812b
            c: Ws2812b
            a.VDD -- V5
            b.VDD -- V5
            c.VDD -- V5
            a.VSS -- GND
            b.VSS -- GND
            c.VSS -- GND
            link.P2 -- series: Res(470) -- a.DIN
            a.DOUT -- b.DIN
            b.DOUT -- c.DIN
            V5 -- ca: Cap(100nF) -- GND
            V5 -- cb: Cap(100nF) -- GND
            V5 -- cc: Cap(22uF, volts: 10V) -- GND
            low: Ao3400a
            V5 -- rl: Res(1k) -- sign: Led(green) -- low.D
            low.S -- GND
            low.G -- link.P3
            link.P3 -- pull: Res(100k) -- GND
            link.P3 -- sw: Button -- V5
            board {
                size 46mm x 34mm
                corner 2mm
                screws "M2.5" inset 3.5mm
                color black
                place b bottom
                place cb bottom
                place sign bottom
                place rl bottom
                place low bottom
                place link bottom
            }
            limits { quantity 5 }
        }
        "#,
    );
    Design { name: "lantern".into(), ..d }
}

/// Nothing but a board.
pub fn bare(width_mm: f64, height_mm: f64, corner_mm: f64) -> Design {
    let d = compile(&format!("device Bare {{ net GND ground\n board {{ size {width_mm}mm x {height_mm}mm; corner {corner_mm}mm }} }}"));
    Design { name: "bare".into(), ..d }
}

/// `count` parts in rows, half of them on the solder side, each at an angle of its own.
/// The ground is poured around them.
pub fn crowd(count: usize) -> (Design, Layout) {
    let mut source = String::from("device Crowd {\n net V5 5V\n net GND ground\n board { size 100mm x 80mm");
    source.extend((0..count / 2).map(|i| format!("\n place c{i} bottom")));
    source += " }\n";
    source.extend((0..count / 2).map(|i| format!("V5 -- r{i}: Res(1k) -- GND\n V5 -- c{i}: Cap(100nF) -- GND\n")));
    source += "}";
    let d = Design { name: "crowd".into(), ..compile(&source) };
    let columns = 20;
    let placements = d.real_parts().enumerate().map(|(i, (part, _))| Placement {
        part,
        x_mm: 5.0 + (i % columns) as f64 * 4.7,
        y_mm: 5.0 + (i / columns) as f64 * 4.7,
        rot_deg: i as f64 * 7.0,
        face: face(&d, part),
    });
    let mut l = Layout { placements: placements.collect(), ..Layout::default() };
    pour(&d, &mut l);
    letter(&d, &mut l);
    // A few are enough: cutting ink takes much longer than everything else.
    l.texts.truncate(20);
    (d, l)
}

/// A ground plane pierced by `columns` x `columns` vias of a supply.
pub fn sieve(columns: usize) -> (Design, Layout) {
    let d = compile("device Sieve { net V5 5V\n net GND ground\n V5 -- c: Cap(100nF) -- GND\n board { size 50mm x 50mm } }");
    let d = Design { name: "sieve".into(), ..d };
    let net = d.net_by_name("V5").expect("the supply is there");
    let mut l = Layout::default();
    let part = d.part_by_path("c").expect("the capacitor is there");
    l.placements.push(Placement { part, x_mm: 25.0, y_mm: 2.0, rot_deg: 0.0, face: Face::Top });
    l.vias.push(Via { net: d.ground, x_mm: 27.0, y_mm: 2.0, drill_mm: 0.3, diameter_mm: 0.6 });
    for i in 0..columns * columns {
        let at = |n: usize| 5.0 + n as f64 * 40.0 / (columns - 1) as f64;
        l.vias.push(Via { net, x_mm: at(i % columns), y_mm: at(i / columns), drill_mm: 0.3, diameter_mm: 0.6 });
    }
    pour(&d, &mut l);
    (d, l)
}

/// xorshift64*
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn within(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.unit() * n as f64) as usize
    }
}

/// Finds a place for every part: what the source fixes first, then the largest, each
/// where it is closest to what it is connected to. `angles` are tried in turn.
pub fn place(d: &Design, seed: u64, angles: &[f64]) -> Vec<Placement> {
    let mut random = Random::new(seed);
    let mut order: Vec<PartId> = d.real_parts().map(|(id, _)| id).collect();
    let size = |p: PartId| d.footprint(p).courtyard.width() * d.footprint(p).courtyard.height();
    order.sort_by(|a, b| fixed(d, *b).is_some().cmp(&fixed(d, *a).is_some()).then(size(*b).total_cmp(&size(*a))));
    let mut standing: Vec<Footing> = Vec::new();
    for part in order {
        let mut best: Option<(f64, Footing)> = None;
        let tries = if fixed(d, part).is_some() { 1 } else { 1500 };
        for _ in 0..tries {
            let at = fixed(d, part).unwrap_or_else(|| {
                let (x_mm, y_mm) = (random.within(0.0, d.board.width_mm), random.within(0.0, d.board.height_mm));
                Placement { part, x_mm, y_mm, rot_deg: angles[random.below(angles.len())], face: face(d, part) }
            });
            let here = Footing::new(d, &at);
            let blocked = here.clash_with_board(d).is_some() || standing.iter().any(|s| here.clash(s).is_some());
            if blocked && tries > 1 {
                continue;
            }
            let wire = wire_mm(d, &at, &standing);
            if best.as_ref().is_none_or(|(w, _)| wire < *w) {
                best = Some((wire, here));
            }
        }
        standing.push(best.unwrap_or_else(|| panic!("no room for {}", d.parts[part].path)).1);
    }
    let mut out: Vec<Placement> = standing.into_iter().map(|f| f.at).collect();
    out.sort_by_key(|p| p.part);
    out
}

fn pads_on(d: &Design, p: &Placement) -> Vec<(NetId, Point)> {
    d.footprint(p.part).pads.iter().filter_map(|x| Some((d.pad_net(p.part, x)?, p.apply((x.x, x.y))))).collect()
}

fn wire_mm(d: &Design, p: &Placement, others: &[Footing]) -> f64 {
    let there: Vec<(NetId, Point)> = others.iter().flat_map(|o| pads_on(d, &o.at)).collect();
    let nearest = |(net, at): (NetId, Point)| {
        let same = there.iter().filter(|(n, _)| *n == net).map(|(_, q)| (at.0 - q.0).hypot(at.1 - q.1));
        same.fold(f64::INFINITY, f64::min)
    };
    pads_on(d, p).into_iter().filter(|(n, _)| *n != d.ground).map(nearest).filter(|w| w.is_finite()).sum()
}

const STEP: f64 = 0.1;

/// Who may put copper here.
#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Anybody,
    Only(NetId),
    Nobody,
}

/// A grid over the board: tracks on both layers, and vias.
struct Maze<'a> {
    d: &'a Design,
    columns: usize,
    rows: usize,
    tracks: [Vec<Cell>; 2],
    vias: Vec<Cell>,
}

impl<'a> Maze<'a> {
    fn new(d: &'a Design, l: &Layout) -> Maze<'a> {
        let (columns, rows) = ((d.board.width_mm / STEP) as usize + 1, (d.board.height_mm / STEP) as usize + 1);
        let empty = vec![Cell::Anybody; columns * rows];
        let mut m = Maze { d, columns, rows, tracks: [empty.clone(), empty.clone()], vias: empty };
        let r = &d.board.rules;
        for (map, inset) in [(0, r.edge_mm + r.track_mm / 2.0), (1, r.edge_mm + r.track_mm / 2.0), (2, r.edge_mm + r.via_mm / 2.0)] {
            let inside = outline(&d.board, inset);
            for i in 0..columns * rows {
                if inside.distance_to(m.point(i)) > 0.0 {
                    m.map(map)[i] = Cell::Nobody;
                }
            }
        }
        for layer in Face::ALL {
            for p in pieces(d, l, d.board.copper(layer)) {
                m.add(&p.shape, p.net, layer);
                m.mark(2, &p.shape, r.clearance_mm + r.via_mm / 2.0, None);
            }
        }
        for h in holes(d, l) {
            m.mark(2, &h.shape, r.hole_to_hole_mm + r.via_drill_mm / 2.0, None);
            if !h.plated {
                m.mark(2, &h.shape, r.hole_clearance_mm + r.via_mm / 2.0, None);
                m.mark(0, &h.shape, r.hole_clearance_mm + r.track_mm / 2.0, None);
                m.mark(1, &h.shape, r.hole_clearance_mm + r.track_mm / 2.0, None);
            }
        }
        for h in &d.board.holes {
            let screw = Shape::disc((h.x_mm, h.y_mm), h.keepout_mm);
            (0..3).for_each(|map| m.mark(map, &screw, r.via_mm / 2.0, None));
        }
        m
    }

    fn map(&mut self, map: usize) -> &mut Vec<Cell> {
        if map == 2 { &mut self.vias } else { &mut self.tracks[map] }
    }

    fn point(&self, i: usize) -> Point {
        ((i % self.columns) as f64 * STEP, (i / self.columns) as f64 * STEP)
    }

    /// Keeps others away from new copper.
    fn add(&mut self, shape: &Shape, net: Option<NetId>, layer: Face) {
        let r = self.d.board.rules;
        self.mark(layer.index(), shape, r.clearance_mm + r.track_mm / 2.0, net);
        self.mark(2, shape, r.clearance_mm + r.via_mm / 2.0, net);
    }

    fn mark(&mut self, map: usize, shape: &Shape, reach: f64, by: Option<NetId>) {
        for i in self.cells(shape, reach) {
            let cell = &mut self.map(map)[i];
            *cell = match (*cell, by) {
                (Cell::Anybody, Some(net)) => Cell::Only(net),
                (Cell::Only(own), Some(net)) if own == net => *cell,
                _ => Cell::Nobody,
            };
        }
    }

    fn cells(&self, shape: &Shape, reach: f64) -> Vec<usize> {
        let b = shape.bounds().grown(reach);
        let span = |a: f64, z: f64, n: usize| {
            ((a / STEP).ceil().max(0.0) as usize, ((z / STEP).floor() as isize + 1).clamp(0, n as isize) as usize)
        };
        let ((x0, x1), (y0, y1)) = (span(b.min.0, b.max.0, self.columns), span(b.min.1, b.max.1, self.rows));
        let all = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| y * self.columns + x);
        all.filter(|&i| shape.distance_to(self.point(i)) < reach.max(1e-9) - 1e-9 || shape.distance_to(self.point(i)) == 0.0).collect()
    }

    /// Cheapest way for `net` from one set of cells to another; cells are numbered
    /// through both layers.
    fn way(&self, net: NetId, from: &[usize], to: &[bool]) -> Option<Vec<usize>> {
        let n = self.columns * self.rows;
        let may = |c: Cell| c == Cell::Anybody || c == Cell::Only(net);
        let mut cost = vec![u32::MAX; 2 * n];
        let mut came = vec![usize::MAX; 2 * n];
        let mut queue = BinaryHeap::new();
        for &i in from {
            cost[i] = 0;
            queue.push((std::cmp::Reverse(0), i));
        }
        while let Some((std::cmp::Reverse(c), i)) = queue.pop() {
            if c > cost[i] {
                continue;
            }
            if to[i] {
                let mut way = vec![i];
                while came[way[way.len() - 1]] != usize::MAX {
                    way.push(came[way[way.len() - 1]]);
                }
                return Some(way);
            }
            let (layer, cell) = (i / n, i % n);
            let mut go = |next: usize, price: u32| {
                if c + price < cost[next] {
                    cost[next] = c + price;
                    came[next] = i;
                    queue.push((std::cmp::Reverse(c + price), next));
                }
            };
            let (x, y) = ((cell % self.columns) as isize, (cell / self.columns) as isize);
            for (dx, dy, price) in [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)] {
                let (x, y) = (x + dx, y + dy);
                if x >= 0 && y >= 0 && (x as usize) < self.columns && (y as usize) < self.rows {
                    let next = y as usize * self.columns + x as usize;
                    if may(self.tracks[layer][next]) {
                        go(layer * n + next, price);
                    }
                }
            }
            if may(self.vias[cell]) && may(self.tracks[1 - layer][cell]) {
                go((1 - layer) * n + cell, 150);
            }
        }
        None
    }
}

/// Connects everything, or as much as it can in a few attempts; every attempt begins
/// with the net that failed before.
pub fn route(d: &Design, placements: Vec<Placement>) -> Layout {
    let bare = Layout { placements, ..Layout::default() };
    let pads: Vec<(NetId, usize, Face, Shape)> = Face::ALL
        .into_iter()
        .flat_map(|layer| pieces(d, &bare, d.board.copper(layer)).into_iter().map(move |p| (p, layer)))
        .filter_map(|(p, layer)| match p.origin {
            Origin::Pad(part, i) => Some((p.net?, part * 1000 + i, layer, p.shape)),
            _ => None,
        })
        .collect();
    let mut order: Vec<NetId> = (0..d.nets.len()).filter(|n| pads.iter().filter(|p| p.0 == *n).count() > 1).collect();
    order.sort_by_key(|n| (*n == d.ground, pads.iter().filter(|p| p.0 == *n).count()));
    let mut best = Layout { unrouted: vec![Unrouted::new(0, (0.0, 0.0), (0.0, 0.0)); 1000], ..bare.clone() };
    for _ in 0..25 {
        let mut l = bare.clone();
        let mut maze = Maze::new(d, &l);
        for &net in &order {
            connect(d, &mut l, &mut maze, net, &pads);
        }
        let failed = l.unrouted.first().map(|u| u.net);
        if l.unrouted.len() < best.unrouted.len() {
            best = l;
        }
        let Some(net) = failed else { break };
        order.retain(|n| *n != net);
        order.insert(0, net);
    }
    best
}

/// Joins the pads of a net one by one.
fn connect(d: &Design, l: &mut Layout, maze: &mut Maze, net: NetId, pads: &[(NetId, usize, Face, Shape)]) {
    let n = maze.columns * maze.rows;
    let r = d.board.rules;
    let mut left: Vec<(usize, Vec<usize>)> = Vec::new();
    for (_, id, layer, shape) in pads.iter().filter(|p| p.0 == net) {
        let own = maze.cells(shape, 0.0).into_iter().map(|c| layer.index() * n + c);
        match left.iter_mut().find(|(i, _)| i == id) {
            Some((_, cells)) => cells.extend(own),
            None => left.push((*id, own.collect())),
        }
    }
    let (_, mut tree) = left.remove(0);
    while !left.is_empty() {
        let mut goal = vec![false; 2 * n];
        left.iter().flat_map(|(_, cells)| cells).for_each(|&c| goal[c] = true);
        let Some(way) = maze.way(net, &tree, &goal) else {
            let at = |c: &[usize]| c.first().map_or((0.0, 0.0), |c| maze.point(c % n));
            l.unrouted.push(Unrouted::new(net, at(&tree), at(&left[0].1)));
            left.remove(0);
            continue;
        };
        let reached = left.iter().position(|(_, cells)| cells.contains(&way[0])).expect("the way ends at a pad");
        tree.extend(left.remove(reached).1);
        tree.extend(&way);
        let mut start = 0;
        for i in 1..way.len() {
            let layer = Face::ALL[way[i] / n];
            if way[i] / n != way[i - 1] / n {
                let (x_mm, y_mm) = maze.point(way[i] % n);
                l.vias.push(Via { net, x_mm, y_mm, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm });
                let disc = Shape::disc((x_mm, y_mm), r.via_mm);
                Face::ALL.iter().for_each(|layer| maze.add(&disc, Some(net), *layer));
                maze.mark(2, &Shape::disc((x_mm, y_mm), r.via_drill_mm), r.hole_to_hole_mm + r.via_drill_mm / 2.0, None);
                start = i;
                continue;
            }
            let bends = way.get(i + 1).is_none_or(|next| *next as isize - way[i] as isize != way[i] as isize - way[i - 1] as isize);
            if bends {
                let (from, to) = (maze.point(way[start] % n), maze.point(way[i] % n));
                l.tracks.push(Track { net, layer: d.board.copper(layer), width_mm: r.track_mm, from, to });
                maze.add(&Shape::stroke(from, to, r.track_mm), Some(net), layer);
                start = i;
            }
        }
    }
}

/// Fills both layers with ground, as wide as the rules want it.
pub fn pour(d: &Design, l: &mut Layout) {
    let r = d.board.rules;
    for layer in d.board.coppers() {
        let board = outline(&d.board, r.edge_mm).polygon(TOLERANCE_MM).into();
        let foreign = pieces(d, l, layer).into_iter().filter(|p| p.net != Some(d.ground)).map(|p| p.shape.grown(r.clearance_mm));
        let bare = holes(d, l).into_iter().filter(|h| !h.plated).map(|h| h.shape.grown(r.hole_clearance_mm));
        let screws = d.board.holes.iter().map(|h| Shape::disc((h.x_mm, h.y_mm), h.keepout_mm));
        let taken: Vec<Polygon> = foreign.chain(bare).chain(screws).map(|s| s.polygon(TOLERANCE_MM).into()).collect();
        let free = subtract(&[board], &taken);
        let wide = grow(&grow(&free, -r.track_mm / 2.0), r.track_mm / 2.0);
        let mut polygons = intersect(&wide, &free);
        let own: Vec<Shape> = pieces(d, l, layer).into_iter().filter(|p| p.net == Some(d.ground)).map(|p| p.shape).collect();
        polygons.retain(|p| own.iter().any(|s| distance(std::slice::from_ref(p), s) == 0.0));
        l.pours.push(Pour { net: d.ground, layer, polygons });
    }
}

/// A designator above every part.
pub fn letter(d: &Design, l: &mut Layout) {
    for p in &l.placements {
        let c = &d.footprint(p.part).courtyard;
        let (x_mm, y_mm) = p.apply(((c.x0 + c.x1) / 2.0, c.y1 + 0.7));
        l.texts.push(SilkText { text: d.parts[p.part].refdes.clone(), face: p.face, x_mm, y_mm, rot_deg: p.rot_deg });
    }
}

/// The same with ground on `layers - 2` layers inside.
pub fn pressed(d: &Design, l: &Layout, layers: u8) -> (Design, Layout) {
    let (mut d, mut l) = (d.clone(), l.clone());
    (d.board.layers, d.board.thickness_mm) = (layers, 1.6);
    if layers >= 6 {
        d.board.finish = Finish::Enig;
    }
    l.tracks.iter_mut().filter(|t| t.layer == Copper(1)).for_each(|t| t.layer = Copper(layers - 1));
    l.pours.clear();
    pour(&d, &mut l);
    (d, l)
}

/// Everything at once.
pub fn board(d: &Design, seed: u64, angles: &[f64]) -> Layout {
    let mut l = route(d, place(d, seed, angles));
    pour(d, &mut l);
    letter(d, &mut l);
    l
}

/// The example, routed.
pub fn sentinel_board() -> &'static (Design, Layout) {
    static BOARD: OnceLock<(Design, Layout)> = OnceLock::new();
    BOARD.get_or_init(|| {
        let d = sentinel();
        let mut l = board(&d, 1, &[0.0, 90.0, 180.0, 270.0]);
        assert!(l.unrouted.is_empty());
        nihilo_fab::add_spots(&d, &mut l);
        assert!(!l.spots.is_empty(), "bare copper for the jig belongs into the files, too");
        (d, l)
    })
}

/// Parts on both sides at angles that are nowhere special.
pub fn lantern_board() -> &'static (Design, Layout) {
    static BOARD: OnceLock<(Design, Layout)> = OnceLock::new();
    BOARD.get_or_init(|| {
        let d = lantern();
        let l = board(&d, 1, &[37.0, 127.0, 217.0, 307.0]);
        assert!(l.unrouted.is_empty());
        (d, l)
    })
}

/// Paste windows and holes below the cases of two parts.
pub fn cooled_board() -> &'static (Design, Layout) {
    static BOARD: OnceLock<(Design, Layout)> = OnceLock::new();
    BOARD.get_or_init(|| {
        let d = compile(&include_str!("../cooled.nhl").replace("PLACE", "place q bottom"));
        let l = board(&d, 1, &[0.0, 90.0, 180.0, 270.0]);
        assert!(l.unrouted.is_empty());
        (d, l)
    })
}

/// What the files of a board must show, as polygons 0.05 um from the true shape: the
/// geometry crate is the author, the files are what is examined.
/// What the file of a layer of copper ends with.
pub fn copper_kind(d: &Design, layer: Copper) -> String {
    match layer.0 {
        0 => "GTL".into(),
        n if n + 1 == d.board.layers => "GBL".into(),
        n => format!("G{n}"),
    }
}

pub fn expected(d: &Design, l: &Layout) -> Value {
    fn ring(points: &[Point]) -> Vec<[f64; 2]> {
        points.iter().map(|p| [p.0, p.1]).collect()
    }
    let one = |s: Shape| vec![ring(&s.polygon(5e-5))];
    let name = nihilo_fab::file_name(d);
    let mut files = serde_json::Map::new();
    for layer in d.board.coppers() {
        let poured = l.pours.iter().filter(|p| p.layer == layer).flat_map(|p| &p.polygons);
        let poured = poured.map(|p| [&p.outer].into_iter().chain(&p.holes).map(|r| ring(r)).collect::<Vec<_>>());
        let copper: Vec<_> = poured.chain(pieces(d, l, layer).into_iter().map(|p| one(p.shape))).collect();
        files.insert(format!("{name}.{}", copper_kind(d, layer)), json!(copper));
    }
    for (layer, letter) in [(Face::Top, 'T'), (Face::Bottom, 'B')] {
        let shown = |openings: Vec<surface::Opening>| openings.into_iter().map(|o| one(o.shape)).collect::<Vec<_>>();
        files.insert(format!("{name}.G{letter}S"), json!(shown(surface::openings(d, l, layer))));
        files.insert(format!("{name}.G{letter}P"), json!(shown(surface::paste(d, l, layer))));
        files.insert(format!("{name}.G{letter}O"), json!(surface::printed(d, l, layer).iter().map(|i| one(i.shape())).collect::<Vec<_>>()));
    }
    let edge = [-0.075, 0.075].map(|inset| match d.board.outline.is_empty() {
        true => ring(&outline(&d.board, inset).polygon(5e-5)),
        false => ring(&nihilo_geom::grow(&[nihilo_geom::edge::polygon(&d.board)], -inset)[0].outer),
    });
    let inner = d.board.cutouts.iter().map(nihilo_geom::place::cutout);
    let inner = inner.map(|c| [0.075, -0.075].map(|by| ring(&c.grown(by).polygon(5e-5))));
    let edges: Vec<_> = std::iter::once(edge).chain(inner).collect();
    files.insert(format!("{name}.GKO"), json!(edges));
    for (kind, plated) in [("PTH", true), ("NPTH", false)] {
        let drilled = holes(d, l).into_iter().filter(|h| !matches!(h.origin, Origin::Cutout(_) | Origin::Beyond(_)));
        let own = drilled.filter(|h| h.plated == plated).map(|h| one(h.shape));
        files.insert(format!("{name}-{kind}.drl"), json!(own.collect::<Vec<_>>()));
    }
    json!({ "size": [d.board.width_mm, d.board.height_mm], "files": files })
}

/// Writes the files of a board the way the package holds them.
pub fn write(dir: &Path, d: &Design, l: &Layout) {
    for (name, data) in nihilo_fab::factory_files(d, l) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("the name is relative")).expect("the directory is writable");
        std::fs::write(path, data).expect("the directory is writable");
    }
}

/// A new empty directory for what a test writes.
pub fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the build directory is writable");
    dir
}

/// Runs a script of `tests/files` and returns what it prints, or None when Python or
/// a module it needs is not installed.
pub fn python(script: &str, args: &[&Path]) -> Option<String> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or_else(|_| "python3".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files").join(script);
    let out = Command::new(python).arg("-B").arg(&script).args(args).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if text.trim() == "missing" {
        return None;
    }
    assert!(out.status.success(), "{}:\n{text}\n{}", script.display(), String::from_utf8_lossy(&out.stderr));
    Some(text)
}
