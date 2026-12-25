//! Flat areas cut along the lines of a square grid.
//!
//! Copper is narrow and lies at any angle, so a cell is not simply full or
//! empty: it holds pieces, as many as the cell cuts out of the area, each with
//! its exact size. Pieces of neighbouring cells touch along an exact length. A
//! flow through a straight strip therefore meets exactly the resistance of the
//! strip, whatever its width and direction; see docs/PHYSICS.md.

use nihilo_geom::{Point, Rect};
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;
use std::ops::Range;

/// Corners of polygons are whole nanometres, and lines run between two of them,
/// so no corner ever lies on a line. Both are counted in half nanometres.
const HALVES: f64 = 2e6;

/// Nearest even number of half nanometres.
fn halves(mm: f64) -> i64 {
    2 * (mm * HALVES / 2.0).round() as i64
}

/// Square cells, counted from the lower left, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Lattice {
    /// Millimetres, a whole number of nanometres.
    pub cell: f64,
    pub columns: usize,
    pub rows: usize,
    /// Lower left corner, in half nanometres.
    origin: (i64, i64),
}

impl Lattice {
    /// Covers `r` from its lower left corner on.
    pub fn over(r: Rect, cell: f64) -> Lattice {
        let cell = halves(cell) as f64 / HALVES;
        let count = |low: f64, high: f64| (((high - low) / cell - 1e-6).ceil() as usize).max(1);
        let (columns, rows) = (count(r.min.0, r.max.0), count(r.min.1, r.max.1));
        Lattice { cell, columns, rows, origin: (halves(r.min.0), halves(r.min.1)) }
    }

    pub fn cells(&self) -> usize {
        self.columns * self.rows
    }

    pub fn centre(&self, cell: usize) -> Point {
        let at = |origin: i64, i: usize| origin as f64 / HALVES + (i as f64 + 0.5) * self.cell;
        (at(self.origin.0, cell % self.columns), at(self.origin.1, cell / self.columns))
    }

    /// Columns and rows that `r` reaches into.
    pub fn touched(&self, r: &Rect) -> (Range<usize>, Range<usize>) {
        let span = |low: f64, high: f64, origin: i64, count: usize| {
            let index = |x: f64| ((x - (origin + 1) as f64 / HALVES) / self.cell).max(0.0) as usize;
            index(low).min(count)..(index(high) + 1).min(count)
        };
        (span(r.min.0, r.max.0, self.origin.0, self.columns), span(r.min.1, r.max.1, self.origin.1, self.rows))
    }

    pub fn cell_at(&self, p: Point) -> Option<usize> {
        let (columns, rows) = self.touched(&Rect { min: p, max: p });
        (!columns.is_empty() && !rows.is_empty()).then(|| rows.start * self.columns + columns.start)
    }

    /// Cells that a convex ring reaches into, each with the area they have in common
    /// and its centre of gravity.
    pub fn overlaps(&self, ring: &[Point]) -> Vec<(usize, (f64, Point))> {
        let Some(bounds) = Rect::around(ring.iter().copied()) else { return Vec::new() };
        let (columns, rows) = self.touched(&bounds);
        let half = self.cell / 2.0;
        let mut out = Vec::new();
        for cell in rows.flat_map(|r| columns.clone().map(move |c| r * self.columns + c)) {
            let (x, y) = self.centre(cell);
            let mut common: Vec<Point> = ring.to_vec();
            common = clipped(&common, |p| p.0 - (x - half));
            common = clipped(&common, |p| (x + half) - p.0);
            common = clipped(&common, |p| p.1 - (y - half));
            common = clipped(&common, |p| (y + half) - p.1);
            if let Some(found) = weigh(&common) {
                out.push((cell, found));
            }
        }
        out
    }

    /// The `count + 1` lines from `origin` on. The outer two leave corners on the
    /// rim of the lattice inside.
    fn lines(&self, origin: i64, count: usize) -> Vec<i64> {
        (0..=count).map(|i| origin + halves(i as f64 * self.cell) + if i == 0 { -1 } else { 1 }).collect()
    }

    // Sides of cells are numbered: first those on upright lines, line by line,
    // then those on level lines.

    fn upright(&self, line: usize, row: usize) -> usize {
        line * self.rows + row
    }

    fn level(&self, line: usize, column: usize) -> usize {
        (self.columns + 1) * self.rows + line * self.columns + column
    }

