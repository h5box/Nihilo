//! A crude placer and router. The boards it makes have to be right, not good.

use nihilo_geom::{Point, Shape, contains, grow, subtract, union};
use nihilo_ir::{BoardHole, Copper, Design, Face, Layout, PadKind, Placement, Polygon, Pour, Track, Via};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const STEP: f64 = 0.2;
const TRACK: f64 = 0.15;
const CLEARANCE: f64 = 0.11;
const VIA: (f64, f64) = (0.6, 0.3);
const EDGE: f64 = 0.4;

/// Numbers that look random and are the same every time.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides
    }
    pub fn within(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.roll(1_000_000) as f64 / 1e6
    }
    pub fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.roll(of.len())]
    }
}

pub struct Wish {
    pub seed: u64,
    /// Angles such as 37 degrees, not only quarters.
    pub odd_angles: bool,
    pub both_sides: bool,
    pub pour: bool,
    pub screws: bool,
}

/// Places and routes a design on a board as large as it needs.
pub fn lay_out(mut design: Design, wish: &Wish) -> (Design, Layout) {
    let mut dice = Dice::new(wish.seed);
    let room: f64 = real(&design)
        .iter()
        .map(|p| {
            let r = design.footprint(*p).courtyard;
            (r.x1 - r.x0 + 1.0) * (r.y1 - r.y0 + 1.0)
        })
        .sum();
    let mut side = (room * 2.2).sqrt().max(20.0);
    loop {
        design.board.width_mm = (side * 2.4).round() / 2.0;
        design.board.height_mm = (side * 2.0 / 1.2).round() / 2.0;
        design.board.corner_mm = *dice.pick(&[0.0, 1.0, 2.5]);
        design.board.holes = if wish.screws { screws(&design) } else { Vec::new() };
        side *= 1.12;
        let Some(placements) = place(&design, wish, &mut dice) else { continue };
        let mut layout = Layout { placements, ..Default::default() };
        if route(&design, &mut layout) {
            if wish.pour {
                pour(&design, &mut layout);
            }
            return (design, layout);
        }
        assert!(side < 400.0, "no way to route this");
    }
}

pub fn real(design: &Design) -> Vec<usize> {
    (0..design.parts.len()).filter(|p| !design.def(*p).is_virtual()).collect()
}

fn screws(design: &Design) -> Vec<BoardHole> {
    let (w, h, i) = (design.board.width_mm, design.board.height_mm, 3.5);
    let mut out: Vec<BoardHole> = [(i, i), (w - i, i), (w - i, h - i), (i, h - i)]
        .iter()
        .map(|(x, y)| BoardHole { x_mm: *x, y_mm: *y, thread_mm: 2.5, drill_mm: 2.7, keepout_mm: 5.4 })
        .collect();
    out.push(BoardHole { x_mm: w / 2.0 + 0.37, y_mm: h - 3.0, thread_mm: 3.0, drill_mm: 3.2, keepout_mm: 6.4 });
    out
}

