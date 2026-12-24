//! What is wrong with a machine before anything runs: cables, supplies, joints.
//!
//! Its devices are checked one by one with [`check`](crate::check). Here is only what no
//! device can know of itself.

use crate::facts::Facts;
use nihilo_ir::machine::*;
use nihilo_ir::*;
// The physical one, not a device of a machine.
use nihilo_ir::Unit;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Voltages of two boards that are meant to be the same differ by no more than this.
const ALIKE: f64 = 0.1;

/// A net of one unit.
pub type Place = (UnitId, NetId);

pub fn check_machine(m: &Machine) -> Diags {
    let mut out = Diags::default();
    let w = Wiring::new(m, None);
    ends(m, &mut out);
    grounds(m, &w, &mut out);
    levels(m, &w, &mut out);
    supplies(m, &w, &mut out);
    benches(m, &mut out);
    bodies(m, &mut out);
    held(m, &mut out);
    crate::bus::buses(m, &w, &mut out);
    crate::stop::stops(m, &mut out);
    out.0.sort_by_key(|d| std::cmp::Reverse(d.severity));
    out
}

/// Which nets of different units are one, joined by cables.
pub struct Wiring {
    /// Each net that a wire comes to, with all it is one with, itself included.
    pub groups: Vec<BTreeSet<Place>>,
}

pub fn ends_of(m: &Machine, c: &Cable, w: &Wire) -> [Option<Place>; 2] {
    [(c.from, w.from), (c.to, w.to)].map(|((unit, part), pin)| Some((unit, m.design(unit).parts[part].pins[pin]?)))
}

fn kind(m: &Machine, p: Place) -> NetKind {
    m.design(p.0).nets[p.1].kind
}

pub fn contact(m: &Machine, (unit, part): (UnitId, PartId), pin: usize) -> String {
    format!("{}/{}", m.units[unit].name, m.design(unit).pin_path(PinRef { part, pin }))
}

impl Wiring {
    /// `without` this wire of this cable.
    pub fn new(m: &Machine, without: Option<(usize, usize)>) -> Wiring {
        let mut groups: Vec<BTreeSet<Place>> = Vec::new();
        for (i, c) in m.cables.iter().enumerate() {
            for (_, w) in c.wires.iter().enumerate().filter(|(k, _)| without != Some((i, *k))) {
                let [Some(a), Some(b)] = ends_of(m, c, w) else { continue };
                let mut one = BTreeSet::from([a, b]);
                groups.retain(|g| {
                    let joined = g.contains(&a) || g.contains(&b);
                    if joined {
                        one.extend(g.iter().copied());
                    }
                    !joined
                });
                groups.push(one);
            }
        }
        groups.sort();
        Wiring { groups }
    }
}

fn about(m: &Machine, d: Diag, c: &Cable) -> Diag {
    let names = [c.from.0, c.to.0].map(|u| m.units[u].name.clone());
    let d = d.at_opt(c.origin.as_ref()).about(&c.name);
    names.into_iter().fold(d, |d, n| d.about(n))
}

/// A cable plugs into connectors, and each contact takes one.
fn ends(m: &Machine, out: &mut Diags) {
    let mut taken: BTreeMap<(UnitId, PartId), &str> = BTreeMap::new();
    for c in &m.cables {
        for (end, pins) in
            [(c.from, c.wires.iter().map(|w| w.from).collect::<BTreeSet<_>>()), (c.to, c.wires.iter().map(|w| w.to).collect())]
        {
            let name = m.part_name(end.0, end.1);
            let def = m.design(end.0).def(end.1);
            if def.class != PartClass::Connector {
                let text = format!("cable {} ends at {name}, which is no connector", c.name);
                out.push(about(m, Diag::error("J001", text), c).help("nobody can plug it in there: put a connector on that board"));
            }
            if let Some(other) = taken.insert(end, &c.name) {
                let text = format!("cables {other} and {} are both plugged into {name}", c.name);
                out.push(about(m, Diag::error("J001", text), c).help("give the board a second connector, or join both in one cable"));
            }
            let used: Vec<String> =
                pins.into_iter().filter(|p| m.design(end.0).parts[end.1].pins[*p].is_none()).map(|p| contact(m, end, p)).collect();
            if !used.is_empty() {
                let text = format!("cable {} brings a wire to {}, where the board has nothing", c.name, used.join(", "));
                out.push(about(m, Diag::warning("J001", text), c).help("wire the contact on that board, or leave the wire out"));
            }
        }
    }
}

