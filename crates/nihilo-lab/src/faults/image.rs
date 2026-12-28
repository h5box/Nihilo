//! Faults in a running circuit: switches that open a pin or join two nets, a few in one image.

use super::list::{Case, Chip, Effect, Level, TOUCH_OHMS};
use crate::plan::faults::extra_def;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// So many switches in one image. Each may tie two circuits together that were solved apart.
const SWITCHES: usize = 16;
/// Of a wire that a switch stands for, ohm: a tenth of a millivolt at one ampere.
const WIRE_OHMS: f64 = 1e-4;
/// Of nothing at all, ohm.
const AIR_OHMS: f64 = 1e12;
/// What an open pin that listens hangs on, ohm.
const HANG_OHMS: f64 = 100e3;

/// What a switch is for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Switch {
    Cut(PinRef),
    Join(NetId, NetId),
}

/// What is done to a session to put a fault in.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Param {
        part: PartId,
        element: String,
        param: &'static str,
        value: f64,
    },
    /// Net, volts, ohms.
    Inject(NetId, f64, f64),
    Chip(PartId, Chip),
    Held {
        part: PartId,
        stimulus: String,
        value: Option<f64>,
    },
}

/// A design with the switches that some faults need. All parts and nets of the device keep
/// their numbers.
pub struct Prepared {
    pub design: Design,
    /// By their places in the list of cases.
    pub cases: Vec<usize>,
    pub switches: BTreeMap<Switch, String>,
    /// The nets on which cut pins are.
    loose: BTreeMap<PinRef, NetId>,
    part: PartId,
    ground: NetId,
}

/// Deals the cases out to images. Neighbours in the list, which often share a switch, come together.
pub fn deal(d: &Design, cases: &[Case]) -> Vec<Prepared> {
    struct Hand {
        members: Vec<usize>,
        have: Vec<Switch>,
        slow: bool,
    }
    let mut all: Vec<Hand> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let mut needs: Vec<Switch> = c.ways.iter().flatten().filter_map(|e| switch(d, e)).collect();
        needs.sort();
        needs.dedup();
        let slow = needs.iter().any(|s| matches!(s, Switch::Cut(r) if is_at_bridge(d, *r)));
        let fits = |h: &Hand| {
            let new = needs.iter().filter(|s| !h.have.contains(s)).count();
            if slow || h.slow { h.have == needs } else { new == 0 || h.have.is_empty() || h.have.len() + new <= SWITCHES }
        };
        match all.iter_mut().find(|h| fits(h)) {
            Some(h) => {
                h.members.push(i);
                h.have.extend(needs.into_iter().filter(|s| !h.have.contains(s)).collect::<Vec<_>>());
            }
            None => all.push(Hand { members: vec![i], have: needs, slow }),
        }
    }
    all.into_iter().map(|h| prepare(d, h.members, h.have)).collect()
}

/// The cases `next`, which are played after or beside `first`, by the images in which they go: whoever makes a converter slow gets
/// one of its own, behind all others, which share theirs.
pub fn apart(d: &Design, cases: &[Case], first: &[usize], next: &[usize]) -> Vec<Vec<usize>> {
    let slow = |c: &usize| is_slow(d, &cases[*c]);
    let (alone, together): (Vec<usize>, Vec<usize>) = next.iter().copied().partition(|c| slow(c) && !first.iter().any(slow));
    let shared = Some(together).filter(|t| !t.is_empty());
    shared.into_iter().chain(alone.into_iter().map(|c| vec![c])).collect()
}

/// Whether it cuts a pin at the bridge of a converter.
pub fn is_slow(d: &Design, case: &Case) -> bool {
    let mut switches = case.ways.iter().flatten().filter_map(|e| switch(d, e));
    switches.any(|s| matches!(s, Switch::Cut(r) if is_at_bridge(d, r)))
}

/// Whether the bridge of a converter works on this pin. With a switch there its coil does not hang on it any more, and
/// each of its pulses has to be played: whatever shares the image would wait for that.
fn is_at_bridge(d: &Design, r: PinRef) -> bool {
    let elements = &d.parts[r.part].elements;
    let mut near = vec![Node::Pin(r.pin)];
    let mut next = 0;
    while let Some(n) = near.get(next).cloned() {
        next += 1;
        for e in elements.iter().filter(|e| e.nodes.contains(&n)) {
            match e.kind {
                ElementKind::Bridge => return true,
                ElementKind::Resistor => near.extend(e.nodes.iter().filter(|x| !near.contains(x)).cloned().collect::<Vec<_>>()),
                _ => {}
            }
        }
    }
    false
}

fn switch(d: &Design, e: &Effect) -> Option<Switch> {
    match e {
        Effect::Cut(r) => Some(Switch::Cut(*r)),
        // Ground is where every net can be touched from outside.
        Effect::Join(a, b) if *a != d.ground && *b != d.ground => Some(Switch::Join(*a, *b)),
        _ => None,
    }
}