fn place(design: &Design, wish: &Wish, dice: &mut Dice) -> Option<Vec<Placement>> {
    let mut parts = real(design);
    let size = |p: &usize| {
        let r = design.footprint(*p).courtyard;
        (r.x1 - r.x0) * (r.y1 - r.y0)
    };
    parts.sort_by(|a, b| size(b).total_cmp(&size(a)));
    let mut taken: Vec<Shape> = design.board.holes.iter().map(|h| Shape::disc((h.x_mm, h.y_mm), h.keepout_mm)).collect();
    let mut out = Vec::new();
    for part in parts {
        let r = design.footprint(part).courtyard;
        let placed = (0..600).find_map(|_| {
            let rot = if wish.odd_angles && dice.roll(3) == 0 { dice.roll(3600) as f64 / 10.0 } else { 90.0 * dice.roll(4) as f64 };
            let layer = if wish.both_sides && dice.roll(3) == 0 { Face::Bottom } else { Face::Top };
            let micron = |v: f64| (v * 1000.0).round() / 1000.0;
            let (x, y) = (micron(dice.within(1.0, design.board.width_mm - 1.0)), micron(dice.within(1.0, design.board.height_mm - 1.0)));
            let p = Placement { part, x_mm: x, y_mm: y, rot_deg: rot, face: layer };
            let middle = p.apply(((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0));
            // The screws of a display stand far outside of its courtyard.
            let mut own: Vec<Shape> = part_holes(design, &p).map(|(a, b, d)| Shape::stroke(a, b, d)).collect();
            own.push(Shape::rect(middle, (r.x1 - r.x0, r.y1 - r.y0), rot, 0.0));
            let inside = own
                .iter()
                .map(Shape::bounds)
                .all(|b| b.min.0 > 1.0 && b.min.1 > 1.0 && b.max.0 < design.board.width_mm - 1.0 && b.max.1 < design.board.height_mm - 1.0);
            (inside && taken.iter().all(|t| own.iter().all(|o| t.distance(o) > 0.8))).then_some((p, own))
        });
        let (p, own) = placed?;
        taken.extend(own);
        out.push(p);
    }
    out.sort_by_key(|p| p.part);
    Some(out)
}

/// A pad on the board: its shape, side (None: both), and net.
pub struct Contact {
    pub part: usize,
    pub num: String,
    pub shape: Shape,
    pub at: Point,
    pub layer: Option<Face>,
    pub net: Option<usize>,
}

pub fn contacts(design: &Design, layout: &Layout) -> Vec<Contact> {
    let mut out = Vec::new();
    for p in &layout.placements {
        let def = design.def(p.part);
        for pad in design.footprint(p.part).pads.iter().filter(|x| x.kind != PadKind::Npth) {
            let at = p.apply((pad.x, pad.y));
            let corner = match pad.shape {
                nihilo_ir::PadShape::Rect => 0.0,
                nihilo_ir::PadShape::RoundRect => 0.25 * pad.w.min(pad.h),
                _ => pad.w.min(pad.h) / 2.0,
            };
            let pin = def.pins.iter().position(|q| q.pads.contains(&pad.num));
            out.push(Contact {
                part: p.part,
                num: pad.num.clone(),
                shape: Shape::rect(at, (pad.w, pad.h), p.rot_deg, corner),
                at,
                layer: (pad.kind == PadKind::Smd).then_some(p.face),
                net: pin.and_then(|q| design.parts[p.part].pins[q]),
            });
        }
    }
    out
}

/// Holes without plating: those of parts and those for screws.
pub fn bare_holes(design: &Design, layout: &Layout) -> Vec<(Point, Point, f64)> {
    let mut out: Vec<(Point, Point, f64)> = design.board.holes.iter().map(|h| ((h.x_mm, h.y_mm), (h.x_mm, h.y_mm), h.drill_mm)).collect();
    out.extend(layout.placements.iter().flat_map(|p| part_holes(design, p)));
    out
}

fn part_holes<'a>(design: &'a Design, p: &'a Placement) -> impl Iterator<Item = (Point, Point, f64)> + 'a {
    let bare = design.footprint(p.part).pads.iter().filter(|x| x.kind == PadKind::Npth);
    bare.map(|pad| slot(p, (pad.x, pad.y), pad.drill.unwrap_or((pad.w, pad.h))))
}

/// Ends and width of a hole on the board.
pub fn slot(p: &Placement, at: Point, drill: (f64, f64)) -> (Point, Point, f64) {
    let long = (drill.0 - drill.1).abs() / 2.0;
    let d = if drill.0 > drill.1 { (long, 0.0) } else { (0.0, long) };
    (p.apply((at.0 - d.0, at.1 - d.1)), p.apply((at.0 + d.0, at.1 + d.1)), drill.0.min(drill.1))
}

const FREE: u32 = u32::MAX;
const WALL: u32 = u32::MAX - 1;

struct Maze {
    nx: usize,
    ny: usize,
    /// Net whose copper is so near to a cell that only its own tracks may pass.
    owner: [Vec<u32>; 2],
    via: Vec<u32>,
}

impl Maze {
    fn new(design: &Design) -> Maze {
        let (nx, ny) = ((design.board.width_mm / STEP) as usize + 1, (design.board.height_mm / STEP) as usize + 1);
        let mut m = Maze { nx, ny, owner: [vec![FREE; nx * ny], vec![FREE; nx * ny]], via: vec![FREE; nx * ny] };
        let far = EDGE + VIA.0 / 2.0;
        for i in 0..nx * ny {
            let p = m.at(i);
            let edge = p.0.min(p.1).min(design.board.width_mm - p.0).min(design.board.height_mm - p.1);
            // Corners are round.
            if edge < far + 0.3 * design.board.corner_mm {
                m.via[i] = WALL;
                (m.owner[0][i], m.owner[1][i]) = (WALL, WALL);
            }
        }
        m
    }
    fn at(&self, i: usize) -> Point {
        ((i % self.nx) as f64 * STEP, (i / self.nx) as f64 * STEP)
    }
    fn cells(&self, s: &Shape, reach: f64) -> Vec<usize> {
        let b = s.bounds().grown(reach);
        let range = |lo: f64, hi: f64, n: usize| (lo / STEP).ceil().max(0.0) as usize..=((hi / STEP).floor().max(0.0) as usize).min(n - 1);
        let mut out = Vec::new();
        for y in range(b.min.1, b.max.1, self.ny) {
            for x in range(b.min.0, b.max.0, self.nx) {
                if s.distance_to((x as f64 * STEP, y as f64 * STEP)) < reach {
                    out.push(y * self.nx + x);
                }
            }
        }
        out
    }
    fn claim(&mut self, s: &Shape, layers: &[Face], net: u32) {
        let mark = |cell: &mut u32| *cell = if *cell == FREE || *cell == net { net } else { WALL };
        for i in self.cells(s, CLEARANCE + TRACK / 2.0) {
            layers.iter().for_each(|l| mark(&mut self.owner[*l as usize][i]));
        }
        for i in self.cells(s, CLEARANCE + VIA.0 / 2.0) {
            mark(&mut self.via[i]);
        }
    }

    /// The cheapest way between two sets of cells; a cell is index and layer.
    fn way(&self, net: u32, from: &[usize], to: &[bool]) -> Option<Vec<usize>> {
        let n = self.nx * self.ny;
        let mut cost = vec![u32::MAX; 2 * n];
        let mut before = vec![u32::MAX; 2 * n];
        let mut queue = BinaryHeap::new();
        for s in from {
            cost[*s] = 0;
            queue.push(Reverse((0u32, *s)));
        }
        while let Some(Reverse((c, i))) = queue.pop() {
            if c > cost[i] {
                continue;
            }
            if to[i] {
                let mut path = vec![i];
                while before[*path.last().unwrap()] != u32::MAX {
                    path.push(before[*path.last().unwrap()] as usize);
                }
                path.reverse();
                return Some(path);
            }
            let (layer, cell) = (i / n, i % n);
            let (x, y) = ((cell % self.nx) as isize, (cell / self.nx) as isize);
            let mut go = |j: usize, c: u32| {
                if c < cost[j] {
                    cost[j] = c;
                    before[j] = i as u32;
                    queue.push(Reverse((c, j)));
                }
            };
            for (dx, dy, step) in [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)] {
                let (x, y) = (x + dx, y + dy);
                if x < 0 || y < 0 || x >= self.nx as isize || y >= self.ny as isize {
                    continue;
                }
                let j = y as usize * self.nx + x as usize;
                let owner = self.owner[layer][j];
                if owner == FREE || owner == net {
                    // Each side has a direction it likes.
                    let dear = if (layer == 0) == (dy != 0) { step / 3 } else { 0 };
                    go(layer * n + j, c + step + dear);
                }
            }
            if self.via[cell] == FREE || self.via[cell] == net {
                go((1 - layer) * n + cell, c + 90);
            }
        }
        None
    }
}