    fn sides(&self) -> usize {
        self.level(self.rows + 1, 0)
    }

    /// The cell on the right of a side or above it.
    fn beyond(&self, side: usize) -> usize {
        match side.checked_sub(self.level(0, 0)) {
            None => side % self.rows * self.columns + side / self.rows,
            Some(side) => side,
        }
    }
}

/// The part of a convex ring where `depth`, a distance from a line, is positive.
fn clipped(ring: &[Point], depth: impl Fn(Point) -> f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(ring.len() + 1);
    for (i, &p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        let (a, b) = (depth(p), depth(q));
        if a >= 0.0 {
            out.push(p);
        }
        if (a >= 0.0) != (b >= 0.0) {
            let t = a / (a - b);
            out.push((p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1)));
        }
    }
    out
}

/// Area and centre of gravity of a ring; none without an area.
fn weigh(ring: &[Point]) -> Option<(f64, Point)> {
    let o = *ring.first()?;
    let (mut area, mut x, mut y) = (0.0, 0.0, 0.0);
    for pair in ring.windows(2) {
        let (p, q) = ((pair[0].0 - o.0, pair[0].1 - o.1), (pair[1].0 - o.0, pair[1].1 - o.1));
        let twice = p.0 * q.1 - p.1 * q.0;
        area += twice / 2.0;
        x += twice * (p.0 + q.0) / 6.0;
        y += twice * (p.1 + q.1) / 6.0;
    }
    (area > 1e-9).then(|| (area, (o.0 + x / area, o.1 + y / area)))
}

/// What a cell cuts out of the area in one connected piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub cell: usize,
    /// Square millimetres.
    pub area: f64,
    /// Length of the rim of the area along this piece.
    pub rim: f64,
}

/// Where two pieces meet on the line between their cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    /// Left or lower piece, right or upper piece.
    pub from: usize,
    pub to: usize,
    /// The cells lie above each other.
    pub upward: bool,
    /// Length along which they touch, and its middle on the line.
    pub open: f64,
    pub middle: f64,
}

/// An area in pieces.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub lattice: Lattice,
    /// Ordered by cell. Those of cell `c` are `first[c]..first[c + 1]`.
    pub pieces: Vec<Piece>,
    first: Vec<u32>,
    /// Ordered by the side they lie on.
    pub joints: Vec<Joint>,
    first_joint: Vec<u32>,
    /// The rim of the area, cut at the lines and ordered by cell.
    rims: Vec<Rim>,
    first_rim: Vec<u32>,
    /// Piece per [`Visit`].
    owner: Vec<u32>,
}

/// Neighbours of every piece.
pub struct Adjacent {
    first: Vec<u32>,
    others: Vec<u32>,
}

impl Adjacent {
    pub fn of(&self, piece: usize) -> &[u32] {
        &self.others[self.first[piece] as usize..self.first[piece + 1] as usize]
    }
}

const NONE: u32 = u32::MAX;

/// A straight part of the rim, the area on its left.
#[derive(Clone, Copy, Debug)]
struct Rim {
    from: Point,
    to: Point,
    visit: u32,
}

/// The rim on its way through one cell. A ring that never leaves its cell has no
/// crossings.
#[derive(Clone, Copy)]
struct Visit {
    cell: usize,
    enter: u32,
    leave: u32,
    /// Twice the area that it sweeps as seen from the centre of the cell.
    sweep: f64,
    length: f64,
}

/// The rim crosses a line.
#[derive(Clone, Copy)]
struct Crossing {
    side: usize,
    /// Position along the line.
    at: f64,
    /// Whether the area begins or ends here for one who follows the line.
    begins: bool,
}

/// A stretch of a side that lies in the area. `low` and `high` are the crossings
/// that end it, [`NONE`] where it reaches a corner of the grid.
struct Gate {
    side: usize,
    from: f64,
    to: f64,
    low: u32,
    high: u32,
}

impl Sheet {
    /// Polygons as they come out of the set operations of `nihilo_geom`: they do
    /// not overlap. They have to lie within the lattice.
    pub fn cut(area: &[Polygon], lattice: &Lattice) -> Sheet {
        let lines = (lattice.lines(lattice.origin.0, lattice.columns), lattice.lines(lattice.origin.1, lattice.rows));
        let mut walk = Walk { lattice, lines, crossings: Vec::new(), visits: Vec::new(), rims: Vec::new() };
        for ring in area.iter().flat_map(|p| std::iter::once(&p.outer).chain(&p.holes)) {
            walk.follow(ring);
        }
        walk.assemble()
    }

