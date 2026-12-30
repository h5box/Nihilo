//! The loops of power stages in which the current jumps from one switch to the other within
//! nanoseconds: capacitor, two switches in series, a shunt if there is one, and back through
//! ground. Every millimetre of them rings, so their parts belong together. Which these are
//! follows from the netlist and from the models of the parts.

use super::model::pads_on;
use nihilo_geom::place;
use nihilo_ir::*;

/// A resistor above this between a stage and ground is no shunt.
pub const MOST_OHMS: f64 = 0.1;

/// A part of the loop, with its pads where the current comes in and where it leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub part: PartId,
    pub enter: Vec<usize>,
    pub leave: Vec<usize>,
}

/// One element that lets current pass from `upper` to `lower` or stops it.
#[derive(Clone, Copy)]
struct Switch {
    part: PartId,
    is_transistor: bool,
    upper: NetId,
    lower: NetId,
}

/// Every pair of switches with a capacitor that closes its loop, in the direction of the
/// current: capacitor, upper switch, lower switch, shunt.
pub fn rings(d: &Design, parts: &[PartId]) -> Vec<Vec<Stop>> {
    let all: Vec<Switch> = parts.iter().flat_map(|p| switches(d, *p)).collect();
    let mut taken = vec![false; d.parts.len()];
    let mut out = Vec::new();
    for high in all.iter().filter(|s| is_supply(d, s.upper) && d.nets[s.lower].kind != NetKind::Ground) {
        let closes = |low: &&Switch| {
            let across = low.upper == high.lower && low.part != high.part && (low.is_transistor || high.is_transistor);
            across && !taken[low.part] && ground_below(d, parts, low.lower).is_some()
        };
        let Some(low) = all.iter().find(closes).copied().filter(|_| !is_supply(d, high.lower) && !taken[high.part]) else { continue };
        let (shunt, ground) = ground_below(d, parts, low.lower).expect("the switch closes the loop");
        let Some(capacitor) = capacitor(d, parts, (high.upper, ground), [high.part, low.part], &taken) else { continue };
        for part in [high.part, low.part, capacitor] {
            taken[part] = true;
        }
        let stop =
            |part: PartId, from: NetId, to: NetId| Stop { part, enter: pads_on(d, part, Some(from)), leave: pads_on(d, part, Some(to)) };
        let mut ring =
            vec![stop(capacitor, ground, high.upper), stop(high.part, high.upper, high.lower), stop(low.part, low.upper, low.lower)];
        ring.extend(shunt.map(|r| stop(r, low.lower, ground)));
        out.push(ring);
    }
    out
}

pub fn is_supply(d: &Design, net: NetId) -> bool {
    d.nets[net].kind != NetKind::Ground && d.nets[net].volts.is_some_and(|v| v > 0.0)
}

fn net_of(d: &Design, part: PartId, node: &Node) -> Option<NetId> {
    if let Node::Pin(pin) = node { d.parts[part].pins[*pin] } else { None }
}

fn switches(d: &Design, part: PartId) -> impl Iterator<Item = Switch> + '_ {
    d.parts[part].elements.iter().filter_map(move |e| {
        let ends = match e.kind {
            ElementKind::Nmos => [0, 2],
            ElementKind::Pmos => [2, 0],
            ElementKind::Diode => [1, 0],
            _ => return None,
        };
        let [upper, lower] = ends.map(|i| net_of(d, part, &e.nodes[i]));
        let (upper, lower) = (upper?, lower?);
        (upper != lower).then_some(Switch { part, is_transistor: e.kind != ElementKind::Diode, upper, lower })
    })
}

/// The two nets and the value of a part that is one element of this kind.
pub fn single(d: &Design, part: PartId, kind: ElementKind, value: &str) -> Option<([NetId; 2], f64)> {
    let [e] = &d.parts[part].elements[..] else { return None };
    let nets = [net_of(d, part, e.nodes.first()?)?, net_of(d, part, e.nodes.get(1)?)?];
    (e.kind == kind).then_some((nets, *e.params.get(value)?))
}

/// The ground that a net is or that it reaches through a shunt, and the shunt.
fn ground_below(d: &Design, parts: &[PartId], net: NetId) -> Option<(Option<PartId>, NetId)> {
    let is_ground = |net: NetId| d.nets[net].kind == NetKind::Ground;
    if is_ground(net) {
        return Some((None, net));
    }
    d.pins_on(net).filter(|(r, _)| parts.contains(&r.part)).find_map(|(r, _)| {
        let ([a, b], ohms) = single(d, r.part, ElementKind::Resistor, "ohms")?;
        let far = if a == net { b } else { a };
        (ohms <= MOST_OHMS && is_ground(far)).then_some((Some(r.part), far))
    })
}

/// The capacitor between these nets that a loop gets for its own: one that the source puts
/// at its switches, else one that is not wished to be elsewhere; the smallest, which is the
/// quickest. One that has a loop already takes a second only if there is no other.
fn capacitor(d: &Design, parts: &[PartId], (supply, ground): (NetId, NetId), switches: [PartId; 2], taken: &[bool]) -> Option<PartId> {
    let across =
        |p: &PartId| single(d, *p, ElementKind::Capacitor, "farads").is_some_and(|(n, _)| n == [supply, ground] || n == [ground, supply]);
    let near =
        |p: PartId| d.parts[p].hints.iter().filter_map(|h| if let PlacementHint::Near { part, .. } = h { Some(*part) } else { None });
    let here = |p: PartId| near(p).any(|n| switches.contains(&n));
    let size = |p: PartId| d.footprint(p).courtyard.width() * d.footprint(p).courtyard.height();
    let free = parts.iter().copied().filter(across).filter(|p| here(*p) || near(*p).next().is_none());
    let rank = |p: PartId| (taken[p], !here(p), place::fixed(d, p).is_some());
    free.min_by(|a, b| rank(*a).cmp(&rank(*b)).then(size(*a).total_cmp(&size(*b))).then(a.cmp(b)))
}
