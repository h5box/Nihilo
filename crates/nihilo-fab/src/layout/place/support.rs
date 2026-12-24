//! Where the test jig can hold the board: at screw holes, and else on pillars
//! close to the corners, with nothing there on either side.

use super::cost::TOUCH_MM;
use super::model::{Pose, Stance};
use nihilo_geom::{Point, Shape, place};
use nihilo_ir::{Design, PadKind, PartClass, Placement};

/// So many corners have to be held, or the board tilts.
const NEEDED: usize = 3;
/// A pillar and the air around it.
const PILLAR_MM: f64 = 1.5 + 0.5;
/// Radius of a contact, which touches a test point.
const TIP_MM: f64 = 0.76;
/// How far from its corner a pillar may stand, as a share of the board's diagonal.
const NEARBY: f64 = 0.2;
/// The jig looks for places on this raster.
const RASTER_MM: f64 = 0.5;
/// Per millimetre by which something stands where a pillar is needed.
const TILTING: f64 = 6.0;
/// Less than this is rounding.
const ROUNDING_MM: f64 = 1e-6;

/// How far parts reach into the place of each pillar.
pub type Taken = [f64; 4];

/// Places for pillars, as close to the corners as what the source fixes allows.
#[derive(Default)]
pub struct Supports {
    pillars: Vec<Point>,
    /// So many of them are enough.
    needed: usize,
}

impl Supports {
    /// None if screws hold the board, or if it cannot be held anyway.
    pub fn new(d: &Design) -> Supports {
        let fixed: Vec<Placement> = d.real_parts().filter_map(|(part, _)| place::fixed(d, part)).collect();
        let (held, pillars) = corners(d, &fixed);
        let needed = NEEDED.saturating_sub(held);
        if (1..=pillars.len()).contains(&needed) { Supports { pillars, needed } } else { Supports::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.pillars.is_empty()
    }

    pub fn taken_by(&self, s: &Stance, p: &Pose) -> Taken {
        let hull = s.hull.shifted(p.x, p.y);
        let mut out = Taken::default();
        for (pillar, taken) in self.pillars.iter().zip(&mut out) {
            if hull.gap_to(*pillar) < PILLAR_MM {
                let all = s.floor.iter().flatten().chain(&s.body);
                let most = all.map(|b| PILLAR_MM - b.shifted(p.x, p.y).gap_to(*pillar)).fold(0.0, f64::max);
                *taken = if most > ROUNDING_MM { most + TOUCH_MM } else { 0.0 };
            }
        }
        out
    }

    /// Those that are easiest to keep count, the others are not needed.
    pub fn cost(&self, taken: &Taken) -> f64 {
        let mut taken = *taken;
        let used = &mut taken[..self.pillars.len()];
        used.sort_unstable_by(f64::total_cmp);
        TILTING * used[..self.needed].iter().sum::<f64>()
    }

    /// How many corners are left where the jig does not hold the board and should.
    pub fn missing(&self, d: &Design, placements: &[Placement]) -> usize {
        if self.is_empty() { 0 } else { self.needed.saturating_sub(corners(d, placements).1.len()) }
    }
}

/// The number of corners with a screw hole. For each other one the closest place
/// for a pillar, if there is any.
fn corners(d: &Design, placements: &[Placement]) -> (usize, Vec<Point>) {
    let b = &d.board;
    let distance = |p: Point, q: Point| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt();
    let far = NEARBY * distance((0.0, 0.0), (b.width_mm, b.height_mm));
    let has_screw = |corner: &Point| b.holes.iter().any(|h| distance((h.x_mm, h.y_mm), *corner) < far);
    let all = [(0.0, 0.0), (b.width_mm, 0.0), (b.width_mm, b.height_mm), (0.0, b.height_mm)];
    let (held, open): (Vec<Point>, Vec<Point>) = all.into_iter().partition(has_screw);
    let standing: Vec<Shape> = placements.iter().flat_map(|p| standing(d, p)).collect();
    let (inside, slack) = (place::outline(b, PILLAR_MM), ROUNDING_MM);
    let is_free = |p: Point| inside.distance_to(p) < slack && standing.iter().all(|s| s.distance_to(p) > PILLAR_MM + slack);
    let along = |length: f64| (0..=(length / RASTER_MM + slack) as i32).map(|k| f64::from(k) * RASTER_MM);
    let closest = |corner: Point| {
        let raster = along(b.height_mm).flat_map(|y| along(b.width_mm).map(move |x| (x, y)));
        let mut near: Vec<(f64, Point)> = raster.map(|p| (distance(p, corner), p)).filter(|x| x.0 <= far).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().map(|x| x.1).find(|p| is_free(*p))
    };
    (held.len(), open.into_iter().filter_map(closest).collect())
}

/// What a part has on either side of the board: its body, its leads, and the
/// contact that touches a test point.
fn standing(d: &Design, p: &Placement) -> Vec<Shape> {
    let body = place::needs(d, p.part).body.map(|(plan, ..)| place::rect(p, &plan));
    let leads = d.footprint(p.part).pads.iter().filter(|x| x.kind != PadKind::Smd).map(|x| place::pad(p, x));
    let tip = (d.def(p.part).class == PartClass::TestPoint).then(|| Shape::disc((p.x_mm, p.y_mm), 2.0 * TIP_MM));
    leads.chain(body).chain(tip).collect()
}
