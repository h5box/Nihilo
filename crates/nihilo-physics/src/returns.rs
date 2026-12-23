//! Where the current of a signal flows back, and the area it goes around on its
//! way. Fast currents take the way through ground that encloses the least.

use crate::sheet::{Adjacent, Lattice, Sheet};
use nihilo_geom::{Point, Rect, copper, place, point_segment};
use nihilo_ir::{Design, Layer, Layout, NetId, PadKind, PinKind, PinRef};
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
}

pub(crate) struct Returns<'a> {
    d: &'a Design,
    l: &'a Layout,
    ground: [Sheet; 2],
    around: [Adjacent; 2],
    /// Pieces on both sides that a plated hole joins, both ways, in order.
    barrels: Vec<(usize, usize)>,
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
        let ground = Layer::ALL.map(|layer| Sheet::cut(&copper::of_net(d, l, layer, d.ground), &lattice));
        let around = [ground[0].adjacent(), ground[1].adjacent()];
        let mut r = Returns { d, l, ground, around, barrels: Vec::new() };
        for hole in copper::holes(d, l).iter().filter(|h| h.net == Some(d.ground) && h.plated) {
            let b = hole.shape.bounds();
            let at = ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0);
            if let [Some(top), Some(bottom)] = Layer::ALL.map(|layer| r.piece_at(layer.index(), at)) {
                r.barrels.extend([(top, bottom), (bottom, top)]);
            }
        }
        r.barrels.sort();
        r
    }

    fn first(&self, layer: usize) -> usize {
        layer * self.ground[0].pieces.len()
    }

    fn piece_at(&self, layer: usize, p: Point) -> Option<usize> {
        self.ground[layer].piece_at(p).map(|piece| self.first(layer) + piece)
    }

    fn count(&self) -> usize {
        self.ground[0].pieces.len() + self.ground[1].pieces.len()
    }

    fn place(&self, node: usize) -> (usize, Point) {
        let layer = (node >= self.first(1)) as usize;
        let sheet = &self.ground[layer];
        (layer, sheet.lattice.centre(sheet.pieces[node - self.first(layer)].cell))
    }

    /// The way of a net's signal from the first of `pins` to the one whose loop is
    /// the largest.
    pub fn of(&self, net: NetId, pins: &[PinRef]) -> Course {
        let pads: Vec<(PinRef, Point)> = pins.iter().flat_map(|r| self.pads(*r).into_iter().map(|p| (*r, p.1))).collect();
        let lines = self.lines(net, &pads);
        let drawn: f64 = self.l.tracks.iter().filter(|t| t.net == net).map(|t| length(t.from, t.to)).sum();
        let Some(&(driver, start)) = pads.first() else { return Course { area: 0.0, length: 0.0, henry: 0.0 } };
        let farthest = pads.iter().map(|(_, p)| length(start, *p)).fold(0.0, f64::max);
        let track = drawn.max(farthest) * 1e-3;
        let ends: Vec<Vec<(usize, f64)>> = pads[1..].iter().map(|(r, p)| self.earth(*r, *p)).collect();
        if ends.is_empty() {
            return Course { area: 0.0, length: track, henry: 0.0 };
        }
        let reached = self.spread(&lines, &self.earth(driver, start));
        let area = |(node, more): &(usize, f64)| reached[*node].map_or(f64::INFINITY, |r| r.area + more);
        let nearest = |end: &Vec<(usize, f64)>| end.iter().map(|e| (area(e), e.0)).min_by(|a, b| a.0.total_cmp(&b.0));
        let worst = ends.iter().map(|e| nearest(e).unwrap_or((f64::INFINITY, 0))).max_by(|a, b| a.0.total_cmp(&b.0));
        match worst {
            Some((area, node)) if area.is_finite() => {
                Course { area: area * 1e-6, length: track, henry: self.henry(&reached, node, &lines) }
            }
            // No ground leads back: whatever the current finds goes around the board.
            _ => {
                let b = &self.d.board;
                let henry = MU0 / std::f64::consts::PI * b.width_mm.max(b.height_mm) * 1e-3;
                Course { area: b.width_mm * b.height_mm * 1e-6, length: track, henry }
            }
        }
    }

    /// Placed pads of a pin with the layers they are on.
    fn pads(&self, r: PinRef) -> Vec<([bool; 2], Point)> {
        let Some(at) = self.l.placement(r.part) else { return Vec::new() };
        let own = self.d.footprint(r.part).pads.iter().filter(|p| self.d.pad_pin(r.part, p) == Some(r));
        own.map(|pad| {
            let b = place::pad(at, pad).bounds();
            let through = pad.kind == PadKind::Tht;
            let on = Layer::ALL.map(|layer| through || at.pad_layers(pad).contains(&layer));
            (on, ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0))
        })
        .collect()
    }

    /// Copper of the signal per layer, as lines through its middle.
    fn lines(&self, net: NetId, pads: &[(PinRef, Point)]) -> [Vec<(Point, Point)>; 2] {
        let mut out = [Vec::new(), Vec::new()];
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
        let pieces = own.flat_map(|(on, p)| (0..2).filter(move |l| on[*l]).filter_map(move |l| self.piece_at(l, p)));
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
    fn gap(&self, node: usize, lines: &[Vec<(Point, Point)>; 2]) -> f64 {
        let (layer, p) = self.place(node);
        let mut least = f64::INFINITY;
        for (l, lines) in lines.iter().enumerate() {
            let below = if l == layer { 0.0 } else { self.d.board.thickness_mm };
            let beside = lines.iter().map(|(a, b)| point_segment(p, *a, *b)).fold(f64::INFINITY, f64::min);
            least = least.min(beside.hypot(below));
        }
        least
    }

    /// Least area between the signal and a way through ground, from any of `start`
    /// to every piece that hangs together with it.
    fn spread(&self, lines: &[Vec<(Point, Point)>; 2], start: &[(usize, f64)]) -> Vec<Option<Reached>> {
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
            let layer = (node >= self.first(1)) as usize;
            let beside = self.around[layer].of(node - self.first(layer)).iter().map(|q| self.first(layer) + *q as usize);
            let through = self.barrels[self.barrels.partition_point(|b| b.0 < node)..].iter().take_while(|b| b.0 == node).map(|b| b.1);
            for (to, step) in beside.map(|n| (n, self.ground[0].lattice.cell)).chain(through.map(|n| (n, self.d.board.thickness_mm))) {
                let sum = area + gap * step;
                if !done[to] && best[to].is_none_or(|b| sum < b.area) {
                    best[to] = Some(Reached { area: sum, from: node });
                    next.push(Reverse((sum.to_bits(), to)));
                }
            }
        }
        best
    }

    /// Adds up along the way to `node` what M. Leone gives for a track above a
    /// ground of limited width: mu0 / pi x height x length / width, and more
    /// towards the edge.
    fn henry(&self, reached: &[Option<Reached>], mut node: usize, lines: &[Vec<(Point, Point)>; 2]) -> f64 {
        let b = &self.d.board;
        let mut sum = 0.0;
        while let Some(r) = reached[node].filter(|r| r.from != node) {
            let ((_, p), (_, q)) = (self.place(node), self.place(r.from));
            let gap = self.gap(r.from, lines);
            let (width, off) = if (p.0 - q.0).abs() >= (p.1 - q.1).abs() {
                (b.height_mm, p.1 - b.height_mm / 2.0)
            } else {
                (b.width_mm, p.0 - b.width_mm / 2.0)
            };
            let from_middle = (2.0 * off / width).powi(2).min(1.0);
            let edge = (1.0 - (1.0 - 2.0 * gap / width).clamp(0.0, 1.0) * from_middle).max(1e-3).sqrt();
            sum += gap * length(p, q) / width / edge;
            node = r.from;
        }
        MU0 / std::f64::consts::PI * sum * 1e-3
    }
}

fn length(a: Point, b: Point) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}