/// Voltages of two boards mean the same only against one ground.
fn grounds(m: &Machine, w: &Wiring, out: &mut Diags) {
    for c in &m.cables {
        let mut common = false;
        let mut carries = [false; 2];
        for wire in &c.wires {
            let [Some(a), Some(b)] = ends_of(m, c, wire) else { continue };
            let kinds = [kind(m, a), kind(m, b)];
            match kinds {
                [NetKind::Ground, NetKind::Ground] => common = true,
                [NetKind::Ground, _] | [_, NetKind::Ground] => {
                    let text = format!("a wire of cable {} joins {} with {}", c.name, m.net_name(a.0, a.1), m.net_name(b.0, b.1));
                    let help = format!(
                        "it leads from {} to {}: one of them is ground, the other is not",
                        contact(m, c.from, wire.from),
                        contact(m, c.to, wire.to)
                    );
                    out.push(about(m, Diag::error("J002", text), c).help(help));
                }
                _ => carries[usize::from(kinds.contains(&NetKind::Power))] = true,
            }
        }
        let elsewhere = || w.groups.iter().any(|g| [c.from.0, c.to.0].iter().all(|u| g.contains(&(*u, m.design(*u).ground))));
        if !common && carries[1] {
            let text = format!("cable {} brings a supply without a ground wire", c.name);
            out.push(about(m, Diag::error("J002", text), c).help("the current has to come back: add a wire between the grounds"));
        } else if !common && carries[0] && !elsewhere() {
            let [a, b] = [c.from.0, c.to.0].map(|u| &m.units[u].name);
            let text = format!("no cable joins the grounds of {a} and {b}");
            out.push(about(m, Diag::warning("J002", text), c).help("their levels mean nothing to each other: add a ground wire"));
        }
    }
}

/// One supply has one voltage on all boards.
fn levels(m: &Machine, w: &Wiring, out: &mut Diags) {
    for g in &w.groups {
        let known: Vec<(Place, f64)> = g.iter().filter_map(|p| Some((*p, m.design(p.0).nets[p.1].volts?))).collect();
        let low = known.iter().min_by(|a, b| a.1.total_cmp(&b.1));
        let high = known.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        if let (Some((a, low)), Some((b, high))) = (low, high)
            && high - low > ALIKE * high.abs()
        {
            let [an, bn] = [a, b].map(|p| m.net_name(p.0, p.1));
            let text = format!("cables join {an}, {}, with {bn}, {}", format_si(*low, Unit::Volt), format_si(*high, Unit::Volt));
            let c = m.cables.iter().find(|c| c.wires.iter().any(|x| ends_of(m, c, x).iter().flatten().any(|p| p == b || p == a)));
            let d = Diag::error("J003", text).help("look at the wires of the cable, or at the voltage each board states for its net");
            out.push(match c {
                Some(c) => about(m, d, c),
                None => d,
            });
        }
    }
}

/// Nets that something in the unit delivers power to. Whatever comes by cable is not in it.
fn fed_within(m: &Machine, unit: UnitId) -> BTreeSet<NetId> {
    let d = m.design(unit);
    let f = Facts::new(d);
    let there = |r: &PinRef| !m.units[unit].replaced.contains(&r.part);
    let source = |r: &PinRef| there(r) && d.def(r.part).pins[r.pin].kind == PinKind::PowerOut;
    let mut fed: BTreeSet<NetId> =
        (0..d.nets.len()).filter(|n| d.nets[*n].kind != NetKind::Ground && d.nets[*n].pins.iter().any(source)).collect();
    let mut queue: VecDeque<NetId> = fed.iter().copied().collect();
    while let Some(net) = queue.pop_front() {
        for w in f.ways(net) {
            let passes = match w.element.kind {
                ElementKind::Diode => w.forward,
                ElementKind::Resistor => w.element.params["ohms"] <= 100.0,
                _ => true,
            };
            if passes && d.nets[w.to].kind != NetKind::Ground && fed.insert(w.to) {
                queue.push_back(w.to);
            }
        }
    }
    fed
}

