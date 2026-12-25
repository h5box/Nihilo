//! Does a device that can do harm say what has to hold when a part of it breaks?

use crate::facts::Facts;
use nihilo_ir::*;

/// A part that moves or heats something, and which of the two.
pub fn acts(f: &Facts) -> Option<(PartId, &'static str)> {
    let does = |id: PartId| {
        let def = f.d.def(id);
        match def.class {
            PartClass::Motor | PartClass::Servo => Some("moves"),
            // One that stands beside the board is called a part of the harness.
            _ if f.d.parts[id].elements.iter().any(|e| matches!(e.kind, ElementKind::Dcmotor | ElementKind::Pmsm)) => Some("moves"),
            _ if def.tells_temperature => Some("heats"),
            _ => None,
        }
    };
    (0..f.d.parts.len()).find_map(|id| Some((id, does(id)?)))
}

pub fn check(f: &Facts, out: &mut Diags) {
    if f.d.safety.is_some() {
        return;
    }
    if let Some((id, what)) = acts(f) {
        let text = format!("{} {what} something, and nothing says what has to hold when a part breaks", f.d.parts[id].path);
        out.push(
            f.about(Diag::note("H013", text), id)
                .help("one line of `safety { .. }` does, such as `temperature any ..150C`; `nihilo faults` then breaks every part once"),
        );
    }
}
