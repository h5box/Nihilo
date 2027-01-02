//! Where the test jig can hold the board: at screw holes, and else on pillars
//! close to the corners, with nothing there on either side.

use super::cost::TOUCH_MM;
use super::model::Pose;
use super::room::{Block, blocks};
use nihilo_geom::place::{self, Claim};
use nihilo_geom::{Point, Shape};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// So many corners have to be held, or the board tilts.
const NEEDED: usize = 3;
/// A pillar and the air around it.
const PILLAR_MM: f64 = 1.5 + 0.5;
/// Radius of a contact, which touches a test point.
const TIP_MM: f64 = 0.76;
/// What is seen, pressed or plugged in from above needs an opening in the jig,
/// larger than itself by this on every side.
const VIEW_MM: f64 = 0.8;
/// How far from its corner a pillar may stand, as a share of the board's diagonal.
const NEARBY: f64 = 0.2;
/// The jig looks for places on this raster.
const RASTER_MM: f64 = 0.5;
/// Per millimetre by which something stands where a pillar is needed.
const TILTING: f64 = 6.0;
/// Less than this is rounding.
const ROUNDING_MM: f64 = 1e-6;

/// Where no pillar can stand because of a part, seen from its origin.
#[derive(Clone, Debug, Default)]
pub struct Shade {
    hull: Block,
    blocks: Vec<Block>,
}

impl Shade {
    pub fn of(d: &Design, at: &Placement) -> Shade {
        let needs = place::needs(d, at.part);
        let all = needs.own.iter().chain(&needs.other).copied().chain(standing(d, at.part, at.face));
        let blocks: Vec<Block> = all.flat_map(|c| blocks(at, &c)).collect();
        let hull = blocks.iter().copied().reduce(Block::around).expect("every part has a courtyard");
        Shade { hull, blocks }
    }
}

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

    pub fn taken_by(&self, s: &Shade, p: &Pose) -> Taken {
        let mut out = Taken::default();
        for (pillar, taken) in self.pillars.iter().zip(&mut out) {
            let there = (pillar.0 - p.x, pillar.1 - p.y);
            if s.hull.gap_to(there) < PILLAR_MM {
                let most = s.blocks.iter().map(|b| PILLAR_MM - b.gap_to(there)).fold(0.0, f64::max);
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
    let distance = |p: Point, q: Point| ((p.0 - q.0).powi_(2) + (p.1 - q.1).powi_(2)).sqrt();
    let far = NEARBY * distance((0.0, 0.0), (b.width_mm, b.height_mm));
    let has_screw = |corner: &Point| b.holes.iter().any(|h| distance((h.x_mm, h.y_mm), *corner) < far);
    let all = [(0.0, 0.0), (b.width_mm, 0.0), (b.width_mm, b.height_mm), (0.0, b.height_mm)];
    let (held, open): (Vec<Point>, Vec<Point>) = all.into_iter().partition(has_screw);
    let shape = |p: &Placement, c: Claim| {
        let middle = p.apply(((c.area.x0 + c.area.x1) / 2.0, (c.area.y0 + c.area.y1) / 2.0));
        Shape::rect(middle, (c.area.width(), c.area.height()), p.rot_deg, c.corner_mm)
    };
    let taken = |p: &Placement| standing(d, p.part, p.face).into_iter().map(|c| shape(p, c)).collect::<Vec<Shape>>();
    let taken: Vec<Shape> = placements.iter().flat_map(taken).chain(place::gone(b)).collect();
    let (inside, slack) = (place::outline(b, PILLAR_MM), ROUNDING_MM);
    let is_free = |p: Point| inside.distance_to(p) < slack && taken.iter().all(|s| s.distance_to(p) > PILLAR_MM + slack);
    let along = |length: f64| (0..=(length / RASTER_MM + slack) as i32).map(|k| f64::from(k) * RASTER_MM);
    let closest = |corner: Point| {
        let raster = along(b.height_mm).flat_map(|y| along(b.width_mm).map(move |x| (x, y)));
        let mut near: Vec<(f64, Point)> = raster.map(|p| (distance(p, corner), p)).filter(|x| x.0 <= far).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().map(|x| x.1).find(|p| is_free(*p))
    };
    (held.len(), open.into_iter().filter_map(closest).collect())
}

/// What is there of a part on either side of the board: its body, its leads, the
/// contact that touches a test point, and the openings in the jig above it.
fn standing(d: &Design, part: PartId, layer: Face) -> Vec<Claim> {
    let around = |(x, y): Point, (w, h): (f64, f64)| RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
    let disc = |at: Point, r: f64| Claim { area: around(at, (2.0 * r, 2.0 * r)), corner_mm: r };
    let (body, middle) = (place::needs(d, part).body, d.body(part).offset_mm);
    let plan = body.map(|(plan, ..)| Claim { area: plan, corner_mm: 0.0 });
    let pads = d.footprint(part).pads.iter().filter(|x| matches!(x.kind, PadKind::Tht | PadKind::Npth));
    let leads = pads.map(|x| Claim { area: around((x.x, x.y), (x.w, x.h)), corner_mm: place::corner(x) });
    let tip = (d.def(part).class == PartClass::TestPoint).then(|| disc((0.0, 0.0), TIP_MM));
    let view = |o: &Opening| {
        let ((x, y, _), (w, h)) = (o.at_mm, o.size_mm);
        // A plug comes from the side that the part faces, or else from above.
        let is_above = d.footprint(part).edge.is_none() && (x - middle.0).abs().max((y - middle.1).abs()) < 0.1;
        match o.kind {
            OpeningKind::Vent | OpeningKind::Sound => None,
            OpeningKind::Plug if !is_above => None,
            OpeningKind::Plug | OpeningKind::Window => {
                Some(Claim { area: around((x, y), (w + 2.0 * VIEW_MM, h + 2.0 * VIEW_MM)), corner_mm: 0.0 })
            }
            OpeningKind::Light | OpeningKind::Button | OpeningKind::Shaft => Some(disc((x, y), w.max(h) / 2.0 + VIEW_MM)),
        }
    };
    let views = d.body(part).openings.iter().filter(|_| layer == Face::Top).filter_map(view);
    leads.chain(plan).chain(tip).chain(views).collect()
}
