//! Space: does everything fit on the board and the board into its limits?

use crate::facts::Facts;
use nihilo_ir::*;

pub fn check(f: &Facts, out: &mut Diags) {
    let b = &f.d.board;
    let mut top = 0.0;
    let mut bottom = 0.0;
    let mut tallest = 0.0f64;
    for (id, p) in f.d.real_parts() {
        let fp = f.d.footprint(id);
        let area = fp.courtyard.width() * fp.courtyard.height();
        if p.hints.contains(&PlacementHint::Bottom) { bottom += area } else { top += area }
        let def = f.d.def(id);
        if !def.reaches_through_lid() {
            tallest = tallest.max(def.body.offset_mm.2 + def.body.size_mm.2);
        }
        let placed = p.hints.iter().any(|h| matches!(h, PlacementHint::Edge { .. } | PlacementHint::At { .. }));
        if fp.edge.is_some() && !placed {
            out.push(
                f.about(Diag::warning("C033", format!("{} has to reach through a board edge, but none is chosen", p.path)), id)
                    .help(format!("add `place {} edge bottom` to `board`", p.path)),
            );
        }
    }
    let holes: f64 = b.holes.iter().map(|h| h.keepout_mm.powi(2) * std::f64::consts::FRAC_PI_4).sum();
    let usable = b.width_mm * b.height_mm - holes;
    for (side, area) in [("top", top), ("bottom", bottom)] {
        let fill = area / usable;
        let text = format!("the parts on the {side} take {:.0} % of the board", 100.0 * fill);
        if fill > 1.0 {
            out.push(Diag::error("C031", text).help("enlarge `size` in `board`"));
        } else if fill > 0.75 {
            out.push(Diag::warning("C031", text).help("routing will be hard; consider a larger board"));
        }
    }
    let (Some(e), Some((lx, ly, lz))) = (&f.d.enclosure, f.d.limits.size_mm) else { return };
    let shell = 2.0 * (e.gap_mm + e.wall_mm);
    let size = [
        b.width_mm + shell,
        b.height_mm + shell,
        2.0 * e.wall_mm + e.below_mm + b.thickness_mm + tallest + e.above_mm,
    ];
    if size[0] > lx || size[1] > ly || size[2] > lz {
        out.push(Diag::error(
            "C032",
            format!(
                "the enclosure becomes {:.1} x {:.1} x {:.1} mm, the limit is {lx:.1} x {ly:.1} x {lz:.1} mm",
                size[0], size[1], size[2]
            ),
        ));
    }
}