/// One wire more or less in parallel does not matter: what a cable has for a group of nets.
struct Lane {
    ohms: f64,
    /// Contacts of the end where the current comes in and of the other, with what one may carry.
    contacts: usize,
    rated: Option<(f64, String)>,
}

fn lane(m: &Machine, c: &Cable, fits: impl Fn([Place; 2]) -> bool) -> Option<Lane> {
    let wires: Vec<&Wire> = c.wires.iter().filter(|w| matches!(ends_of(m, c, w), [Some(a), Some(b)] if fits([a, b]))).collect();
    let siemens: f64 = wires.iter().map(|w| 1.0 / c.ohms(w)).sum();
    let rated = wires
        .iter()
        .flat_map(|w| [(c.from, w.from), (c.to, w.to)])
        .filter_map(|(end, pin)| Some((m.design(end.0).def(end.1).pins[pin].max_amps?, contact(m, end, pin))));
    let rated = rated.min_by(|a, b| a.0.total_cmp(&b.0));
    (!wires.is_empty()).then(|| Lane { ohms: 1.0 / siemens, contacts: wires.len(), rated })
}

/// Who feeds whom, with what current, and what the copper on the way costs.
fn supplies(m: &Machine, w: &Wiring, out: &mut Diags) {
    let fed: Vec<BTreeSet<NetId>> = (0..m.units.len()).map(|u| fed_within(m, u)).collect();
    for g in &w.groups {
        let volts = g.iter().find_map(|p| m.design(p.0).nets[p.1].volts);
        if g.iter().all(|p| kind(m, *p) != NetKind::Power) {
            continue;
        }
        let sources: BTreeSet<UnitId> = g.iter().filter(|p| fed[p.0].contains(&p.1)).map(|p| p.0).collect();
        let units: BTreeSet<UnitId> = g.iter().map(|p| p.0).collect();
        let name = |u: &UnitId| m.units[*u].name.clone();
        let first = g.iter().next().map(|p| m.net_name(p.0, p.1)).unwrap_or_default();
        let nets = |d: Diag| units.iter().fold(d, |d, u| d.about(name(u)));
        let mut from = sources.iter();
        let (Some(source), None) = (from.next(), from.next()) else {
            if sources.is_empty() {
                let text = format!("nothing in the machine feeds {first} and what is joined to it");
                out.push(
                    nets(Diag::error("J004", text))
                        .help("a battery or supply is a unit too, and `without` takes away the one a device brings for its own tests"),
                );
            } else {
                let all: Vec<String> = sources.iter().map(name).collect();
                let text = format!("{} all feed {first}", all.join(" and "));
                out.push(
                    nets(Diag::warning("J004", text))
                        .help("the stronger one feeds the others: take the bench supply out with `without`, or join them through diodes"),
                );
            }
            continue;
        };
        let demand = |u: UnitId| m.design(u).limits.supply_amps;
        let silent: Vec<String> = units.iter().filter(|u| *u != source && demand(**u).is_none()).map(name).collect();
        if !silent.is_empty() {
            let text = format!("nobody says what {} may draw from {first}, so its cables are not judged", silent.join(", "));
            out.push(
                nets(Diag::warning("J005", text))
                    .help("give each device `limits { supply-current 2A }`; its own simulation holds it to that"),
            );
        }
        // Along the shortest way from the source; a second way would only help.
        let mut order = vec![(*source, None::<CableId>)];
        let mut at = 0;
        while at < order.len() {
            let (here, _) = order[at];
            for (id, c) in m.cables.iter().enumerate() {
                let joins = c.wires.iter().any(|x| matches!(ends_of(m, c, x), [Some(a), Some(b)] if g.contains(&a) && g.contains(&b)));
                let to = if c.from.0 == here {
                    c.to.0
                } else if c.to.0 == here {
                    c.from.0
                } else {
                    continue;
                };
                if joins && order.iter().all(|(u, _)| *u != to) {
                    order.push((to, Some(id)));
                }
            }
            at += 1;
        }
        let parent = |i: usize| {
            let (unit, cable) = order[i];
            let c = &m.cables[cable?];
            let from = if c.from.0 == unit { c.to.0 } else { c.from.0 };
            order.iter().position(|(u, _)| *u == from)
        };
        let mut amps: Vec<f64> = order.iter().skip(1).map(|(u, _)| demand(*u).unwrap_or(0.0)).collect();
        amps.insert(0, 0.0);
        for i in (1..order.len()).rev() {
            if let Some(p) = parent(i) {
                amps[p] += amps[i];
            }
        }
        let mut lost = vec![0.0; order.len()];
        for i in 1..order.len() {
            let (unit, Some(cable)) = order[i] else { continue };
            let c = &m.cables[cable];
            let forth = lane(m, c, |ends| ends.iter().all(|p| g.contains(p)));
            let back = lane(m, c, |ends| ends.iter().all(|p| kind(m, *p) == NetKind::Ground));
            let lanes: Vec<Lane> = forth.into_iter().chain(back).collect();
            lost[i] = parent(i).map_or(0.0, |p| lost[p]) + amps[i] * lanes.iter().map(|l| l.ohms).sum::<f64>();
            for l in lanes {
                let each = amps[i] / l.contacts as f64;
                if let Some((most, at)) = l.rated.filter(|(most, _)| each > *most) {
                    let text = format!(
                        "{} may have to carry {} for the units behind cable {}, and bears {}",
                        at,
                        format_si(each, Unit::Ampere),
                        c.name,
                        format_si(most, Unit::Ampere)
                    );
                    out.push(
                        about(m, Diag::error("J006", text), c).help("use more contacts, a larger connector, or feed the units one by one"),
                    );
                }
            }
            if let Some(v) = volts.filter(|v| lost[i] > m.limits.cable_drop * v.abs()) {
                let text = format!(
                    "{} gets {} less than the {} of {}: {} on the way there and back at {}",
                    m.units[unit].name,
                    format_si(lost[i], Unit::Volt),
                    format_si(v, Unit::Volt),
                    m.units[*source].name,
                    format_si(lost[i] / v.abs(), Unit::Percent),
                    format_si(amps[i], Unit::Ampere),
                );
                let help = format!(
                    "`limits {{ cable-drop {} }}` allows less; thicker or shorter wires, or more of them",
                    format_si(m.limits.cable_drop, Unit::Percent)
                );
                out.push(about(m, Diag::error("J006", text), c).help(help));
            }
        }
    }
}

