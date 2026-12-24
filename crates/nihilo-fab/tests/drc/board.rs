//! Finished boards to measure: crude, but by the rules. Nothing here knows how the
//! rule check works.

#![allow(dead_code)]

use nihilo_geom::surface::{letters, openings, printed};
use nihilo_geom::{Grid, Shape, contains, copper, grow, intersect, place, subtract, union};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet, VecDeque};
use std::path::Path;

/// Repeatable numbers: SplitMix64.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn within(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A device from its body: parts, wires and `board { .. }`.
pub fn device(uses: &str, body: &str) -> Design {
    compiled(format!("use {uses}\ndevice T {{\n{body}\n}}"))
}

pub fn compiled(source: String) -> Design {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn sentinel() -> Design {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
    let c = compile(&Project::load(&dir).unwrap_or_else(|e| panic!("{}", e.render(&Default::default()))));
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// A sensor node with half of its parts on the solder side, supply on short ways, and
/// rules of its own.
pub fn both_sides() -> Design {
    let below = ["r1", "r2", "led", "c2", "sw", "q", "env"];
    let below: String = below.iter().map(|p| format!("place {p} bottom\n")).collect();
    let body = format!(
        r#"
        net V3V3 3.3V
        net GND ground
        link: Header4
        link.P1 -- GND
        link.P4 -- V3V3
        mcu: Ch32v003
        mcu.VDD -- V3V3
        mcu.VSS -- GND
        mcu.uart(serial).tx -- link.P2
        mcu.uart(serial).rx -- link.P3
        env: Sht40
        env.VDD -- V3V3
        env.VSS -- GND
        mcu.i2c(bus) -- env.i2c
        c1: Cap(10uF)
        V3V3 -- c1 -- GND
        c2: Cap(100nF)
        V3V3 -- c2 -- GND
        mcu.out(status) -- r1: Res(1k) -- led: Led(red) -- GND
        mcu.in(button) -- sw: Button -- GND
        q: Ao3400a
        mcu.out(load) -- r2: Res(100) -- q.G
        q.S -- GND
        q.D -- out.P2
        out: Header4
        out.P1 -- V3V3
        board {{
            size 44mm x 34mm
            corner 2mm
            screws "M2" inset 3mm
            color white
            rules {{ track 0.22mm; clearance 0.21mm; via 0.7mm drill 0.35mm; edge 0.6mm }}
            place link edge left at 17mm
            {below}
            text "IN" near link.P1
            text "both sides" at 22mm 31mm
        }}
        "#
    );
    device("mcu/ch32v003\nuse sensor/sht40\nuse led/indicator\nuse switch/ts1187a\nuse connector/header\nuse transistor/ao3400a", &body)
}

/// The same circuit on a round board of four layers with a hole in the middle and a slot at
/// an odd angle, placed and routed by the product.
pub fn ring() -> (Design, Layout) {
    let board = r#"circle 62mm
        screws "M2" circle 55mm count 3 from 90deg
        cutout circle 16mm
        cutout 11mm x 2mm at 31mm 11mm corner 1mm rot 12deg
        layers 4
        rules { edge 0.4mm }"#;
    laid_on("ring", board)
}

/// The same on an L with a slanted side, round corners inside and outside, and a slot.
pub fn angle() -> (Design, Layout) {
    let board = r#"outline {
            at 0mm 0mm corner 4mm
            at 64mm 0mm
            at 64mm 26mm corner 6mm
            at 36mm 26mm corner 3mm
            at 28mm 56mm corner 1mm
            at 0mm 56mm
        }
        hole "M2" at 60mm 4mm
        cutout 9mm x 2mm at 45mm 13mm corner 1mm rot 30deg"#;
    laid_on("angle", board)
}

fn laid_on(name: &str, board: &str) -> (Design, Layout) {
    let mut d = both_sides();
    let source = format!("net GND ground\n a: Res(1k)\n GND -- a -- GND\n board {{ {board} }}");
    d.board = BoardSpec { texts: Vec::new(), color: "white".into(), ..device("passive", &source).board };
    d.parts.iter_mut().for_each(|p| p.hints.retain(|h| matches!(h, PlacementHint::Bottom)));
    d.name = name.into();
    let l = nihilo_fab::layout(&d, &nihilo_fab::LayoutOptions { effort: 2, ..Default::default() });
    let l = l.unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    let wrong: Vec<_> = nihilo_fab::drc(&d, &l).0.into_iter().filter(|x| x.severity == Severity::Error).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    (d, l)
}

/// The same small circuit many times over: 15 parts on each of `columns * rows` fields.
pub fn fields(columns: usize, rows: usize) -> Design {
    const WIDE: usize = 30;
    const HIGH: usize = 24;
    let one = |i: usize| -> String {
        let text = r#"
        net #V 3.3V
        #link: Header4
        #link.P1 -- #V
        #link.P4 -- GND
        #c1: Cap(10uF)
        #V -- #c1 -- GND
        #c2: Cap(100nF)
        #V -- #c2 -- GND
        #link.P2 -- #r1: Res(1k) -- #red: Led(red) -- GND
        #q: Ao3400a
        #link.P3 -- #r2: Res(100) -- #q.G
        #q.S -- GND
        #V -- #r3: Res(1k) -- #blue: Led(red) -- #q.D
        #r4: Res(10k)
        #V -- #r4 -- #key
        net #key
        #sw: Button
        #sw.A -- #key
        #sw.B -- GND
        #c3: Cap(100nF)
        #key -- #c3 -- GND
        #r5: Res(1k)
        #V -- #r5 -- #white: Led(red) -- GND
        #d: Diode4148
        #link.P2 -- #d -- #V
        "#;
        text.replace('#', &format!("f{i}_"))
    };
    let all: String = (0..columns * rows).map(one).collect();
    let below: String =
        (0..columns * rows).map(|i| format!("place f{i}_c1 bottom\nplace f{i}_sw bottom\nplace f{i}_r5 bottom\n")).collect();
    let board = format!("board {{ size {}mm x {}mm\ncorner 0mm\n{below} }}", WIDE * columns, HIGH * rows);
    device(
        "led/indicator\nuse switch/ts1187a\nuse connector/header\nuse transistor/ao3400a\nuse diode/1n4148w",
        &format!("net GND ground\n{all}\n{board}"),
    )
}

/// All fields of [`fields`] laid out like the first, ground poured over the whole board.
pub fn repeated(columns: usize, rows: usize) -> (Design, Layout) {
    let (one, d) = (fields(1, 1), fields(columns, rows));
    let cell = finished(&one, 1);
    let mut l = Layout::default();
    for i in 0..columns * rows {
        let (dx, dy) = ((i % columns) as f64 * one.board.width_mm, (i / columns) as f64 * one.board.height_mm);
        let moved = |p: (f64, f64)| (p.0 + dx, p.1 + dy);
        let name = |of: &str| of.replacen("f0_", &format!("f{i}_"), 1);
        let part = |p: PartId| d.part_by_path(&name(&one.parts[p].path)).unwrap();
        let net = |n: NetId| d.net_by_name(&name(&one.nets[n].name)).unwrap();
        l.placements.extend(cell.placements.iter().map(|p| Placement { part: part(p.part), x_mm: p.x_mm + dx, y_mm: p.y_mm + dy, ..*p }));
        l.tracks.extend(cell.tracks.iter().map(|t| Track { net: net(t.net), from: moved(t.from), to: moved(t.to), ..*t }));
        l.vias.extend(cell.vias.iter().map(|v| Via { net: net(v.net), x_mm: v.x_mm + dx, y_mm: v.y_mm + dy, ..*v }));
        l.texts.extend(cell.texts.iter().map(|t| SilkText { x_mm: t.x_mm + dx, y_mm: t.y_mm + dy, ..t.clone() }));
    }
    l.placements.sort_by_key(|p| p.part);
    l.pours = poured(&d, &l);
    (d, l)
}

/// Everything there is: placed, routed, poured, lettered.
pub fn finished(d: &Design, seed: u64) -> Layout {
    finished_at(d, seed, &[0.0, 90.0, 180.0, 270.0])
}

/// The same board with ground on `layers - 2` layers inside.
pub fn pressed(d: &Design, l: &Layout, layers: u8) -> (Design, Layout) {
    let (mut d, mut l) = (d.clone(), l.clone());
    (d.board.layers, d.board.thickness_mm) = (layers, 1.6);
    if layers >= 6 {
        d.board.finish = Finish::Enig;
    }
    l.tracks.iter_mut().filter(|t| t.layer == Copper(1)).for_each(|t| t.layer = Copper(layers - 1));
    l.pours = poured(&d, &l);
    (d, l)
}

/// The same with parts turned by one of these angles.
pub fn finished_at(d: &Design, seed: u64, angles: &[f64]) -> Layout {
    let finish = |placements| {
        let mut l = routed(d, placements, 0.1);
        l.pours = poured(d, &l);
        l.texts = lettered(d, &l)?;
        (!hangs_by_a_thread(d, &l)).then_some(l)
    };
    let mut all = (0..30).filter_map(|again| placed(d, 100 * seed + again, angles));
    all.find_map(finish).expect("room for all parts and texts, and copper as wide as it has to be")
}

/// Whether an area meets a track of its net in less than the width of a track, or its own
/// rim at a hair's breadth. The crude pour looks at neither.
fn hangs_by_a_thread(d: &Design, l: &Layout) -> bool {
    let shape = |all: &[Polygon]| (all.len(), all.iter().map(|p| p.holes.len()).sum::<usize>());
    l.pours.iter().any(|p| {
        let all = union(&p.polygons, &copper::of_net(d, l, p.layer, p.net));
        [0.003 - d.board.rules.track_mm / 2.0, 0.015].iter().any(|by| shape(&all) != shape(&grow(&all, *by)))
    })
}

// ---------------------------------------------------------------------------
// Places

/// Moves parts about, at first wildly, then less and less, until they stand well.
pub fn placed(d: &Design, seed: u64, angles: &[f64]) -> Option<Vec<Placement>> {
    let mut r = Random(seed);
    let mut table = Table::new(d, &mut r, angles);
    let free: Vec<usize> = (0..table.all.len()).filter(|i| place::fixed(d, table.all[*i].at.part).is_none()).collect();
    let steps = 6000 * free.len();
    for step in 0..steps {
        let left = 1.0 - step as f64 / steps as f64;
        let i = free[r.below(free.len().max(1))];
        let (before, old) = (table.price(i), table.all[i].clone());
        table.all[i] = place::Footing::new(d, &elsewhere(d, &old.at, 1.0 + 25.0 * left * left, &mut r, angles));
        let worse = table.price(i) - before;
        if worse > 0.0 && r.within(0.0, 1.0) >= (-worse / (30.0 * left * left * left + 0.01)).exp() {
            table.all[i] = old;
        }
    }
    let out: Vec<Placement> = table.all.iter().map(|f| f.at).collect();
    let l = Layout { placements: out.clone(), ..Layout::default() };
    (place::misses(d, &l).is_empty() && place::clashes(d, &out).is_empty()).then_some(out)
}

struct Table<'a> {
    d: &'a Design,
    /// In the order of the parts.
    all: Vec<place::Footing>,
    /// The pads of each net but ground: index into `all`, and place in the footprint.
    pads: Vec<Vec<(usize, (f64, f64))>>,
    nets: Vec<Vec<NetId>>,
}

