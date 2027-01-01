//! The mistakes of an assembly line: which ones a board can have, and what
//! each does to the circuit.

use nihilo_geom::{Rect, Shape, place};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// Solder joins two pads over this much bare board, mm. Reflowed paste rarely
/// gets beyond 1 mm; solder that a wave or an iron leaves on the leads of a
/// SOT-23 does.
const REACH_MM: f64 = 1.4;
/// A lead that stands this far off the middle of a pad misses it, mm.
const MISS_MM: f64 = 0.35;
/// Resistance of a blob of solder.
const BRIDGE_OHMS: f64 = 0.05;
/// Supply voltage that no chip ever gets.
const NEVER: f64 = 1e6;
/// Path of the part that [`join`] adds.
pub const BRIDGE: &str = "~bridge";

/// Copper that solder is put on.
struct Land {
    pin: PinRef,
    shape: Shape,
    bounds: Rect,
    layers: &'static [Face],
}

fn lands(d: &Design, l: &Layout) -> Vec<Land> {
    let mut all = Vec::new();
    for p in &l.placements {
        for pad in &d.footprint(p.part).pads {
            let (Some(pin), layers) = (d.pad_pin(p.part, pad), p.pad_faces(pad)) else { continue };
            // Nothing is soldered to a test point.
            if layers.is_empty() || d.def(p.part).class == PartClass::TestPoint {
                continue;
            }
            let shape = place::pad(p, pad);
            all.push(Land { pin, bounds: shape.bounds(), shape, layers });
        }
    }
    all
}

/// Pads with nothing between them that solder can join, as pairs of pins in the
/// order of the parts: no third pad on the same side of the board is closer to
/// both than they are to each other.
pub fn neighbours(d: &Design, l: &Layout) -> Vec<(PinRef, PinRef)> {
    let lands = lands(d, l);
    let mut near: Vec<Vec<(usize, f64)>> = vec![Vec::new(); lands.len()];
    for (i, a) in lands.iter().enumerate() {
        let room = a.bounds.grown(REACH_MM);
        for (j, b) in lands.iter().enumerate().skip(i + 1) {
            if !room.touches(&b.bounds) || !a.layers.iter().any(|x| b.layers.contains(x)) {
                continue;
            }
            let gap = a.shape.distance(&b.shape);
            if gap <= REACH_MM {
                near[i].push((j, gap));
                near[j].push((i, gap));
            }
        }
    }
    let gap_to = |i: usize, j: usize| near[i].iter().find(|(k, _)| *k == j).map_or(f64::INFINITY, |(_, gap)| *gap);
    let mut pairs = Vec::new();
    for (i, around) in near.iter().enumerate() {
        for (j, gap) in around.iter().filter(|(j, _)| *j > i) {
            let between = around.iter().any(|(k, other)| *other < *gap && gap_to(*j, *k) < *gap && lies_beside(&lands, i, *j, *k));
            let (a, b) = (lands[i].pin, lands[*j].pin);
            if !between && a != b {
                pairs.push((a.min(b), a.max(b)));
            }
        }
    }
    pairs.sort();
    pairs.dedup();
    pairs
}

/// Whether solder between `i` and `j` would also touch `k`: they share a side of
/// the board.
fn lies_beside(lands: &[Land], i: usize, j: usize, k: usize) -> bool {
    lands[k].layers.iter().any(|x| lands[i].layers.contains(x) && lands[j].layers.contains(x))
}

/// Everything that can go wrong with one board, one at a time: parts missing,
/// parts turned around, joints open, neighbouring pads bridged.
pub fn faults(d: &Design, l: &Layout) -> Vec<Fault> {
    let fitted: Vec<PartId> = d.real_parts().map(|(id, _)| id).filter(|id| d.def(*id).class != PartClass::TestPoint).collect();
    let mut all: Vec<Fault> = fitted.iter().map(|&part| Fault::Missing { part }).collect();
    all.extend(fitted.iter().filter(|p| turned(d, **p).is_some()).map(|&part| Fault::Reversed { part }));
    for &part in &fitted {
        let wired = d.parts[part].pins.iter().enumerate().filter(|(_, net)| net.is_some());
        all.extend(wired.map(|(pin, _)| Fault::Open { pin: PinRef { part, pin } }));
    }
    let net = |r: PinRef| d.parts[r.part].pins[r.pin];
    let differ = |a: PinRef, b: PinRef| net(a).is_none() || net(a) != net(b);
    all.extend(neighbours(d, l).into_iter().filter(|(a, b)| differ(*a, *b)).map(|(a, b)| Fault::Bridge { a, b }));
    all
}

