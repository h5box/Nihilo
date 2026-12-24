//! Where large currents flow: what the source has to say about them, and what stands in
//! their way when something is shorted.

use crate::facts::Facts;
use nihilo_ir::*;

/// From here on a transistor, or a plug, is there for a large current, amperes.
const LARGE: f64 = 5.0;
/// A contact that bears this is no contact for signals, amperes.
const LARGE_CONTACT: f64 = 10.0;
/// Resistors up to this one measure a current, ohms.
const SHUNT: f64 = 0.01;

pub fn check(f: &Facts, out: &mut Diags) {
    unnamed(f, out);
    unfused(f, out);
}

fn amps(v: f64) -> String {
    format_si(v, Unit::Ampere)
}

/// A net that is no supply by its name joins parts for large currents: it is laid like a signal.
fn unnamed(f: &Facts, out: &mut Diags) {
    let d = f.d;
    let laid_thin = |n: &Net| n.kind == NetKind::Signal && n.volts.is_none() && n.class.amps.is_none();
    for (id, net) in d.nets.iter().enumerate().filter(|(_, n)| laid_thin(n)) {
        let mut ends: Vec<PartId> = Vec::new();
        for (r, pin) in d.pins_on(id).filter(|(r, _)| d.def(r.part).on_board()) {
            let (p, def) = (&d.parts[r.part], d.def(r.part));
            let here = |n: &Node| *n == Node::Pin(r.pin);
            let large = def.ratings.amps.is_some_and(|a| a >= LARGE);
            let is_end = |e: &Element| match e.kind {
                ElementKind::Nmos | ElementKind::Pmos => large && (here(&e.nodes[0]) || here(&e.nodes[2])),
                ElementKind::Resistor => e.params["ohms"] <= SHUNT && e.nodes.iter().any(here),
                _ => false,
            };
            let contact = def.class == PartClass::Connector && pin.max_amps.is_some_and(|a| a >= LARGE_CONTACT);
            // Two transistors of one case are two ends.
            let count = p.elements.iter().filter(|e| is_end(e)).count().max(usize::from(contact));
            ends.extend(std::iter::repeat_n(r.part, count));
        }
        let [first, second, ..] = ends[..] else { continue };
        let between = if first == second {
            format!("joins two transistors of {}", f.path(first))
        } else {
            format!("lies between {} and {}", f.path(first), f.path(second))
        };
        let text =
            format!("{} {between}, made for large currents, and is laid like a signal, {} mm wide", net.name, d.board.rules.track_mm);
        let help = format!("say what it carries, for example `net {} amps {}`", net.name, amps(LARGE));
        out.push(f.about(Diag::warning("C062", text).help(help), first).about(&net.name));
    }
}

/// A plug or a battery that gives a large current reaches the first part that can fail shorted.
fn unfused(f: &Facts, out: &mut Diags) {
    let d = f.d;
    for (id, p) in d.delivered_parts() {
        let def = d.def(id);
        let usb = def.ports.iter().any(|port| port.interface == Interface::Usb);
        for (pin, net) in p.pins.iter().enumerate().filter_map(|(i, n)| Some((i, (*n)?))) {
            if d.nets[net].kind == NetKind::Ground {
                continue;
            }
            let gives = match def.class {
                PartClass::Battery => f.is_plus(PinRef { part: id, pin }) && def.ratings.amps.is_none_or(|a| a >= LARGE),
                PartClass::Connector => {
                    !usb && def.pins[pin].max_amps.is_some_and(|a| a >= LARGE) && fed_with(d, net, PinRef { part: id, pin }) >= LARGE
                }
                _ => false,
            };
            if !gives {
                continue;
            }
            let fails = |r: &PinRef| {
                let (part, def) = (&d.parts[r.part], d.def(r.part));
                let electrolytic = || def.needs.iter().any(|n| matches!(n, Need::Polarity { .. }));
                let to_ground = || part.pins.iter().flatten().any(|n| d.nets[*n].kind == NetKind::Ground);
                match def.class {
                    PartClass::Transistor | PartClass::Regulator => true,
                    PartClass::Capacitor => electrolytic() && to_ground(),
                    _ => false,
                }
            };
            let Some(first) = d.pins_on(net).map(|(r, _)| r).find(fails) else { continue };
            let text =
                format!("nothing melts between {} and {}: a short behind it gets all that the supply has", f.path(id), f.path(first.part));
            let help = "put a fuse right behind it; if the supply or the battery gives less than 5 A, say so with `rating { amps 3A }` of its part";
            out.push(f.about(Diag::warning("C063", text).help(help), id).about(&d.nets[net].name));
            break;
        }
    }
}

/// What feeds a net from outside through this plug gives at most, amperes: endless where nobody says, nothing where
/// nobody feeds it, or where the source says that the supply is plugged in somewhere else.
fn fed_with(d: &Design, net: NetId, plug: PinRef) -> f64 {
    let here = |r: PinRef| d.plugged(r).next().is_none() || d.plugged(r).any(|real| real == plug);
    let feeds = d.pins_on(net).filter(|(r, p)| d.def(r.part).is_virtual() && p.kind == PinKind::PowerOut && here(*r));
    let gives = |r: PinRef| d.parts[r.part].params.get("amps").map(|q| q.value).or(d.def(r.part).ratings.amps).unwrap_or(f64::INFINITY);
    feeds.map(|(r, _)| gives(r)).fold(0.0, f64::max)
}
