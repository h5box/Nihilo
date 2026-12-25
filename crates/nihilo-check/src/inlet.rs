//! What USB asks of a device that a cable feeds.

use crate::facts::Facts;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// USB Type-C 2.x, table 4-27: a sink is found by 5.1 kohm to ground, 20 % either way.
const RD_OHMS: Range = Range { min: 4080.0, max: 6120.0 };
/// USB 2.0, 7.2.4.1: a device may take the charge of 10 uF at 5 V when it is plugged in.
const INRUSH_COULOMBS: f64 = 50e-6;
const VBUS_VOLTS: f64 = 5.0;
/// A resistor so small only slows the charge down.
const IN_LINE_OHMS: f64 = 1.0;

pub fn check(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        let Some(port) = def.ports.iter().find(|x| x.interface == Interface::Usb && def.class == PartClass::Connector) else { continue };
        let role = |name: &str| port.roles.iter().find(|(r, _)| r == name).map(|(_, pin)| *pin);
        let Some(vbus) = role("vbus").and_then(|pin| p.pins[pin]) else { continue };
        // A socket that the board feeds is no inlet.
        if f.d.pins_on(vbus).any(|(r, pin)| pin.kind == PinKind::PowerOut && !f.d.def(r.part).is_virtual()) {
            continue;
        }
        if let (Some(one), Some(two)) = (role("cc1"), role("cc2")) {
            sink(f, id, [one, two], out);
        }
        inrush(f, id, vbus, out);
    }
}

/// The source on the other side looks at two contacts, one of which the cable connects. It gives
/// 5 V when it finds one with the resistor of a sink.
fn sink(f: &Facts, id: PartId, pins: [usize; 2], out: &mut Diags) {
    let p = &f.d.parts[id];
    let name = |pin: usize| f.d.pin_path(PinRef { part: id, pin });
    let mut warn = |text: String, help: &str| out.push(f.about(Diag::warning("C067", text).help(help), id));
    let help = "give each its own: `usb.CC1 -- r1: Res(5.1k) -- GND` and `usb.CC2 -- r2: Res(5.1k) -- GND`";
    if let [Some(a), Some(b)] = pins.map(|pin| p.pins[pin])
        && a == b
    {
        let text = format!(
            "{} and {} share one net: a cable with a chip in it, as those for 5 A have, gets no power",
            name(pins[0]),
            name(pins[1])
        );
        return warn(text, help);
    }
    let mut lacks = Vec::new();
    for pin in pins {
        let Some(net) = p.pins[pin] else {
            lacks.push(pin);
            continue;
        };
        let passive = |r: PinRef| {
            use PartClass::{Capacitor, Connector, Diode, Resistor, TestPoint};
            f.d.def(r.part).is_virtual() || matches!(f.d.def(r.part).class, Capacitor | Connector | Diode | Resistor | TestPoint)
        };
        // A chip for this wire brings what it needs.
        if f.d.pins_on(net).any(|(r, _)| !passive(r)) {
            continue;
        }
        let down = f.resistors(net).filter(|(.., to)| f.d.nets[*to].kind == NetKind::Ground);
        let siemens: f64 = down.map(|(_, ohms, _)| 1.0 / ohms).sum();
        if siemens == 0.0 {
            lacks.push(pin);
        } else if !RD_OHMS.contains(1.0 / siemens) {
            let show = |v| format_si(v, Unit::Ohm);
            let text = format!("{} has {} to ground; USB-C knows a device by {}", name(pin), show(1.0 / siemens), show(5100.0));
            warn(text, help);
        }
    }
    if !lacks.is_empty() {
        let has = if lacks.len() == 1 { "has" } else { "have" };
        let names = lacks.into_iter().map(name).collect::<Vec<_>>().join(" and ");
        let text = format!("{names} {has} no resistor to ground: a source with a USB-C socket gives such a device nothing");
        warn(text, help);
    }
}

/// What a ceramic takes until it has `volts`, by the law of the simulator.
fn coulombs(e: &Element, volts: f64) -> f64 {
    let of = |name: &str| e.params.get(name).copied().unwrap_or(0.0);
    let (farads, half, floor) = (of("farads"), of("v_half"), of("floor"));
    if half <= 0.0 { farads * volts } else { farads * (floor * volts + (1.0 - floor) * half * (volts / half).atan_()) }
}

/// The capacitors that lie on the cable itself, or behind what does not hold their current back.
fn inrush(f: &Facts, id: PartId, vbus: NetId, out: &mut Diags) {
    let (mut nets, mut at) = (vec![vbus], 0);
    while let Some(&net) = nets.get(at) {
        at += 1;
        for w in f.ways(net) {
            let lets_through = match w.element.kind {
                ElementKind::Resistor => w.element.params["ohms"] <= IN_LINE_OHMS,
                ElementKind::Inductor => true,
                ElementKind::Diode => w.forward,
                _ => false,
            };
            let real = !f.d.def(w.part).is_virtual();
            if lets_through && real && f.d.nets[w.to].kind != NetKind::Ground && !nets.contains(&w.to) {
                nets.push(w.to);
            }
        }
    }
    let grounded = |n: Option<NetId>| n.is_some_and(|n| f.d.nets[n].kind == NetKind::Ground);
    let mut taken = BTreeSet::new();
    let mut charge = 0.0;
    for (part, p) in f.d.real_parts().filter(|(part, _)| f.d.def(*part).class == PartClass::Capacitor) {
        if p.pins.iter().any(|n| grounded(*n)) && p.pins.iter().flatten().any(|n| nets.contains(n)) {
            let own = p.elements.iter().filter(|e| e.kind == ElementKind::Capacitor);
            charge += own.map(|e| coulombs(e, VBUS_VOLTS)).sum::<f64>();
            taken.insert(part);
        }
    }
    if charge > INRUSH_COULOMBS {
        let names = taken.iter().map(|c| f.path(*c)).collect::<Vec<_>>().join(", ");
        let as_farads = |q: f64| format_si(q / VBUS_VOLTS, Unit::Farad);
        let text = format!(
            "{names} take the charge of {} when {} is plugged in; USB allows {}, and a computer may switch its socket off",
            as_farads(charge),
            f.path(id),
            as_farads(INRUSH_COULOMBS)
        );
        let help = "put the large ones behind a load switch or a regulator that starts slowly, or take smaller ones";
        out.push(f.about(Diag::warning("C067", text).help(help), id));
    }
}
