//! Pads and their holes as packages make them, against what the factory can do. The numbers are
//! those of docs/FAB.md, "Rules"; no rule of the source covers them.

use nihilo_ir::*;

/// The factory has no smaller drill for holes without copper.
pub const PLAIN_HOLE_MM: f64 = 0.5;
const PLAIN_SLOT_MM: f64 = 1.0;
const PLATED_SLOT_MM: f64 = 0.5;
/// How many times longer than wide a plated slot is at least.
const SLOT_LENGTH: f64 = 2.0;
/// "Minimum SMD pad: 0.25mm x 0.25mm", <https://jlcpcb.com/capabilities/pcb-capabilities>. Land
/// patterns of chips with 0.5 mm from pin to pin are often drawn narrower.
const SURFACE_PAD_MM: f64 = 0.25;
/// Lands of balls, which are round: "0.2mm-0.25mm BGA pad diameter requires ENIG", the same page.
const BALL_PAD_MM: f64 = 0.2;
/// Less than this is rounding.
const EPS_MM: f64 = 0.0005;

/// Copper around the plated hole of a pad. For thick copper the factory asks for ten
/// thousandths of an inch, 0.254 mm; drills wander more than the difference.
pub fn ring_mm(b: &BoardSpec) -> f64 {
    if b.finest().track_mm > DesignRules::LIMIT.track_mm { 0.25 } else { 0.18 }
}

/// What the factory cannot make of a pad.
pub struct PadFault {
    /// The end of a sentence that begins with the pad.
    pub what: String,
    pub is: f64,
    pub must: f64,
}

pub fn fault(pad: &Pad, b: &BoardSpec) -> Option<PadFault> {
    let (hole, copper) = (b.finest().via_drill_mm, ring_mm(b));
    let all = match (pad.kind, pad.drill) {
        (PadKind::Npth, hole) => {
            let (w, h) = hole.unwrap_or((pad.w, pad.h));
            vec![(" is {} mm wide", w.min(h), if w == h { PLAIN_HOLE_MM } else { PLAIN_SLOT_MM })]
        }
        (PadKind::Tht, Some((w, h))) if w == h => {
            vec![(" has a hole of {} mm", w, hole), (" has a ring of {} mm around its hole", ring(pad, (w, h)), copper)]
        }
        (PadKind::Tht, Some((w, h))) => vec![
            (" has a slot {} mm wide", w.min(h), PLATED_SLOT_MM),
            (" has a slot {} mm long, less than twice its width", w.max(h), SLOT_LENGTH * w.min(h)),
            (" has a ring of {} mm around its slot", ring(pad, (w, h)), copper),
        ],
        _ if pad.shape == PadShape::Circle && b.finish == Finish::Enig => vec![(" is {} mm wide", pad.w, BALL_PAD_MM)],
        _ if pad.shape == PadShape::Circle && pad.w > BALL_PAD_MM - EPS_MM => {
            vec![(" is a land of {} mm for a ball, which takes `finish enig`", pad.w, SURFACE_PAD_MM)]
        }
        _ => vec![(" is {} mm wide", pad.w.min(pad.h), SURFACE_PAD_MM)],
    };
    let (what, is, must) = all.into_iter().find(|(_, is, must)| *is < must - EPS_MM)?;
    let is_mm = (is * 1000.0).round() / 1000.0;
    Some(PadFault { what: what.replace("{}", &is_mm.to_string()), is, must })
}

/// Copper around the hole of a pad where there is least. Hole and pad share their
/// middle and their axes.
pub fn ring(pad: &Pad, (w, h): (f64, f64)) -> f64 {
    let short = pad.w.min(pad.h);
    let corner = match pad.shape {
        PadShape::Rect => 0.0,
        PadShape::RoundRect => 0.25 * short,
        PadShape::Oval | PadShape::Circle => 0.5 * short,
    };
    // From the end of the slot's axis to the rim of the pad.
    let r = w.min(h) / 2.0;
    let (x, y) = (w / 2.0 - r - (pad.w / 2.0 - corner), h / 2.0 - r - (pad.h / 2.0 - corner));
    let rim = corner - if x > 0.0 && y > 0.0 { x.hypot(y) } else { x.max(y) };
    rim - r
}
