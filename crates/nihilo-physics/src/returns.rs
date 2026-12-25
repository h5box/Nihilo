//! Where the current of a signal flows back, and the area it goes around on its
//! way. Fast currents take the way through ground that encloses the least.

use crate::sheet::{Adjacent, Lattice, Sheet};
use crate::stack::foils;
use nihilo_geom::{Point, Rect, copper, place, point_segment};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Design, Layout, NetId, PinKind, PinRef};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const CELL_MM: f64 = 0.5;
/// Cells grow on large boards so that a layer has no more than this many.
const MOST_CELLS: f64 = 40_000.0;
/// Magnetic constant, H/m.
pub(crate) const MU0: f64 = 1.256_637e-6;

/// The way of a signal and back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Course {
    /// Square metres between the signal and its return.
    pub area: f64,
    /// Metres of track.
    pub length: f64,
    /// What the return through a ground of limited width adds to the inductance.
    /// The voltage across it drives cables.
    pub henry: f64,
    /// Square metres between the signal and the ground next to it, more towards the
    /// edge of the board, where its charge gathers. The voltage across it drives
    /// cables too.
    pub lift: f64,
    /// Millimetres from the track to the nearest other layer that has ground there.
    pub height: f64,
    /// Where the return leaves the load and where it reaches the driver, millimetres.
    pub ends: (Point, Point),
}

pub(crate) struct Returns<'a> {
    d: &'a Design,
    l: &'a Layout,
    /// By layer of copper.
    ground: Vec<Sheet>,
    around: Vec<Adjacent>,
    /// Number of the first piece of each layer, and how deep it lies, millimetres.
    firsts: Vec<usize>,
    depths: Vec<f64>,
    /// Pieces that a plated hole joins, from one layer with ground to the next, both ways, in
    /// order, and the millimetres between them.
    barrels: Vec<(usize, usize, f64)>,
}

/// The least area known on the way to a piece of ground, and whence it came.
#[derive(Clone, Copy)]
struct Reached {
    area: f64,
    from: usize,
}