fn route(design: &Design, layout: &mut Layout) -> bool {
    let contacts = contacts(design, layout);
    let mut order: Vec<usize> = (0..design.nets.len()).collect();
    let pads = |n: &usize| contacts.iter().filter(|c| c.net == Some(*n)).count();
    order.retain(|n| pads(n) > 1);
    order.sort_by_key(pads);
    for _ in 0..8 {
        layout.tracks.clear();
        layout.vias.clear();
        let mut maze = Maze::new(design);
        for (i, c) in contacts.iter().enumerate() {
            let net = c.net.map_or(WALL - 1 - i as u32, |n| n as u32);
            let layers: &[Face] = match c.layer {
                Some(Face::Top) => &[Face::Top],
                Some(Face::Bottom) => &[Face::Bottom],
                None => &Face::ALL,
            };
            maze.claim(&c.shape, layers, net);
        }
        for (a, b, d) in bare_holes(design, layout) {
            let s = Shape::stroke(a, b, d + 0.3);
            maze.claim(&s, &Face::ALL, WALL);
        }
        let failed = order.iter().position(|net| !connect(&mut maze, &contacts, *net, layout));
        let Some(k) = failed else { return true };
        // Whoever found no way goes first next time.
        let net = order.remove(k);
        order.insert(0, net);
    }
    false
}

