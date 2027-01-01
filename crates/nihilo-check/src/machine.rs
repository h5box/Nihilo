//! What is wrong with a machine before anything runs: cables, supplies, joints.
//!
//! Its devices are checked one by one with [`check`](crate::check). Here is only what no
//! device can know of itself.

use crate::facts::{Facts, Way};
use crate::traffic::{Busy, busy};
use nihilo_ir::machine::*;
use nihilo_ir::solid::{Form, Pose};
use nihilo_ir::*;
// The physical one, not a device of a machine.
use nihilo_ir::Unit;
use nihilo_motion::machine::{Moving, rotor};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Voltages of two boards that are meant to be the same differ by no more than this.
const ALIKE: f64 = 0.1;

/// A net of one unit.
pub type Place = (UnitId, NetId);

/// What a supply of the machine may have to give by cable, if all units take what they may at once.
pub struct Feed {
    /// The unit where it begins, and its net.
    pub from: String,
    pub amps: f64,
    pub units: Vec<String>,
    /// Those that do not say what they take, which is not in `amps`.
    pub silent: Vec<String>,
    /// Of the net where it begins, if the source says it.
    pub volts: Option<f64>,
    /// The unit where it begins, then the others, each behind the one that feeds it.
    pub lines: Vec<Line>,
}

/// A unit on a supply that comes by cable.
pub struct Line {
    pub unit: UnitId,
    /// Index into [`Feed::lines`]; `None` where it begins.
    pub before: Option<usize>,
    /// Of the copper between the two, there and back, at 20 °C.
    pub ohms: f64,
}

/// What crosses the border of a machine at one voltage: of one inside of this one, or of this one if a supply comes from outside.
pub struct Inlet {
    /// `row1`; empty for this one.
    pub of: String,
    pub volts: Option<f64>,
    /// What it takes; below 0 it gives more than it takes.
    pub amps: f64,
    /// Units in it that do not say what they take, which is not in `amps`.
    pub silent: Vec<String>,
}

/// What a drive has to hold in the hardest pose, N m or N.
pub struct Hold {
    pub joint: String,
    pub torque: f64,
    pub most: Option<f64>,
    pub unit: Unit,
}

/// What the checks have worked out, for whoever wants to know how much room there is.
pub struct Numbers {
    pub feeds: Vec<Feed>,
    pub inlets: Vec<Inlet>,
    pub holds: Vec<Hold>,
    pub buses: Vec<Busy>,
}

/// The same numbers that [`check_machine`] judges.
pub fn numbers(m: &Machine) -> Numbers {
    let (w, mut told) = (Wiring::new(m, None), Diags::default());
    let (feeds, inlets) = supplies(&at_one_end(m, true), &w, &mut told);
    Numbers { feeds, inlets, holds: held(m, &mut told), buses: busy(m, &w, &mut told) }
}

pub fn check_machine(m: &Machine) -> Diags {
    check_machine_with(m, &mut crate::stop::proof)
}

/// `proof` judges a machine that has one stop, and nothing in it but what a proof reads. With [`proof`](crate::proof) it takes
/// minutes for a large one, so whoever has judged the same before may answer from memory.
pub fn check_machine_with(m: &Machine, proof: &mut dyn FnMut(&Machine) -> Diags) -> Diags {
    let mut out = Diags::default();
    let w = Wiring::new(m, None);
    ends(m, &mut out);
    grounds(m, &w, &mut out);
    untouched(m, &mut out);
    over_nothing(m, &mut out);
    levels(m, &w, &mut out);
    let low = varies(m).then(|| at_one_end(m, false));
    let m = &at_one_end(m, true);
    supplies(m, &w, &mut out);
    if let Some(low) = &low {
        let mut found = Diags::default();
        supplies(low, &w, &mut found);
        join(&mut out, found);
    }
    benches(m, &mut out);
    bodies(m, &mut out);
    shafts(m, &mut out);
    lets_go(m, &mut out);
    held(m, &mut out);
    unpromised(m, &mut out);
    crate::bus::buses(m, &w, &mut out);
    busy(m, &w, &mut out);
    for stop in &m.stops {
        let mut found = proof(&crate::stop::read_by_a_proof(m, stop));
        if let Some(low) = &low {
            join(&mut found, proof(&crate::stop::read_by_a_proof(low, stop)));
        }
        found.0.iter_mut().for_each(|d| d.span = stop.origin.clone());
        out.extend(found);
    }
    out.0.sort_by_key(|d| std::cmp::Reverse(d.severity));
    out
}

fn varies(m: &Machine) -> bool {
    m.designs.iter().flat_map(|d| &d.nets).any(|n| n.class.varies_to_volts.is_some())
}

/// The machine with every supply that varies at one end: the one farther from ground, or the nearer one.
fn at_one_end(m: &Machine, far: bool) -> Machine {
    let mut m = m.clone();
    for net in m.designs.iter_mut().flat_map(|d| &mut d.nets) {
        let most = net.class.varies_to_volts.take();
        net.volts = most.filter(|_| far).or(net.volts);
    }
    m
}

/// Adds what is wrong at the other end of a range. The same finding stays once, as it is worse.
fn join(out: &mut Diags, more: Diags) {
    for d in more.0 {
        match out.0.iter_mut().find(|x| (&x.code, &x.subject, &x.span) == (&d.code, &d.subject, &d.span)) {
            Some(x) if d.severity > x.severity => *x = d,
            Some(_) => {}
            None => out.push(d),
        }
    }
}

/// Which nets of different units are one, joined by cables.
pub struct Wiring {
    /// Each net that a wire comes to, with all it is one with, itself included.
    pub groups: Vec<BTreeSet<Place>>,
}