impl<'a> Table<'a> {
    fn new(d: &'a Design, r: &mut Random, angles: &[f64]) -> Table<'a> {
        let start = |(id, _)| place::Footing::new(d, &place::fixed(d, id).unwrap_or_else(|| somewhere(d, id, r, angles)));
        let all: Vec<place::Footing> = d.real_parts().map(start).collect();
        let (mut pads, mut nets) = (vec![Vec::new(); d.nets.len()], vec![Vec::new(); all.len()]);
        for (i, f) in all.iter().enumerate() {
            for x in &d.footprint(f.at.part).pads {
                let Some(net) = d.pad_net(f.at.part, x).filter(|n| *n != d.ground) else { continue };
                pads[net].push((i, (x.x, x.y)));
                if !nets[i].contains(&net) {
                    nets[i].push(net);
                }
            }
        }
        Table { d, all, pads, nets }
    }

    /// What the place of one part costs: overlaps, missed wishes, long wires.
    fn price(&self, i: usize) -> f64 {
        let (d, me) = (self.d, &self.all[i]);
        let at = |part| self.all.iter().find(|f| f.at.part == part).map(|f| f.at);
        // How far one of the two has to move until they are apart.
        let overlap = |f: &place::Footing| {
            let (a, b) = (f.room(), me.room());
            (a.max.0.min(b.max.0) - a.min.0.max(b.min.0)).min(a.max.1.min(b.max.1) - a.min.1.max(b.min.1)).max(0.0)
        };
        let others = self.all.iter().enumerate().filter(|(k, f)| *k != i && f.clash(me).is_some());
        let clashes: f64 = others.map(|(_, f)| 10.0 + 10.0 * overlap(f)).sum();
        let clashes = clashes + if me.clash_with_board(d).is_some() { 40.0 } else { 0.0 };
        let names_me =
            |h: &&PlacementHint| matches!(h, PlacementHint::Near { part, .. } | PlacementHint::Away { part, .. } if *part == me.at.part);
        let mine = d.parts[me.at.part].hints.iter().map(|h| place::miss(d, &me.at, h, at));
        let theirs = self.all.iter().flat_map(|f| d.parts[f.at.part].hints.iter().filter(names_me).map(move |h| (f.at, h)));
        let missed: f64 = mine.chain(theirs.map(|(p, h)| place::miss(d, &p, h, at))).sum();
        let wires: f64 = self.nets[i].iter().map(|n| self.wire(*n)).sum();
        clashes + 20.0 * missed + wires
    }

    fn wire(&self, net: NetId) -> f64 {
        let around = nihilo_geom::Rect::around(self.pads[net].iter().map(|(i, q)| self.all[*i].at.apply(*q)));
        around.map_or(0.0, |b| b.max.0 - b.min.0 + b.max.1 - b.min.1)
    }
}

fn elsewhere(d: &Design, p: &Placement, far: f64, r: &mut Random, angles: &[f64]) -> Placement {
    if r.below(12) == 0 || d.parts[p.part].hints.iter().any(|h| matches!(h, PlacementHint::Edge { .. })) {
        return somewhere(d, p.part, r, angles);
    }
    let on = |v: f64, size: f64| ((v * 10.0).round() / 10.0).clamp(0.0, size);
    let (x_mm, y_mm) = (on(p.x_mm + r.within(-far, far), d.board.width_mm), on(p.y_mm + r.within(-far, far), d.board.height_mm));
    let rot_deg = if r.below(4) == 0 { angles[r.below(angles.len())] } else { p.rot_deg };
    Placement { x_mm, y_mm, rot_deg, ..*p }
}

fn somewhere(d: &Design, part: PartId, r: &mut Random, angles: &[f64]) -> Placement {
    let b = &d.board;
    // On a raster of a tenth, as a person would.
    let mut on = |size: f64| (r.within(0.0, size) * 10.0).round() / 10.0;
    let (x_mm, y_mm) = (on(b.width_mm), on(b.height_mm));
    let rot_deg = angles[r.below(angles.len())];
    let side = d.parts[part].hints.iter().find_map(|h| match h {
        PlacementHint::Edge { side, at_mm: None } => Some(*side),
        _ => None,
    });
    match side {
        Some(side @ (Side::Left | Side::Right)) => place::at_edge(d, part, side, y_mm),
        Some(side) => place::at_edge(d, part, side, x_mm),
        None => Placement { part, x_mm, y_mm, rot_deg, face: place::face(d, part) },
    }
}

// ---------------------------------------------------------------------------
// Tracks

/// Nobody may pass.
const SHUT: u32 = u32::MAX;
const VIA_COST: u32 = 120;

struct Maze<'a> {
    d: &'a Design,
    pitch: f64,
    nx: usize,
    ny: usize,
    /// Per layer and node: 0, the one net (plus 1) whose tracks may pass, or `SHUT`.
    wall: [Vec<u32>; 2],
    wall_via: Vec<u32>,
    /// How many other nets have copper too close to this node, and how often it was
    /// fought over.
    soft: [Vec<u16>; 2],
    soft_via: Vec<u16>,
    fought: Vec<u16>,
    /// Pads and their nets by layer, and steps that pass one of them too closely although
    /// both of their ends keep away.
    pads: [Vec<(Shape, u32)>; 2],
    near: [Grid; 2],
    shut: HashSet<(usize, usize, usize)>,
}

