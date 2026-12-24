//! What is right by all rules and may still surprise whoever wrote the source.

use super::warm::{kelvin, too_warm};
use nihilo_ir::*;
use serde_json::json;

/// Displays that nobody asked to be turned, and that did not find room upright.
pub fn remarks(d: &Design, l: &Layout) -> Diags {
    let mut out = Diags::default();
    for p in l.placements.iter().filter(|p| d.def(p.part).class == PartClass::Display && p.rot_deg != 0.0) {
        let part = &d.parts[p.part];
        if part.hints.iter().any(|h| matches!(h, PlacementHint::At { .. })) {
            continue;
        }
        let (name, turn) = (&part.path, p.rot_deg);
        let um = |mm: f64| (mm * 1000.0).round() / 1000.0;
        let (x, y) = (um(p.x_mm), um(p.y_mm));
        let text = format!("the display {name} is turned by {turn} degrees, and its picture with it");
        let by_edge = part.hints.iter().any(|h| matches!(h, PlacementHint::Edge { .. }));
        let instead = if by_edge { "instead of `edge` " } else { "" };
        let help = format!(
            "to have it upright, give it room and write {instead}`place {name} at {x}mm {y}mm rot 0deg`, with a place that you choose; \
             if you look at it from that side, write {instead}`place {name} at {x}mm {y}mm rot {turn}deg`"
        );
        let note = Diag::note("F022", text).about(name.clone()).at_opt(part.origin.as_ref()).help(help);
        out.push(note.data(json!({ "rot_deg": turn, "at": [x, y] })));
    }
    warmest(d, l).into_iter().for_each(|f| out.push(f));
    out
}

/// The place where a current that the source states warms its copper most, if it is too much. A
/// warning only: that all of it goes between these two parts is a guess, on the safe side.
fn warmest(d: &Design, l: &Layout) -> Option<Diag> {
    let found = too_warm(d, &[], l);
    let first = found.first()?;
    let more = match found.len() {
        1 => String::new(),
        n => format!("; {} more ways are too warm", n - 1),
    };
    let text = format!("with all that `amps` says, {}{more}", first.message);
    let help = "leave the copper more room: a larger board, `layers 4`, `copper 70um`, or parts with this current closer together and nothing between them";
    let diag = Diag::warning("F029", text).help(help);
    Some(diag.data(json!({ "rise_kelvin": kelvin(first), "ways": found.len() })))
}
