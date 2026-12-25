//! How far the gate of a transistor gets from its source, by what resistors, other transistors and pins can do to it.

use crate::facts::Facts;
use crate::load::sources;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// What lies between a source and its supply is a shunt, and loses nothing that counts here.
const SHUNT_OHMS: f64 = 1.0;
/// A bipolar transistor that is on.
const SATURATED_OHMS: f64 = 10.0;
/// Forward across a diode.
const FORWARD_VOLTS: f64 = 0.8;

pub fn check(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        let Some(max) = f.d.def(id).ratings.gate_volts else { continue };
        let mut told = BTreeSet::new();
        for e in p.elements.iter().filter(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos)) {
            let net = |i: usize| match e.nodes[i] {
                Node::Pin(pin) => p.pins[pin],
                Node::Internal(_) => None,
            };
            let (Some(gate), Some(source)) = (net(1), net(2)) else { continue };
            if gate == source || !told.insert((gate, source)) {
                continue;
            }
            let Some(at) = stands(f, source) else { continue };
            let Some((level, by)) = reach(f, id, gate).into_iter().max_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs())) else {
                continue;
            };
            let across = (level - at).abs();
            if across > max * (1.0 + 1e-6) {
                let show = |v| format_si(v, Unit::Volt);
                let through = by.map_or(String::new(), |by| format!(" through {by}"));
                let text = format!(
                    "the gate of {} gets to {}{through} while its source is at {}: {} between them, and it bears {}",
                    f.path(id),
                    show(level),
                    show(at),
                    show(across),
                    show(max)
                );
                let help = "let two resistors share the voltage, or put a Zener diode between gate and source and a resistor in front of them; or take a transistor that bears more";
                out.push(f.about(Diag::error("C073", text).help(help), id).about(&f.d.nets[gate].name));
            }
        }
    }
}

/// The voltage of a net that has one, straight or behind a shunt.
fn stands(f: &Facts, net: NetId) -> Option<f64> {
    let known = |n: NetId| if f.d.nets[n].kind == NetKind::Ground { Some(0.0) } else { f.d.nets[n].volts };
    known(net).or_else(|| f.resistors(net).filter(|(_, ohms, _)| *ohms <= SHUNT_OHMS).find_map(|(.., to)| known(to)))
}

/// A way from one of the nets around a gate to a known voltage.
struct Leg {
    at: usize,
    volts: f64,
    siemens: f64,
    by: PartId,
}

