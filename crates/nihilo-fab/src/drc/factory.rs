//! What the factory can make, as far as that depends on the board: the thicker the copper,
//! the less finely it is etched; the deeper a hole, the wider it has to be. The numbers are
//! those of docs/FAB.md, "Rules".

use nihilo_ir::*;

/// The narrowest track and the narrowest gap, in millimetres, of copper up to so many
/// micrometres thick.
const ETCHED: [(f64, f64); 5] = [(35.0, 0.1), (70.0, 0.16), (87.5, 0.2), (122.5, 0.25), (157.5, 0.3)];
/// The thickness of the copper is a number with a unit in the source; this much is rounding.
const ROUNDING_UM: f64 = 0.01;

fn is_thick(b: &BoardSpec) -> bool {
    b.copper_um > ETCHED[0].0 + ROUNDING_UM
}

/// The narrowest track and the narrowest gap that can be etched into the copper of this board.
pub fn to_etch(b: &BoardSpec) -> f64 {
    let (thickest, widest) = ETCHED[ETCHED.len() - 1];
    let fits = ETCHED.iter().find(|(um, _)| b.copper_um <= um + ROUNDING_UM);
    // Nobody sells thicker copper. It would need more in proportion.
    fits.map_or(widest * b.copper_um / thickest, |(_, mm)| *mm)
}

/// The narrowest hole that can be plated: into those that are more than ten times deeper
/// than wide the copper does not get.
pub fn to_plate(b: &BoardSpec) -> f64 {
    (b.thickness_mm / 10.0).max(DesignRules::LIMIT.via_drill_mm)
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
    const LIMIT: DesignRules = DesignRules::LIMIT;
    let (r, mut out) = (d.board.rules, d.clone());
    let etched = to_etch(&d.board);
    let via_drill_mm = r.via_drill_mm.max(to_plate(&d.board));
    out.board.rules = DesignRules {
        track_mm: r.track_mm.max(etched),
        power_track_mm: r.power_track_mm.max(etched),
        clearance_mm: r.clearance_mm.max(etched),
        via_drill_mm,
        via_mm: r.via_mm.max(via_drill_mm + LIMIT.via_mm - LIMIT.via_drill_mm),
        edge_mm: r.edge_mm.max(LIMIT.edge_mm),
        hole_to_hole_mm: r.hole_to_hole_mm.max(LIMIT.hole_to_hole_mm),
        hole_clearance_mm: r.hole_clearance_mm.max(LIMIT.hole_clearance_mm),
        ..r
    };
    out
}