    pub fn pieces_of(&self, cell: usize) -> Range<usize> {
        self.first[cell] as usize..self.first[cell + 1] as usize
    }

    /// Which pieces touch which.
    pub fn adjacent(&self) -> Adjacent {
        let both = || self.joints.iter().flat_map(|j| [(j.from, j.to), (j.to, j.from)]);
        let mut first = vec![0u32; self.pieces.len() + 1];
        both().for_each(|(p, _)| first[p + 1] += 1);
        (1..first.len()).for_each(|i| first[i] += first[i - 1]);
        let mut next = first.clone();
        let mut others = vec![0; 2 * self.joints.len()];
        for (p, q) in both() {
            others[next[p] as usize] = q as u32;
            next[p] += 1;
        }
        Adjacent { first, others }
    }

    /// The cells to the right of `cell` and above it, each with the joints on the
    /// way.
    pub fn neighbours(&self, cell: usize) -> impl Iterator<Item = (Range<usize>, usize)> + '_ {
        let l = &self.lattice;
        let (column, row) = (cell % l.columns, cell / l.columns);
        let right = (column + 1 < l.columns).then(|| (l.upright(column + 1, row), cell + 1));
        let above = (row + 1 < l.rows).then(|| (l.level(row + 1, column), cell + l.columns));
        right.into_iter().chain(above).map(|(side, other)| (self.first_joint[side] as usize..self.first_joint[side + 1] as usize, other))
    }

    /// The piece at a point of the area; none outside of it.
    pub fn piece_at(&self, p: Point) -> Option<usize> {
        let cell = self.lattice.cell_at(p)?;
        // The rim that lies next on the left knows the piece. Without one, the
        // piece reaches the left side of the cell.
        let mut nearest: Option<(f64, &Rim)> = None;
        for r in &self.rims[self.first_rim[cell] as usize..self.first_rim[cell + 1] as usize] {
            if (r.from.1 > p.1) != (r.to.1 > p.1) {
                let x = r.from.0 + (r.to.0 - r.from.0) * (p.1 - r.from.1) / (r.to.1 - r.from.1);
                if x < p.0 && nearest.is_none_or(|(best, _)| x > best) {
                    nearest = Some((x, r));
                }
            }
        }
        if let Some((_, rim)) = nearest {
            let owner = self.owner[rim.visit as usize];
            return (rim.to.1 < rim.from.1 && owner != NONE).then_some(owner as usize);
        }
        let side = self.lattice.upright(cell % self.lattice.columns, cell / self.lattice.columns);
        let left = &self.joints[self.first_joint[side] as usize..self.first_joint[side + 1] as usize];
        left.iter().find(|j| (p.1 - j.middle).abs() <= j.open / 2.0).map(|j| j.to)
    }

    /// Rings that lie within one cell and have the area around them.
    fn cut_out(&mut self, visits: &[Visit]) {
        let mut leftmost: Vec<Point> = vec![(f64::INFINITY, 0.0); visits.len()];
        for r in &self.rims {
            let best = &mut leftmost[r.visit as usize];
            if r.from.0 < best.0 {
                *best = r.from;
            }
        }
        let mut holes: Vec<usize> = (0..visits.len()).filter(|v| visits[*v].enter == NONE && visits[*v].sweep < 0.0).collect();
        // What lies between a hole and the rim on its left has to know its piece.
        holes.sort_by(|a, b| leftmost[*a].0.total_cmp(&leftmost[*b].0));
        for v in holes {
            if let Some(piece) = self.piece_at(leftmost[v]) {
                self.owner[v] = piece as u32;
                self.pieces[piece].area += visits[v].sweep / 2.0;
                self.pieces[piece].rim += visits[v].length;
            }
        }
    }
}

/// Follows the rims of the area and notes where they cross the lines.
struct Walk<'a> {
    lattice: &'a Lattice,
    lines: (Vec<i64>, Vec<i64>),
    crossings: Vec<Crossing>,
    visits: Vec<Visit>,
    rims: Vec<Rim>,
}