pub fn ends_of(m: &Machine, c: &Cable, w: &Wire) -> [Option<Place>; 2] {
    [(&c.from, w.from), (&c.to, w.to)].map(|(end, p)| Some((end.unit, m.design(end.unit).parts[p.part].pins[p.pin]?)))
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
        Wiring::with(m, |cable, wire| without != Some((cable, wire)), None)
    }

    /// With these wires, and two of a cable that touch each other.
    pub fn with(m: &Machine, there: impl Fn(usize, usize) -> bool, touch: Option<(usize, usize, usize)>) -> Wiring {
        let mut groups: Vec<BTreeSet<Place>> = Vec::new();
        for (i, c) in m.cables.iter().enumerate() {
            let wires = (0..c.wires.len()).filter(|k| there(i, *k)).map(|k| [k, k]);
            for pair in wires.chain(touch.filter(|t| t.0 == i).map(|t| [t.1, t.2])) {
                let ends: Vec<Option<Place>> = pair.iter().flat_map(|k| ends_of(m, c, &c.wires[*k])).collect();
                let mut one: BTreeSet<Place> = ends.iter().flatten().copied().collect();
                // A wire that ends at a contact with nothing on it joins nothing.
                if pair[0] == pair[1] && ends.contains(&None) || one.is_empty() {
                    continue;
                }
                groups.retain(|g| {
                    let joined = !g.is_disjoint(&one);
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
    let names = [c.from.unit, c.to.unit].map(|u| m.units[u].name.clone());
    let d = d.at_opt(c.origin.as_ref()).about(&c.name);
    names.into_iter().fold(d, |d, n| d.about(n))
}

/// A cable plugs into connectors, and each contact takes one, or two if its package says so. Or its wires are soldered into holes, one each.
fn ends(m: &Machine, out: &mut Diags) {
    let mut taken: BTreeMap<(UnitId, PartId), Vec<&Cable>> = BTreeMap::new();
    let mut soldered: BTreeMap<(UnitId, PinRef), Vec<&Cable>> = BTreeMap::new();
    for c in &m.cables {
        for (end, side) in [(&c.from, 0), (&c.to, 1)] {
            let wires: Vec<(PinRef, f64)> = c.wires.iter().map(|w| ([w.from, w.to][side], w.section_mm2)).collect();
            for &part in &end.parts {
                let own: Vec<(usize, f64)> = wires.iter().filter(|w| w.0.part == part).map(|w| (w.0.pin, w.1)).collect();
                one_end(m, c, (end.unit, part), &own, &mut taken, &mut soldered, out);
            }
        }
    }
}

/// How wide a strand is whose copper would make one wire `round` wide. With n layers of equal wires around one it is 2n + 1 wires wide
/// and has 3n(n + 1) + 1 of them: 3/sqrt(7) = 1.134 for seven wires, 5/sqrt(19) = 1.147 for nineteen, and never more than 2/sqrt(3).
fn strand_of(round: f64) -> f64 {
    round * 2.0 / 3f64.sqrt()
}

/// `wires`: what comes to each contact of this part, with its copper in mm2.
fn one_end<'a>(
    m: &Machine,
    c: &'a Cable,
    end: (UnitId, PartId),
    wires: &[(usize, f64)],
    taken: &mut BTreeMap<(UnitId, PartId), Vec<&'a Cable>>,
    soldered: &mut BTreeMap<(UnitId, PinRef), Vec<&'a Cable>>,
    out: &mut Diags,
) {
    let name = m.part_name(end.0, end.1);
    let def = m.design(end.0).def(end.1);
    if wires.is_empty() {
        let text = format!("cable {} is said to end at {name}, and none of its wires does", c.name);
        out.push(about(m, Diag::warning("J001", text), c).help("give it a `wire`, or leave the part out"));
    }
    if def.takes_wires() {
        for &(pin, mm2) in wires {
            let at = PinRef { part: end.1, pin };
            let others = soldered.entry((end.0, at)).or_default();
            if let (Some(other), None) = (others.first(), def.ratings.twin_m2) {
                let whose =
                    if other.name == c.name { format!("cable {}", c.name) } else { format!("cables {} and {}", other.name, c.name) };
                let text = format!("two wires, of {whose}, are soldered into the one hole {}", contact(m, end, pin));
                let help = "give each its own hole; `twin 0.5mm2` in the `rating` of the part says that its holes are made for two";
                out.push(about(m, Diag::error("J001", text), c).help(help));
            }
            others.push(c);
            // The least that this much copper takes is one round wire.
            let round = (4.0 * mm2 / std::f64::consts::PI).sqrt();
            let strand = strand_of(round);
            if let Some(hole) = def.hole_mm(&def.pins[pin]).filter(|h| strand > h * (1.0 + 1e-9)) {
                let solid = round > hole * (1.0 + 1e-9);
                let size = if solid { format!("at least {round:.2} mm across") } else { format!("as a strand {strand:.2} mm across") };
                let text = format!(
                    "a wire of cable {} has {} mm2, {size}, and the hole {} is {hole} mm wide",
                    c.name,
                    (mm2 * 1000.0).round() / 1000.0,
                    contact(m, end, pin)
                );
                let (d, help) = if solid {
                    (Diag::error("J001", text), "it does not go in: drill the hole wider, or take a thinner wire")
                } else {
                    let help = "only one solid wire of that copper goes in: drill the hole wider, or take a thinner wire";
                    (Diag::warning("J001", text), help)
                };
                out.push(about(m, d, c).help(help));
            }
        }
    } else {
        if def.class != PartClass::Connector {
            let text = format!("cable {} ends at {name}, which is no connector", c.name);
            let help = "nobody can plug it in there: put a connector on that board; or solder it, into a part of class `test-point` whose pads have a hole each";
            out.push(about(m, Diag::error("J001", text), c).help(help));
        }
        let others = taken.entry(end).or_default();
        if let Some(why) = crowded(others, c, end, def) {
            let text = match &others[..] {
                [other] => format!("cables {} and {} are both plugged into {name}{why}", other.name, c.name),
                _ => format!("cable {} is one more that is plugged into {name}{why}", c.name),
            };
            let help = "give the board a second connector, or join both in one cable; `twin 0.5mm2` in the `rating` of a connector says that a contact holds two wires";
            out.push(about(m, Diag::error("J001", text), c).help(help));
        }
        others.push(c);
    }
    let pins: BTreeSet<usize> = wires.iter().map(|w| w.0).collect();
    let open = pins.into_iter().filter(|p| m.design(end.0).parts[end.1].pins[*p].is_none());
    let open: Vec<String> = open.map(|pin| contact(m, end, pin)).collect();
    if !open.is_empty() {
        let text = format!("cable {} brings a wire to {}, where the board has nothing", c.name, open.join(", "));
        out.push(about(m, Diag::warning("J001", text), c).help("wire the contact on that board, or leave the wire out"));
    }
    let Some(held) = def.ratings.wires_m2.map(|r| Range::new(r.min * 1e6, r.max * 1e6)) else { return };
    // As the sizes are written, not as they are counted in square metres.
    let fits = |w: &f64| (held.min * (1.0 - 1e-9)..=held.max * (1.0 + 1e-9)).contains(w);
    if let Some(size) = wires.iter().map(|w| w.1).find(|w| !fits(w)) {
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        let range = match (held.min.is_finite(), held.max.is_finite()) {
            (true, true) => format!("{} to {} mm2", round(held.min), round(held.max)),
            (true, false) => format!("no less than {} mm2", round(held.min)),
            _ => format!("no more than {} mm2", round(held.max)),
        };
        let text = format!("a wire of cable {} has {} mm2, and the contacts of {name} hold {range}", c.name, round(size));
        let help = "take another wire, or another connector: one that is too thin slips out, one too thick does not go in";
        out.push(about(m, Diag::warning("J001", text), c).help(help));
    }
}

/// Why this cable does not go in where `others` are already.
fn crowded(others: &[&Cable], c: &Cable, end: (UnitId, PartId), def: &PartDef) -> Option<String> {
    if others.is_empty() {
        return None;
    }
    let Some(most) = def.ratings.twin_m2.map(|m2| m2 * 1e6) else { return Some(String::new()) };
    let at = |c: &Cable| -> Vec<(usize, f64)> {
        let ends = c.wires.iter().flat_map(|w| [(c.from.unit, w.from, w.section_mm2), (c.to.unit, w.to, w.section_mm2)]);
        ends.filter(|(unit, p, _)| (*unit, p.part) == end).map(|(_, p, mm2)| (p.pin, mm2)).collect()
    };
    let there: Vec<(usize, f64)> = others.iter().flat_map(|o| at(o)).collect();
    for (pin, mm2) in at(c) {
        let same: Vec<f64> = there.iter().filter(|(p, _)| *p == pin).map(|(_, x)| *x).chain([mm2]).collect();
        let name = &def.pins[pin].name;
        if same.len() > 2 {
            return Some(format!(", and its contact {name} holds two wires and no {}", same.len()));
        }
        if let Some(x) = same.iter().find(|x| same.len() == 2 && **x > most * (1.0 + 1e-9)) {
            let round = |v: f64| (v * 1000.0).round() / 1000.0;
            return Some(format!(", and of two wires {name} holds {} mm2 each, not {}", round(most), round(*x)));
        }
    }
    None
}

/// A net is ground as well if a fuse, a bead or a shunt of no more joins it with ground: a resettable fuse for the thin wire of a
/// bus has some ohms. 1 A through it lifts it by 30 V, but then it is no ground wire that is wrong. Our own choice.
const GROUND_OHMS: f64 = 30.0;

/// Whether this net is the ground of its board, be it behind something that only limits the current. What joins a supply with ground
/// is a load, however small it is.
fn is_ground(m: &Machine, (unit, net): Place) -> bool {
    let d = m.design(unit);
    // A net, or a node inside of a part.
    let mut near: BTreeMap<Result<NetId, (PartId, &str)>, f64> = BTreeMap::from([(Ok(net), 0.0_f64)]);
    let mut done = BTreeSet::new();
    while let Some((at, ohms)) = near.iter().filter(|(n, _)| !done.contains(*n)).min_by(|a, b| a.1.total_cmp(b.1)).map(|(n, x)| (*n, *x)) {
        done.insert(at);
        let parts: BTreeSet<PartId> = match at {
            Ok(n) if d.nets[n].kind == NetKind::Ground => return true,
            Ok(n) if d.nets[n].kind == NetKind::Power => continue,
            Ok(n) => d.pins_on(n).map(|(r, _)| r.part).filter(|p| !m.units[unit].replaced.contains(p)).collect(),
            Err((p, _)) => BTreeSet::from([p]),
        };
        let limits = |p: &PartId| matches!(d.def(*p).class, PartClass::Fuse | PartClass::Inductor | PartClass::Resistor);
        for p in parts.into_iter().filter(limits) {
            for e in &d.parts[p].elements {
                let more = match e.kind {
                    ElementKind::Resistor => e.params.get("ohms").copied().unwrap_or(f64::INFINITY),
                    ElementKind::Inductor => 0.0,
                    _ => continue,
                };
                let ends = e.nodes.iter().map(|x| match x {
                    Node::Pin(i) => d.parts[p].pins[*i].map(Ok),
                    Node::Internal(name) => Some(Err((p, name.as_str()))),
                });
                let ends: Vec<_> = ends.flatten().collect();
                let all = ohms + more;
                if let [a, b] = ends[..]
                    && (a == at || b == at)
                    && all <= GROUND_OHMS
                {
                    let x = near.entry(if a == at { b } else { a }).or_insert(all);
                    *x = x.min(all);
                }
            }
        }
    }
    false
}

/// Ohm. A net that nothing but resistors of no more joins with anything, and with ground alone, is the ground of a wire that is to carry
/// next to nothing: no signal, for nobody could hear it. Our own choice.
const THIN_OHMS: f64 = 1000.0;

/// Whether this net is only the end of a thin ground wire. It is no wrong wire then, but no ground that two boards share.
fn is_thin_ground(m: &Machine, (unit, net): Place) -> bool {
    let d = m.design(unit);
    let mut tied = false;
    for (pin, _) in d.pins_on(net) {
        if m.units[unit].replaced.contains(&pin.part) {
            continue;
        }
        match d.def(pin.part).class {
            PartClass::Connector | PartClass::Capacitor | PartClass::TestPoint => {}
            PartClass::Resistor => {
                let part = &d.parts[pin.part];
                let to_ground = part.pins.iter().flatten().all(|n| *n == net || d.nets[*n].kind == NetKind::Ground);
                let ohms: f64 = part.elements.iter().filter_map(|e| e.params.get("ohms")).sum();
                if !to_ground || part.elements.is_empty() || ohms > THIN_OHMS {
                    return false;
                }
                tied = true;
            }
            _ => return false,
        }
    }
    tied
}

/// What in the scene no pad of the machine can touch: the simulator lets everything else through.
fn untouched(m: &Machine, out: &mut Diags) {
    if m.links.iter().any(|l| !l.pads.is_empty()) {
        return;
    }
    let stands = m.stands().iter().filter(|_| m.loose_things().is_empty()).map(|s| (&s.name, &s.origin));
    for (name, origin) in stands.chain(m.loose_things().iter().map(|l| (&l.name, &l.origin))) {
        let text = format!("nothing of the machine can touch `{name}`: no link has a `pad`");
        let help =
            "`pad 3mm at 0mm 12mm 40mm` in the link that is to touch it; without one `sim` only tells when a link gets into it (J026)";
        out.push(Diag::warning("J045", text).at_opt(origin.as_ref()).about(name).help(help));
    }
}

type Ends = ([f64; 3], [f64; 3]);

/// The box around forms, mm, in the axes in which they stand.
fn around<'a>(forms: impl Iterator<Item = (&'a Form, Pose)>) -> Option<Ends> {
    let corners = forms.flat_map(|(f, at)| {
        let (low, high) = match f {
            Form::Box { low, high } => (*low, *high),
            Form::Cylinder { radius: r, height } => ([-r, -r, 0.0], [*r, *r, *height]),
            Form::Prism { .. } | Form::Turned { .. } => ([0.0; 3], [0.0; 3]),
        };
        (0..8).map(move |i| at.point([0, 1, 2].map(|k| if i >> k & 1 == 1 { high[k] } else { low[k] })))
    });
    corners.map(|p| (p, p)).reduce(|a, b| ([0, 1, 2].map(|k| a.0[k].min(b.0[k])), [0, 1, 2].map(|k| a.1[k].max(b.1[k]))))
}

/// What is loose over nothing falls for ever.
fn over_nothing(m: &Machine, out: &mut Diags) {
    // mm that somebody may have rounded away.
    const NEAR: f64 = 0.5;
    let loose: Vec<Option<Ends>> = m.loose_things().iter().map(|l| around(l.shapes.iter().map(|s| (&s.form, s.at.then(&l.at))))).collect();
    let stands: Vec<Option<Ends>> = m.stands().iter().map(|s| around(s.forms.iter().map(|(f, at)| (f, *at)))).collect();
    let links = m.at_zero();
    let pads: Vec<[f64; 3]> = m.links.iter().zip(&links).flat_map(|(l, at)| l.pads.iter().map(|p| at.point(p.at_mm))).collect();
    for (i, l) in m.loose_things().iter().enumerate() {
        let Some((low, high)) = loose[i] else { continue };
        let under = |(a, b): &Ends| (0..2).all(|k| a[k] < high[k] && low[k] < b[k]) && a[2] < low[2];
        let others = loose.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, e)| e.as_ref());
        if m.ground.is_some() && low[2] > -NEAR || others.chain(stands.iter().flatten()).any(under) {
            continue;
        }
        if pads.iter().any(|p| (0..2).all(|k| low[k] < p[k] && p[k] < high[k]) && p[2] < low[2]) {
            continue;
        }
        let text = format!("there is nothing under `{}` at {:.0} mm: it falls for ever", l.name, low[2]);
        let help = "put it over something of the `scene`, or say `ground friction 0.8` in the machine: then there is a floor at z = 0";
        out.push(Diag::warning("J046", text).at_opt(l.origin.as_ref()).about(&l.name).help(help));
    }
}

