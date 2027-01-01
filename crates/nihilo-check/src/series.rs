//! What stands in a line between a chip and the plug: nothing, where the chip has all in itself, or the resistor that its
//! maker asks for.

use crate::facts::Facts;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// The way along a line to its end.
#[derive(Clone)]
struct Line {
    ohms: f64,
    /// Resistors, beads and coils on it. What guards against sparks, chokes for both wires of a pair and the switches of
    /// a chip are none of them.
    parts: Vec<PartId>,
    end: PinRef,
}

pub fn check(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        for need in &f.d.def(id).needs {
            let Need::Series { pin, ohms } = *need else { continue };
            let (Some(net), true) = (p.pins[pin], is_used_so(f.d, id, pin)) else { continue };
            let Some(line) = line(f, id, net) else { continue };
            let wrong = match ohms {
                None => !line.parts.is_empty(),
                Some(range) => line.ohms < range.min || line.ohms > range.max,
            };
            if !wrong {
                continue;
            }
            let (name, end) = (f.d.pin_path(PinRef { part: id, pin }), f.d.pin_path(line.end));
            let there = if line.parts.is_empty() {
                "nothing".to_string()
            } else {
                let all: Vec<String> = line.parts.iter().map(|x| f.d.parts[*x].path.clone()).collect();
                format!("{} ({})", all.join(" and "), format_si(line.ohms, Unit::Ohm))
            };
            let (wanted, help) = match ohms {
                None => (
                    "nothing at all there, no resistor either".to_string(),
                    "join the two nets; a guard against sparks and a choke for both wires of the pair may stay".to_string(),
                ),
                Some(r) => {
                    let (least, most) = (format_si(r.min, Unit::Ohm), format_si(r.max, Unit::Ohm));
                    (
                        format!("{least} to {most} there"),
                        format!("a resistor in the line, close to the chip: `{name} -- r_line: Res(27ohm) -- ..`, of {least} to {most}")
                            .replace("27ohm", &format!("{}ohm", middle(r))),
                    )
                }
            };
            let text = format!("between {name} and {end} stands {there}; the maker wants {wanted}");
            out.push(f.about(Diag::error("C085", text), id).about(&name).help(help));
        }
    }
}

/// Of the values that are made, the one nearest to the middle, where the ends are some ten ohms.
fn middle(r: Range) -> f64 {
    const MADE: [f64; 24] =
        [1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1];
    let wanted = (r.min + r.max) / 2.0;
    let all = [1.0, 10.0, 100.0, 1000.0].iter().flat_map(|times| MADE.iter().map(move |v| (v * times * 10.0).round() / 10.0));
    all.min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs())).unwrap_or(wanted)
}

/// A pin that can be many things has to be a wire of a pair now: a controller may use it for a lamp.
fn is_used_so(d: &Design, part: PartId, pin: usize) -> bool {
    let pairs = |i: Interface| matches!(i, Interface::Usb | Interface::Usbfs);
    let mut can = d.def(part).functions.iter().filter(|g| pairs(g.interface));
    if !can.any(|g| g.maps.iter().any(|m| m.pins.iter().any(|p| p.contains(&pin)))) {
        return true;
    }
    d.functions.iter().any(|g| g.part == part && pairs(g.interface) && g.pins.iter().any(|(_, p)| *p == pin))
}

/// From a net along what conducts to the plug, or to the next chip that speaks the same; the way with the least in it.
fn line(f: &Facts, from: PartId, net: NetId) -> Option<Line> {
    let d = f.d;
    let ends = |net: NetId| {
        d.pins_on(net).map(|(r, _)| r).find(|r| {
            let def = d.def(r.part);
            let speaks =
                |p: &PortDef| matches!(p.interface, Interface::Usb | Interface::Usbfs) && p.roles.iter().any(|(_, pin)| *pin == r.pin);
            r.part != from
                && (matches!(def.class, PartClass::Connector | PartClass::Harness) || def.off_board || def.ports.iter().any(speaks))
        })
    };
    let mut open = BTreeMap::from([(net, (0.0, Vec::new()))]);
    let mut done = BTreeMap::new();
    while let Some(here) = open.iter().min_by(|a, b| (a.1.1.len(), a.1.0).partial_cmp(&(b.1.1.len(), b.1.0)).expect("finite")).map(|x| *x.0)
    {
        let (ohms, parts): (f64, Vec<PartId>) = open.remove(&here)?;
        if let Some(end) = ends(here) {
            return Some(Line { ohms, parts, end });
        }
        done.insert(here, ());
        for w in f.ways(here) {
            let def = d.def(w.part);
            if w.part == from || d.nets[w.to].kind != NetKind::Signal || done.contains_key(&w.to) {
                continue;
            }
            let choke = def.class == PartClass::Inductor && def.pins.len() > 2;
            let more = match w.element.kind {
                _ if choke => 0.0,
                ElementKind::Resistor => w.element.params["ohms"],
                ElementKind::Inductor => w.element.params.get("dcr").copied().unwrap_or(0.0),
                ElementKind::Switch => 0.0,
                _ => continue,
            };
            let mut with = parts.clone();
            // A bridge of no ohms is a piece of wire.
            if !choke && (more > 0.0 || w.element.kind == ElementKind::Inductor) && w.element.kind != ElementKind::Switch {
                with.push(w.part);
            }
            let found = (ohms + more, with);
            let better = open.get(&w.to).is_none_or(|old| (found.1.len(), found.0) < (old.1.len(), old.0));
            if better {
                open.insert(w.to, found);
            }
        }
    }
    None
}
