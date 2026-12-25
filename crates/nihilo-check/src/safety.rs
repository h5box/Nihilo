//! Does a device that can do harm say what has to hold when a part of it breaks, and who tries it?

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

/// The stimulus by which somebody presses this part, if it is made to stop what it belongs to.
pub fn stops(d: &Design, part: PartId) -> Option<&str> {
    d.parts[part].options.get("stops").map(String::as_str)
}

/// A button that is there to stop the device, and no word of what is dead once it is pressed.
fn unpromised(f: &Facts, out: &mut Diags) {
    for (id, press) in (0..f.d.parts.len()).filter_map(|id| Some((id, stops(f.d, id)?))) {
        let presses = |act: &Action| matches!(act, Action::Set { part, stimulus, .. } if *part == id && stimulus == press);
        if f.d.safety.iter().flat_map(|s| &s.demands).any(|w| presses(&w.act) && !w.promises.is_empty()) {
            continue;
        }
        let path = f.path(id);
        let text = format!("{path} is there to stop this device, and nothing says what is dead once it is pressed");
        let help = format!(
            "`safety {{ when set {path}.{press} 1 {{ volts NET ..1V within 100ms }} }}`: `nihilo faults` and `nihilo redteam mad` judge by it. \
             Without it nobody tries this button"
        );
        out.push(f.about(Diag::note("J039", text), id).help(help));
    }
}

pub fn check(f: &Facts, out: &mut Diags) {
    unpromised(f, out);
    if let Some(safety) = &f.d.safety {
        out.push(
            Diag::note("H014", "nobody has tried here whether `safety` holds when a part breaks: neither `check` nor `sim` does")
                .at_opt(safety.origin.as_ref())
                .help("`nihilo faults` breaks every part once and judges by this block"),
        );
        return;
    }
    if let Some((id, what)) = acts(f) {
        let text = format!("{} {what} something, and nothing says what has to hold when a part breaks", f.d.parts[id].path);
        out.push(
            f.about(Diag::note("H013", text), id)
                .help("one line of `safety { .. }` does, such as `temperature any ..150C`, and `nihilo faults` lists what can break"),
        );
    }
}