/// Voltages of two boards mean the same only against one ground.
fn grounds(m: &Machine, w: &Wiring, out: &mut Diags) {
    for c in &m.cables {
        let mut common = false;
        let mut carries = [false; 2];
        for wire in &c.wires {
            let [Some(a), Some(b)] = ends_of(m, c, wire) else { continue };
            let kinds = [a, b].map(|p| if is_ground(m, p) { NetKind::Ground } else { kind(m, p) });
            match kinds {
                [NetKind::Ground, NetKind::Ground] => common = true,
                [NetKind::Ground, _] if is_thin_ground(m, b) => {}
                [_, NetKind::Ground] if is_thin_ground(m, a) => {}
                [NetKind::Ground, _] | [_, NetKind::Ground] => {
                    let text = format!("a wire of cable {} joins {} with {}", c.name, m.net_name(a.0, a.1), m.net_name(b.0, b.1));
                    let help = format!(
                        "it leads from {} to {}: one of them is ground, the other is not",
                        contact(m, (c.from.unit, wire.from.part), wire.from.pin),
                        contact(m, (c.to.unit, wire.to.part), wire.to.pin)
                    );
                    out.push(about(m, Diag::error("J002", text), c).help(help));
                }
                _ => carries[usize::from(kinds.contains(&NetKind::Power))] = true,
            }
        }
        let elsewhere = || w.groups.iter().any(|g| [c.from.unit, c.to.unit].iter().all(|u| g.contains(&(*u, m.design(*u).ground))));
        if !common && carries[1] {
            let text = format!("cable {} brings a supply without a ground wire", c.name);
            out.push(about(m, Diag::error("J002", text), c).help("the current has to come back: add a wire between the grounds"));
        } else if !common && carries[0] && !elsewhere() {
            let [a, b] = [c.from.unit, c.to.unit].map(|u| &m.units[u].name);
            let text = format!("no cable joins the grounds of {a} and {b}");
            out.push(about(m, Diag::warning("J002", text), c).help("their levels mean nothing to each other: add a ground wire"));
        }
    }
}

/// One supply has one voltage on all boards.
fn levels(m: &Machine, w: &Wiring, out: &mut Diags) {
    for g in &w.groups {
        // Of ranges the ends that are nearest to each other.
        let of = |volts: &dyn Fn(&Net) -> Option<f64>| g.iter().filter_map(|p| Some((*p, volts(&m.design(p.0).nets[p.1])?))).collect();
        let tops: Vec<(Place, f64)> = of(&|n| n.volts.zip(n.most_volts()).map(|(a, b)| a.max(b)));
        let bottoms: Vec<(Place, f64)> = of(&|n| n.volts.zip(n.most_volts()).map(|(a, b)| a.min(b)));
        let low = tops.iter().min_by(|a, b| a.1.total_cmp(&b.1));
        let high = bottoms.iter().max_by(|a, b| a.1.total_cmp(&b.1));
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

/// No lead has more. Our own choice, wide enough for a thin wire with its contacts.
const LEAD_OHMS: f64 = 1.0;

/// Behind more than this nothing is fed.
const PASSED_OHMS: f64 = 100.0;

/// Parts that can stand in the way of a supply without ending it, and where they lead.
fn onward<'a>(m: &Machine, unit: UnitId, f: &Facts<'a>, net: NetId) -> Vec<Way<'a>> {
    let mut ways = f.ways(net);
    ways.extend(through_harness(f.d, net));
    // What a chip makes of its supply does not feed that.
    let made = |w: &Way| {
        let has = |kind: PinKind, on: NetId| f.d.pins_on(on).any(|(r, p)| r.part == w.part && p.kind == kind);
        has(PinKind::PowerOut, net) && has(PinKind::PowerIn, w.to)
    };
    ways.retain(|w| {
        let passes = match w.element.kind {
            ElementKind::Diode => w.forward,
            ElementKind::Resistor => w.element.params["ohms"] <= PASSED_OHMS,
            _ => true,
        };
        passes && !made(w) && f.d.nets[w.to].kind != NetKind::Ground && !m.units[unit].replaced.contains(&w.part)
    });
    ways
}

/// Ways through parts of a harness whose elements stand one behind the other inside, such as a lead with its ohms and its henries: a cell comes to
/// its board through them.
fn through_harness(d: &Design, net: NetId) -> Vec<Way<'_>> {
    let mut out = Vec::new();
    let parts: BTreeSet<PartId> = d.nets[net].pins.iter().map(|r| r.part).filter(|p| d.def(*p).is_virtual()).collect();
    for part in parts {
        let p = &d.parts[part];
        let mut open: Vec<&Node> = Vec::new();
        let mut seen: Vec<&Node> = Vec::new();
        let begin = |n: &Node| matches!(n, Node::Pin(i) if p.pins[*i] == Some(net));
        let copper = |e: &&Element| match e.kind {
            ElementKind::Resistor => e.params["ohms"] <= LEAD_OHMS,
            // As it stands before a scenario opens it.
            ElementKind::Switch => e.params["closed"] >= 0.5 && e.params["ron"] <= LEAD_OHMS,
            kind => kind == ElementKind::Inductor,
        };
        let wires: Vec<&Element> = p.elements.iter().filter(copper).collect();
        open.extend(wires.iter().flat_map(|e| &e.nodes).filter(|n| begin(n)));
        while let Some(at) = open.pop() {
            if seen.contains(&at) {
                continue;
            }
            seen.push(at);
            for e in wires.iter().filter(|e| e.nodes.contains(at)) {
                for to in e.nodes.iter().filter(|n| *n != at) {
                    match to {
                        Node::Internal(_) => open.push(to),
                        // One element from pin to pin is known already.
                        Node::Pin(_) if begin(at) => {}
                        Node::Pin(i) => out.extend(p.pins[*i].filter(|n| *n != net).map(|to| Way { part, element: e, to, forward: true })),
                    }
                }
            }
        }
    }
    out
}