/// For every pin the pins whose pads its leads stand on after half a turn. None
/// if it does not matter which way round the part is, or if it does not go in.
fn turned(d: &Design, part: PartId) -> Option<Vec<Vec<usize>>> {
    let def = d.def(part);
    if matches!(def.class, PartClass::Connector | PartClass::Switch) {
        return None;
    }
    let copper: Vec<&Pad> = d.footprint(part).pads.iter().filter(|p| p.kind.is_land()).collect();
    let middle = Rect::around(copper.iter().map(|p| (p.x, p.y)))?;
    let (cx, cy) = (middle.min.0 + middle.max.0, middle.min.1 + middle.max.1);
    let mut lands_on = vec![Vec::new(); def.pins.len()];
    for lead in &copper {
        let (x, y) = (cx - lead.x, cy - lead.y);
        let pad = copper.iter().find(|p| (p.x - x).abs() <= MISS_MM && (p.y - y).abs() <= MISS_MM);
        if pad.is_none() && lead.kind == PadKind::Tht {
            return None;
        }
        let (Some(from), Some(to)) = (d.pad_pin(part, lead), pad.and_then(|p| d.pad_pin(part, p))) else { continue };
        if !lands_on[from.pin].contains(&to.pin) {
            lands_on[from.pin].push(to.pin);
        }
    }
    (!symmetrical(d, part, &lands_on)).then_some(lands_on)
}

/// The part does the same when its pins are swapped like this.
fn symmetrical(d: &Design, part: PartId, lands_on: &[Vec<usize>]) -> bool {
    let p = &d.parts[part];
    if lands_on.iter().enumerate().all(|(pin, to)| to.len() == 1 && p.pins[to[0]] == p.pins[pin]) {
        return true;
    }
    if d.def(part).behavior.is_some() || lands_on.iter().any(|to| to.len() != 1) {
        return false;
    }
    let ends = |e: &Element, swapped: bool| {
        let mut nodes: Vec<String> = e.nodes.iter().map(|n| node_name(n, swapped.then_some(lands_on))).collect();
        if matches!(e.kind, ElementKind::Resistor | ElementKind::Capacitor | ElementKind::Inductor | ElementKind::Switch) {
            nodes.sort();
        }
        (e.kind.name(), nodes, e.params.iter().map(|(k, v)| (k.clone(), v.to_bits())).collect::<Vec<_>>())
    };
    let all = |swapped| {
        let mut all: Vec<_> = p.elements.iter().map(|e| ends(e, swapped)).collect();
        all.sort();
        all
    };
    all(false) == all(true)
}

fn node_name(n: &Node, lands_on: Option<&[Vec<usize>]>) -> String {
    match (n, lands_on) {
        (Node::Pin(pin), Some(to)) => format!("pin {}", to[*pin][0]),
        (Node::Pin(pin), None) => format!("pin {pin}"),
        (Node::Internal(name), _) => format!("inside {name}"),
    }
}

/// The design of a board with this fault.
pub fn damaged(good: &Design, fault: Fault) -> Design {
    let mut d = good.clone();
    match fault {
        Fault::Missing { part } => {
            for pin in 0..d.parts[part].pins.len() {
                disconnect(&mut d, PinRef { part, pin });
            }
        }
        Fault::Open { pin } => disconnect(&mut d, pin),
        Fault::Reversed { part } => reverse(&mut d, part),
        Fault::Bridge { a, b } => {
            // Solder on a contact that leads nowhere is no part of the circuit.
            if [a, b].iter().all(|r| d.parts[r.part].pins[r.pin].is_some() || works(&d, *r)) {
                let (a, b) = (net_of(&mut d, a), net_of(&mut d, b));
                join(&mut d, a, b);
            }
        }
    }
    isolate(&mut d);
    starve(&mut d, good);
    d
}

/// Takes a pin off its net. What is plugged into a connector goes with it.
fn disconnect(d: &mut Design, r: PinRef) {
    let Some(net) = d.parts[r.part].pins[r.pin] else { return };
    let contacts = |d: &Design, class| d.pins_on(net).filter(|(p, _)| d.def(p.part).class == class).map(|(p, _)| p).collect::<Vec<_>>();
    let cable = match contacts(d, PartClass::Connector)[..] {
        [only] if only == r => contacts(d, PartClass::Harness),
        // Of two contacts of a socket that turn both ways round the cable has one.
        _ => contacts(d, PartClass::Harness)
            .into_iter()
            .filter(|h| d.plugged(*h).count() > 0 && d.plugged(*h).all(|real| real == r))
            .collect(),
    };
    unwire(d, r);
    if !cable.is_empty() {
        let end = add_net(d, format!("~{}", d.pin_path(r)));
        for pin in cable.into_iter().chain([r]) {
            unwire(d, pin);
            wire(d, pin, end);
        }
    }
}

