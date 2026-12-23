//! Places without copper: keep-outs of the footprints and the room around screws.

use nihilo_geom::{Shape, place};
use nihilo_ir::*;

/// How much farther than the shortest way out of a keep-out a track may lie that ends
/// on a pad inside it.
const LEAVE_MM: f64 = 0.4;

/// Where a track may lie that ends on a pad of the part to which the keep-out belongs:
/// one shape for each such pad. The pads of a sensor reach under it, and a track has to
/// end on them; but it must not go on to the other side.
pub fn ways_out(d: &Design, p: &Placement, k: &Keepout) -> Vec<Shape> {
    let area = place::rect(p, &k.area);
    let pads = d.footprint(p.part).pads.iter().filter(|x| x.kind != PadKind::Npth).map(|x| (x, place::pad(p, x)));
    pads.filter(|(_, s)| s.distance(&area) == 0.0).map(|(x, s)| s.grown(way(x, &k.area) + LEAVE_MM)).collect()
}

/// The shortest way from a pad to the rim of the area; 0 if it reaches beyond.
fn way(x: &Pad, a: &RectMm) -> f64 {
    let (w, h) = (x.w / 2.0, x.h / 2.0);
    let sides = [x.x - w - a.x0, a.x1 - x.x - w, x.y - h - a.y0, a.y1 - x.y - h];
    sides.into_iter().fold(f64::INFINITY, f64::min).max(0.0)
}