/// Nets of a unit that a supply gets to from these, each with the net it comes from.
fn reached(m: &Machine, unit: UnitId, from: impl IntoIterator<Item = NetId>) -> BTreeMap<NetId, Option<NetId>> {
    let f = Facts::new(m.design(unit));
    let mut seen: BTreeMap<NetId, Option<NetId>> = from.into_iter().map(|n| (n, None)).collect();
    let mut queue: VecDeque<NetId> = seen.keys().copied().collect();
    while let Some(net) = queue.pop_front() {
        for w in onward(m, unit, &f, net) {
            if let Entry::Vacant(e) = seen.entry(w.to) {
                e.insert(Some(net));
                queue.push_back(w.to);
            }
        }
    }
    seen
}

/// The most that a unit takes of `volts` on these nets, if all that hangs on them says so: resistors, capacitors, and pins that only look.
/// `None` as soon as something else hangs there, or nothing but plugs and holes, for then somebody left out what takes it.
fn sip(m: &Machine, unit: UnitId, nets: impl IntoIterator<Item = NetId>, volts: f64) -> Option<f64> {
    let d = m.design(unit);
    let ways = reached(m, unit, nets);
    let (mut amps, mut known) = (0.0, false);
    for (r, pin) in ways.keys().flat_map(|net| d.pins_on(*net)).filter(|(r, _)| !m.units[unit].replaced.contains(&r.part)) {
        let (part, class) = (&d.parts[r.part], d.def(r.part).class);
        if pin.kind == PinKind::Input {
            known = true;
            continue;
        }
        if matches!(class, PartClass::Connector | PartClass::TestPoint) && part.elements.is_empty() {
            continue;
        }
        let own = |n: &Node| *n == Node::Pin(r.pin);
        let mut there = part.elements.iter().filter(|e| e.nodes.iter().any(own)).peekable();
        if pin.kind != PinKind::Passive || there.peek().is_none() {
            return None;
        }
        for e in there {
            // What stays among these nets is looked at from its other end as well.
            let stays = |n: &Node| own(n) || matches!(n, Node::Pin(i) if part.pins[*i].is_some_and(|net| ways.contains_key(&net)));
            match e.kind {
                _ if e.nodes.iter().all(stays) => {}
                ElementKind::Capacitor => {}
                ElementKind::Resistor if e.params["ohms"] > PASSED_OHMS => {
                    amps += volts.abs() / e.params["ohms"];
                    known = true;
                }
                _ => return None,
            }
        }
    }
    known.then_some(amps)
}

/// Units that hang on a supply with nothing but some thousand ohms, by group and unit, with what they take of it. What such a unit may draw
/// comes from elsewhere, if there is such a place: a source of its own, or another cable. Else the whole of it counts, for nobody has drawn where it goes.
fn sips(m: &Machine, w: &Wiring, wanted: &[usize], springs: &[Vec<(PinRef, NetId)>]) -> BTreeMap<(usize, UnitId), f64> {
    let mut on: BTreeMap<UnitId, Vec<(usize, Option<f64>)>> = BTreeMap::new();
    for &group in wanted {
        let g = &w.groups[group];
        let volts = g.iter().filter_map(|p| m.design(p.0).nets[p.1].most_volts()).reduce(f64::max);
        for unit in g.iter().map(|p| p.0).collect::<BTreeSet<_>>() {
            let nets = g.iter().filter(|p| p.0 == unit).map(|p| p.1);
            on.entry(unit).or_default().push((group, volts.and_then(|v| sip(m, unit, nets, v))));
        }
    }
    let fed = |unit: UnitId, all: &[(usize, Option<f64>)]| !springs[unit].is_empty() || all.iter().any(|x| x.1.is_none());
    let thin = on.into_iter().filter(|(unit, all)| fed(*unit, all));
    thin.flat_map(|(unit, all)| all.into_iter().filter_map(move |(group, amps)| Some(((group, unit), amps?)))).collect()
}

/// The way that [`reached`] took to a net, from there to its beginning.
fn back(inside: &BTreeMap<NetId, Option<NetId>>, mut net: NetId) -> Vec<(NetId, Option<NetId>)> {
    let mut out = Vec::new();
    while let Some(before) = inside.get(&net) {
        out.push((net, *before));
        let Some(next) = before else { break };
        net = *next;
    }
    out
}

/// Pins of a unit that deliver power, and their nets. Whatever comes by cable is not in it. Where a cell is on the net, also behind a lead, a fuse or a
/// switch, that delivers what the others take, and a chip with an output there charges it.
fn springs(m: &Machine, unit: UnitId) -> Vec<(PinRef, NetId)> {
    let d = m.design(unit);
    let all = (0..d.nets.len()).filter(|n| d.nets[*n].kind != NetKind::Ground).flat_map(|n| d.nets[n].pins.iter().map(move |p| (*p, n)));
    let gives = |r: &PinRef| !m.units[unit].replaced.contains(&r.part) && d.def(r.part).pins[r.pin].kind == PinKind::PowerOut;
    let mut out: Vec<(PinRef, NetId)> = all.filter(|(r, _)| gives(r)).collect();
    let is_cell = |p: PartId| d.parts[p].elements.iter().any(|e| e.kind == ElementKind::Battery);
    let mut held: BTreeSet<NetId> = out.iter().filter(|s| is_cell(s.0.part)).map(|s| s.1).collect();
    if held.is_empty() {
        return out;
    }
    let f = Facts::new(d);
    let mut open: Vec<NetId> = held.iter().copied().collect();
    while let Some(net) = open.pop() {
        // A diode lets the other source carry it as well.
        let more = onward(m, unit, &f, net).into_iter().filter(|w| w.element.kind != ElementKind::Diode);
        open.extend(more.map(|w| w.to).filter(|n| held.insert(*n)));
    }
    out.retain(|s| is_cell(s.0.part) || d.def(s.0.part).is_virtual() || !held.contains(&s.1));
    out
}

/// What feeds the first unit of a tree by cable.
struct Above {
    tree: usize,
    /// Amperes that it has to give for one of this tree.
    share: f64,
    /// If a regulator, or a switch that is a chip, stands in between: the ways on the board to its
    /// input, and that. What is lost before it is not lost behind it.
    chip: Option<(BTreeMap<NetId, Option<NetId>>, NetId)>,
}

/// How a supply gets from its source to the units that cables join.
struct Tree {
    /// Index into [`Wiring::groups`].
    group: usize,
    above: Option<Above>,
    /// Ways on the board of the first unit, from the source or from the tree above.
    inside: BTreeMap<NetId, Option<NetId>>,
    /// Each unit once, with the cable that it hangs on; the first one feeds the others.
    order: Vec<(UnitId, Option<CableId>)>,
    /// The first unit is no source, but the one where the supply comes in from outside of the machine.
    outside: bool,
    /// Those of [`sips`].
    thin: BTreeSet<UnitId>,
    /// What flows into each of them.
    amps: Vec<f64>,
    /// What is lost up to each of them.
    lost: Vec<f64>,
}

impl Tree {
    /// Along the shortest way from the source; a second way would only help.
    fn new(
        m: &Machine,
        w: &Wiring,
        group: usize,
        above: Option<Above>,
        outside: bool,
        source: UnitId,
        inside: BTreeMap<NetId, Option<NetId>>,
    ) -> Tree {
        let g = &w.groups[group];
        let mut order = vec![(source, None)];
        let mut at = 0;
        while at < order.len() {
            let (here, _) = order[at];
            for (id, c) in m.cables.iter().enumerate() {
                let joins = c.wires.iter().any(|x| matches!(ends_of(m, c, x), [Some(a), Some(b)] if g.contains(&a) && g.contains(&b)));
                let to = match here {
                    x if x == c.from.unit => c.to.unit,
                    x if x == c.to.unit => c.from.unit,
                    _ => continue,
                };
                if joins && order.iter().all(|(u, _)| *u != to) {
                    order.push((to, Some(id)));
                }
            }
            at += 1;
        }
        let draw = |u: UnitId| m.design(u).limits.supply_amps.unwrap_or(0.0);
        let amps = order.iter().enumerate().map(|(i, (u, _))| if i == 0 && !outside { 0.0 } else { draw(*u) }).collect();
        Tree { group, above, inside, lost: vec![0.0; order.len()], order, outside, thin: BTreeSet::new(), amps }
    }

    /// Nobody says what this one takes.
    fn is_silent(&self, m: &Machine, unit: UnitId) -> bool {
        m.design(unit).limits.supply_amps.is_none() && !self.thin.contains(&unit)
    }

    /// Those that take from it.
    fn fed(&self) -> impl Iterator<Item = UnitId> {
        self.order[usize::from(!self.outside)..].iter().map(|(u, _)| *u)
    }

    /// The nets on the board of the first unit from where its cables take the supply back to where it
    /// comes from, each with the one before it.
    fn way_out(&self, w: &Wiring) -> Vec<(NetId, Option<NetId>)> {
        let unit = self.order[0].0;
        let ends = w.groups[self.group].iter().filter(|p| p.0 == unit && self.inside.contains_key(&p.1));
        ends.map(|p| back(&self.inside, p.1)).min_by_key(Vec::len).unwrap_or_default()
    }