impl Walk<'_> {
    fn follow(&mut self, ring: &[Point]) {
        let index = |lines: &[i64], x: i64| lines.partition_point(|l| *l < x).clamp(1, lines.len() - 1) - 1;
        let corner = |i: usize| (halves(ring[i % ring.len()].0), halves(ring[i % ring.len()].1));
        let Some(&(mut here)) = ring.first() else { return };
        let mut cell = (index(&self.lines.0, corner(0).0), index(&self.lines.1, corner(0).1));
        let opening = self.visits.len();
        self.enter(cell, NONE);
        for i in 0..ring.len() {
            let (p, q) = (corner(i), corner(i + 1));
            let d = (q.0 - p.0, q.1 - p.1);
            let goal = (index(&self.lines.0, q.0), index(&self.lines.1, q.1));
            while cell != goal {
                // The upright and the level line ahead, and which of them comes first.
                let ahead = (cell.0 + (d.0 > 0) as usize, cell.1 + (d.1 > 0) as usize);
                let to = (self.lines.0[ahead.0] - p.0, self.lines.1[ahead.1] - p.1);
                let sooner = (to.0 as i128 * d.1 as i128).abs() <= (to.1 as i128 * d.0 as i128).abs();
                let upright = cell.1 == goal.1 || (cell.0 != goal.0 && sooner);
                let there = if upright {
                    let at = (p.1 as f64 + d.1 as f64 * (to.0 as f64 / d.0 as f64)) / HALVES;
                    self.crossings.push(Crossing { side: self.lattice.upright(ahead.0, cell.1), at, begins: d.0 > 0 });
                    (self.lines.0[ahead.0] as f64 / HALVES, at)
                } else {
                    let at = (p.0 as f64 + d.0 as f64 * (to.1 as f64 / d.1 as f64)) / HALVES;
                    self.crossings.push(Crossing { side: self.lattice.level(ahead.1, cell.0), at, begins: d.1 < 0 });
                    (at, self.lines.1[ahead.1] as f64 / HALVES)
                };
                self.draw(here, there);
                here = there;
                match (upright, d.0 > 0, d.1 > 0) {
                    (true, true, _) => cell.0 += 1,
                    (true, false, _) => cell.0 -= 1,
                    (false, _, true) => cell.1 += 1,
                    (false, _, false) => cell.1 -= 1,
                }
                let crossing = self.crossings.len() as u32 - 1;
                self.visit().leave = crossing;
                self.enter(cell, crossing);
            }
            let there = ring[(i + 1) % ring.len()];
            self.draw(here, there);
            here = there;
        }
        self.close(opening);
    }

    fn visit(&mut self) -> &mut Visit {
        self.visits.last_mut().expect("a ring starts with a visit")
    }

    fn enter(&mut self, (column, row): (usize, usize), enter: u32) {
        self.visits.push(Visit { cell: row * self.lattice.columns + column, enter, leave: NONE, sweep: 0.0, length: 0.0 });
    }

    fn draw(&mut self, from: Point, to: Point) {
        let c = self.lattice.centre(self.visit().cell);
        let visit = self.visit();
        visit.sweep += (from.0 - c.0) * (to.1 - c.1) - (from.1 - c.1) * (to.0 - c.0);
        visit.length += (to.0 - from.0).hypot_(to.1 - from.1);
        self.rims.push(Rim { from, to, visit: self.visits.len() as u32 - 1 });
    }

    /// A ring ends in the cell in which it began: its last visit continues in its
    /// first.
    fn close(&mut self, opening: usize) {
        if self.visits.len() > opening + 1 {
            let end = self.visits.pop().expect("there are two");
            let start = &mut self.visits[opening];
            start.enter = end.enter;
            start.sweep += end.sweep;
            start.length += end.length;
            let last = self.visits.len() as u32;
            self.rims.iter_mut().rev().take_while(|r| r.visit == last).for_each(|r| r.visit = opening as u32);
        }
    }

    /// Follows every line and notes where it runs inside. Returns the gates in the
    /// order of their sides, and the gate that each crossing ends.
    fn gates(&self) -> (Vec<Gate>, Vec<u32>) {
        let mut order: Vec<u32> = (0..self.crossings.len() as u32).collect();
        order.sort_by(|a, b| {
            let (a, b) = (&self.crossings[*a as usize], &self.crossings[*b as usize]);
            a.side.cmp(&b.side).then(a.at.total_cmp(&b.at))
        });
        let mut order = order.into_iter().peekable();
        let mut gates: Vec<Gate> = Vec::new();
        let mut gate_of = vec![NONE; self.crossings.len()];
        let mm = |line: i64| line as f64 / HALVES;
        // How many polygons lie over the current point of the line.
        let mut depth = 0;
        for side in 0..self.lattice.sides() {
            let (lines, step) = match side.checked_sub(self.lattice.level(0, 0)) {
                None => (&self.lines.1, side % self.lattice.rows),
                Some(side) => (&self.lines.0, side % self.lattice.columns),
            };
            if step == 0 {
                depth = 0;
            }
            let (mut from, mut low) = (mm(lines[step]), NONE);
            while let Some(c) = order.next_if(|c| self.crossings[*c as usize].side == side) {
                let Crossing { at, begins, .. } = self.crossings[c as usize];
                depth += if begins { 1 } else { -1 };
                if begins && depth == 1 {
                    (from, low) = (at, c);
                    gate_of[c as usize] = gates.len() as u32;
                } else if !begins && depth == 0 {
                    gate_of[c as usize] = gates.len() as u32;
                    gates.push(Gate { side, from, to: at.max(from), low, high: c });
                }
            }
            if depth > 0 {
                gates.push(Gate { side, from, to: mm(lines[step + 1]).max(from), low, high: NONE });
            }
        }
        (gates, gate_of)
    }

    /// The half of the gate at crossing `c` that faces `cell`; see [`Walk::join`].
    fn half_of(&self, c: u32, cell: usize, gate_of: &[u32]) -> Option<usize> {
        let gate = *gate_of.get(c as usize)?;
        let far = self.lattice.beyond(self.crossings[c as usize].side) == cell;
        (gate != NONE).then_some(2 * gate as usize + far as usize)
    }

    /// Finds out which gates of a cell open into the same piece. Every gate has
    /// two halves: `2 g` faces the cell on the left or below, `2 g + 1` the other.
    fn join(&self, gates: &[Gate], first: &[u32], gate_of: &[u32]) -> Groups {
        let mut groups = Groups::new(2 * gates.len());
        let on = |side: usize| first[side] as usize..first[side + 1] as usize;
        let starts = |side: usize| on(side).next().filter(|g| gates[*g].low == NONE);
        let ends = |side: usize| on(side).last().filter(|g| gates[*g].high == NONE);
        let l = self.lattice;
        for line in 1..l.columns {
            for row in 1..l.rows {
                // Where a corner of the grid lies in the area, four gates meet.
                let (up, down) = (starts(l.upright(line, row)), ends(l.upright(line, row - 1)));
                let (right, left) = (starts(l.level(row, line)), ends(l.level(row, line - 1)));
                if let (Some(up), Some(down), Some(right), Some(left)) = (up, down, right, left) {
                    groups.join(2 * up + 1, 2 * right + 1);
                    groups.join(2 * up, 2 * left + 1);
                    groups.join(2 * down, 2 * left);
                    groups.join(2 * down + 1, 2 * right);
                }
            }
        }
        for v in &self.visits {
            if let (Some(a), Some(b)) = (self.half_of(v.enter, v.cell, gate_of), self.half_of(v.leave, v.cell, gate_of)) {
                groups.join(a, b);
            }
        }
        groups
    }

    fn assemble(self) -> Sheet {
        let l = self.lattice;
        let (gates, gate_of) = self.gates();
        let first_joint = starts(gates.iter().map(|g| g.side), l.sides());
        let mut groups = self.join(&gates, &first_joint, &gate_of);
        let mut islands: Vec<usize> =
            (0..self.visits.len()).filter(|v| self.visits[*v].enter == NONE && self.visits[*v].sweep > 0.0).collect();
        islands.sort_by_key(|v| self.visits[*v].cell);
        let mut islands = islands.into_iter().peekable();
        let (mut pieces, mut first) = (Vec::new(), Vec::with_capacity(l.cells() + 1));
        let mut owner = vec![NONE; self.visits.len()];
        let mut opens_into = vec![NONE; 2 * gates.len()];
        for cell in 0..l.cells() {
            first.push(pieces.len() as u32);
            let (column, row) = (cell % l.columns, cell / l.columns);
            let around =
                [(l.upright(column, row), 1), (l.upright(column + 1, row), 0), (l.level(row, column), 1), (l.level(row + 1, column), 0)];
            for (side, half) in around {
                for g in first_joint[side] as usize..first_joint[side + 1] as usize {
                    let root = groups.root(2 * g + half);
                    if opens_into[root] == NONE {
                        opens_into[root] = pieces.len() as u32;
                        pieces.push(Piece { cell, area: 0.0, rim: 0.0 });
                    }
                    opens_into[2 * g + half] = opens_into[root];
                    // The triangle between the gate and the centre of the cell.
                    pieces[opens_into[root] as usize].area += (gates[g].to - gates[g].from) * l.cell / 4.0;
                }
            }
            while let Some(v) = islands.next_if(|v| self.visits[*v].cell == cell) {
                owner[v] = pieces.len() as u32;
                pieces.push(Piece { cell, area: 0.0, rim: 0.0 });
            }
        }
        first.push(pieces.len() as u32);
        for (v, visit) in self.visits.iter().enumerate() {
            let half = self.half_of(visit.enter, visit.cell, &gate_of).or(self.half_of(visit.leave, visit.cell, &gate_of));
            if let Some(half) = half {
                owner[v] = opens_into[half];
            }
            if let Some(p) = pieces.get_mut(owner[v] as usize) {
                p.area += visit.sweep / 2.0;
                p.rim += visit.length;
            }
        }
        let joint = |(g, gate): (usize, &Gate)| Joint {
            from: opens_into[2 * g] as usize,
            to: opens_into[2 * g + 1] as usize,
            upward: gate.side >= l.level(0, 0),
            open: gate.to - gate.from,
            middle: (gate.from + gate.to) / 2.0,
        };
        let joints = gates.iter().enumerate().map(joint).collect();
        let mut rims = self.rims;
        let cell_of = |r: &Rim| self.visits[r.visit as usize].cell;
        rims.sort_by_key(cell_of);
        let first_rim = starts(rims.iter().map(cell_of), l.cells());
        let mut sheet = Sheet { lattice: l.clone(), pieces, first, joints, first_joint, rims, first_rim, owner };
        sheet.cut_out(&self.visits);
        sheet
    }
}

