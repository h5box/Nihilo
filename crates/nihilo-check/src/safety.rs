//! Does a device that can do harm say what has to hold when a part of it breaks, and who tries it?

use crate::facts::Facts;
use nihilo_ir::*;

/// Diagnostic code for an emergency stop that neither `safety` nor a machine's `stop` section judges.
pub const UNGUARDED_STOP: &str = "J029";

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
    emergency_stops(f, out);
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
                .help("one line of `safety { .. }` does, such as `temperature any ..150C`; `nihilo faults` then breaks every part once"),
        );
    }
}

/// A net name to show in an example `safety` or `stop` promise.
pub(crate) fn example_net(d: &Design) -> &str {
    let preferred = ["OUT", "VOUT", "VSERVO", "VMOT", "VBUS"];
    for wanted in preferred {
        if let Some(n) = d.nets.iter().find(|n| n.kind != NetKind::Ground && n.name == wanted) {
            return &n.name;
        }
    }
    d.nets
        .iter()
        .find(|n| n.kind != NetKind::Ground && !n.name.starts_with('_') && n.volts.is_some())
        .or_else(|| d.nets.iter().find(|n| n.kind != NetKind::Ground && !n.name.starts_with('_')))
        .map_or("VOUT", |n| n.name.as_str())
}

fn stop_stimulus(def: &PartDef) -> (&str, String) {
    let Some(s) = def.stimuli.first() else {
        return ("pressed", "1".into());
    };
    let value = match s.range {
        Some(r) if (s.default.value - r.min).abs() <= (r.max - s.default.value).abs() => r.max,
        Some(r) => r.min,
        None => 1.0,
    };
    let text = if s.default.unit == Unit::One && (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        format_si(value, s.default.unit)
    };
    (&s.name, text)
}

fn emergency_stops(f: &Facts, out: &mut Diags) {
    let demands = f.d.safety.as_ref().map_or(&[][..], |s| s.demands.as_slice());
    let has_when = demands.iter().any(|w| !w.promises.is_empty());
    let net = example_net(f.d);
    let mut flagged_part = false;
    for id in (0..f.d.parts.len()).filter(|&id| f.d.def(id).emergency_stop) {
        let covered = demands
            .iter()
            .any(|w| !w.promises.is_empty() && matches!(w.act, Action::Set { part, .. } | Action::Pulse { part, .. } if part == id));
        if covered {
            continue;
        }
        flagged_part = true;
        let path = &f.d.parts[id].path;
        let (stim, val) = stop_stimulus(f.d.def(id));
        let text = format!("{path} is an emergency stop, and nothing judges what has to be dead once it is pressed");
        let help = format!(
            "add `safety {{ when set {path}.{stim} {val} {{ volts {net} ..1V within 50ms }} }}` so `nihilo faults` and `nihilo redteam mad` judge it"
        );
        out.push(f.about(Diag::note(UNGUARDED_STOP, text), id).help(help));
    }
    if has_when || flagged_part {
        return;
    }
    for sm in &f.d.stop_modules {
        let text = format!("{} is an emergency stop, and nothing judges what has to be dead once it is pressed", sm.path);
        let help = format!(
            "add `safety {{ when set stop.pressed 1 {{ volts {net} ..1V within 50ms }} }}` naming its contact so `nihilo faults` and `nihilo redteam mad` judge it"
        );
        out.push(Diag::note(UNGUARDED_STOP, text).at_opt(sm.origin.as_ref()).about(&sm.path).help(help));
    }
}