    fn place(&self, unit: UnitId) -> Option<usize> {
        self.order.iter().position(|(u, _)| *u == unit)
    }

    fn parent(&self, m: &Machine, i: usize) -> Option<usize> {
        let (unit, cable) = self.order[i];
        let c = &m.cables[cable?];
        self.place(if c.from.unit == unit { c.to.unit } else { c.from.unit })
    }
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
        .flat_map(|w| [(c.from.unit, w.from), (c.to.unit, w.to)])
        .filter_map(|(unit, p)| Some((m.design(unit).def(p.part).pins[p.pin].max_amps?, contact(m, (unit, p.part), p.pin))));
    let rated = rated.min_by(|a, b| a.0.total_cmp(&b.0));
    (!wires.is_empty()).then(|| Lane { ohms: 1.0 / siemens, contacts: wires.len(), rated })
}

/// Who feeds whom, with what current, and what the copper on the way costs.
fn supplies(m: &Machine, w: &Wiring, out: &mut Diags) -> (Vec<Feed>, Vec<Inlet>) {
    let supply = |g: &BTreeSet<Place>| g.iter().any(|p| kind(m, *p) == NetKind::Power);
    let wanted: Vec<usize> = (0..w.groups.len()).filter(|g| supply(&w.groups[*g])).collect();
    let mut trees: Vec<Tree> = Vec::new();
    let mut open = Vec::new();
    let springs: Vec<_> = (0..m.units.len()).map(|u| springs(m, u)).collect();
    let sips = sips(m, w, &wanted, &springs);
    for group in wanted {
        let g = &w.groups[group];
        let units: BTreeSet<UnitId> = g.iter().map(|p| p.0).collect();
        let mut sources = Vec::new();
        for u in units {
            let ways = reached(m, u, springs[u].iter().map(|s| s.1));
            if g.iter().any(|p| p.0 == u && ways.contains_key(&p.1)) {
                sources.push((u, ways));
            }
        }
        match sources.len() {
            0 => match m.fed.iter().find(|p| g.contains(p)) {
                Some((u, net)) => trees.push(Tree::new(m, w, group, None, true, *u, BTreeMap::from([(*net, None)]))),
                None => open.push(group),
            },
            1 => {}
            _ => {
                let all: Vec<&str> = sources.iter().map(|(u, _)| m.units[*u].name.as_str()).collect();
                let text = format!("{} all feed {}", all.join(" and "), first(m, g));
                let help =
                    "the stronger one feeds the others: take the bench supply out with `without`, or join them through diodes".to_string();
                out.push(all_of(m, g, Diag::warning("J004", text)).help(help));
            }
        }
        // If there are several, as if the first were alone.
        if let Some((u, ways)) = sources.into_iter().next() {
            trees.push(Tree::new(m, w, group, None, false, u, ways));
        }
    }
    // A unit in between may pass on what it gets, through a switch or a fuse.
    let mut at = 0;
    while at < trees.len() {
        for i in 1..trees[at].order.len() {
            let unit = trees[at].order[i].0;
            let from = w.groups[trees[at].group].iter().filter(|p| p.0 == unit).map(|p| p.1);
            let ways = reached(m, unit, from);
            open.retain(|&group| {
                let passes = w.groups[group].iter().any(|p| p.0 == unit && ways.contains_key(&p.1));
                if passes {
                    let above = Above { tree: at, share: 1.0, chip: None };
                    trees.push(Tree::new(m, w, group, Some(above), false, unit, ways.clone()));
                }
                !passes
            });
        }
        at += 1;
    }
    for g in open.into_iter().map(|g| &w.groups[g]) {
        let text = format!("nothing in the machine feeds {} and what is joined to it", first(m, g));
        let help = "a battery or supply is a unit too, and `without` takes away the one a device brings for its own tests; `fed pump/V24` says that it comes from outside, where this machine is a part of a larger one";
        out.push(all_of(m, g, Diag::error("J004", text)).help(help));
    }
    for t in &mut trees {
        for i in usize::from(!t.outside)..t.order.len() {
            let unit = t.order[i].0;
            if let Some(amps) = sips.get(&(t.group, unit)) {
                t.amps[i] = *amps;
                t.thin.insert(unit);
            }
        }
    }
    for t in &trees {
        let silent: Vec<UnitId> = t.fed().filter(|u| t.is_silent(m, *u)).collect();
        if !silent.is_empty() {
            let g = &w.groups[t.group];
            let names: Vec<&str> = silent.iter().map(|u| m.units[*u].name.as_str()).collect();
            let text = format!("nobody says what {} may draw from {}, so its cables are not judged", names.join(", "), first(m, g));
            let help = "give each device `limits { supply-current 2A }`; its own simulation holds it to that";
            out.push(all_of(m, g, Diag::warning("J005", text)).help(help));
        }
    }

    for t in 0..trees.len() {
        if trees[t].above.is_none() {
            trees[t].above = behind_a_chip(m, w, &trees, t, &springs);
        }
    }
    // From a source to what it feeds. Those that feed each other in a ring have no source at all.
    let depth = |mut t: usize| {
        let mut n = 0;
        while let Some(a) = trees[t].above.as_ref().filter(|_| n <= trees.len()) {
            (t, n) = (a.tree, n + 1);
        }
        n
    };
    let mut order: Vec<(usize, usize)> = (0..trees.len()).map(|t| (depth(t), t)).collect();
    order.sort();
    for (_, t) in order.iter().filter(|(depth, _)| *depth > trees.len()) {
        let text = format!("what feeds {} is fed by it in the end", first(m, &w.groups[trees[*t].group]));
        let help = "a battery or a supply has to stand at the beginning";
        out.push(all_of(m, &w.groups[trees[*t].group], Diag::error("J004", text)).help(help));
    }
    order.retain(|(depth, _)| *depth <= trees.len());

    // Currents add up towards the source, losses away from it.
    for &(_, t) in order.iter().rev() {
        for i in (1..trees[t].order.len()).rev() {
            if let Some(p) = trees[t].parent(m, i) {
                trees[t].amps[p] += trees[t].amps[i];
            }
        }
        let (unit, amps) = (trees[t].order[0].0, trees[t].amps[0]);
        if let Some((tree, share)) = trees[t].above.as_ref().map(|a| (a.tree, a.share))
            && let Some(i) = trees[tree].place(unit)
        {
            trees[tree].amps[i] += amps * share;
        }
    }
    for &(_, t) in &order {
        if let Some(above) = trees[t].above.as_ref().filter(|a| a.chip.is_none()).map(|a| &trees[a.tree])
            && let Some(i) = above.place(trees[t].order[0].0)
        {
            trees[t].lost[0] = above.lost[i];
        }
        cables(m, w, &mut trees[t], out);
    }
    boards(m, w, &trees, &springs, out);
    let first_of_all = trees.iter().filter(|t| t.above.is_none() && t.order.len() > 1);
    let feeds = first_of_all
        .map(|t| {
            let name = |u: UnitId| m.units[u].name.clone();
            let from = w.groups[t.group].iter().find(|p| p.0 == t.order[0].0).map(|p| m.net_name(p.0, p.1)).unwrap_or_default();
            let from = if t.outside { format!("what feeds {from} from outside") } else { from };
            let quiet = |u: &UnitId| t.is_silent(m, *u);
            let g = &w.groups[t.group];
            let ohms = |cable: CableId| lanes(m, g, &m.cables[cable]).iter().map(|l| l.ohms).sum();
            let line = |(i, (unit, cable)): (usize, &(UnitId, Option<CableId>))| Line {
                unit: *unit,
                before: t.parent(m, i),
                ohms: cable.map_or(0.0, ohms),
            };
            Feed {
                from,
                amps: t.amps[0],
                units: t.fed().map(name).collect(),
                silent: t.fed().filter(quiet).map(name).collect(),
                volts: g.iter().find_map(|p| m.design(p.0).nets[p.1].volts),
                lines: t.order.iter().enumerate().map(line).collect(),
            }
        })
        .collect();
    (feeds, inlets(m, w, &trees))
}

