//! Diodes that let through more, once they are warm, than the resistor beside them can carry away.

use crate::facts::{Facts, Role};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Inside a device it is warmer than around it, by so many K: an estimate, the one with which capacitors are chosen.
const WARMER_K: f64 = 25.0;
/// A share of the voltage that a level or a measured value can lose without harm: our own choice.
const MOST: f64 = 0.1;

pub fn check(f: &Facts, out: &mut Diags) {
    let warm = f.d.limits.ambient_c.max + WARMER_K;
    for (id, p) in f.d.real_parts() {
        let Some(leaks) = f.d.def(id).ratings.leaks_amps.filter(|r| r.min > 0.0) else { continue };
        let amps = leaks.min * (leaks.max / leaks.min).powf_((warm - 25.0) / 75.0);
        for e in p.elements.iter().filter(|e| e.kind == ElementKind::Diode) {
            let at = |i: usize| match e.nodes.get(i) {
                Some(Node::Pin(pin)) => p.pins[*pin],
                _ => None,
            };
            let (Some(anode), Some(cathode)) = (at(0), at(1)) else { continue };
            // Backwards it carries from the cathode to the anode: one end sinks, the other rises.
            for (net, other, falls) in [(cathode, anode, true), (anode, cathode, false)] {
                // Against the resistor it moves the level. Along with it a capacitor is charged or emptied too soon.
                let against = held(f, net, falls);
                let along = || held(f, net, !falls).filter(|_| timed(f, net));
                let Some((volts, ohms, by)) = against.or_else(along) else { continue };
                if !may_be(f, other, !falls) || amps * ohms <= MOST * volts {
                    continue;
                }
                let does = match (against.is_some(), falls) {
                    (true, true) => "no longer gets as high as it should",
                    (true, false) => "no longer gets as low as it should",
                    (false, _) => "ends the time that its capacitor makes too soon",
                };
                let name = &f.d.nets[net].name;
                let text = format!(
                    "at {warm:.0} °C some {} leak through {}: that is {} at the {} of {}, and {name} {does}",
                    format_si(amps, Unit::Ampere),
                    f.path(id),
                    format_si((amps * ohms).min(volts), Unit::Volt),
                    format_si(ohms, Unit::Ohm),
                    f.path(by),
                );
                let help = "a smaller resistor, or a diode that leaks less, such as a silicon one";
                out.push(f.about(Diag::warning("C072", text).help(help), id).about(name));
            }
        }
    }
}

/// The voltage and the resistance by which resistors alone hold a net up, or down to ground, and the one that does most.
/// `None` where something else has a say.
fn held(f: &Facts, net: NetId, up: bool) -> Option<(f64, f64, PartId)> {
    let strong = |(r, p): (PinRef, &PinDef)| {
        matches!(p.kind, PinKind::PowerIn | PinKind::PowerOut | PinKind::Ground)
            || f.role(r) == Role::Drives
            || f.d.def(r.part).class == PartClass::Connector
            || f.d.def(r.part).is_virtual()
    };
    if f.d.nets[net].kind != NetKind::Signal || f.d.pins_on(net).any(strong) {
        return None;
    }
    let all: Vec<_> = f.resistors(net).filter(|(_, ohms, _)| *ohms > 0.0).collect();
    let to_end = |to: NetId| if up { f.d.nets[to].volts } else { (f.d.nets[to].kind == NetKind::Ground).then_some(0.0) };
    let (by, _, end) = all.iter().filter(|(_, _, to)| to_end(*to).is_some_and(|v| !up || v > 0.0)).min_by(|a, b| a.1.total_cmp(&b.1))?;
    // Behind a resistor to another signal there may be a stronger one.
    if all.iter().any(|(_, _, to)| f.d.nets[*to].kind == NetKind::Signal) {
        return None;
    }
    let siemens: f64 = all.iter().map(|(_, ohms, _)| 1.0 / ohms).sum();
    let volts = if up { f.d.nets[*end].volts? } else { f.d.nets.iter().filter_map(|n| n.volts).filter(|v| *v > 0.0).reduce(f64::min)? };
    Some((volts, 1.0 / siemens, *by))
}

fn timed(f: &Facts, net: NetId) -> bool {
    f.d.pins_on(net).any(|(r, _)| f.d.def(r.part).class == PartClass::Capacitor)
}

/// Whether the far end can be high, or low.
fn may_be(f: &Facts, net: NetId, high: bool) -> bool {
    let kind = f.d.nets[net].kind;
    let driven = f.digital(net).any(|(_, _, role)| role == Role::Drives || (role == Role::Sinks && !high));
    driven || kind == if high { NetKind::Power } else { NetKind::Ground }
}