#[derive(Clone, Default)]
struct Wire {
    tracks: Vec<Track>,
    vias: Vec<Via>,
}

impl<'a> Maze<'a> {
    fn new(d: &'a Design, l: &Layout, pitch: f64) -> Maze<'a> {
        let (b, r) = (&d.board, &d.board.rules);
        let (nx, ny) = ((b.width_mm / pitch) as usize + 1, (b.height_mm / pitch) as usize + 1);
        let n = nx * ny;
        let mut m = Maze {
            d,
            pitch,
            nx,
            ny,
            wall: [vec![0; n], vec![0; n]],
            wall_via: vec![0; n],
            soft: [vec![0; n], vec![0; n]],
            soft_via: vec![0; n],
            fought: vec![0; n],
            pads: [Vec::new(), Vec::new()],
            near: [Grid::new(2.0), Grid::new(2.0)],
            shut: HashSet::new(),
        };
        let (half, via) = (r.track_mm / 2.0, r.via_mm / 2.0);
        for i in 0..n {
            let depth = depth(b, m.at(i));
            if depth < r.edge_mm + half {
                m.wall[0][i] = SHUT;
                m.wall[1][i] = SHUT;
            }
            if depth < r.edge_mm + via {
                m.wall_via[i] = SHUT;
            }
        }
        for layer in Face::ALL {
            for p in copper::pieces(d, l, d.board.copper(layer)) {
                let own = p.net.map_or(SHUT, |n| n as u32 + 1);
                m.near[layer.index()].insert(p.shape.bounds());
                m.pads[layer.index()].push((p.shape.clone(), own));
                for i in m.around(&p.shape, half + r.clearance_mm) {
                    join(&mut m.wall[layer.index()][i], own);
                }
                for i in m.around(&p.shape, via + r.clearance_mm) {
                    join(&mut m.wall_via[i], own);
                }
                for i in m.around(&p.shape, via) {
                    m.wall_via[i] = SHUT;
                }
            }
        }
        for h in copper::holes(d, l) {
            for i in m.around(&h.shape, r.via_drill_mm / 2.0 + r.hole_to_hole_mm) {
                m.wall_via[i] = SHUT;
            }
            if !h.plated {
                for i in m.around(&h.shape, half + r.hole_clearance_mm) {
                    m.wall[0][i] = SHUT;
                    m.wall[1][i] = SHUT;
                }
            }
        }
        for h in &b.holes {
            let head = Shape::disc((h.x_mm, h.y_mm), h.keepout_mm);
            for i in m.around(&head, half) {
                m.wall[0][i] = SHUT;
                m.wall[1][i] = SHUT;
            }
            for i in m.around(&head, via) {
                m.wall_via[i] = SHUT;
            }
        }
        for p in &l.placements {
            m.keepouts(p, half, via);
        }
        m
    }

    fn keepouts(&mut self, p: &Placement, half: f64, via: f64) {
        let d = self.d;
        for k in &d.footprint(p.part).keepouts {
            let area = place::rect(p, &k.area);
            if k.vias {
                for i in self.around(&area, via) {
                    self.wall_via[i] = SHUT;
                }
            }
            if k.tracks {
                for i in self.around(&area, half) {
                    // Only the net of a pad right here may leave.
                    let near = p.pads(d.footprint(p.part)).find(|(x, _, _)| place::pad(p, x).distance_to(self.at(i)) < 0.15);
                    let own = near.and_then(|(x, _, _)| d.pad_net(p.part, x)).map_or(SHUT, |n| n as u32 + 1);
                    join(&mut self.wall[p.face.index()][i], own);
                }
            }
        }
    }

    fn at(&self, i: usize) -> (f64, f64) {
        ((i % self.nx) as f64 * self.pitch, (i / self.nx) as f64 * self.pitch)
    }

    /// Nodes closer to the shape than `by`.
    fn around(&self, s: &Shape, by: f64) -> Vec<usize> {
        let b = s.bounds().grown(by);
        let range = |low: f64, high: f64, n: usize| {
            let clip = |v: f64| (v / self.pitch).clamp(0.0, n as f64 - 1.0);
            clip(low).ceil() as usize..=clip(high).floor() as usize
        };
        let columns = range(b.min.0, b.max.0, self.nx);
        let all = range(b.min.1, b.max.1, self.ny).flat_map(|y| columns.clone().map(move |x| y * self.nx + x));
        all.filter(|i| s.distance_to(self.at(*i)) < by - 1e-4).collect()
    }

    /// Adds or takes away what a routed net means to the others.
    fn mark(&mut self, w: &Wire, sign: i32) {
        let r = self.d.board.rules;
        let (half, via) = (r.track_mm / 2.0, r.via_mm / 2.0);
        let mut on_track: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
        let mut on_via: Vec<usize> = Vec::new();
        for t in &w.tracks {
            let s = Shape::stroke(t.from, t.to, t.width_mm);
            on_track[t.layer.index()].extend(self.around(&s, half + r.clearance_mm));
            on_via.extend(self.around(&s, via + r.clearance_mm));
        }
        for v in &w.vias {
            let s = Shape::disc((v.x_mm, v.y_mm), v.diameter_mm);
            on_track.iter_mut().for_each(|o| o.extend(self.around(&s, half + r.clearance_mm)));
            on_via.extend(self.around(&s, via + r.clearance_mm));
        }
        let change = |all: &mut Vec<usize>, map: &mut Vec<u16>| {
            all.sort_unstable();
            all.dedup();
            for i in all.iter() {
                map[*i] = map[*i].wrapping_add_signed(sign as i16);
            }
        };
        change(&mut on_track[0], &mut self.soft[0]);
        change(&mut on_track[1], &mut self.soft[1]);
        change(&mut on_via, &mut self.soft_via);
    }

    /// The steps of a wire that come too close to the pads of others.
    fn too_close(&self, w: &Wire, net: NetId) -> Vec<(usize, usize, usize)> {
        let r = &self.d.board.rules;
        let node = |p: (f64, f64)| (p.1 / self.pitch).round() as usize * self.nx + (p.0 / self.pitch).round() as usize;
        let mut out = Vec::new();
        for t in &w.tracks {
            let steps = ((t.to.0 - t.from.0).abs().max((t.to.1 - t.from.1).abs()) / self.pitch).round();
            let at = |k: f64| (t.from.0 + k / steps * (t.to.0 - t.from.0), t.from.1 + k / steps * (t.to.1 - t.from.1));
            let layer = t.layer.index();
            for k in 0..steps as usize {
                let (a, b) = (at(k as f64), at(k as f64 + 1.0));
                let step = Shape::stroke(a, b, t.width_mm);
                let near = self.near[layer].near(&step.bounds().grown(r.clearance_mm)).into_iter().map(|i| &self.pads[layer][i]);
                if near.into_iter().any(|(s, own)| *own != net as u32 + 1 && s.distance(&step) < r.clearance_mm - 2e-4) {
                    out.extend([(layer, node(a), node(b)), (layer, node(b), node(a))]);
                }
            }
        }
        out
    }

    /// Connects all pads of a net, or says from where to where it did not get.
    fn net(&self, net: NetId, pads: &[(Shape, &'static [Face])]) -> (Wire, Vec<Unrouted>) {
        let n = self.nx * self.ny;
        // The round end of a track has to lie in the pad, or the way from one to the
        // other is narrower than the track.
        let half = self.d.board.rules.track_mm / 2.0;
        let holds = |s: &Shape, i: usize| {
            let (p, h) = (self.at(i), half * std::f64::consts::FRAC_1_SQRT_2);
            let rim = [(half, 0.0), (h, h), (0.0, half), (-h, h), (-half, 0.0), (-h, -h), (0.0, -half), (h, -h)];
            rim.iter().all(|r| s.distance_to((p.0 + r.0, p.1 + r.1)) == 0.0)
        };
        let nodes = |(s, layers): &(Shape, &'static [Face])| -> Vec<usize> {
            let inside: Vec<usize> = self.around(s, 1e-3).into_iter().filter(|i| holds(s, *i)).collect();
            assert!(!inside.is_empty(), "no place for the end of a track");
            layers.iter().flat_map(|l| inside.iter().map(move |i| l.index() * n + i)).collect()
        };
        let mut wire = Wire::default();
        let mut tree = nodes(&pads[0]);
        let mut rest: Vec<(Vec<usize>, &Shape)> = pads[1..].iter().map(|p| (nodes(p), &p.0)).collect();
        let mut missing = Vec::new();
        while !rest.is_empty() {
            let Some(path) = self.search(net, &tree, &rest, &wire.vias) else {
                let here = middle(&pads[0].0);
                missing.extend(rest.iter().map(|r| Unrouted { net, from: here, to: middle(r.1) }));
                break;
            };
            let end = path[path.len() - 1];
            let reached = rest.iter().position(|r| r.0.contains(&end)).unwrap();
            tree.extend(rest.swap_remove(reached).0);
            self.draw(net, &path, &mut wire);
            tree.extend(path);
        }
        (wire, missing)
    }

    fn search(&self, net: NetId, from: &[usize], to: &[(Vec<usize>, &Shape)], own: &[Via]) -> Option<Vec<usize>> {
        let n = self.nx * self.ny;
        let me = net as u32 + 1;
        let mut goal = vec![false; 2 * n];
        to.iter().flat_map(|t| &t.0).for_each(|i| goal[*i] = true);
        let boxes: Vec<_> = to.iter().map(|t| t.1.bounds()).collect();
        let far = |i: usize| -> u32 {
            let p = self.at(i % n);
            let one = |b: &nihilo_geom::Rect| {
                let dx = (b.min.0 - p.0).max(p.0 - b.max.0).max(0.0) / self.pitch;
                let dy = (b.min.1 - p.1).max(p.1 - b.max.1).max(0.0) / self.pitch;
                (10.0 * dx.max(dy) + 4.0 * dx.min(dy)) as u32
            };
            boxes.iter().map(one).min().unwrap_or(0)
        };
        let mut best = vec![u32::MAX; 2 * n];
        let mut back = vec![u32::MAX; 2 * n];
        let mut heap = BinaryHeap::new();
        for i in from {
            best[*i] = 0;
            heap.push(Reverse((far(*i), 0, *i)));
        }
        while let Some(Reverse((_, g, i))) = heap.pop() {
            if g > best[i] {
                continue;
            }
            if goal[i] {
                let mut path = vec![i];
                while back[path[path.len() - 1]] != u32::MAX {
                    path.push(back[path[path.len() - 1]] as usize);
                }
                path.reverse();
                return Some(path);
            }
            let (layer, k) = (i / n, i % n);
            let (x, y) = (k % self.nx, k / self.nx);
            let mut step = |to: usize, price: u32| {
                if g + price < best[to] {
                    best[to] = g + price;
                    back[to] = i as u32;
                    heap.push(Reverse((g + price + far(to), g + price, to)));
                }
            };
            for (dx, dy, price) in [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)] {
                let (Some(x), Some(y)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else { continue };
                if x >= self.nx || y >= self.ny {
                    continue;
                }
                let q = y * self.nx + x;
                let wall = self.wall[layer][q];
                if (wall == 0 || wall == me) && !self.shut.contains(&(layer, k, q)) {
                    let fight = u32::from(self.soft[layer][q]) * (60 + 20 * u32::from(self.fought[q]));
                    step(layer * n + q, price + fight);
                }
            }
            let wall = self.wall_via[k];
            let p = self.at(k);
            let apart = |v: &Via| {
                let gap = (v.x_mm - p.0).hypot(v.y_mm - p.1);
                gap < 1e-6 || gap > v.drill_mm + self.d.board.rules.hole_to_hole_mm
            };
            if (wall == 0 || wall == me) && own.iter().all(apart) {
                step((1 - layer) * n + k, VIA_COST + u32::from(self.soft_via[k]) * 400);
            }
        }
        None
    }

    fn draw(&self, net: NetId, path: &[usize], out: &mut Wire) {
        let n = self.nx * self.ny;
        let r = &self.d.board.rules;
        let mut start = 0;
        for i in 1..path.len() {
            let (a, b) = (path[i - 1], path[i]);
            let turns = path.get(i + 1).is_none_or(|c| *c as i64 - b as i64 != b as i64 - a as i64);
            if a / n != b / n {
                let (x_mm, y_mm) = self.at(a % n);
                let v = Via { net, x_mm, y_mm, drill_mm: r.via_drill_mm, diameter_mm: r.via_mm };
                if !out.vias.contains(&v) {
                    out.vias.push(v);
                }
                start = i;
            } else if turns {
                let layer = Face::ALL[a / n];
                out.tracks.push(Track {
                    net,
                    layer: self.d.board.copper(layer),
                    width_mm: r.track_mm,
                    from: self.at(path[start] % n),
                    to: self.at(b % n),
                });
                start = i;
            }
        }
    }
}

fn join(wall: &mut u32, net: u32) {
    *wall = if *wall == 0 || *wall == net { net } else { SHUT };
}

fn middle(s: &Shape) -> (f64, f64) {
    let b = s.bounds();
    ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0)
}

/// How far inside the outline a point is.
pub fn depth(b: &BoardSpec, p: (f64, f64)) -> f64 {
    let (w, h, c) = (b.width_mm / 2.0, b.height_mm / 2.0, b.corner_mm);
    let (x, y) = ((p.0 - w).abs(), (p.1 - h).abs());
    if x > w - c && y > h - c { c - (x - w + c).hypot(y - h + c) } else { (w - x).min(h - y) }
}

/// Routes every net; one that stands in the way of another is taken up again.
pub fn routed(d: &Design, placements: Vec<Placement>, pitch: f64) -> Layout {
    let mut l = Layout { placements, ..Layout::default() };
    let mut maze = Maze::new(d, &l, pitch);
    let mut pads: Vec<Vec<(Shape, &'static [Face])>> = vec![Vec::new(); d.nets.len()];
    for p in &l.placements {
        for x in &d.footprint(p.part).pads {
            if let (Some(net), layers @ [_, ..]) = (d.pad_net(p.part, x), p.pad_faces(x)) {
                pads[net].push((place::pad(p, x), layers));
            }
        }
    }
    let mut wires: Vec<Option<(Wire, Vec<Unrouted>)>> = vec![None; d.nets.len()];
    let mut order: Vec<NetId> = (0..d.nets.len()).filter(|n| pads[*n].len() > 1).collect();
    order.sort_by_key(|n| (*n == d.ground, pads[*n].len()));
    let mut queue: VecDeque<NetId> = order.into();
    let mut turns = 40 * queue.len();
    while let Some(net) = queue.pop_front() {
        let (wire, missing) = loop {
            let found = maze.net(net, &pads[net]);
            let shut = maze.too_close(&found.0, net);
            if shut.is_empty() {
                break found;
            }
            maze.shut.extend(shut);
        };
        let shapes = |w: &Wire| -> Vec<(Shape, Option<Copper>)> {
            let tracks = w.tracks.iter().map(|t| (Shape::stroke(t.from, t.to, t.width_mm), Some(t.layer)));
            tracks.chain(w.vias.iter().map(|v| (Shape::disc((v.x_mm, v.y_mm), v.diameter_mm), None))).collect()
        };
        let mine = shapes(&wire);
        let too_close = |(s, a): &(Shape, Option<Copper>), (t, b): &(Shape, Option<Copper>)| {
            (a.is_none() || b.is_none() || a == b) && s.distance(t) < d.board.rules.clearance_mm - 1e-6
        };
        for (other, theirs) in wires.iter_mut().enumerate() {
            let Some((w, _)) = theirs.as_ref() else { continue };
            let copper = shapes(w);
            let fights: Vec<Shape> = copper.iter().filter(|t| mine.iter().any(|m| too_close(m, t))).map(|t| t.0.clone()).collect();
            if fights.is_empty() {
                continue;
            }
            for i in fights.iter().flat_map(|s| maze.around(s, 0.3)).collect::<Vec<_>>() {
                maze.fought[i] = maze.fought[i].saturating_add(1);
            }
            maze.mark(w, -1);
            *theirs = None;
            queue.push_back(other);
        }
        maze.mark(&wire, 1);
        wires[net] = Some((wire, missing));
        turns -= 1;
        if turns == 0 {
            break;
        }
    }
    for net in 0..wires.len() {
        match wires[net].take() {
            Some((w, missing)) => {
                l.tracks.extend(w.tracks);
                l.vias.extend(w.vias);
                l.unrouted.extend(missing);
            }
            None if pads[net].len() > 1 => l.unrouted.push(Unrouted { net, from: middle(&pads[net][0].0), to: middle(&pads[net][1].0) }),
            None => {}
        }
    }
    l
}

// ---------------------------------------------------------------------------
// Areas

/// Ground on both sides, by the rule under "Pours" in docs/FAB.md.
pub fn poured(d: &Design, l: &Layout) -> Vec<Pour> {
    d.board.coppers().map(|layer| Pour { net: d.ground, layer, polygons: pour(d, l, layer, d.ground) }).collect()
}

pub fn pour(d: &Design, l: &Layout, layer: Copper, net: NetId) -> Vec<Polygon> {
    const FINE: f64 = 0.001;
    let (b, r) = (&d.board, &d.board.rules);
    let polygon = |s: Shape| Polygon::from(s.polygon(FINE));
    let (mut taken, mut spokes, mut holds) = (Vec::new(), Vec::new(), Vec::new());
    for p in copper::pieces(d, l, layer) {
        if p.net != Some(net) {
            taken.push(polygon(p.shape.grown(r.clearance_mm)));
            continue;
        }
        if !matches!(p.origin, copper::Origin::Track(_)) {
            holds.push(p.shape.clone());
        }
        let copper::Origin::Pad(part, i) = p.origin else { continue };
        let (at, x) = (l.placement(part).unwrap(), &d.footprint(part).pads[i]);
        if x.kind == PadKind::Tht {
            taken.push(polygon(p.shape.grown(r.clearance_mm)));
            let reach = x.w.max(x.h) / 2.0 + r.clearance_mm + 0.2;
            for (dx, dy) in [(reach, 0.0), (0.0, reach), (-reach, 0.0), (0.0, -reach)] {
                let (from, to) = (at.apply((x.x, x.y)), at.apply((x.x + dx, x.y + dy)));
                let bar = Shape::rect(
                    ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0),
                    if dy == 0.0 { (reach, r.power_track_mm) } else { (r.power_track_mm, reach) },
                    at.rot_deg,
                    0.0,
                );
                spokes.push(polygon(bar));
            }
        }
    }
    let holes = copper::holes(d, l).into_iter().filter(|h| !h.plated);
    let mut never: Vec<Polygon> = holes.map(|h| polygon(h.shape.grown(r.hole_clearance_mm))).collect();
    never.extend(b.holes.iter().map(|h| polygon(Shape::disc((h.x_mm, h.y_mm), h.keepout_mm))));
    for p in &l.placements {
        let here = |k: &&Keepout| k.pour && (d.board.copper(p.face) == layer || (k.tracks && k.vias && d.board.face(layer).is_none()));
        never.extend(d.footprint(p.part).keepouts.iter().filter(here).map(|k| polygon(place::rect(p, &k.area))));
    }
    let foreign: Vec<Polygon> =
        copper::pieces(d, l, layer).into_iter().filter(|p| p.net != Some(net)).map(|p| polygon(p.shape.grown(r.clearance_mm))).collect();
    // The polygon of a shape is a little larger than the shape, which is right for
    // everything that is cut out, but not for the board itself.
    let board = [Polygon::from(place::outline(b, r.edge_mm + 2.0 * FINE).polygon(FINE))];
    let spokes = subtract(&intersect(&spokes, &board), &[foreign, never.clone()].concat());
    let free = union(&subtract(&board, &[taken, never].concat()), &spokes);
    let core: Vec<Polygon> = grow(&free, -r.track_mm / 2.0);
    let held = |p: &Polygon| holds.iter().any(|s| nihilo_geom::distance(std::slice::from_ref(p), s) < r.track_mm);
    let core: Vec<Polygon> = core.into_iter().filter(held).collect();
    intersect(&grow(&core, r.track_mm / 2.0), &free)
}

// ---------------------------------------------------------------------------
// Letters

/// The texts of the source, unless one finds no room, and as many designators as do.
pub fn lettered(d: &Design, l: &Layout) -> Option<Vec<SilkText>> {
    let mut l = Layout { texts: Vec::new(), ..l.clone() };
    for t in &d.board.texts {
        let place = match t.place {
            TextPlace::At { x_mm, y_mm, rot_deg } => Some(SilkText { text: t.text.clone(), face: Face::Top, x_mm, y_mm, rot_deg }),
            TextPlace::Near { part, pin } => {
                let p = l.placement(part).unwrap();
                let own = |x: &Pad| pin.is_none() || d.pad_pin(part, x).map(|r| r.pin) == pin;
                let (pads, others): (Vec<_>, Vec<_>) = p.pads(d.footprint(part)).partition(|(x, _, _)| own(x));
                let at = pads.first().map_or((p.x_mm, p.y_mm), |x| x.1);
                // It has to be closer to its own pad than to the next.
                let far = |all: &[(&Pad, (f64, f64), f64)], ink: &[Shape]| {
                    let pads = all.iter().map(|(x, _, _)| place::pad(p, x));
                    pads.flat_map(|pad| ink.iter().map(move |s| pad.distance(s))).fold(f64::INFINITY, f64::min)
                };
                beside(d, &l, &t.text, p.face, at, &|ink| far(&pads, ink) + 0.05 < far(&others, ink))
            }
        };
        l.texts.push(place?);
    }
    for p in &l.placements.clone() {
        let found = beside(d, &l, &d.parts[p.part].refdes, p.face, (p.x_mm, p.y_mm), &|_| true);
        l.texts.extend(found);
    }
    Some(l.texts)
}

/// The nearest free place for a text, on a raster around a point.
fn beside(d: &Design, l: &Layout, text: &str, layer: Face, at: (f64, f64), clear: &dyn Fn(&[Shape]) -> bool) -> Option<SilkText> {
    let mut tries: Vec<(f64, f64, f64)> = Vec::new();
    for i in -24..=24 {
        for k in -24..=24 {
            let (dx, dy) = (f64::from(i) * 0.25, f64::from(k) * 0.25);
            tries.push((dx.hypot(dy), at.0 + dx, at.1 + dy));
        }
    }
    tries.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let shapes = |t: &SilkText| -> Vec<Shape> {
        letters(t, &d.board.rules).into_iter().map(|(a, b)| Shape::stroke(a, b, d.board.rules.silk_width_mm)).collect()
    };
    let open: Vec<Shape> = openings(d, l, layer).into_iter().map(|o| o.shape).collect();
    let ink: Vec<Shape> = printed(d, l, layer).iter().map(|i| i.shape()).collect();
    tries.into_iter().map(|(_, x_mm, y_mm)| SilkText { text: text.into(), face: layer, x_mm, y_mm, rot_deg: 0.0 }).find(|t| {
        let own = shapes(t);
        let inside = |s: &Shape| s.polygon(0.01).into_iter().all(|p| depth(&d.board, p) > 0.2);
        own.iter().all(|s| inside(s) && open.iter().all(|o| o.distance(s) > 0.2) && ink.iter().all(|o| o.distance(s) > 0.2)) && clear(&own)
    })
}

/// Whether a point is in copper of an area.
pub fn in_area(l: &Layout, layer: Face, p: (f64, f64)) -> bool {
    l.pours.iter().any(|x| x.layer == Copper(layer as u8) && contains(&x.polygons, p))
}