/// For each machine what comes in over its border, less what goes out again, at each voltage.
fn inlets(m: &Machine, w: &Wiring, trees: &[Tree]) -> Vec<Inlet> {
    let mut out: Vec<Inlet> = Vec::new();
    for t in trees {
        let volts = w.groups[t.group].iter().find_map(|p| m.design(p.0).nets[p.1].volts);
        let mut crosses = |of: &str, amps: f64, silent: Option<&str>| {
            let at = out.iter().position(|x| x.of == of && x.volts == volts).unwrap_or_else(|| {
                out.push(Inlet { of: of.to_string(), volts, amps: 0.0, silent: Vec::new() });
                out.len() - 1
            });
            out[at].amps += amps;
            out[at].silent.extend(silent.map(String::from));
        };
        for (i, (unit, _)) in t.order.iter().enumerate() {
            let name = m.units[*unit].name.as_str();
            let from = t.parent(m, i).map(|p| m.units[t.order[p].0].name.as_str());
            // The first one has what it feeds from its own source, or from outside of everything.
            if from.is_none() && !t.outside {
                continue;
            }
            let around = |name: &str| -> BTreeSet<String> { name.match_indices('/').map(|(at, _)| name[..at].to_string()).collect() };
            let (here, there) = (around(name), from.map(around).unwrap_or_default());
            here.difference(&there).for_each(|of| crosses(of, t.amps[i], None));
            there.difference(&here).for_each(|of| crosses(of, -t.amps[i], None));
            if from.is_none() {
                crosses("", t.amps[i], None);
            }
            if t.is_silent(m, *unit) {
                // Only where the supply comes from outside of that machine, `t` begins elsewhere.
                let begins = around(&m.units[t.order[0].0].name);
                here.iter().filter(|of| t.outside || !begins.contains(*of)).for_each(|of| crosses(of, 0.0, Some(name)));
                if t.outside {
                    crosses("", 0.0, Some(name));
                }
            }
        }
    }
    // What goes through leaves nothing but rounding.
    out.retain(|x| x.amps.abs() > 1e-9 || !x.silent.is_empty());
    out.sort_by(|a, b| a.of.cmp(&b.of).then(b.volts.unwrap_or(0.0).total_cmp(&a.volts.unwrap_or(0.0))));
    out
}

/// A converter that changes the voltage gives at least this share of the power on. A choice of ours:
/// what is worth buying does better at the currents for which cables matter.
const CONVERTED: f64 = 0.8;

/// The tree that feeds the chip at the root of another one, if a cable brings the supply of that chip.
fn behind_a_chip(m: &Machine, w: &Wiring, trees: &[Tree], t: usize, springs: &[Vec<(PinRef, NetId)>]) -> Option<Above> {
    let unit = trees[t].order[0].0;
    let d = m.design(unit);
    let net = trees[t].way_out(w).last()?.0;
    for part in springs[unit].iter().filter(|s| s.1 == net).map(|(pin, _)| pin.part) {
        let inputs = (d.def(part).pins.iter().zip(&d.parts[part].pins)).filter(|(def, _)| def.kind == PinKind::PowerIn);
        for input in inputs.filter_map(|(_, net)| *net) {
            for (tree, above) in trees.iter().enumerate().filter(|(i, x)| *i != t && x.place(unit).is_some_and(|p| p > 0)) {
                let ways = reached(m, unit, w.groups[above.group].iter().filter(|p| p.0 == unit).map(|p| p.1));
                if !ways.contains_key(&input) {
                    continue;
                }
                let linear = d.parts[part].elements.iter().any(|e| e.kind == ElementKind::Ldo);
                let share = match (d.nets[net].volts, d.nets[input].volts) {
                    (Some(to), Some(from)) if !linear && (to - from).abs() > ALIKE * from.abs() => (to / from).abs() / CONVERTED,
                    _ => 1.0,
                };
                return Some(Above { tree, share, chip: Some((ways, input)) });
            }
        }
    }
    None
}

fn first(m: &Machine, g: &BTreeSet<Place>) -> String {
    g.iter().next().map(|p| m.net_name(p.0, p.1)).unwrap_or_default()
}

fn all_of(m: &Machine, g: &BTreeSet<Place>, d: Diag) -> Diag {
    let units: BTreeSet<UnitId> = g.iter().map(|p| p.0).collect();
    units.into_iter().fold(d, |d, u| d.about(&m.units[u].name))
}

/// Forth and back through a cable of a supply.
fn lanes(m: &Machine, g: &BTreeSet<Place>, c: &Cable) -> Vec<Lane> {
    let forth = lane(m, c, |ends| ends.iter().all(|p| g.contains(p)));
    let back = lane(m, c, |ends| ends.iter().all(|p| kind(m, *p) == NetKind::Ground));
    forth.into_iter().chain(back).collect()
}

/// What the contacts of the cables of one supply have to bear, and what is lost in their copper.
fn cables(m: &Machine, w: &Wiring, t: &mut Tree, out: &mut Diags) {
    let g = &w.groups[t.group];
    let volts = g.iter().find_map(|p| m.design(p.0).nets[p.1].volts);
    for i in 1..t.order.len() {
        let (unit, Some(cable)) = t.order[i] else { continue };
        let (c, amps) = (&m.cables[cable], t.amps[i]);
        let lanes = lanes(m, g, c);
        t.lost[i] = t.parent(m, i).map_or(0.0, |p| t.lost[p]) + amps * lanes.iter().map(|l| l.ohms).sum::<f64>();
        for l in lanes {
            let each = amps / l.contacts as f64;
            if let Some((most, at)) = l.rated.filter(|(most, _)| each > *most) {
                let text = format!(
                    "{at} may have to carry {} for the units behind cable {}, and bears {}",
                    format_si(each, Unit::Ampere),
                    c.name,
                    format_si(most, Unit::Ampere)
                );
                let help = "use more contacts, a larger connector, or feed the units one by one";
                out.push(about(m, Diag::error("J006", text), c).help(help));
            }
        }
        if let Some(v) = volts.filter(|v| t.lost[i] > m.limits.cable_drop * v.abs()) {
            let text = format!(
                "{} gets {} less than the {} of {}: {} on the way there and back at {}",
                m.units[unit].name,
                format_si(t.lost[i], Unit::Volt),
                format_si(v, Unit::Volt),
                m.units[t.order[0].0].name,
                format_si(t.lost[i] / v.abs(), Unit::Percent),
                format_si(amps, Unit::Ampere),
            );
            let help = format!(
                "`limits {{ cable-drop {} }}` allows less; thicker or shorter wires, or more of them",
                format_si(m.limits.cable_drop, Unit::Percent)
            );
            out.push(about(m, Diag::error("J006", text), c).help(help));
        }
        // An inner machine answers for its own cables, from where the supply comes into it.
        for (of, share) in m.drops.iter().filter(|(of, _)| !of.is_empty() && m.units[unit].name.starts_with(of.as_str())) {
            let mut enters = i;
            while let Some(p) = t.parent(m, enters).filter(|p| m.units[t.order[*p].0].name.starts_with(of.as_str())) {
                enters = p;
            }
            let lost = t.lost[i] - t.lost[enters];
            if let Some(v) = volts.filter(|v| lost > share * v.abs()) {
                let text = format!(
                    "{} gets {} less than {}, {} of {} within {}",
                    m.units[unit].name,
                    format_si(lost, Unit::Volt),
                    m.units[t.order[enters].0].name,
                    format_si(lost / v.abs(), Unit::Percent),
                    format_si(v, Unit::Volt),
                    of.trim_end_matches('/'),
                );
                let help = format!(
                    "`limits {{ cable-drop {} }}` of that machine allows less; what it passes on to others flows there too",
                    format_si(*share, Unit::Percent)
                );
                out.push(about(m, Diag::error("J006", text), c).help(help));
            }
        }
    }
}

/// Whether the sources, fuses, switches and shunts on the feeding boards bear what flows out by all
/// their cables together.
fn boards(m: &Machine, w: &Wiring, trees: &[Tree], springs: &[Vec<(PinRef, NetId)>], out: &mut Diags) {
    // The current through a part, and the least of its ratings.
    let mut loads: BTreeMap<Place, (f64, Option<f64>)> = BTreeMap::new();
    let least = |unit: UnitId, part: PartId, pins: &[usize]| {
        let def = m.design(unit).def(part);
        pins.iter().filter_map(|p| def.pins[*p].max_amps).chain(def.ratings.amps).min_by(f64::total_cmp)
    };
    for t in trees {
        let (unit, amps) = (t.order[0].0, t.amps[0]);
        let d = m.design(unit);
        let f = Facts::new(d);
        let mut add = |amps: f64, parts: BTreeMap<PartId, Vec<usize>>| {
            // Several side by side share it.
            let each = amps / parts.len() as f64;
            for (part, pins) in parts {
                let load = loads.entry((unit, part)).or_insert((0.0, least(unit, part, &pins)));
                load.0 += each;
            }
        };
        let between = |a: NetId, b: NetId| {
            let there = onward(m, unit, &f, a).into_iter().filter(|x| x.to == b);
            let pins =
                |part: PartId| d.parts[part].pins.iter().enumerate().filter(|(_, n)| **n == Some(a) || **n == Some(b)).map(|(i, _)| i);
            there.map(|x| (x.part, pins(x.part).collect())).collect()
        };
        let way = t.way_out(w);
        for (net, before) in &way {
            if let Some(before) = before {
                add(amps, between(*before, *net));
            }
        }
        let chip = t.above.as_ref().map(|a| &a.chip);
        if let (None | Some(Some(_)), Some((net, _))) = (chip, way.last()) {
            let mut parts: BTreeMap<PartId, Vec<usize>> = BTreeMap::new();
            springs[unit].iter().filter(|s| s.1 == *net).for_each(|(p, _)| parts.entry(p.part).or_default().push(p.pin));
            add(amps, parts);
        }
        if let Some(Above { share, chip: Some((ways, input)), .. }) = &t.above {
            for (net, before) in back(ways, *input) {
                if let Some(before) = before {
                    add(amps * share, between(before, net));
                }
            }
        }
    }
    for ((unit, part), (amps, most)) in loads {
        if let Some(most) = most.filter(|most| amps > *most) {
            let (amps, most) = (format_si(amps, Unit::Ampere), format_si(most, Unit::Ampere));
            let text = format!("{} may have to carry {amps} for the other units of the machine, and bears {most}", m.part_name(unit, part));
            let help = "if all of them take what their `supply-current` allows at once: a stronger part, more of them side by side, or lower limits";
            out.push(Diag::error("J008", text).at_opt(m.units[unit].origin.as_ref()).about(&m.units[unit].name).help(help));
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
            if d.def(part).is_virtual() && !u.replaced.contains(&part) && !u.kept.contains(&part) && !met.is_empty() {
                let text = format!("{} is still on {}, where a cable comes to", m.part_name(id, part), met.join(", "));
                let help = format!(
                    "it stands for the world in the tests of this device alone: `{}: .. {{ without {} }}`; if it belongs to the machine, `with` in place of `without`",
                    u.name, p.path
                );
                out.push(Diag::warning("J007", text).at_opt(u.origin.as_ref()).about(&u.name).help(help));
            }
        }
    }
}