fn connect(maze: &mut Maze, contacts: &[Contact], net: usize, layout: &mut Layout) -> bool {
    let n = maze.nx * maze.ny;
    let own: Vec<&Contact> = contacts.iter().filter(|c| c.net == Some(net)).collect();
    let cells = |maze: &Maze, c: &Contact| -> Vec<usize> {
        let inside: Vec<usize> = maze.cells(&c.shape.grown(-0.06), 1e-9);
        let layers: &[usize] = match c.layer {
            Some(Face::Top) => &[0],
            Some(Face::Bottom) => &[1],
            None => &[0, 1],
        };
        layers.iter().flat_map(|l| inside.iter().map(move |i| l * n + i)).filter(|i| maze.owner[i / n][i % n] == net as u32).collect()
    };
    let pads: Vec<Vec<usize>> = own.iter().map(|c| cells(maze, c)).collect();
    if pads.iter().any(Vec::is_empty) {
        return false;
    }
    let mut reached = vec![false; own.len()];
    reached[0] = true;
    let mut tree = pads[0].clone();
    while let Some(_open) = reached.iter().position(|r| !r) {
        let mut to = vec![false; 2 * n];
        for (cells, _) in pads.iter().zip(&reached).filter(|(_, r)| !**r) {
            cells.iter().for_each(|c| to[*c] = true);
        }
        let Some(path) = maze.way(net as u32, &tree, &to) else { return false };
        let end = *path.last().unwrap();
        for (k, cells) in pads.iter().enumerate() {
            if !reached[k] && cells.contains(&end) {
                reached[k] = true;
                tree.extend(cells);
                track(maze, layout, net, own[k].at, maze.at(end % n), end / n);
            }
        }
        let start = path[0];
        if let Some(k) = pads.iter().position(|c| c.contains(&start)) {
            track(maze, layout, net, own[k].at, maze.at(start % n), start / n);
        }
        draw(maze, layout, net, &path);
        tree.extend(path);
    }
    true
}

fn track(maze: &mut Maze, layout: &mut Layout, net: usize, from: Point, to: Point, layer: usize) {
    let layer = Face::ALL[layer];
    layout.tracks.push(Track { net, layer: Copper(layer as u8), width_mm: TRACK, from, to });
    maze.claim(&Shape::stroke(from, to, TRACK), &[layer], net as u32);
}

fn draw(maze: &mut Maze, layout: &mut Layout, net: usize, path: &[usize]) {
    let n = maze.nx * maze.ny;
    let mut k = 0;
    while k + 1 < path.len() {
        let (a, b) = (path[k], path[k + 1]);
        if a % n == b % n {
            let at = maze.at(a % n);
            layout.vias.push(Via { net, x_mm: at.0, y_mm: at.1, drill_mm: VIA.1, diameter_mm: VIA.0 });
            maze.claim(&Shape::disc(at, VIA.0), &Face::ALL, net as u32);
            k += 1;
            continue;
        }
        let step = b as isize - a as isize;
        let mut end = k + 1;
        while end + 1 < path.len() && path[end + 1] as isize - path[end] as isize == step {
            end += 1;
        }
        track(maze, layout, net, maze.at(a % n), maze.at(path[end] % n), a / n);
        k = end;
    }
}

/// Ground on the solder side, wherever there is room.
fn pour(design: &Design, layout: &mut Layout) {
    let net = design.ground;
    let layer = Face::Bottom;
    let (w, h) = (design.board.width_mm, design.board.height_mm);
    let all: Vec<Polygon> = vec![vec![(0.6, 0.6), (w - 0.6, 0.6), (w - 0.6, h - 0.6), (0.6, h - 0.6)].into()];
    let copper = |own: bool| {
        let mut out: Vec<Polygon> = Vec::new();
        for c in contacts(design, layout).iter().filter(|c| (c.net == Some(net)) == own && c.layer != Some(Face::Top)) {
            out.push(c.shape.polygon(0.005).into());
        }
        for t in layout.tracks.iter().filter(|t| (t.net == net) == own && t.layer == Copper(layer as u8)) {
            out.push(Shape::stroke(t.from, t.to, t.width_mm).polygon(0.005).into());
        }
        for v in layout.vias.iter().filter(|v| (v.net == net) == own) {
            out.push(Shape::disc((v.x_mm, v.y_mm), v.diameter_mm).polygon(0.005).into());
        }
        union(&out, &[])
    };
    let mut away = grow(&copper(false), 0.2);
    away.extend(bare_holes(design, layout).iter().map(|(a, b, d)| Shape::stroke(*a, *b, d + 0.6).polygon(0.005).into()));
    // Necks that are narrower than a track are no copper.
    let area = grow(&grow(&subtract(&all, &away), -0.1), 0.1);
    let own = copper(true);
    let joined = |p: &Polygon| own.iter().any(|o| o.outer.iter().any(|q| contains(std::slice::from_ref(p), *q)));
    let polygons: Vec<Polygon> = area.into_iter().filter(joined).collect();
    layout.pours.push(Pour { net, layer: Copper(layer as u8), polygons });
}