fn reverse(d: &mut Design, part: PartId) {
    let Some(lands_on) = turned(d, part) else { return };
    let nets = d.parts[part].pins.clone();
    for pin in 0..nets.len() {
        unwire(d, PinRef { part, pin });
    }
    for (pin, pads) in lands_on.iter().enumerate() {
        let mut to = pads.iter().filter_map(|p| nets[*p]);
        let Some(first) = to.next() else { continue };
        wire(d, PinRef { part, pin }, first);
        for other in to.filter(|n| *n != first).collect::<Vec<_>>() {
            join(d, first, other);
        }
    }
}

/// A part of which a single pin is left carries no current: it is as if it were
/// not there. This makes one circuit of faults that come to the same.
fn isolate(d: &mut Design) {
    for part in 0..d.parts.len() {
        let wired: Vec<usize> = (0..d.parts[part].pins.len()).filter(|p| d.parts[part].pins[*p].is_some()).collect();
        if let ([pin], false, true) = (&wired[..], d.def(part).is_virtual(), d.parts[part].pins.len() > 1) {
            unwire(d, PinRef { part, pin: *pin });
        }
    }
}

/// Chips whose supply or ground is not where it belongs stay off. Their signals
/// would feed them through the protection diodes up to the voltage at which they
/// start, down again by what they draw then, and so on, some million times a second.
fn starve(d: &mut Design, good: &Design) {
    for (part, p) in good.parts.iter().enumerate() {
        let def = good.def(part);
        let Some(supply) = def.behavior.as_ref().and_then(|b| b.supply) else { continue };
        let now = &d.parts[part].pins;
        let kept = |pin: usize| now[pin].is_some() && now[pin] == p.pins[pin];
        let mut grounds = (0..now.len()).filter(|pin| def.pins[*pin].kind == PinKind::Ground);
        if !kept(supply) || !grounds.any(kept) {
            let mut off = def.clone();
            off.behavior.iter_mut().for_each(|b| b.supply_on = NEVER);
            d.defs.push(off);
            d.parts[part].def = d.defs.len() - 1;
        }
    }
}

/// Whether [`starve`] has switched this chip off.
pub fn starved(d: &Design, part: PartId) -> bool {
    d.def(part).behavior.as_ref().is_some_and(|b| b.supply_on >= NEVER)
}

pub fn unwire(d: &mut Design, r: PinRef) {
    if let Some(net) = d.parts[r.part].pins[r.pin].take() {
        d.nets[net].pins.retain(|p| *p != r);
    }
}

pub fn wire(d: &mut Design, r: PinRef, net: NetId) {
    d.parts[r.part].pins[r.pin] = Some(net);
    d.nets[net].pins.push(r);
}

pub fn add_net(d: &mut Design, name: String) -> NetId {
    d.nets.push(Net { name, kind: NetKind::Signal, volts: None, class: NetClass::default(), pins: Vec::new(), origin: None });
    d.nets.len() - 1
}

/// The net of a pin; one that has none gets its own.
fn net_of(d: &mut Design, r: PinRef) -> NetId {
    d.parts[r.part].pins[r.pin].unwrap_or_else(|| {
        let net = add_net(d, format!("~{}", d.pin_path(r)));
        wire(d, r, net);
        net
    })
}

/// Solder between two nets.
fn join(d: &mut Design, a: NetId, b: NetId) {
    resistor(d, BRIDGE, a.min(b), a.max(b), BRIDGE_OHMS);
}

/// Joins two nets by a resistor that no source mentions.
pub fn resistor(d: &mut Design, name: &str, a: NetId, b: NetId, ohms: f64) {
    let pins = vec![PinDef::new("A", "1", PinKind::Passive), PinDef::new("B", "2", PinKind::Passive)];
    let params = BTreeMap::from([("ohms".to_string(), ohms), ("tc".to_string(), 0.0)]);
    let nodes = vec![Node::Pin(0), Node::Pin(1)];
    let r = Element { name: "r".into(), kind: ElementKind::Resistor, nodes, params, bind: BTreeMap::new() };
    let part = add_part(d, name, extra_def(name, pins), vec![r]);
    wire(d, PinRef { part, pin: 0 }, a);
    wire(d, PinRef { part, pin: 1 }, b);
}

/// Holds a net at so many volts against ground, from behind so many ohms, by something that stands beside the board and that no source mentions.
pub fn hold(d: &mut Design, net: NetId, volts: f64, ohms: f64) {
    beside(d, "~hold", ElementKind::Supply, net, [("volts", volts), ("ohms", ohms)]);
}

/// Takes so many amperes from a net to ground as soon as it has so many volts, and in proportion less below.
/// Returns the part that does.
pub fn load(d: &mut Design, net: NetId, amps: f64, volts: f64) -> PartId {
    // At the end of a lead: what stands on the net itself counts as the board's own, not as taken from it.
    let end = add_net(d, format!("~end{}", d.nets.len()));
    resistor(d, "~lead", net, end, BRIDGE_OHMS);
    beside(d, "~load", ElementKind::Load, end, [("amps", amps), ("volts_min", volts)])
}

