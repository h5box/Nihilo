//! Measures a finished layout against the rules of docs/FAB.md. Trusts nothing the
//! layout says about itself: what makes no sense is reported and left out, nets are
//! read from the copper. Shares nothing with the router but the geometry.

mod claims;
mod fault;
mod gaps;
pub(crate) mod keepout;
mod nets;
mod parts;
mod scene;
pub(crate) mod sound;
mod surface;
pub(crate) mod width;

use fault::Faults;
use nihilo_ir::{Design, DesignRules, Diags, Layout};
use scene::Scene;

/// Everything that keeps this layout from being made. Empty for a good one.
pub fn drc(d: &Design, l: &Layout) -> Diags {
    let d = &possible(d);
    let (l, mut out) = sound::sound(d, l);
    parts::clashes(d, &l, &mut out);
    parts::wishes(d, &l, &mut out);
    parts::texts(d, &l, &mut out);
    let mut s = Scene::new(d, &l);
    let corrected = claims::corrected(&s);
    if let Some((l, found)) = &corrected {
        s = Scene::new(d, l);
        out.extend(found.clone());
    }
    let mut faults = Faults::default();
    gaps::copper(&s, &mut faults);
    nets::check(&s, &mut faults, &mut out);
    gaps::holes(&s, &mut faults);
    gaps::edge(&s, &mut faults);
    gaps::holes_at_the_edge(&s, &mut faults);
    gaps::between_holes(&s, &mut faults);
    width::tracks(&s, &mut faults);
    width::vias(&s, &mut faults);
    width::packages(&s, &mut faults);
    keepout::check(&s, &mut faults);
    surface::mask(&s, &mut faults);
    surface::silk(&s, &mut faults);
    out.extend(faults.findings(d));
    out
}

/// The design with the rules of its source, but no distance below what the factory can
/// make. Letters and openings have the size that is written there, right or wrong.
pub(crate) fn possible(d: &Design) -> Design {
    const LIMIT: DesignRules = DesignRules::LIMIT;
    let (r, mut out) = (d.board.rules, d.clone());
    let via_drill_mm = r.via_drill_mm.max(LIMIT.via_drill_mm).max(width::to_plate(&d.board));
    out.board.rules = DesignRules {
        track_mm: r.track_mm.max(LIMIT.track_mm),
        power_track_mm: r.power_track_mm.max(LIMIT.power_track_mm),
        clearance_mm: r.clearance_mm.max(LIMIT.clearance_mm),
        via_drill_mm,
        via_mm: r.via_mm.max(via_drill_mm + LIMIT.via_mm - LIMIT.via_drill_mm),
        edge_mm: r.edge_mm.max(LIMIT.edge_mm),
        hole_to_hole_mm: r.hole_to_hole_mm.max(LIMIT.hole_to_hole_mm),
        hole_clearance_mm: r.hole_clearance_mm.max(LIMIT.hole_clearance_mm),
        ..r
    };
    out
}
