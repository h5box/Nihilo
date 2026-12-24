//! Standoffs, posts and the screws through them.

use super::{Case, Screws, post};
use crate::device::{self, Block, Item, spot, tenth};
use crate::print::{self, COARSE_MM, NARROWING_MM, WALL_MM};
use nihilo_geom::exact::{self, Area, circle};
use nihilo_ir::BoardHole;

/// Largest diameter and height of a flat round head. M3 is ISO 7380-1; smaller
/// ones are not in the standard, but shops have them, and the largest they give
/// are these (fastenright.com, accu-components.com, westfieldfasteners.co.uk).
fn head(thread: f64) -> (f64, f64) {
    match thread {
        2.0 => (3.5, 1.3),
        2.5 => (4.7, 1.5),
        3.0 => (5.7, 1.65),
        _ => (1.9 * thread, 0.65 * thread),
    }
}

/// The hole that a head sits in, up from the outer face of the floor, and the wall
/// around it, which stands on the floor like a ring.
#[derive(Clone, Copy, Debug)]
pub(super) struct Well {
    /// What the head bears on.
    pub seat: f64,
    /// Of the wall: its outer radius, and where it ends.
    pub radius: f64,
    pub top: f64,
}

impl Well {
    /// With the head of the screw flush, if the floor lies at `floor`.
    pub fn flush(thread: f64, floor: f64) -> Well {
        let (wide, deep) = head(thread);
        let seat = floor + deep;
        Well { seat, radius: wide / 2.0 + HEAD_AIR_MM + WALL_MM, top: seat + COARSE_MM + WALL_MM }
    }

    fn deeper(self, by: f64) -> Well {
        Well { seat: self.seat + by, top: self.top + by, ..self }
    }
}

/// From one screw to the next: the holes for the heads need a wall between them.
pub(super) fn apart(h: &BoardHole) -> f64 {
    head(h.thread_mm).0 + 2.0 * HEAD_AIR_MM + WALL_MM
}

/// Around the head.
const HEAD_AIR_MM: f64 = 0.25;
const LENGTHS_MM: [f64; 12] = [4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0];
/// Pilot hole for a metric screw that cuts its own thread, as a share of the
/// thread.
const PILOT: f64 = 0.84;
/// Depth of the wider mouth of the pilot hole. Without it the first turn raises a
/// burr that keeps the post off the board.
const MOUTH_MM: f64 = 0.4;
/// Between the tip of the screw and the end of its hole.
const TIP_MM: f64 = 0.2;
/// Diameters of thread in the plastic: what is wanted, and what will do for a lid
/// that is pulled by hand.
const GRIP: (f64, f64) = (2.0, 1.0);
/// A head sits deeper in steps of this.
const DEEPER_MM: f64 = 0.5;