/// What stands in for the world while a device is tested alone, and is still there.
fn benches(m: &Machine, out: &mut Diags) {
    for (id, u) in m.units.iter().enumerate() {
        let d = m.design(id);
        let wired: BTreeSet<NetId> = (m.cables.iter())
            .flat_map(|c| c.wires.iter().flat_map(|w| ends_of(m, c, w)))
            .flatten()
            .filter(|p| p.0 == id && p.1 != d.ground)
            .map(|p| p.1)
            .collect();
        for (part, p) in d.parts.iter().enumerate() {
            // Two supplies on one net are J004, and one alone is that of the machine.
            if d.def(part).pins.iter().any(|x| x.kind == PinKind::PowerOut) {
                continue;
            }
            let met: Vec<&str> = p.pins.iter().flatten().filter(|n| wired.contains(n)).map(|n| d.nets[*n].name.as_str()).collect();
            if d.def(part).is_virtual() && !u.replaced.contains(&part) && !met.is_empty() {
                let text = format!("{} is still on {}, where a cable comes to", m.part_name(id, part), met.join(", "));
                let help = format!("it stands for the world in the tests of this device alone: `{}: .. {{ without {} }}`", u.name, p.path);
                out.push(Diag::warning("J007", text).at_opt(u.origin.as_ref()).about(&u.name).help(help));
            }
        }
    }
}