impl<'a> Returns<'a> {
    pub fn new(d: &'a Design, l: &'a Layout) -> Returns<'a> {
        let size = (d.board.width_mm, d.board.height_mm);
        let cell = CELL_MM.max((size.0 * size.1 / MOST_CELLS).sqrt());
        let lattice = Lattice::over(Rect { min: (0.0, 0.0), max: size }, cell);
        let ground: Vec<Sheet> = d.board.coppers().map(|layer| Sheet::cut(&copper::of_net(d, l, layer, d.ground), &lattice)).collect();
        let around = ground.iter().map(Sheet::adjacent).collect();
        let mut firsts = vec![0];
        ground.iter().for_each(|s| firsts.push(firsts[firsts.len() - 1] + s.pieces.len()));
        let depths = foils(&d.board).iter().map(|f| f.depth_mm).collect();
        let mut r = Returns { d, l, ground, around, firsts, depths, barrels: Vec::new() };
        for hole in copper::holes(d, l).iter().filter(|h| h.net == Some(d.ground) && h.plated) {
            let b = hole.shape.bounds();
            let at = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
            let met: Vec<(usize, usize)> = (0..r.ground.len()).filter_map(|layer| Some((layer, r.piece_at(layer, at)?))).collect();
            for two in met.windows(2) {
                let ((above, upper), (below, lower)) = (two[0], two[1]);
                let long = r.depths[below] - r.depths[above];
                r.barrels.extend([(upper, lower, long), (lower, upper, long)]);
            }
        }
        r.barrels.sort_by_key(|b| (b.0, b.1));
        r
    }

    fn apart(&self, a: usize, b: usize) -> f64 {
        (self.depths[a] - self.depths[b]).abs()
    }

    fn layer(&self, node: usize) -> usize {
        self.firsts.partition_point(|first| *first <= node) - 1
    }

    fn piece_at(&self, layer: usize, p: Point) -> Option<usize> {
        self.ground[layer].piece_at(p).map(|piece| self.firsts[layer] + piece)
    }

    fn count(&self) -> usize {
        self.firsts[self.ground.len()]
    }

    fn place(&self, node: usize) -> (usize, Point) {
        let layer = self.layer(node);
        let sheet = &self.ground[layer];
        (layer, sheet.lattice.centre(sheet.pieces[node - self.firsts[layer]].cell))
    }

    /// The way of a net's signal from the first of `pins` to the one whose loop is
    /// the largest.
    pub fn of(&self, net: NetId, pins: &[PinRef]) -> Course {
        let pads: Vec<(PinRef, Point)> = pins.iter().flat_map(|r| self.pads(*r).into_iter().map(|p| (*r, p.1))).collect();
        let lines = self.lines(net, &pads);
        let drawn: f64 = self.l.tracks.iter().filter(|t| t.net == net).map(|t| length(t.from, t.to)).sum();
        let nowhere = Course { area: 0.0, length: 0.0, henry: 0.0, lift: 0.0, height: self.height(&lines), ends: ((0.0, 0.0), (0.0, 0.0)) };
        let Some(&(driver, start)) = pads.first() else { return nowhere };
        let farthest = pads.iter().map(|(_, p)| length(start, *p)).fold(0.0, f64::max);
        let track = drawn.max(farthest) * 1e-3;
        let ends: Vec<Vec<(usize, f64)>> = pads[1..].iter().map(|(r, p)| self.earth(*r, *p)).collect();
        if ends.is_empty() {
            return Course { length: track, ..nowhere };
        }
        let reached = self.spread(&lines, &self.earth(driver, start));
        let area = |(node, more): &(usize, f64)| reached[*node].map_or(f64::INFINITY, |r| r.area + more);
        let nearest = |end: &Vec<(usize, f64)>| end.iter().map(|e| (area(e), e.0)).min_by(|a, b| a.0.total_cmp(&b.0));
        let worst = ends.iter().map(|e| nearest(e).unwrap_or((f64::INFINITY, 0))).max_by(|a, b| a.0.total_cmp(&b.0));
        match worst {
            Some((area, node)) if area.is_finite() => {
                self.follow(&reached, node, &lines, Course { area: area * 1e-6, length: track, lift: self.lift(&lines), ..nowhere })
            }
            // No ground leads back: whatever the current finds goes around the board.
            _ => {
                let (w, h) = (self.d.board.width_mm, self.d.board.height_mm);
                let (area, henry) = (w * h * 1e-6, MU0 / std::f64::consts::PI * w.max(h) * 1e-3);
                Course { area, length: track, henry, lift: area, ends: ((0.0, 0.0), (w, h)), ..nowhere }
            }
        }
    }

    /// Placed pads of a pin with the layers they are on.
    fn pads(&self, r: PinRef) -> Vec<(Vec<bool>, Point)> {
        let Some(at) = self.l.placement(r.part) else { return Vec::new() };
        let own = self.d.footprint(r.part).pads.iter().filter(|p| self.d.pad_pin(r.part, p) == Some(r));
        own.map(|pad| {
            let b = place::pad(at, pad).bounds();
            let through = pad.kind.is_plated();
            let board = &self.d.board;
            let on = board.coppers().map(|c| through || board.face(c).is_some_and(|face| at.pad_faces(pad).contains(&face))).collect();
            (on, ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0))
        })
        .collect()
    }

    /// Copper of the signal per layer, as lines through its middle.
    fn lines(&self, net: NetId, pads: &[(PinRef, Point)]) -> Vec<Vec<(Point, Point)>> {
        let mut out = vec![Vec::new(); self.ground.len()];
        for t in self.l.tracks.iter().filter(|t| t.net == net) {
            out[t.layer.index()].push((t.from, t.to));
        }
        for v in self.l.vias.iter().filter(|v| v.net == net) {
            out.iter_mut().for_each(|o| o.push(((v.x_mm, v.y_mm), (v.x_mm, v.y_mm))));
        }
        for (on, p) in pads.iter().flat_map(|(r, _)| self.pads(*r)) {
            out.iter_mut().zip(on).filter(|(_, on)| *on).for_each(|(o, _)| o.push((p, p)));
        }
        out
    }

    /// Ground of the part to which a pad belongs: its ground pads, or the nearest
    /// copper, with the area that the way there encloses.
    fn earth(&self, r: PinRef, pad: Point) -> Vec<(usize, f64)> {
        let def = self.d.def(r.part);
        let grounds =
            (0..def.pins.len()).filter(|&i| def.pins[i].kind == PinKind::Ground || self.d.parts[r.part].pins[i] == Some(self.d.ground));
        let own = grounds.filter(|&i| self.d.parts[r.part].pins[i] == Some(self.d.ground)).flat_map(|pin| self.pads(PinRef { pin, ..r }));
        let pieces = own.flat_map(|(on, p)| on.into_iter().enumerate().filter(|(_, on)| *on).filter_map(move |(l, _)| self.piece_at(l, p)));
        let found: Vec<(usize, f64)> = pieces.map(|n| (n, 0.0)).collect();
        if !found.is_empty() {
            return found;
        }
        let away = |node: usize| {
            let (_, p) = self.place(node);
            length(p, pad)
        };
        let nearest = (0..self.count()).map(|n| (away(n), n)).min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map(|(away, n)| (n, away * away / 2.0)).into_iter().collect()
    }

    /// Millimetres from a piece of ground to the signal.
    fn gap(&self, node: usize, lines: &[Vec<(Point, Point)>]) -> f64 {
        let (layer, p) = self.place(node);
        let mut least = f64::INFINITY;
        for (l, lines) in lines.iter().enumerate() {
            let below = self.apart(l, layer);
            let beside = lines.iter().map(|(a, b)| point_segment(p, *a, *b)).fold(f64::INFINITY, f64::min);
            // Right below a track is what it crosses, wherever in the cell it does.
            let beside = if below > 0.0 && beside <= self.ground[0].lattice.cell / 2.0 { 0.0 } else { beside };
            least = least.min(beside.hypot_(below));
        }
        least
    }

    /// Least area between the signal and a way through ground, from any of `start`
    /// to every piece that hangs together with it.
    fn spread(&self, lines: &[Vec<(Point, Point)>], start: &[(usize, f64)]) -> Vec<Option<Reached>> {
        let mut best: Vec<Option<Reached>> = vec![None; self.count()];
        let mut done = vec![false; self.count()];
        // Areas are not negative, so their bits are in the same order as they are.
        let mut next: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
        for &(node, area) in start {
            best[node] = Some(Reached { area, from: node });
            next.push(Reverse((area.to_bits(), node)));
        }
        while let Some(Reverse((bits, node))) = next.pop() {
            if std::mem::replace(&mut done[node], true) {
                continue;
            }
            let (area, gap) = (f64::from_bits(bits), self.gap(node, lines));
            let layer = self.layer(node);
            let beside = self.around[layer].of(node - self.firsts[layer]).iter().map(|q| self.firsts[layer] + *q as usize);
            let through =
                self.barrels[self.barrels.partition_point(|b| b.0 < node)..].iter().take_while(|b| b.0 == node).map(|b| (b.1, b.2));
            for (to, step) in beside.map(|n| (n, self.ground[0].lattice.cell)).chain(through) {
                let sum = area + gap * step;
                if !done[to] && best[to].is_none_or(|b| sum < b.area) {
                    best[to] = Some(Reached { area: sum, from: node });
                    next.push(Reverse((sum.to_bits(), to)));
                }
            }
        }
        best
    }

    /// Width of the board across a step, and how much stronger the field `gap` above
    /// it is there than above its middle.
    fn towards_the_edge(&self, p: Point, q: Point, gap: f64) -> (f64, f64) {
        let b = &self.d.board;
        let (width, off) = if (p.0 - q.0).abs() >= (p.1 - q.1).abs() {
            (b.height_mm, p.1 - b.height_mm / 2.0)
        } else {
            (b.width_mm, p.0 - b.width_mm / 2.0)
        };
        let from_middle = (2.0 * off / width).powi_(2).min(1.0);
        (width, 1.0 / (1.0 - (1.0 - 2.0 * gap / width).clamp(0.0, 1.0) * from_middle).max(1e-3).sqrt())
    }

    /// See [`Course::lift`].
    fn lift(&self, lines: &[Vec<(Point, Point)>]) -> f64 {
        let mut sum = 0.0;
        for (layer, lines) in lines.iter().enumerate() {
            for &(a, b) in lines.iter().filter(|(a, b)| a != b) {
                let steps = (length(a, b) / self.ground[0].lattice.cell).ceil();
                for i in 0..steps as usize {
                    let at = (i as f64 + 0.5) / steps;
                    let gap = self.above_ground(layer, (a.0 + (b.0 - a.0) * at, a.1 + (b.1 - a.1) * at));
                    sum += gap * length(a, b) / steps * self.towards_the_edge(a, b, gap).1;
                }
            }
        }
        sum * 1e-6
    }

    /// See [`Course::height`]: the mean along the tracks, the thickness of the board where no other
    /// layer has ground right there.
    fn height(&self, lines: &[Vec<(Point, Point)>]) -> f64 {
        let whole = self.depths[self.depths.len() - 1];
        let (mut sum, mut all) = (0.0, 0.0);
        for (layer, lines) in lines.iter().enumerate() {
            for &(a, b) in lines.iter().filter(|(a, b)| a != b) {
                let steps = (length(a, b) / self.ground[0].lattice.cell).ceil();
                for i in 0..steps as usize {
                    let at = (i as f64 + 0.5) / steps;
                    let p = (a.0 + (b.0 - a.0) * at, a.1 + (b.1 - a.1) * at);
                    let others = (0..self.ground.len()).filter(|o| *o != layer && self.piece_at(*o, p).is_some());
                    sum += length(a, b) / steps * others.map(|o| self.apart(o, layer)).reduce(f64::min).unwrap_or(whole);
                }
                all += length(a, b);
            }
        }
        if all > 0.0 { sum / all } else { whole }
    }

    /// Millimetres from a point of a layer to the nearest cell with ground, a cell
    /// more or less.
    fn above_ground(&self, layer: usize, p: Point) -> f64 {
        let l = &self.ground[0].lattice;
        let Some(cell) = l.cell_at(p) else { return 0.0 };
        let (column, row) = ((cell % l.columns) as isize, (cell / l.columns) as isize);
        let mut least = f64::INFINITY;
        for away in 0..l.columns.max(l.rows) as isize {
            if (away - 1) as f64 * l.cell >= least {
                break;
            }
            let square = (-away..=away).flat_map(|y| {
                let step = if y.abs() == away { 1 } else { 2 * away as usize };
                (-away..=away).step_by(step.max(1)).map(move |x| (x, y))
            });
            for (x, y) in square.map(|(x, y)| (column + x, row + y)) {
                if (0..l.columns as isize).contains(&x) && (0..l.rows as isize).contains(&y) {
                    let cell = y as usize * l.columns + x as usize;
                    let beside = if away == 0 { 0.0 } else { length(l.centre(cell), p) };
                    for below in (0..self.ground.len()).filter(|other| !self.ground[*other].pieces_of(cell).is_empty()) {
                        least = least.min(beside.hypot_(self.apart(below, layer)));
                    }
                }
            }
        }
        if least.is_finite() { least } else { 0.0 }
    }

    /// Adds up along the way back from `node` what M. Leone gives for a track above a
    /// ground of limited width: mu0 / pi x height x length / width, and more towards
    /// the edge.
    fn follow(&self, reached: &[Option<Reached>], mut node: usize, lines: &[Vec<(Point, Point)>], mut c: Course) -> Course {
        let load = self.place(node).1;
        while let Some(r) = reached[node].filter(|r| r.from != node) {
            let ((_, p), (_, q)) = (self.place(node), self.place(r.from));
            let gap = self.gap(r.from, lines);
            let (width, more) = self.towards_the_edge(p, q, gap);
            c.henry += MU0 / std::f64::consts::PI * gap * length(p, q) / width * more * 1e-3;
            node = r.from;
        }
        c.ends = (load, self.place(node).1);
        c
    }
}

fn length(a: Point, b: Point) -> f64 {
    (b.0 - a.0).hypot_(b.1 - a.1)
}