impl Case<'_> {
    pub(super) fn screws(&mut self) -> Option<Screws> {
        let holes = self.d.board.holes.clone();
        let thread_mm = holes[0].thread_mm;
        let (well, length_mm) = self.choose(thread_mm)?;
        self.well = well;
        let wide = head(thread_mm).0 / 2.0 + HEAD_AIR_MM;

        let posts = |below: bool| holes.iter().flat_map(|h| self.joins(h, below).into_iter().chain([post(h)])).collect::<Vec<Area>>();
        let (standoffs, posts) = (posts(true), posts(false));
        self.lid.add(0.0, self.lid.inside, &posts);
        self.base.add(0.0, self.base.inside, &standoffs);
        let walls: Vec<Area> = holes.iter().map(|h| circle(spot(h), well.radius)).collect();
        self.base.solid.add(self.base.z(self.base.outside), well.top, &walls);

        let discs = |diameter: &dyn Fn(&BoardHole) -> f64| holes.iter().map(|h| circle(spot(h), diameter(h) / 2.0)).collect::<Vec<Area>>();
        let end = (well.seat + length_mm + 1.0).min(self.lid.outside - WALL_MM);
        self.lid.cut(0.0, end, &discs(&|h| PILOT * h.thread_mm));
        self.lid.cut(0.0, MOUTH_MM, &discs(&|h| h.thread_mm + 0.2));
        let (bottom, top) = (self.base.z(self.base.outside), self.base.face);
        self.base.solid.cut(bottom, well.seat, &discs(&|_| 2.0 * wide));
        for h in &holes {
            print::narrow(&mut self.base.solid, spot(h), wide, h.drill_mm / 2.0 + 0.1, (well.seat, top));
        }
        Some(Screws { count: holes.len() as u32, thread_mm, length_mm })
    }

    /// How deep the heads sit, and how long the screws are. A screw that holds well
    /// is worth a deeper hole for its head; if there is none, the one that holds best
    /// will do.
    fn choose(&mut self, thread: f64) -> Option<(Well, f64)> {
        // Between the corners of the narrowing hole only what is above them carries.
        let highest = self.base.face - NARROWING_MM - WALL_MM;
        let flush = self.well;
        if flush.seat > highest + 1e-9 {
            let below = tenth(self.spec.below_mm + flush.seat - highest);
            self.refuse(
                None,
                format!("the head of an M{thread} screw does not go into a floor of {} mm", self.spec.wall_mm),
                format!("write `below {below}mm` in `enclosure`, or a thicker `wall`"),
            );
            return None;
        }
        let steps = ((highest - flush.seat) / DEEPER_MM + 1e-9) as usize;
        let end = self.lid.outside - WALL_MM - TIP_MM;
        let grip = |o: &(Well, f64)| (o.0.seat + o.1 - MOUTH_MM) / thread;
        // The flush one first, and with it nothing has to be asked about the others.
        let wells = || (0..=steps).map(|k| (k, flush.deeper(k as f64 * DEEPER_MM))).filter(|(k, w)| *k == 0 || self.has_room(w));
        let all = || wells().flat_map(|(_, w)| LENGTHS_MM.map(|l| (w, l)));
        let fits = || all().filter(|o| o.0.seat + o.1 <= end + 1e-9);
        let best = || fits().filter(|o| grip(o) >= GRIP.1).reduce(|a, b| if grip(&b) > grip(&a) + 1e-9 { b } else { a });
        let found = fits().find(|o| grip(o) >= GRIP.0).or_else(best);
        if found.is_none() {
            let over = all().filter(|o| grip(o) >= GRIP.1).map(|o| o.0.seat + o.1 - end).reduce(f64::min);
            let help = match over {
                Some(mm) => format!("write `above {}mm` in `enclosure`", tenth(self.spec.above_mm + mm)),
                None => "make the enclosure lower".into(),
            };
            self.refuse(None, format!("no M{thread} screw of a usual length holds the lid without coming out of it"), help);
        }
        found
    }

    /// Whether neither a part nor a plug is where the wall of a well would stand.
    fn has_room(&self, w: &Well) -> bool {
        let walls: Vec<Area> = self.d.board.holes.iter().map(|h| circle(spot(h), w.radius)).collect();
        let parts = self.items.iter().flat_map(|i| i.blocks(super::AIR_MM));
        let plugs = self.items.iter().flat_map(Item::ways).map(|way| {
            let plan = vec![self.patch(way.side, way.along, (way.mouth.min(0.0), f64::INFINITY))];
            Block { plan, low: way.z.0, high: way.z.1 }
        });
        !parts.chain(plugs).any(|b| b.low < w.top && !exact::intersect(&b.plan, &walls).is_empty())
    }

    /// Fills the slits between a post and the walls beside it, unless something
    /// stands there.
    fn joins(&self, h: &BoardHole, below: bool) -> Vec<Area> {
        let rects = device::joins(self.d, self.spec.gap_mm, spot(h), h.keepout_mm / 2.0 - super::AIR_MM);
        // The corners of the case may be rounder than those rectangles.
        let mut out = exact::intersect(&rects, &[self.outline(0.0)]);
        let half = if below { &self.base } else { &self.lid };
        let (low, high) = half.span(0.0, half.inside);
        let mut blocks = self.items.iter().flat_map(|i| i.blocks(super::AIR_MM)).filter(|b| b.low < high && b.high > low);
        if blocks.any(|b| !exact::intersect(&out, &b.plan).is_empty()) {
            out.clear();
        }
        out
    }
}
