//! What the current of a cable does after an electronic switch has cut it. The wires of a harness have no inductance of their own, so
//! no scenario shows it unless the source hangs a cable there.

use crate::facts::{Facts, Way};
use nihilo_ir::*;
use std::collections::BTreeSet;

/// Of a package: pins between which the chip conducts only while an input is high.
const OPENS: &str = "open-while-low";
/// A fuse, a shunt or a transistor: all of a large current goes through them.
const WAY_OHMS: f64 = 2.0;

pub fn check(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        let said = p.options.get(OPENS).map_or("", String::as_str);
        let outputs = said.split(';').filter_map(|x| def.pin(x.split(':').next()?.split_whitespace().nth(1)?));
        for pin in outputs {
            let Some(net) = p.pins[pin].filter(|n| f.d.nets[*n].kind != NetKind::Ground) else { continue };
            let Some((contact, at)) = leaves(f, id, net) else { continue };
            let name = f.d.pin_path(PinRef { part: id, pin });
            let least = def.pins[pin].absolute.map(|r| r.min).filter(|v| v.is_finite());
            // Made for this: it bears as much below ground as its supply above.
            let supply = f.d.nets[net].volts.or_else(|| f.passes_from(PinRef { part: id, pin }).and_then(|n| f.d.nets[n].volts));
            if least.zip(supply).is_some_and(|(least, supply)| least <= -supply) {
                continue;
            }
            let bears = least.map_or("how far below ground it may go its package does not say".into(), |v| {
                format!("its maker allows {}", format_si(v, Unit::Volt))
            });
            let text = format!(
                "{} cuts the current of a cable at {}, and no scenario sees what that does: the harness has no cable there, only ideal wires. In a real one \
                 the current flows on for some microseconds and pulls {name} below ground, and {bears}",
                f.path(id),
                f.d.pin_path(contact)
            );
            let promise =
                least.map_or(String::new(), |v| format!(", with `expect volts {} {}..`", f.d.nets[net].name, format_si(v, Unit::Volt)));
            let help = format!(
                "`use world/cable`, in `harness` `wires: TwoWires(1m)` with `wires.P -- {}` and `wires.N` to ground, and in a scenario \
                 `at 100ms set wires.shorted 1`{promise}",
                f.d.nets[at].name
            );
            out.push(f.about(Diag::note("C080", text).help(help), id).about(&name));
        }
    }
}

/// The contact of a plug through which the output of a switch leaves the board without a cable in the harness, and the net there.
fn leaves(f: &Facts, own: PartId, output: NetId) -> Option<(PinRef, NetId)> {
    let (mut seen, mut next) = (BTreeSet::from([output]), vec![output]);
    let mut found = None;
    while let Some(net) = next.pop() {
        let outside = |kinds: &[ElementKind]| {
            let mut parts = f.d.pins_on(net).map(|(r, _)| r.part).filter(|part| f.d.def(*part).is_virtual());
            parts.any(|part| f.d.parts[part].elements.iter().any(|e| kinds.contains(&e.kind)))
        };
        // One cable in the source shows it for all contacts of this output.
        if outside(&[ElementKind::Inductor]) {
            return None;
        }
        // Where something outside feeds the board, no current is cut that flows out.
        let is_fed = outside(&[ElementKind::Supply, ElementKind::Battery]);
        let is_plug = |r: &PinRef| f.d.def(r.part).class == PartClass::Connector && f.d.def(r.part).on_board();
        if !is_fed && found.is_none() {
            found = f.d.pins_on(net).map(|(r, _)| r).find(is_plug).map(|r| (r, net));
        }
        let leads = |w: &Way| match w.element.kind {
            ElementKind::Resistor => w.element.params["ohms"] <= WAY_OHMS,
            ElementKind::Inductor | ElementKind::Nmos | ElementKind::Pmos => true,
            _ => false,
        };
        let further = f.ways(net).into_iter().filter(|w| w.part != own && !f.d.def(w.part).is_virtual() && leads(w)).map(|w| w.to);
        next.extend(further.filter(|n| f.d.nets[*n].kind != NetKind::Ground && seen.insert(*n)));
    }
    found
}
