//! How many pins want tracks and vias in the same place, those of both sides together.

use super::model::{Manner, Model, Pose};

/// Side of a cell.
const CELL_MM: f64 = 1.5;
/// So many pins on a square millimetre cost nothing. A chip with a pin every half millimetre has
/// about twice as many along its edge.
const FREE: f64 = 0.3;
/// Of a cell with one pin on a square millimetre more than that. Tried on a motor controller with
/// 119 parts on both sides of 38 mm x 38 mm, one attempt each with four seeds: 22 to 37
/// connections were missing without this, 17 to 41 with 10 and 4 to 13 with 60; 200 was no better.
const PRICE: f64 = 60.0;
/// Weights are whole numbers, so that taking away leaves nothing behind.
const ONE: f64 = 4096.0;

pub struct Crowd {
    /// Otherwise it costs nothing.
    counts: bool,
    columns: usize,
    rows: usize,
    /// For every cell, in parts of a pin.
    pins: Vec<i64>,
    /// What a step adds.
    changes: Vec<i64>,
    /// Cells that it changes, some of them more than once.
    changed: Vec<usize>,
}

impl Crowd {
    pub fn new(m: &Model) -> Crowd {
        let count = |mm: f64| (mm / CELL_MM).ceil().max(1.0) as usize;
        let (columns, rows) = (count(m.board.width), count(m.board.height));
        let cells = columns * rows;
        Crowd { counts: m.manner != Manner::Usual, columns, rows, pins: vec![0; cells], changes: vec![0; cells], changed: Vec::new() }
    }

    /// Counts the pins of an item that comes to a place, or goes from there with a `sign` of -1.
    pub fn take(&mut self, m: &Model, i: usize, sign: i64, p: Pose) {
        if !self.counts {
            return;
        }
        for at in &m.items[i].stances[p.turn].wants {
            let (row, column) = (shares(at.1 + p.y), shares(at.0 + p.x));
            for (y, v) in row.iter().filter(|r| (0..self.rows as i64).contains(&r.0)) {
                for (x, u) in column.iter().filter(|c| (0..self.columns as i64).contains(&c.0)) {
                    let cell = *y as usize * self.columns + *x as usize;
                    self.changes[cell] += sign * (ONE * u * v).round() as i64;
                    self.changed.push(cell);
                }
            }
        }
    }

    pub fn cost(&self) -> f64 {
        self.pins.iter().map(|p| price(*p)).sum()
    }

    /// What the changes cost.
    pub fn more(&mut self) -> f64 {
        self.changed.sort_unstable();
        self.changed.dedup();
        self.changed.iter().map(|c| price(self.pins[*c] + self.changes[*c]) - price(self.pins[*c])).sum()
    }

    /// Ends a step, which stays or not.
    pub fn finish(&mut self, stays: bool) {
        for c in self.changed.drain(..) {
            if stays {
                self.pins[c] += self.changes[c];
            }
            self.changes[c] = 0;
        }
    }
}

fn price(pins: i64) -> f64 {
    let over = (pins as f64 / (ONE * CELL_MM * CELL_MM) - FREE).max(0.0);
    PRICE * over * over
}

/// The three cells around a place and what each gets of it, without a jump where the place moves
/// from one to the next: a quadratic spline.
fn shares(at: f64) -> [(i64, f64); 3] {
    let v = at / CELL_MM - 0.5;
    let k = v.round();
    let f = v - k;
    [(k as i64 - 1, 0.5 * (0.5 - f) * (0.5 - f)), (k as i64, 0.75 - f * f), (k as i64 + 1, 0.5 * (0.5 + f) * (0.5 + f))]
}
