//! What the factory can make, as far as that depends on the board: the thicker the copper,
//! the less finely it is etched; the deeper a hole, the wider it has to be. The numbers are
//! those of docs/FAB.md, "Rules".

use nihilo_ir::*;

fn is_thick(b: &BoardSpec) -> bool {
    to_etch(b) > DesignRules::LIMIT.track_mm
}

/// The narrowest track and the narrowest gap that can be etched into the copper of this board.
pub fn to_etch(b: &BoardSpec) -> f64 {
    b.finest().track_mm
}

/// The narrowest hole that can be plated.
pub fn to_plate(b: &BoardSpec) -> f64 {
    b.finest().via_drill_mm
}

/// Copper around the plated hole of a pad. For thick copper the factory asks for ten
/// thousandths of an inch, 0.254 mm; drills wander more than the difference.
pub fn ring_mm(b: &BoardSpec) -> f64 {
    if is_thick(b) { 0.25 } else { 0.18 }
}

/// Web of solder mask between two pads.
pub fn web_mm(b: &BoardSpec) -> f64 {
    if is_thick(b) { 0.2 } else { line_of_mask_mm(b) }
}

/// The narrowest line of solder mask in the colour of the board.
pub fn line_of_mask_mm(b: &BoardSpec) -> f64 {
    if matches!(&b.color[..], "white" | "black") { 0.13 } else { 0.1 }
}

/// The design with the rules of its source, but no distance below what the factory can
/// make. Letters and openings have the size that is written there, right or wrong.
pub fn possible(d: &Design) -> Design {
    let (r, least, mut out) = (d.board.rules, d.board.finest(), d.clone());
    let via_drill_mm = r.via_drill_mm.max(least.via_drill_mm);
    out.board.rules = DesignRules {
        track_mm: r.track_mm.max(least.track_mm),
        power_track_mm: r.power_track_mm.max(least.power_track_mm),
        clearance_mm: r.clearance_mm.max(least.clearance_mm),
        via_drill_mm,
        via_mm: r.via_mm.max(via_drill_mm + least.via_mm - least.via_drill_mm),
        edge_mm: r.edge_mm.max(least.edge_mm),
        hole_to_hole_mm: r.hole_to_hole_mm.max(least.hole_to_hole_mm),
        hole_clearance_mm: r.hole_clearance_mm.max(least.hole_clearance_mm),
        ..r
    };
    out
}
