//! What is right by all rules and may still surprise whoever wrote the source.

use super::back::Flows;
use super::demands::Shown;
use super::warm::{kelvin, warm_ways};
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
    out.extend(super::vias::missing(d, l));
    warmest(d, l).into_iter().for_each(|f| out.push(f));
    out
}

/// The place where a current that the source states warms its copper most, if the rule of the
/// product (P003) finds it. That all of it goes between these two parts is a guess, on the safe side:
/// a warning where the rule speaks of an error, and a note where it warns.
fn warmest(d: &Design, l: &Layout) -> Option<Diag> {
    let found: Vec<Diag> = warm_ways(d, &Flows::of(d, &Shown::default()), l).into_iter().map(|way| way.finding).collect();
    let first = found.first()?;
    let ways = found.iter().filter(|f| f.severity == first.severity).count();
    let more = match ways {
        1 => String::new(),
        n => format!("; {} more ways are too warm", n - 1),
    };
    let text = format!("with all that `amps` says, {}{more}", first.message);
    let diag = if first.severity == Severity::Error { Diag::warning("F029", text) } else { Diag::note("F029", text) };
    let help = "leave the copper more room: a larger board, `layers 4`, `copper 70um`, or parts with this current closer together and nothing between them";
    Some(diag.help(help).data(json!({ "rise_kelvin": kelvin(first), "ways": ways })))
}
