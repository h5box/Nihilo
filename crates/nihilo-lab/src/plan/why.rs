//! Why a board with a mistake passes.

use super::bench::Reading;
use super::{faults, limits};
use nihilo_ir::*;

/// A reading that moved by less than this share of what it may move has not
/// moved.
const STILL: f64 = 0.02;
/// Of all that happens at a connector the jig sees nothing.
const PLUG: &str = "no wire of the jig is on that contact of the plug";

/// Why a board with `fault` passes all steps: what is known about the part, and
/// how close the plan came to noticing.
pub fn why(d: &Design, fault: Fault, plan: &TestPlan, good: &[Reading], bad: &[Reading]) -> String {
    if !faults::matters(d, fault) {
        return "nothing that works is connected there".into();
    }
    if let Some(why) = bad.iter().find_map(|r| if let Reading::Lost(why) = r { Some(why) } else { None }) {
        return format!("nobody knows what this board does: {why}");
    }
    let closest = closest(plan, good, bad);
    match about(d, fault) {
        Some(text) => format!("{text}; {closest}"),
        None => closest,
    }
}

/// What the kind of part says about it.
fn about(d: &Design, fault: Fault) -> Option<String> {
    let part = match fault {
        Fault::Missing { part } | Fault::Reversed { part } => part,
        Fault::Open { pin } => pin.part,
        Fault::Bridge { a, b } => {
            let idle = [a, b].into_iter().find(|r| d.parts[r.part].pins[r.pin].is_none())?;
            let plug = d.def(idle.part).class == PartClass::Connector;
            return Some(if plug { PLUG.into() } else { format!("{} is not used", d.pin_path(idle)) });
        }
    };
    let def = d.def(part);
    if def.class == PartClass::Capacitor {
        return beside(d, part);
    }
    if def.ratings.esd_contact_volts.is_some() && def.class == PartClass::Diode {
        return Some("it only works while a surge comes in".into());
    }
    (def.class == PartClass::Connector).then(|| PLUG.into())
}

/// A capacitor next to much larger ones cannot be told from their tolerance.
fn beside(d: &Design, part: PartId) -> Option<String> {
    let farads = |p: PartId| d.parts[p].value.filter(|v| v.unit == Unit::Farad).map(|v| v.value);
    let [Some(a), Some(b)] = d.parts[part].pins[..] else { return None };
    let own = farads(part)?;
    let ends = [a.min(b), a.max(b)];
    let parallel = |p: &PartId| matches!(d.parts[*p].pins[..], [Some(x), Some(y)] if [x.min(y), x.max(y)] == ends);
    let others: f64 = d.real_parts().map(|(id, _)| id).filter(|id| *id != part && parallel(id)).filter_map(farads).sum();
    let hot = if a == d.ground { b } else { a };
    let net = &d.nets[hot].name;
    let text = format!("{} beside {} on {net}", format_si(own, Unit::Farad), format_si(others, Unit::Farad));
    (others > 0.0).then_some(text)
}

/// The step whose reading came closest to its limits.
fn closest(plan: &TestPlan, good: &[Reading], bad: &[Reading]) -> String {
    let mut most = (STILL, None);
    for ((step, good), bad) in plan.steps.iter().zip(good).zip(bad) {
        let (Some(good), Some(bad)) = (limits::numbers(good), limits::numbers(bad)) else { continue };
        for ((good, bad), (min, max)) in good.iter().zip(&bad).zip(limits::ranges(&step.action)) {
            let room = if bad > good { max - good } else { good - min };
            let share = (bad - good).abs() / room;
            if share > most.0 {
                let show = |v: f64| limits::amount(&step.action, v);
                let end = |v: f64, open: &str| if v.abs() > 1e300 { open.into() } else { show(v) };
                let range = format!("{} to {}", end(min, "anything"), end(max, "anything"));
                most = (share, Some(format!("at `{}` it shows {}, and {range} is good", step.name, show(*bad))));
            }
        }
    }
    most.1.unwrap_or("every step reads the same as on a good board".into())
}