fn prepare(d: &Design, cases: Vec<usize>, wanted: Vec<Switch>) -> Prepared {
    let mut design = d.clone();
    let part = d.parts.len();
    let (mut pins, mut elements) = (Vec::new(), Vec::new());
    let (mut switches, mut loose) = (BTreeMap::new(), BTreeMap::new());
    for (i, s) in wanted.into_iter().enumerate() {
        let (ends, closed) = match s {
            Switch::Join(a, b) => ([a, b], false),
            Switch::Cut(r) => {
                let Some(net) = design.parts[r.part].pins[r.pin] else { continue };
                let own = design.nets.len();
                let goes: Vec<PinRef> = plugged(d, r).into_iter().chain([r]).collect();
                design.nets[net].pins.retain(|x| !goes.contains(x));
                for x in &goes {
                    design.parts[x.part].pins[x.pin] = Some(own);
                }
                let (name, kind, volts) = (format!("({})", d.pin_path(r)), design.nets[net].kind, design.nets[net].volts);
                design.nets.push(Net { name, kind, volts, class: NetClass::default(), pins: goes, origin: None });
                loose.insert(r, own);
                ([own, net], true)
            }
        };
        for (k, net) in ends.into_iter().enumerate() {
            design.nets[net].pins.push(PinRef { part, pin: 2 * i + k });
            pins.push(Some(net));
        }
        let name = format!("s{i}");
        elements.push(element(&name, 2 * i, closed));
        switches.insert(s, name);
    }
    if !elements.is_empty() {
        let def = design.defs.len();
        design.defs.push(extra_def("Faults", (0..pins.len()).map(|i| end(format!("E{i}"))).collect()));
        design.parts.push(Part {
            path: "(faults)".into(),
            refdes: "(faults)".into(),
            def,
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
    }
    Prepared { design, cases, switches, loose, part, ground: d.ground }
}

/// The wires of the harness that lead to a contact. One that is only said to be on the net is taken
/// to be at the first contact of that.
fn plugged(d: &Design, contact: PinRef) -> Vec<PinRef> {
    let is_contact = |r: PinRef| d.def(r.part).class == PartClass::Connector;
    if !is_contact(contact) {
        return Vec::new();
    }
    let Some(net) = d.parts[contact.part].pins[contact.pin] else { return Vec::new() };
    let first = d.pins_on(net).map(|(r, _)| r).find(|r| is_contact(*r));
    let here = |r: &PinRef| {
        let mut said = d.plugged(*r).peekable();
        if said.peek().is_none() { first == Some(contact) } else { said.any(|real| real == contact) }
    };
    d.pins_on(net).map(|(r, _)| r).filter(|r| !d.def(r.part).on_board()).filter(here).collect()
}

fn element(name: &str, pin: usize, closed: bool) -> Element {
    let params = [
        ("ron", if closed { WIRE_OHMS } else { TOUCH_OHMS }),
        ("roff", AIR_OHMS),
        ("closed", f64::from(closed)),
        ("limit", 0.0),
        ("arc", 0.0),
    ];
    Element {
        name: name.into(),
        kind: ElementKind::Switch,
        nodes: vec![Node::Pin(pin), Node::Pin(pin + 1)],
        params: params.map(|(k, v)| (k.to_string(), v)).into(),
        bind: BTreeMap::new(),
    }
}

fn end(name: String) -> PinDef {
    PinDef {
        inside: false,
        name,
        pads: Vec::new(),
        kind: PinKind::Passive,
        thermistor: None,
        supply: None,
        against: None,
        operating: None,
        per: None,
        absolute: None,
        absolute_over_supply: None,
        vih: None,
        vil: None,
        drive_ohms: None,
        pull_ohms: None,
        max_amps: None,
        draws_amps: None,
        leakage_amps: None,
        clamp_max_amps: None,
        farads: None,
        resolution: None,
        rests_high: None,
        off_while: None,
        required: false,
        optional: false,
    }
}

impl Prepared {
    /// What puts this way of a fault in. `highest`: of every net of the device, over all sound runs.
    pub fn acts(&self, way: &[Effect], highest: &[f64]) -> Vec<Act> {
        let throw = |s: Switch, closed: bool| {
            let element = self.switches[&s].clone();
            Act::Param { part: self.part, element, param: "closed", value: f64::from(closed) }
        };
        let one = |e: &Effect| match e {
            Effect::Param { part, element, param, value } => Act::Param { part: *part, element: element.clone(), param, value: *value },
            Effect::Cut(r) => throw(Switch::Cut(*r), false),
            Effect::Join(a, b) if *a == self.ground => Act::Inject(*b, 0.0, TOUCH_OHMS),
            Effect::Join(a, b) if *b == self.ground => Act::Inject(*a, 0.0, TOUCH_OHMS),
            Effect::Join(a, b) => throw(Switch::Join(*a, *b), true),
            Effect::Hang(r, level) => {
                let volts = match level {
                    Level::Ground => 0.0,
                    Level::Supply(net) => highest[*net],
                    Level::Highest => self.net_before(*r).map_or(0.0, |n| highest[n]),
                };
                Act::Inject(self.loose[r], volts, HANG_OHMS)
            }
            Effect::Held { part, stimulus, value } => Act::Held { part: *part, stimulus: stimulus.clone(), value: *value },
            Effect::Chip(part, how) => Act::Chip(*part, *how),
        };
        way.iter().map(one).collect()
    }

    /// The nets of which the loose ends are a part while their switches are closed, in the order of the nets that they are by themselves.
    pub fn ends(&self) -> Vec<NetId> {
        let mut own: Vec<(NetId, PinRef)> = self.loose.iter().map(|(r, net)| (*net, *r)).collect();
        own.sort();
        own.into_iter().map(|(_, r)| self.net_before(r).expect("its switch is there")).collect()
    }

    /// The net on which a cut pin is while its switch is closed.
    fn net_before(&self, r: PinRef) -> Option<NetId> {
        let name = &self.switches[&Switch::Cut(r)];
        let e = self.design.parts[self.part].elements.iter().find(|e| e.name == *name)?;
        let Node::Pin(pin) = &e.nodes[1] else { return None };
        self.design.parts[self.part].pins[*pin]
    }
}

#[cfg(test)]
mod tests {
    use super::super::list;
    use super::*;
    use nihilo_lang::Project;

    /// The pin of the coil gets an image of its own: with a switch between, the pulses of the converter do not go by their
    /// mean.
    #[test]
    fn who_makes_a_converter_slow_is_alone() {
        let test = concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry/power/ap63205/test");
        let p = Project::load(std::path::Path::new(test)).unwrap();
        let d = nihilo_lang::compile(&p).design.unwrap();
        let faults = list::faults(&d);
        let cases = list::cases(&d, &faults);
        let sw = d.part_by_path("u").map(|part| PinRef { part, pin: d.def(part).pin("SW").unwrap() }).unwrap();
        let cuts = |i: usize| cases[i].ways.iter().flatten().any(|e| *e == Effect::Cut(sw));
        let images = deal(&d, &cases);
        let mut dealt: Vec<usize> = images.iter().flat_map(|i| i.cases.clone()).collect();
        dealt.sort();
        assert_eq!(dealt, (0..cases.len()).collect::<Vec<_>>());
        let with: Vec<&Prepared> = images.iter().filter(|i| i.switches.contains_key(&Switch::Cut(sw))).collect();
        assert_eq!(with.len(), 1);
        assert!(with[0].cases.iter().all(|i| cuts(*i)), "{:?}", with[0].cases);
    }

    /// The same where faults come one after the other: whatever does not touch that pin does not wait for its pulses.
    #[test]
    fn what_breaks_next_is_not_made_slow() {
        let test = concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry/power/ap63205/test");
        let p = Project::load(std::path::Path::new(test)).unwrap();
        let d = nihilo_lang::compile(&p).design.unwrap();
        let faults = list::faults(&d);
        let cases = list::cases(&d, &faults);
        let sw = d.part_by_path("u").map(|part| PinRef { part, pin: d.def(part).pin("SW").unwrap() }).unwrap();
        let cuts = |i: &usize| cases[*i].ways.iter().flatten().any(|e| *e == Effect::Cut(sw));
        let of_chip = |i: &usize| cases[*i].ways.iter().flatten().any(|e| matches!(e, Effect::Cut(r) if r.part == sw.part));
        let all: Vec<usize> = (0..cases.len()).collect();
        let slow = all.iter().copied().find(cuts).unwrap();
        let first = all.iter().copied().find(|i| !of_chip(i)).unwrap();
        let groups = apart(&d, &cases, &[first], &all);
        assert!(all.iter().filter(|i| !of_chip(i)).all(|i| groups[0].contains(i)) && !groups[0].contains(&slow), "{groups:?}");
        assert!(groups[1..].contains(&vec![slow]) && groups[1..].iter().all(|g| g.len() == 1 && of_chip(&g[0])), "{groups:?}");
        assert_eq!(groups.concat().len(), all.len());
        // Where the first one makes it slow, nothing is won.
        assert_eq!(apart(&d, &cases, &[slow], &all), std::slice::from_ref(&all));
        assert_eq!(apart(&d, &cases, &[first], &[]), Vec::<Vec<usize>>::new());
    }
}
