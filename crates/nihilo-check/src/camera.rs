//! Whether a camera sees out of its case, and whether anybody knows what its pictures show.

use crate::facts::Facts;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Less is rounding.
const ROUNDING_MM: f64 = 1e-6;
/// A shape that differs by less is the same: 1366 x 768 counts as 16:9.
const SAME_SHAPE: f64 = 0.01;

pub fn check(f: &Facts, out: &mut Diags) {
    let d = f.d;
    let outside = d.enclosure.as_ref().map(|e| d.stack().above_mm + e.above_mm + e.wall_mm);
    for (id, p) in d.parts.iter().enumerate() {
        let Some(lens) = &d.def(id).lens else { continue };
        let at = p.origin.as_ref();
        if let Some(outside) = outside.filter(|_| !d.def(id).off_board)
            && let Some((text, help)) = hidden(d, id, lens, outside)
        {
            out.push(Diag::warning("C083", format!("{} {text}", p.path)).about(&p.path).at_opt(at).help(help));
        }
        let shape = |(w, h): (u32, u32)| f64::from(w) / f64::from(h);
        let other = |m: &&PictureMode| m.view_deg.is_none() && (shape(m.pixels) / shape(lens.pixels) - 1.0).abs() > SAME_SHAPE;
        let cut: Vec<String> = lens.modes.iter().filter(other).map(|m| format!("{} x {}", m.pixels.0, m.pixels.1)).collect();
        if !cut.is_empty() {
            let (w, h) = lens.pixels;
            let text = format!(
                "pictures of {} have another shape than the {w} x {h} pixels of {}, and nobody says what is cut off",
                cut.join(" and "),
                p.path
            );
            let help = "ask for one of the other modes, or measure what it shows and write that behind the mode: `view 50deg x 38deg`";
            out.push(Diag::note("C084", text).about(&p.path).at_opt(at).help(help));
        }
    }
}

/// What the case takes away of its view, and what to do.
fn hidden(d: &Design, id: PartId, lens: &Lens, outside: f64) -> Option<(String, String)> {
    if lens.out != (0.0, 0.0, 1.0) || d.is_below(id) {
        let text = "does not look out of the lid, and the case has windows nowhere else: it sees the inside of a wall".into();
        return Some((text, "turn it towards the lid, leave the case away, or let it look out of a housing of your own".into()));
    }
    let far = outside - lens.at_mm.2;
    if far <= ROUNDING_MM {
        return None;
    }
    let reach = |deg: f64| (deg.to_radians() / 2.0).tan_() * far;
    let (across, up) = (reach(lens.view_deg.0), reach(lens.view_deg.1));
    // Half of what it sees where the lid ends, along x and along y.
    let (x, y) = if lens.up.0 == 0.0 { (across, up) } else { (up, across) };
    let needs = format!("`opening window {:.1}mm x {:.1}mm at {}mm {}mm ..`", 2.0 * x + 0.05, 2.0 * y + 0.05, lens.at_mm.0, lens.at_mm.1);
    let Some(o) = d.body(id).openings.iter().find(|o| o.kind == OpeningKind::Window) else {
        return Some(("sees the inside of the lid: nothing opens it".into(), format!("write {needs} in its part")));
    };
    let ((w, h), side) = (o.size_mm, |at: f64, glass: f64, half: f64, reach: f64| (at - glass).abs() + reach - half);
    let hides = side(o.at_mm.0, lens.at_mm.0, w / 2.0, x).max(side(o.at_mm.1, lens.at_mm.1, h / 2.0, y));
    (hides > ROUNDING_MM).then(|| {
        let text = format!(
            "looks through a window of {w} x {h} mm, whose edge stands in its picture: the lid ends {far:.1} mm in front of the glass"
        );
        (text, format!("write {needs}, or bring the lid closer with a smaller `above` or `wall` in `enclosure`"))
    })
}
