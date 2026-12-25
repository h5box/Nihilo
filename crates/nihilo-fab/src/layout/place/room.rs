//! What things take up, in a form the search can ask millions of times:
//! rectangles with sides parallel to the board's.

use nihilo_geom::{Point, place::Claim};
use nihilo_ir::{Placement, RectMm};

/// Everything closer than `round` to a rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Block {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub round: f64,
}

impl Block {
    pub fn new((x0, y0): Point, (x1, y1): Point, round: f64) -> Block {
        Block { x0, y0, x1, y1, round }
    }

    pub fn shifted(&self, x: f64, y: f64) -> Block {
        Block { x0: self.x0 + x, y0: self.y0 + y, x1: self.x1 + x, y1: self.y1 + y, round: self.round }
    }

    /// The rectangle around it, with sharp corners.
    pub fn hull(&self) -> Block {
        let r = self.round;
        Block { x0: self.x0 - r, y0: self.y0 - r, x1: self.x1 + r, y1: self.y1 + r, round: 0.0 }
    }

    pub fn around(a: Block, b: Block) -> Block {
        let (a, b) = (a.hull(), b.hull());
        Block { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1), round: 0.0 }
    }

    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    /// In square millimetres.
    pub fn surface(&self) -> f64 {
        let r = self.round;
        (self.width() + 2.0 * r) * (self.height() + 2.0 * r) - (4.0 - std::f64::consts::PI) * r * r
    }

    /// The gap between two blocks. Below zero: by how much one has to be shifted
    /// until they only touch.
    pub fn gap(&self, o: &Block) -> f64 {
        let dx = (self.x0 - o.x1).max(o.x0 - self.x1);
        let dy = (self.y0 - o.y1).max(o.y0 - self.y1);
        let between = if dx > 0.0 && dy > 0.0 { (dx * dx + dy * dy).sqrt() } else { dx.max(dy) };
        between - self.round - o.round
    }

    /// Like `gap` for sharp corners, but along the axes only: never more.
    pub fn apart(&self, o: &Block) -> f64 {
        (self.x0 - o.x1).max(o.x0 - self.x1).max(self.y0 - o.y1).max(o.y0 - self.y1)
    }

    pub fn gap_to(&self, p: Point) -> f64 {
        self.gap(&Block::new(p, p, 0.0))
    }
}

/// How thick the slices are that stand for something at an odd angle.
pub const SLICE_MM: f64 = 0.2;
/// The same for a chip that the search turns by 45 degrees. With thin slices it takes four
/// times as long, and around such a chip more room than half of this is wanted anyway.
pub const COARSE_MM: f64 = 0.5;

/// A claim of a part on the board. It is exact at multiples of 90 degrees, and
/// slices that cover it at other angles.
pub fn blocks(at: &Placement, c: &Claim) -> Vec<Block> {
    sliced(at, c, SLICE_MM)
}

pub fn sliced(at: &Placement, c: &Claim, slice_mm: f64) -> Vec<Block> {
    let r = c.corner_mm.min(c.area.width() / 2.0).min(c.area.height() / 2.0);
    let core = RectMm { x0: c.area.x0 + r, y0: c.area.y0 + r, x1: c.area.x1 - r, y1: c.area.y1 - r };
    let corners = [(core.x0, core.y0), (core.x1, core.y0), (core.x1, core.y1), (core.x0, core.y1)].map(|p| at.apply(p));
    let min = corners.iter().fold((f64::INFINITY, f64::INFINITY), |m, p| (m.0.min(p.0), m.1.min(p.1)));
    let max = corners.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |m, p| (m.0.max(p.0), m.1.max(p.1)));
    if at.rot_deg.rem_euclid(90.0) == 0.0 {
        return vec![Block::new(min, max, r)];
    }
    let count = ((max.1 - min.1) / slice_mm).ceil().clamp(1.0, 200.0);
    let step = (max.1 - min.1) / count;
    let slice = |k: usize| {
        let (low, high) = (min.1 + k as f64 * step, min.1 + (k + 1) as f64 * step);
        // The corners in this slice and where its borders cut the sides.
        let cuts = (0..4).flat_map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            [low, high].map(|y| {
                let t = if a.1 == b.1 { 0.0 } else { ((y - a.1) / (b.1 - a.1)).clamp(0.0, 1.0) };
                (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
            })
        });
        let xs = cuts.filter(|p| p.1 >= low - 1e-9 && p.1 <= high + 1e-9).map(|p| p.0);
        let (x0, x1) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
        Block::new((x0, low), (x1, high), r)
    };
    (0..count as usize).map(slice).filter(|b| b.x0 <= b.x1).collect()
}