fn bodies(m: &Machine, out: &mut Diags) {
    for u in &m.units {
        if let (Some((link, _)), None) = (&u.mount, u.mass_kg)
            && m.base() != Some(*link)
        {
            let text = format!("nobody says what {} weighs, so {} carries nothing for it", u.name, m.links[*link].name);
            out.push(
                Diag::warning("J010", text)
                    .at_opt(u.origin.as_ref())
                    .about(&u.name)
                    .help("`mass 120g` in its block, with motor and housing"),
            );
        }
    }
    for j in &m.joints {
        if j.drive.is_some() && (j.max_speed.is_none() || j.max_torque.is_none()) {
            let slides = j.kind == JointKind::Slide;
            let (torque, example) = if slides { ("force", "speed 0.2m/s; force 200N") } else { ("torque", "speed 60rpm; torque 20Nm") };
            let text = format!(
                "joint {} has a drive but no limit for its {}",
                j.name,
                match (j.max_speed, j.max_torque) {
                    (None, None) => format!("speed and {torque}"),
                    (None, _) => "speed".into(),
                    _ => torque.into(),
                }
            );
            out.push(
                Diag::warning("J011", text)
                    .at_opt(j.origin.as_ref())
                    .about(&j.name)
                    .help(format!("`{example}`: every run and every attack is held to it")),
            );
        }
    }
    for c in &m.cables {
        for j in c.over.iter().map(|j| &m.joints[*j]) {
            if j.kind == JointKind::Hinge && !j.range.max.is_finite() {
                let text = format!("cable {} goes over {}, which turns without end", c.name, j.name);
                out.push(
                    about(m, Diag::error("J012", text), c)
                        .help("give the joint a `range`, or carry the wires through a slip ring, a unit of its own"),
                );
            }
        }
    }
    let all: f64 = (0..m.links.len()).map(|l| m.mass(l).kg).sum();
    if let Some(most) = m.limits.mass_kg.filter(|most| all > *most) {
        let text = format!(
            "the links and what is mounted on them weigh {}, more than the {} allowed",
            format_si(all * 1e3, Unit::Gram),
            format_si(most * 1e3, Unit::Gram)
        );
        out.push(Diag::error("J013", text).help("`limits { mass .. }`"));
    }
}

/// Whether each drive can hold what hangs on its joint, in the pose in which that is hardest.
fn held(m: &Machine, out: &mut Diags) {
    let (bodies, _) = nihilo_motion::machine::bodies(m);
    for h in bodies.hardest() {
        let Some(j) = bodies.links[h.joint].joint.axis().and_then(|a| m.joints.iter().find(|j| j.name == a.name)) else { continue };
        let (Some(_), Some(most)) = (&j.drive, j.max_torque) else { continue };
        if h.torque > most {
            let (unit, word) = if j.kind == JointKind::Slide { (Unit::Newton, "force") } else { (Unit::NewtonMetre, "torque") };
            let text = format!(
                "{} has to hold {} against gravity, and its {word} ends at {}",
                j.name,
                format_si(h.torque, unit),
                format_si(most, unit)
            );
            let moving = m.joints.iter().filter(|x| x.kind != JointKind::Fixed);
            let pose = moving.filter_map(|x| {
                let at = h.angles[bodies.joint(&x.name)?];
                let (value, unit) = if x.kind == JointKind::Slide { (at, Unit::Metre) } else { (at.to_degrees(), Unit::Degree) };
                Some(format!("{} {}", x.name, format_si((value * 1e3).round() / 1e3 + 0.0, unit)))
            });
            let help = format!(
                "that is at {}: less weight, a shorter arm, more torque, or a range that leaves this pose out",
                pose.collect::<Vec<_>>().join(", ")
            );
            out.push(Diag::error("J014", text).at_opt(j.origin.as_ref()).about(&j.name).help(help));
        }
    }
}