fn beside(d: &mut Design, name: &str, kind: ElementKind, net: NetId, params: [(&str, f64); 2]) -> PartId {
    let pins = vec![PinDef::new("P", "1", PinKind::Passive), PinDef::new("N", "2", PinKind::Passive)];
    let params = params.map(|(p, v)| (p.to_string(), v)).into();
    let e = Element { name: "e".into(), kind, nodes: vec![Node::Pin(0), Node::Pin(1)], params, bind: BTreeMap::new() };
    let (part, ground) = (add_part(d, name, extra_def(name, pins), vec![e]), d.ground);
    wire(d, PinRef { part, pin: 0 }, net);
    wire(d, PinRef { part, pin: 1 }, ground);
    part
}

/// Adds a part behind all others, so that no number changes. Its pins are free.
pub fn add_part(d: &mut Design, path: &str, def: PartDef, elements: Vec<Element>) -> PartId {
    let pins = vec![None; def.pins.len()];
    d.defs.push(def);
    d.parts.push(Part {
        path: format!("{path}{}", d.parts.len()),
        refdes: String::new(),
        def: d.defs.len() - 1,
        value: None,
        pins,
        source: Sourcing::default(),
        footprint: 0,
        elements,
        params: BTreeMap::new(),
        options: BTreeMap::new(),
        hints: Vec::new(),
        origin: None,
        inferred: None,
    });
    d.parts.len() - 1
}

/// The part does something at this pin, or a plug brings it out, where a meter gets at it.
fn works(d: &Design, r: PinRef) -> bool {
    let modelled = |e: &Element| e.nodes.contains(&Node::Pin(r.pin));
    let def = d.def(r.part);
    let brought_out = def.class == PartClass::Connector && !def.is_virtual();
    brought_out || d.parts[r.part].elements.iter().any(modelled) || (def.behavior.is_some() && def.pins[r.pin].kind != PinKind::NoConnect)
}

/// What tells one damaged circuit from another: which pins hang together.
pub fn wiring(d: &Design) -> Vec<Vec<PinRef>> {
    let mut nets: Vec<Vec<PinRef>> = d.nets.iter().map(|n| n.pins.iter().copied().filter(|r| works(d, *r)).collect()).collect();
    nets.iter_mut().for_each(|pins| pins.sort());
    nets
}

/// Whether the person who is asked at this step sees that the part is missing.
pub fn absent(action: &TestAction, fault: Fault) -> bool {
    matches!((action, fault), (TestAction::Operator { fitted, .. }, Fault::Missing { part }) if fitted.contains(&part))
}

/// Whether the fault is one. Solder between two free pins of chips is none, and neither
/// is solder at a pin that ends inside its package. No simulation knows what is plugged
/// into the finished device, so everything at a connector counts.
pub fn matters(d: &Design, fault: Fault) -> bool {
    let Fault::Bridge { a, b } = fault else { return true };
    let ends_inside = |r: PinRef| d.def(r.part).pins[r.pin].kind == PinKind::NoConnect;
    let free = |r: PinRef| d.parts[r.part].pins[r.pin].is_none() && d.def(r.part).class != PartClass::Connector;
    !(ends_inside(a) || ends_inside(b) || free(a) && free(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    /// Read off the drawings of the footprints. Pins are counted from 0.
    #[test]
    fn half_a_turn() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
        let d = compile(&Project::load(&root).unwrap()).design.unwrap();
        let on = |path: &str| turned(&d, d.part_by_path(path).unwrap_or_else(|| panic!("no {path}")));
        let pads = |to: &[Option<usize>]| Some(to.iter().map(|pad| Vec::from_iter(*pad)).collect::<Vec<_>>());
        // Two rows of ten, numbered round the chip: 1 comes to lie on 11.
        assert_eq!(on("mcu"), pads(&(0..20).map(|pin| Some((pin + 10) % 20)).collect::<Vec<_>>()));
        // Leads 1 2 3 on one side, 4 5 on the other: 1 on 4, 3 on 5, 2 on nothing.
        assert_eq!(on("usb.ldo"), pads(&[Some(3), None, Some(4), Some(0), Some(2)]));
        // Two and one: each between two pads.
        assert_eq!(on("buzzer.q"), pads(&[None; 3]));
        // One in each corner, and four in a row.
        assert_eq!(on("env"), pads(&[Some(2), Some(3), Some(0), Some(1)]));
        assert_eq!(on("oled"), pads(&[Some(3), Some(2), Some(1), Some(0)]));
        // A resistor works either way round, and nobody turns plugs and buttons.
        for path in ["rled", "usb.j", "link", "sw"] {
            assert_eq!(on(path), None, "{path}");
        }
    }
}
