//! A cable with two wires exchanged. Between the harness and the contacts of the
//! device go switches, so that one image can be wired right and wrong while it runs.

use super::attack::Move;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// Metal on metal.
const CLOSED_OHMS: f64 = 0.01;
const OPEN_OHMS: f64 = 1e9;

/// Two contacts of one connector that may be mixed up.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub names: (String, String),
    pub nets: (NetId, NetId),
}

/// Neighbours on connectors that do not say by their shape what goes where. A wire
/// exchanged with ground is a short to ground, and has an attack of its own.
pub fn pairs(d: &Design) -> Vec<Pair> {
    let mut out: Vec<Pair> = Vec::new();
    for (part, p) in d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Connector) {
        if d.def(part).ports.iter().any(|x| x.interface == Interface::Usb) {
            continue;
        }
        let contacts: Vec<(String, NetId)> = p
            .pins
            .iter()
            .enumerate()
            .filter_map(|(pin, net)| Some((d.pin_path(PinRef { part, pin }), net.filter(|n| *n != d.ground)?)))
            .collect();
        for w in contacts.windows(2) {
            let ((a, na), (b, nb)) = (&w[0], &w[1]);
            let used = |net: NetId| d.pins_on(net).any(|(r, _)| d.def(r.part).is_virtual());
            if na != nb && (used(*na) || used(*nb)) && !out.iter().any(|x| x.nets == (*na, *nb)) {
                out.push(Pair { names: (a.clone(), b.clone()), nets: (*na, *nb) });
            }
        }
    }
    out
}

/// The design with switches in the cable; None when nothing can be mixed up.
pub fn with_switches(d: &Design) -> Option<Design> {
    let mut nets: Vec<NetId> = pairs(d).into_iter().flat_map(|p| [p.nets.0, p.nets.1]).collect();
    nets.sort_unstable();
    nets.dedup();
    let model = d.parts.iter().find(|p| d.defs[p.def].is_virtual()).filter(|_| !nets.is_empty())?;
    let mut design = d.clone();
    let (part, def) = (switches(d), design.defs.len());

    let pin = |name: String| PinDef { name, kind: PinKind::Passive, ..bare_pin() };
    let mut crossing = PartDef { name: "Crossing".into(), ..d.defs[model.def].clone() };
    crossing.pins = nets.iter().flat_map(|n| [pin(format!("CABLE{n}")), pin(format!("CONTACT{n}"))]).collect();
    crossing.ports.clear();
    crossing.stimuli.clear();
    crossing.behavior = None;
    crossing.needs.clear();
    crossing.through = None;
    design.defs.push(crossing);

    let mut pins = Vec::new();
    for (i, net) in nets.iter().enumerate() {
        // Whatever of the harness was on the contact is now on the cable.
        let (cable, mine): (Vec<PinRef>, Vec<PinRef>) = design.nets[*net].pins.iter().partition(|r| design.def(r.part).is_virtual());
        let new = design.nets.len();
        for r in &cable {
            design.parts[r.part].pins[r.pin] = Some(new);
        }
        let end = |pin| PinRef { part, pin };
        design.nets[*net].pins = mine.into_iter().chain([end(2 * i + 1)]).collect();
        design.nets.push(Net {
            name: format!("cable.{}", d.nets[*net].name),
            kind: NetKind::Signal,
            volts: None,
            pins: cable.into_iter().chain([end(2 * i)]).collect(),
            origin: None,
        });
        pins.extend([Some(new), Some(*net)]);
    }
    let mut elements = Vec::new();
    for (i, a) in nets.iter().enumerate() {
        for (j, b) in nets.iter().enumerate() {
            let wanted = i == j || pairs(d).iter().any(|p| p.nets == (*a, *b) || p.nets == (*b, *a));
            if wanted {
                elements.push(switch(name(*a, *b), 2 * i, 2 * j + 1, i == j));
            }
        }
    }
    design.parts.push(Part {
        path: PATH.into(),
        refdes: "X99".into(),
        def,
        pins,
        elements,
        params: BTreeMap::new(),
        options: BTreeMap::new(),
        hints: Vec::new(),
        origin: None,
        inferred: None,
        value: None,
        ..model.clone()
    });
    Some(design)
}

/// No part of a device can have this path.
const PATH: &str = "(crossing)";

/// The part they are in comes after all others.
fn switches(d: &Design) -> PartId {
    d.parts.len()
}

/// What makes the wires of a pair change places, or go back.
pub fn exchange(d: &Design, p: &Pair, crossed: bool) -> Vec<Move> {
    let (part, (a, b)) = (switches(d), p.nets);
    let set = |from, to, closed: bool| Move::Param { part, element: name(from, to), param: "closed".into(), value: f64::from(closed) };
    // Open first: for a moment nothing is connected, as with real wires.
    let (open, close) = if crossed { ([(a, a), (b, b)], [(a, b), (b, a)]) } else { ([(a, b), (b, a)], [(a, a), (b, b)]) };
    open.into_iter().map(|(f, t)| set(f, t, false)).chain(close.into_iter().map(|(f, t)| set(f, t, true))).collect()
}

fn name(from: NetId, to: NetId) -> String {
    format!("s{from}_{to}")
}

fn switch(name: String, a: usize, b: usize, closed: bool) -> Element {
    let params = [("ron", CLOSED_OHMS), ("roff", OPEN_OHMS), ("closed", f64::from(closed))];
    Element {
        name,
        kind: ElementKind::Switch,
        nodes: vec![Node::Pin(a), Node::Pin(b)],
        params: params.map(|(k, v)| (k.to_string(), v)).into(),
        bind: BTreeMap::new(),
    }
}

fn bare_pin() -> PinDef {
    PinDef {
        name: String::new(),
        pads: Vec::new(),
        kind: PinKind::Passive,
        supply: None,
        operating: None,
        absolute: None,
        absolute_over_supply: None,
        vih: None,
        vil: None,
        drive_ohms: None,
        pull_ohms: None,
        max_amps: None,
        leakage_amps: None,
        clamp_max_amps: None,
        farads: None,
        required: false,
    }
}