/// Where each of `count` groups starts in a list that is ordered by group, and
/// where the last one ends.
fn starts(groups: impl Iterator<Item = usize>, count: usize) -> Vec<u32> {
    let mut first = vec![0; count + 1];
    groups.for_each(|g| first[g + 1] += 1);
    (0..count).for_each(|g| first[g + 1] += first[g]);
    first
}

/// Sets that grow together. The smallest member stands for each.
pub struct Groups(Vec<u32>);

impl Groups {
    pub fn new(members: usize) -> Groups {
        Groups((0..members as u32).collect())
    }

    pub fn root(&mut self, mut a: usize) -> usize {
        while self.0[a] as usize != a {
            self.0[a] = self.0[self.0[a] as usize];
            a = self.0[a] as usize;
        }
        a
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b) as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::Network;
    use nihilo_geom::{Shape, TOLERANCE_MM, area, contains, subtract, union};
    use std::f64::consts::{FRAC_PI_2, PI};

    fn board(width: f64, height: f64) -> Rect {
        Rect { min: (0.0, 0.0), max: (width, height) }
    }

    fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Polygon {
        vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into()
    }

    fn polygons(shapes: &[Shape]) -> Vec<Polygon> {
        let each: Vec<Polygon> = shapes.iter().map(|s| s.polygon(TOLERANCE_MM).into()).collect();
        union(&each, &[])
    }

