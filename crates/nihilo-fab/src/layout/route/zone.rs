//! Places from which copper keeps other nets away.

use super::raster::Raster;
use super::scene::Scene;
use super::search::Path;

/// Nodes and cells that are too close to some copper: for thin tracks, for wide
/// ones, and for vias.
#[derive(Clone, Default)]
pub struct Zone {
    nodes: [Vec<u32>; 2],
    cells: [Vec<u32>; 2],
    vias: Vec<u32>,
}

impl Zone {
    pub fn put(&self, r: &mut Raster) {
        self.count(r, |busy| *busy += 1);
    }

    pub fn take(&self, r: &mut Raster) {
        self.count(r, |busy| *busy -= 1);
    }

    fn count(&self, r: &mut Raster, change: impl Fn(&mut u16)) {
        for class in 0..2 {
            self.nodes[class].iter().for_each(|k| change(&mut r.tracks[class][*k as usize].busy));
            self.cells[class].iter().for_each(|k| change(&mut r.tracks[class][*k as usize].cell_busy));
        }
        self.vias.iter().for_each(|k| change(&mut r.vias[*k as usize].busy));
    }
}

/// The zones around one node and around the middle of one cell, once and for all.
pub struct Stamps {
    /// By what lies there (thin, wide, via) and what comes (thin, wide, via).
    discs: [[Disc; 3]; 3],
    /// The last round in which a node or cell was listed.
    seen: [Vec<u32>; 5],
    round: u32,
}

/// Rows of a disc: `(dy, from dx, to dx)`.
type Rows = Vec<(isize, isize, isize)>;

struct Disc {
    /// Nodes and cells around a node.
    node: [Rows; 2],
    /// Nodes and cells around the middle of a cell.
    cell: [Rows; 2],
}

impl Disc {
    /// `radius` in steps of the raster.
    fn new(radius: f64) -> Disc {
        // `offset` is how far targets lie beyond the raster of their sources.
        let rows = |offset: f64| -> Rows {
            let reach = radius.ceil() as isize + 1;
            let hit = |dx: isize, dy: isize| (dx as f64 + offset).hypot(dy as f64 + offset) < radius - 1e-5;
            let row = |dy: isize| {
                let first = (-reach..=reach).find(|dx| hit(*dx, dy))?;
                let last = (-reach..=reach).rev().find(|dx| hit(*dx, dy))?;
                Some((dy, first, last))
            };
            (-reach..=reach).filter_map(row).collect()
        };
        Disc { node: [rows(0.0), rows(0.5)], cell: [rows(-0.5), rows(0.0)] }
    }
}

const VIA: usize = 2;

impl Stamps {
    pub fn new(s: &Scene, r: &Raster) -> Stamps {
        let clearance = s.board.rules.clearance_mm;
        let disc = |there: usize, comes: usize| {
            let apart = r.half[there] + clearance + r.half[comes];
            Disc::new(if there == VIA && comes == VIA { apart.max(r.via_apart) } else { apart } / r.pitch)
        };
        let n = r.side();
        Stamps {
            discs: std::array::from_fn(|there| std::array::from_fn(|comes| disc(there, comes))),
            seen: [2, 2, 2, 2, 1].map(|sides| vec![0; sides * n]),
            round: 0,
        }
    }

    pub fn zone<'a>(&mut self, r: &Raster, paths: impl Iterator<Item = &'a Path>) -> Zone {
        self.round += 1;
        let mut z = Zone::default();
        for p in paths {
            for (step, wide) in p.nodes.windows(2).zip(&p.wide) {
                let (a, b) = (step[0] as usize, step[1] as usize);
                let what = if a % r.side() == b % r.side() { VIA } else { usize::from(*wide) };
                self.stamp(r, &mut z, a, what, false);
                self.stamp(r, &mut z, b, what, false);
                if let Some(cell) = crossed(a, b, r.nx) {
                    self.stamp(r, &mut z, cell, what, true);
                }
            }
        }
        z
    }

    /// Lists what is too close to a node or to the middle of a cell.
    fn stamp(&mut self, r: &Raster, z: &mut Zone, at: usize, what: usize, middle: bool) {
        let (side, nx, ny) = (r.side(), r.nx as isize, r.ny as isize);
        let (layer, k) = (at / side, at % side);
        let (x, y) = ((k % r.nx) as isize, (k / r.nx) as isize);
        for comes in 0..3 {
            let disc = &self.discs[what][comes];
            let rows = if middle { &disc.cell } else { &disc.node };
            for (kind, rows) in rows.iter().enumerate().filter(|(kind, _)| comes != VIA || *kind == 0) {
                let (seen, list, offset) = match (comes, kind) {
                    (VIA, _) => (&mut self.seen[4], &mut z.vias, 0),
                    (_, 0) => (&mut self.seen[2 * comes], &mut z.nodes[comes], layer * side),
                    _ => (&mut self.seen[2 * comes + 1], &mut z.cells[comes], layer * side),
                };
                for (dy, from, to) in rows.iter().filter(|(dy, ..)| (0..ny).contains(&(y + dy))) {
                    for column in (x + from).max(0)..=(x + to).min(nx - 1) {
                        let i = offset + ((y + dy) * nx + column) as usize;
                        if seen[i] != self.round {
                            seen[i] = self.round;
                            list.push(i as u32);
                        }
                    }
                }
            }
        }
    }
}

/// The cell that a diagonal step crosses.
pub fn crossed(a: usize, b: usize, nx: usize) -> Option<usize> {
    let nx = nx as isize;
    match b as isize - a as isize {
        s if s == nx + 1 => Some(a),
        s if s == nx - 1 => Some(a - 1),
        s if s == -nx - 1 => Some(b),
        s if s == 1 - nx => Some(b - 1),
        _ => None,
    }
}