/// Whether any joint between a link and the base can move: one that is fixed to the base is part of it.
fn swings(m: &Machine, link: LinkId) -> bool {
    let mut at = link;
    // A ring of joints is an error of its own.
    for _ in 0..m.links.len() {
        let Some(j) = m.holds(at) else { return m.base() != Some(at) };
        if m.joints[j].kind != JointKind::Fixed {
            return true;
        }
        at = m.joints[j].parent;
    }
    true
}

fn bodies(m: &Machine, out: &mut Diags) {
    for u in &m.units {
        if let (Some((link, _)), None) = (&u.mount, u.mass_kg)
            && swings(m, *link)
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
    moved(m, out);
    out.extend(weight(m));
}

/// Against the `limits` of this machine (J013).
pub fn weight(m: &Machine) -> Diags {
    let mut out = Diags::default();
    let all: f64 = (0..m.links.len()).map(|l| m.mass(l).kg).sum();
    if let Some(most) = m.limits.mass_kg.filter(|most| all > *most) {
        let text = format!(
            "the links and what is mounted on them weigh {}, more than the {} allowed",
            format_si(all * 1e3, Unit::Gram),
            format_si(most * 1e3, Unit::Gram)
        );
        out.push(Diag::error("J013", text).help("`limits { mass .. }`"));
    }
    out
}

/// A part on the shaft of a drive, or behind a gear on it.
struct Turning {
    part: PartId,
    /// Turns of it for one of the shaft that the machine drives by, without the sign.
    turns: f64,
}

/// All that turns with the shaft of a drive, and what the machine has instead of it left out.
fn turning(m: &Machine, drive: &Drive) -> Vec<Turning> {
    let d = m.design(drive.unit);
    let gone = &m.units[drive.unit].replaced;
    // The shaft that moves the joint may be wired to nothing on the board.
    let mut found = vec![Turning { part: drive.part, turns: 1.0 }];
    let mut open: Vec<(Option<NetId>, f64)> = vec![(d.parts[drive.part].pins[drive.pin], 1.0)];
    if let Some((ratio, outside, other)) = gear(d, drive.part, drive.pin) {
        open.push((d.parts[drive.part].pins[other], if outside { ratio } else { 1.0 / ratio }));
    }
    while let Some((net, turns)) = open.pop() {
        for pin in net.map_or(&[][..], |n| &d.nets[n].pins) {
            if gone.contains(&pin.part) || found.iter().any(|t| t.part == pin.part) {
                continue;
            }
            found.push(Turning { part: pin.part, turns });
            if let Some((ratio, outside, other)) = gear(d, pin.part, pin.pin) {
                open.push((d.parts[pin.part].pins[other], if outside { turns * ratio } else { turns / ratio }));
            }
        }
    }
    found
}

/// Of a gear between two shafts: its ratio without the sign, whether this pin is the slow side, and the
/// pin of the other side.
fn gear(d: &Design, part: PartId, pin: usize) -> Option<(f64, bool, usize)> {
    let ratio = d.parts[part].params.get("ratio")?.value.abs();
    let side =
        |name: &str| d.def(part).ports.iter().find(|p| p.interface == Interface::Shaft && p.name == name)?.roles.first().map(|r| r.1);
    let (fast, slow) = (side("in")?, side("out")?);
    (ratio > 0.0 && (pin == fast || pin == slow)).then_some((ratio, pin == slow, if pin == slow { fast } else { slow }))
}

/// N m that the brakes on a drive hold at its joint without any supply; `None` if there is no brake.
fn brakes(m: &Machine, drive: &Drive) -> Option<f64> {
    let d = m.design(drive.unit);
    let each = turning(m, drive).into_iter().filter_map(|t| Some(d.parts[t.part].params.get("holds")?.value * t.turns));
    each.reduce(|a, b| a + b).map(|all| all * drive.ratio.abs())
}

/// The chips without which no current can brake a motor: what its windings and the gates of the transistors at them hang on. None if a
/// relay or a switch sits at the windings, which may short them without anybody's help.
fn moves(d: &Design, motors: &BTreeSet<PartId>) -> Option<BTreeSet<PartId>> {
    let runs = |n: &NetId| d.nets[*n].kind != NetKind::Ground && d.nets[*n].volts.is_none();
    let nets_of = |part: PartId| d.parts[part].pins.iter().flatten().copied().filter(runs).collect::<BTreeSet<NetId>>();
    let feeds = |part: PartId| d.def(part).pins.iter().any(|p| p.kind == PinKind::PowerIn);
    let mut chips: BTreeSet<PartId> = motors.iter().copied().filter(|p| feeds(*p)).collect();
    let windings: BTreeSet<NetId> = motors.iter().flat_map(|p| nets_of(*p)).collect();
    let mut seen = windings.clone();
    let mut next: Vec<NetId> = windings.into_iter().collect();
    while let Some(net) = next.pop() {
        for pin in &d.nets[net].pins {
            let def = d.def(pin.part);
            let more: BTreeSet<NetId> = match def.class {
                PartClass::Relay | PartClass::Switch => return None,
                _ if def.is_virtual() || motors.contains(&pin.part) => continue,
                PartClass::Transistor => {
                    let gates = d.parts[pin.part].elements.iter().filter(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos));
                    let gates = gates.filter_map(|e| if let Node::Pin(i) = e.nodes[1] { d.parts[pin.part].pins[i] } else { None });
                    gates.filter(runs).collect()
                }
                // What stands in series with a gate, or measures a current.
                PartClass::Resistor => nets_of(pin.part),
                PartClass::Mcu => continue,
                _ if feeds(pin.part) => {
                    let drives = |k: PinKind| matches!(k, PinKind::Output | PinKind::PowerOut | PinKind::Passive);
                    if drives(def.pins[pin.pin].kind) {
                        chips.insert(pin.part);
                    }
                    continue;
                }
                _ => continue,
            };
            next.extend(more.into_iter().filter(|n| seen.insert(*n)));
        }
    }
    Some(chips)
}

/// Joints that are to brake or to hold when something is wrong, by a drive from which the stop takes what it needs for that.
fn lets_go(m: &Machine, out: &mut Diags) {
    let wiring = Wiring::new(m, None);
    for j in m.joints.iter().filter(|j| matches!(j.safe, Safe::Damp | Safe::Hold)) {
        let Some(drive) = &j.drive else { continue };
        let d = m.design(drive.unit);
        let motors = turning(m, drive).into_iter().map(|t| t.part).collect();
        let Some(chips) = moves(d, &motors) else { continue };
        for s in &m.stops {
            let taken = |pin: &&PinRef| {
                chips.contains(&pin.part) && matches!(d.def(pin.part).pins[pin.pin].kind, PinKind::Input | PinKind::PowerIn)
            };
            let mut nets = s.cuts.iter().flat_map(|c| {
                let place = (c.unit, c.net);
                // Through a cable as well.
                wiring.groups.iter().find(|g| g.contains(&place)).map_or_else(|| vec![place], |g| g.iter().copied().collect())
            });
            let lost = nets.find_map(|(unit, net)| if unit == drive.unit { d.nets[net].pins.iter().find(taken) } else { None });
            let Some(pin) = lost else { continue };
            let (word, does) = if j.safe == Safe::Damp { ("damp", "slows it down") } else { ("hold", "holds it") };
            let (chip, pin) = (m.part_name(drive.unit, pin.part), &d.def(pin.part).pins[pin.pin].name);
            let text =
                format!("joint {} says `safe {word}`, and {} takes {chip}.{pin} away, so nothing {does}: it turns freely", j.name, s.name);
            let help = "`safe coast` says what happens; `sim` shows how far and how hard it falls. To brake after the stop, short the motor with \
                        a relay that closes without current, or put a brake on the shaft that a spring closes: `safe brake`";
            out.push(Diag::warning("J029", text).at_opt(j.origin.as_ref()).about(&j.name).about(&s.name).help(help));
        }
    }
}