    /// Numbers between 0 and 1, always the same.
    fn numbers(mut seed: u64) -> impl FnMut() -> f64 {
        move || {
            seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            ((z ^ (z >> 27)) >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    #[test]
    fn a_full_cell_is_one_piece() {
        let s = Sheet::cut(&[rectangle(0.0, 0.0, 2.0, 1.0)], &Lattice::over(board(2.0, 1.0), 0.5));
        assert_eq!((s.lattice.columns, s.lattice.rows, s.pieces.len(), s.joints.len()), (4, 2, 8, 3 * 2 + 4));
        assert!(s.pieces.iter().all(|p| (p.area - 0.25).abs() < 1e-5), "{:?}", s.pieces);
        assert!(s.joints.iter().all(|j| (j.open - 0.5).abs() < 1e-5));
        assert!((s.pieces.iter().map(|p| p.rim).sum::<f64>() - 6.0).abs() < 1e-9);
        assert_eq!(s.piece_at((0.6, 0.6)), Some(5));
        assert_eq!(s.piece_at((2.1, 0.6)), None);
    }

    /// Two strips in one cell are two pieces, and a slit parts a cell.
    #[test]
    fn gaps_finer_than_a_cell_stay_open() {
        let strips = [rectangle(0.0, 0.1, 4.0, 0.2), rectangle(0.0, 0.4, 4.0, 0.2)];
        let s = Sheet::cut(&strips, &Lattice::over(board(4.0, 1.0), 1.0));
        assert_eq!((s.pieces.len(), s.joints.len()), (8, 6));
        assert!(s.pieces.iter().all(|p| (p.area - 0.2).abs() < 1e-5), "{:?}", s.pieces);
        assert!(s.joints.iter().all(|j| (j.open - 0.2).abs() < 1e-5));
        let (low, high) = (s.piece_at((1.5, 0.2)), s.piece_at((1.5, 0.5)));
        assert!(low.is_some() && high.is_some() && low != high);
        assert_eq!(s.piece_at((1.5, 0.35)), None);
    }

    /// Rings that lie within a cell: a disc, a disc with a hole, and a hole in a
    /// hole's shadow.
    #[test]
    fn small_rings() {
        let ring = |x: f64, y: f64, d: f64| Shape::disc((x, y), d);
        let area_of = |a: &[Shape], b: &[Shape]| subtract(&polygons(a), &polygons(b));
        let washer = area_of(&[ring(0.5, 0.5, 0.6)], &[ring(0.5, 0.5, 0.3)]);
        let s = Sheet::cut(&washer, &Lattice::over(board(1.0, 1.0), 1.0));
        assert_eq!(s.pieces.len(), 1);
        assert!((s.pieces[0].area - PI * (0.09 - 0.0225)).abs() < 1e-3);
        assert!((s.pieces[0].rim - PI * 0.9).abs() < 0.01);
        assert_eq!((s.piece_at((0.5, 0.5)), s.piece_at((0.3, 0.5))), (None, Some(0)));
        let sieve = subtract(&[rectangle(0.0, 0.0, 3.0, 3.0)], &polygons(&[ring(1.3, 1.5, 0.2), ring(1.7, 1.5, 0.2)]));
        let s = Sheet::cut(&sieve, &Lattice::over(board(3.0, 3.0), 1.0));
        assert!((s.pieces[4].area - 1.0 + 2.0 * PI * 0.01).abs() < 1e-3, "{:?}", s.pieces);
        assert_eq!((s.piece_at((1.5, 1.5)), s.piece_at((1.7, 1.5)), s.piece_at((1.9, 1.5))), (Some(4), None, Some(4)));
    }

    /// Areas add up, joints are as long as the lines run inside, and every point
    /// finds the piece of its cell that it is connected with.
    #[test]
    fn random_areas() {
        let mut next = numbers(7);
        let mut within = |low: f64, high: f64| low + next() * (high - low);
        for round in 0..40 {
            let shapes: Vec<Shape> = (0..30)
                .map(|i| {
                    let (a, b) = ((within(1.0, 11.0), within(1.0, 9.0)), (within(1.0, 11.0), within(1.0, 9.0)));
                    match i % 3 {
                        0 => Shape::stroke(a, b, within(0.05, 0.5)),
                        1 => Shape::disc(a, within(0.2, 1.8)),
                        _ => Shape::rect(a, (within(0.1, 2.0), within(0.1, 2.0)), within(0.0, 360.0), 0.1),
                    }
                })
                .collect();
            let holes: Vec<Shape> = (0..25).map(|_| Shape::disc((within(1.0, 11.0), within(1.0, 9.0)), within(0.1, 0.9))).collect();
            let copper = subtract(&polygons(&shapes), &polygons(&holes));
            let lattice = Lattice::over(board(12.0, 10.0), [0.25, 0.5, 1.0, 0.37][round % 4]);
            let s = Sheet::cut(&copper, &lattice);
            let total: f64 = s.pieces.iter().map(|p| p.area).sum();
            assert!((total - area(&copper)).abs() < 2e-3, "{total} {}", area(&copper));
            assert!(s.pieces.iter().all(|p| p.area > -1e-6), "{round}");
            for _ in 0..200 {
                let p = (within(0.0, 12.0), within(0.0, 10.0));
                let found = s.piece_at(p);
                assert_eq!(found.is_some(), contains(&copper, p), "{round} {p:?}");
                assert!(found.is_none_or(|i| Some(s.pieces[i].cell) == lattice.cell_at(p)));
            }
            check_connections(&copper, &s);
        }
    }

    /// Pieces that hang together through joints are exactly the polygons.
    fn check_connections(copper: &[Polygon], s: &Sheet) {
        let mut groups = Groups::new(s.pieces.len());
        s.joints.iter().for_each(|j| groups.join(j.from, j.to));
        let mut sizes = std::collections::BTreeMap::new();
        for (i, p) in s.pieces.iter().enumerate() {
            *sizes.entry(groups.root(i)).or_insert(0.0) += p.area;
        }
        let mut found: Vec<f64> = sizes.into_values().filter(|a| *a > 1e-5).collect();
        let mut exact: Vec<f64> = copper.iter().map(|p| area(std::slice::from_ref(p))).filter(|a| *a > 1e-5).collect();
        found.sort_by(f64::total_cmp);
        exact.sort_by(f64::total_cmp);
        assert_eq!(found.len(), exact.len());
        assert!(found.iter().zip(&exact).all(|(a, b)| (a - b).abs() < 1e-3), "{found:?} {exact:?}");
    }

    /// Resistance of a sheet between two of its ends, in squares.
    fn squares(copper: &[Polygon], lattice: &Lattice, from: impl Fn(Point) -> bool, to: impl Fn(Point) -> bool) -> f64 {
        let s = Sheet::cut(copper, lattice);
        let mut net = Network::new(s.pieces.len());
        s.joints.iter().for_each(|j| net.link(j.from, j.to, j.open / lattice.cell));
        for (i, p) in s.pieces.iter().enumerate() {
            let c = lattice.centre(p.cell);
            if from(c) {
                net.hold(i, 1e6, 1.0);
            } else if to(c) {
                net.hold(i, 1e6, 0.0);
            }
        }
        let mut u = vec![0.0; s.pieces.len()];
        net.solve(&mut u, 1e-10);
        let current = |i: usize| if from(lattice.centre(s.pieces[i].cell)) { 1e6 * (1.0 - u[i]) } else { 0.0 };
        1.0 / (0..u.len()).map(current).sum::<f64>()
    }

    /// A straight strip conducts exactly as its length and width say, at any angle
    /// and from much narrower than a cell to much wider.
    #[test]
    fn strips_at_any_angle() {
        for degrees in [0.0, 7.0, 30.0, 45.0, 72.0f64] {
            for width in [0.11, 0.5, 2.3] {
                let (s, c) = degrees.to_radians().sin_cos_();
                let along = |p: Point| (p.0 - 15.0) * c + (p.1 - 15.0) * s;
                let strip = Shape::rect((15.0, 15.0), (28.0, width), degrees, 0.0).polygon(0.0).into();
                let lattice = Lattice::over(board(30.0, 30.0), 0.5);
                // The potential falls evenly, so it can be read off at two marks.
                let sheet = Sheet::cut(&[strip], &lattice);
                let mut net = Network::new(sheet.pieces.len());
                sheet.joints.iter().for_each(|j| net.link(j.from, j.to, j.open / lattice.cell));
                let place = |i: usize| along(lattice.centre(sheet.pieces[i].cell));
                let ends = |i: usize| place(i).abs() > 12.0;
                (0..sheet.pieces.len()).filter(|i| ends(*i)).for_each(|i| net.hold(i, 1e6, place(i)));
                let mut u = vec![0.0; sheet.pieces.len()];
                net.solve(&mut u, 1e-9);
                let worst = (0..u.len()).map(|i| (u[i] - place(i)).abs()).fold(0.0, f64::max);
                assert!(worst < 1e-3, "{degrees} {width}: {worst}");
            }
        }
    }

    /// A quarter of a ring from one straight end to the other: angle over
    /// logarithm of the radii.
    #[test]
    fn a_ring() {
        let quarter = |cell: f64| {
            let disc = |r: f64| polygons(&[Shape::disc((0.0, 0.0), 2.0 * r)]);
            let ring = nihilo_geom::intersect(&subtract(&disc(9.0), &disc(5.0)), &[rectangle(0.0, 0.0, 10.0, 10.0)]);
            let r = squares(&ring, &Lattice::over(board(10.0, 10.0), cell), |c| c.1 < cell, |c| c.0 < cell);
            // The held rows of cells end half a cell inside.
            r / (FRAC_PI_2 / (9.0f64 / 5.0).ln_()) - 1.0
        };
        let (coarse, fine) = (quarter(0.5), quarter(0.25));
        println!("{coarse:.4} {fine:.4}");
        assert!(fine.abs() < 0.6 * coarse.abs());
    }
}