/// The levels that a gate can have: with nothing but its resistors, and with each of the others on by itself. Empty where a
/// chip holds it in a way that its package does not tell.
fn reach(f: &Facts, own: PartId, gate: NetId) -> Vec<(f64, Option<String>)> {
    if let Some(volts) = stands_alone(f, gate) {
        return vec![(volts, None)];
    }
    let mut nets = vec![gate];
    let (mut fixed, mut links, mut optional) = (Vec::new(), Vec::new(), Vec::new());
    let mut at = 0;
    while let Some(&net) = nets.get(at) {
        // The output of a gate driver is a passive pin with a model of its own behind it.
        let chip = |part: PartId| {
            matches!(
                f.d.def(part).class,
                PartClass::Other | PartClass::Logic | PartClass::Regulator | PartClass::Module | PartClass::Mcu | PartClass::Battery
            )
        };
        let untold = |r: PinRef, p: &PinDef| match p.kind {
            PinKind::Analog | PinKind::PowerOut => !f.d.def(r.part).is_virtual(),
            PinKind::Passive => chip(r.part),
            _ => false,
        };
        let holds = |r: PinRef, p: &PinDef| r.part != own && untold(r, p);
        if f.d.pins_on(net).any(|(r, p)| holds(r, p)) {
            return Vec::new();
        }
        for w in f.ways(net) {
            let ohms = match w.element.kind {
                ElementKind::Resistor if !w.element.bind.contains_key("ohms") => w.element.params["ohms"],
                ElementKind::Inductor => w.element.params["dcr"],
                ElementKind::Nmos | ElementKind::Pmos if w.part == own => continue,
                ElementKind::Nmos | ElementKind::Pmos | ElementKind::Switch | ElementKind::Npn | ElementKind::Pnp => {
                    let ohms = match w.element.kind {
                        ElementKind::Switch => w.element.params["ron"],
                        ElementKind::Npn | ElementKind::Pnp => SATURATED_OHMS,
                        _ => w.element.params["rds"],
                    };
                    for high in [false, true] {
                        for p in sources(f, w.to, high, w.part, 2) {
                            optional.push(Leg { at, volts: p.volts, siemens: 1.0 / (p.ohms + ohms).max(1e-3), by: w.part });
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            let siemens = 1.0 / ohms.max(1e-3);
            if let Some(volts) = stands_alone(f, w.to) {
                fixed.push(Leg { at, volts, siemens, by: w.part });
            } else {
                let to = nets.iter().position(|n| *n == w.to).unwrap_or_else(|| {
                    nets.push(w.to);
                    nets.len() - 1
                });
                // Seen from both ends, and counted from one.
                if to > at {
                    links.push((at, to, siemens));
                }
            }
        }
        for high in [false, true] {
            for p in sources(f, net, high, own, 0) {
                let Some(pin) = p.pin else { continue };
                optional.push(Leg { at, volts: p.volts, siemens: 1.0 / p.ohms.max(1e-3), by: pin.part });
            }
        }
        at += 1;
    }
    let alone = [(level(nets.len(), &fixed, &links, None), None)].into_iter();
    let each = optional.iter().map(|leg| (level(nets.len(), &fixed, &links, Some(leg)), Some(f.path(leg.by).to_string())));
    alone.chain(each).filter_map(|(v, by)| Some((clamped(f, gate, v?), by))).collect()
}

fn stands_alone(f: &Facts, net: NetId) -> Option<f64> {
    if f.d.nets[net].kind == NetKind::Ground { Some(0.0) } else { f.d.nets[net].volts }
}

/// The voltage of the first of so many nets that resistors join with each other and with known voltages. None if nothing
/// leads there.
fn level(nets: usize, fixed: &[Leg], links: &[(usize, usize, f64)], on: Option<&Leg>) -> Option<f64> {
    // What nothing holds is held by next to nothing at 0 V, so that the equations have a solution.
    const NOTHING: f64 = 1e-15;
    let mut rows: Vec<Vec<f64>> = (0..nets).map(|i| (0..=nets).map(|j| if i == j { NOTHING } else { 0.0 }).collect()).collect();
    for leg in fixed.iter().chain(on) {
        rows[leg.at][leg.at] += leg.siemens;
        rows[leg.at][nets] += leg.siemens * leg.volts;
    }
    for &(a, b, siemens) in links {
        rows[a][a] += siemens;
        rows[b][b] += siemens;
        rows[a][b] -= siemens;
        rows[b][a] -= siemens;
    }
    // Whether anything holds the first net: go along the links.
    let mut seen = BTreeSet::from([0]);
    while let Some(next) = links.iter().find_map(|&(a, b, _)| match (seen.contains(&a), seen.contains(&b)) {
        (true, false) => Some(b),
        (false, true) => Some(a),
        _ => None,
    }) {
        seen.insert(next);
    }
    if !fixed.iter().chain(on).any(|leg| seen.contains(&leg.at)) {
        return None;
    }
    // The matrix is that of a network of resistors: its diagonal is the largest of each column.
    for i in (1..nets).rev() {
        let row = rows[i].clone();
        for upper in &mut rows[..i] {
            let share = upper[i] / row[i];
            for (x, y) in upper.iter_mut().zip(&row) {
                *x -= share * y;
            }
        }
    }
    Some(rows[0][nets] / rows[0][0])
}

/// What diodes between the gate and a known voltage leave of a level: a Zener diode holds it at its breakdown.
fn clamped(f: &Facts, gate: NetId, level: f64) -> f64 {
    let (mut least, mut most) = (f64::NEG_INFINITY, f64::INFINITY);
    for w in f.ways(gate).into_iter().filter(|w| w.element.kind == ElementKind::Diode) {
        let Some(there) = stands(f, w.to) else { continue };
        let breaks = Some(w.element.params["bv"]).filter(|v| *v > 0.0).unwrap_or(f64::INFINITY);
        // `forward`: the gate is at the anode.
        let (down, up) = if w.forward { (breaks, FORWARD_VOLTS) } else { (FORWARD_VOLTS, breaks) };
        (least, most) = (least.max(there - down), most.min(there + up));
    }
    if least > most { level } else { level.clamp(least, most) }
}