/// Buttons that are there to stop the machine, and no `stop` that says what is dead once they are pressed.
fn unpromised(m: &Machine, out: &mut Diags) {
    for (unit, u) in m.units.iter().enumerate() {
        let d = m.design(unit);
        let buttons = (0..d.parts.len()).filter(|p| !u.replaced.contains(p) && crate::safety::stops(d, *p).is_some());
        for part in buttons.filter(|p| !m.stops.iter().any(|s| (s.unit, s.part) == (unit, *p))) {
            let name = m.part_name(unit, part);
            let text = format!("{name} is there to stop something, and no `stop` of the machine says what is dead once it is pressed");
            let help = format!(
                "`stop halt {{ press {name}; cuts UNIT/NET ..1V; within 100ms }}`: `check` then looks for a way past it, and `sim` measures it"
            );
            out.push(Diag::note("J039", text).at_opt(u.origin.as_ref()).about(&u.name).help(help));
        }
    }
}

/// Brakes that are not there, gears that count twice, and what the bench has left on a shaft.
fn shafts(m: &Machine, out: &mut Diags) {
    for j in &m.joints {
        let Some(drive) = &j.drive else { continue };
        let (d, unit) = (m.design(drive.unit), &m.units[drive.unit]);
        let shaft = format!("{}.{}", m.part_name(drive.unit, drive.part), d.def(drive.part).pins[drive.pin].name);
        if j.safe == Safe::Brake && brakes(m, drive).is_none() {
            let text = format!("joint {} is to brake without supply, and nothing on {shaft} does", j.name);
            let help = "a motor whose wires are shorted only slows down: that is `safe damp`. Put a brake that closes by a spring on the shaft; \
                        its package says with `param holds number 2` how many Nm it holds";
            out.push(Diag::error("J016", text).at_opt(j.origin.as_ref()).about(&j.name).help(help));
        }
        let own = [PinRef { part: drive.part, pin: drive.pin }];
        let net = d.parts[drive.part].pins[drive.pin];
        for pin in net.map_or(&own[..], |n| &d.nets[n].pins) {
            let (path, param) = (&d.parts[pin.part].path, |name: &str| d.parts[pin.part].params.contains_key(name));
            if unit.replaced.contains(&pin.part) {
                continue;
            }
            let geared = gear(d, pin.part, pin.pin);
            if let Some((ratio, true, _)) = geared {
                if (drive.ratio.abs() - 1.0).abs() > 1e-9 {
                    let text = format!(
                        "between the motor and joint {} are two gears: {} with {ratio}:1 and the `drive` with {}:1, together {}:1",
                        j.name,
                        m.part_name(drive.unit, pin.part),
                        drive.ratio.abs(),
                        ratio * drive.ratio.abs()
                    );
                    let help = format!(
                        "if there is only one, take the shaft before {path} for the drive and leave {path} out with `without`, or drop `ratio`"
                    );
                    out.push(Diag::warning("J017", text).at_opt(j.origin.as_ref()).about(&j.name).help(help));
                }
                continue;
            }
            if pin.part != drive.part && d.def(pin.part).is_virtual() && !unit.kept.contains(&pin.part) && !param("holds") {
                let text = format!("{} is still on {shaft}, which moves joint {} now", m.part_name(drive.unit, pin.part), j.name);
                let help = format!(
                    "it stands for the world in the tests of this device alone: `{}: .. {{ without {path} }}`; if it belongs to the machine, `with` in place of `without`",
                    unit.name
                );
                out.push(Diag::warning("J007", text).at_opt(unit.origin.as_ref()).about(&unit.name).help(help));
            }
        }
    }
}

/// Whether each drive can hold what hangs on its joint, in the pose in which that is hardest.
/// What the joints between the two ends of a cable do to it.
fn moved(m: &Machine, out: &mut Diags) {
    let link = |unit: UnitId| m.units[unit].mount.as_ref().map(|(link, _)| *link);
    let up = |mut at: LinkId| {
        let mut path = BTreeSet::new();
        while let Some((j, joint)) = m.joints.iter().enumerate().find(|(_, j)| j.child == at)
            && path.insert(j)
        {
            at = joint.parent;
        }
        path
    };
    for c in &m.cables {
        let (Some(a), Some(b)) = (link(c.from.unit), link(c.to.unit)) else { continue };
        let between: Vec<JointId> = up(a).symmetric_difference(&up(b)).copied().filter(|j| m.joints[*j].kind != JointKind::Fixed).collect();
        let names = |all: &[JointId]| all.iter().map(|j| m.joints[*j].name.as_str()).collect::<Vec<_>>().join(" ");
        let unsaid: Vec<JointId> = between.iter().copied().filter(|j| !c.over.contains(j)).collect();
        if !unsaid.is_empty() {
            let text = format!(
                "cable {} goes from {} to {} and does not say that {} moves it",
                c.name,
                m.links[a].name,
                m.links[b].name,
                names(&unsaid)
            );
            let help = format!("`over {}`: then it is known what bends it and what it has to last", names(&between));
            out.push(about(m, Diag::warning("J037", text), c).help(help));
        }
        for j in between.iter().map(|j| &m.joints[*j]).filter(|j| j.kind == JointKind::Slide) {
            // Wherever the ends stand, at one end of the travel they are half of it apart or more.
            let (travel, least) = ((j.range.max - j.range.min) * 1e3, (j.range.max - j.range.min) * 5e2);
            if c.length_mm < least {
                let mm = |v: f64| format_si(v / 1e3, Unit::Metre);
                let text =
                    format!("cable {} is {} long, and {} takes its ends {} along each other", c.name, mm(c.length_mm), j.name, mm(travel));
                let help =
                    format!("at one end of the travel they are {} apart at least, and a cable that is moved needs a loop", mm(least));
                out.push(about(m, Diag::error("J038", text), c).help(help));
            }
        }
    }
}

/// What rods bear while the machine stands still: against their `force`, and against the load under which a slender one bends aside (Euler, both ends free
/// to turn). One without a `force` is a note.
fn pulled(m: &Machine, bodies: &nihilo_motion::Bodies, out: &mut Diags) {
    for ((r, [draws, pushes]), i) in m.rods.iter().zip(bodies.most_borne()).zip(0..) {
        let newton = |v: f64| format_si(v, Unit::Newton);
        let d = |d: Diag| d.at_opt(r.origin.as_ref()).about(&r.name);
        let most = draws.max(pushes);
        match r.force {
            Some(force) if most > force => {
                let text =
                    format!("`rod {}` has to bear {} while the machine stands still, and bears {}", r.name, newton(most), newton(force));
                out.push(d(Diag::error("J049", text)).help("a stronger rod and ends, a longer lever where it ends, or less weight"));
            }
            Some(_) => {}
            None => {
                let text =
                    format!("nobody says what `rod {}` bears: {} while the machine stands still, more when it moves", r.name, newton(most));
                out.push(d(Diag::note("J049", text)).help("say its `force`, that of its ends as their maker gives it"));
            }
        }
        // E I / l2 from the stiffness of a full round one: E A / l, and I / A = d2 / 16.
        let Some(round) = r.round_mm.filter(|_| r.material.is_some()) else { continue };
        let length = bodies.rods[i].length;
        let across = std::f64::consts::PI * round * 1e-3;
        let euler = across * across * r.stiffness / (16.0 * length);
        let meant = pushes.max(r.force.unwrap_or(0.0));
        if euler < meant {
            let whose = if pushes > euler { "which it gets while the machine stands still" } else { "less than its `force`" };
            let text = format!("`rod {}` bends aside under {}, {whose}", r.name, newton(euler));
            let help = "a thicker or a shorter one; a tube is stiffer than a full one of the same weight, and may say its own `stiffness`";
            let sort = if pushes > euler { Diag::error("J049", text) } else { Diag::warning("J049", text) };
            out.push(d(sort).help(help));
        }
    }
}

fn held(m: &Machine, out: &mut Diags) -> Vec<Hold> {
    let mut all = Vec::new();
    let (Moving { bodies, .. }, light) = Moving::new(m, |d| rotor(m, d));
    out.extend(light);
    if !m.rods.is_empty() {
        let mut start = bodies.at_start();
        let held = vec![false; start.len()];
        if let Err(apart) = bodies.close(&mut start, &held) {
            out.push(bodies.stuck(&apart, "no place within the ranges of the joints").at_opt(m.rods[apart[0].rod].origin.as_ref()));
            return all;
        }
        pulled(m, &bodies, out);
    }
    for mut h in bodies.hardest() {
        // What sines and cosines leave of nothing.
        if h.torque < 1e-9 {
            h.torque = 0.0;
        }
        let Some(j) = bodies.links[h.joint].joint.axis().and_then(|a| m.joints.iter().find(|j| j.name == a.name)) else { continue };
        let Some(drive) = &j.drive else { continue };
        let unit = if j.kind == JointKind::Slide { Unit::Newton } else { Unit::NewtonMetre };
        all.push(Hold { joint: j.name.clone(), torque: h.torque, most: j.max_torque, unit });
        if j.safe == Safe::Brake
            && let Some(brake) = brakes(m, drive).filter(|b| h.torque > *b)
        {
            let nm = |v| format_si(v, unit);
            let text = format!("without supply {} has to hold {} against gravity, and its brake holds {}", j.name, nm(h.torque), nm(brake));
            let help = "a stronger brake, or one before a gear with more turns";
            out.push(Diag::error("J016", text).at_opt(j.origin.as_ref()).about(&j.name).help(help));
        }
        let Some(most) = j.max_torque else { continue };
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
    all
}
