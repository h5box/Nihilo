//! Pins that come off and nets that touch while a device runs: switches behind all that is there, so that no part and no net of
//! the device gets another number.

use crate::*;
use std::collections::BTreeMap;

/// Two things that touch, ohm. The same as in the mistakes of an assembly line.
pub const TOUCH_OHMS: f64 = 0.05;
/// Of a wire that a switch stands for, ohm: a tenth of a millivolt at one ampere.
pub const WIRE_OHMS: f64 = 1e-4;
/// Of nothing at all, ohm.
const AIR_OHMS: f64 = 1e12;

/// What a switch is for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Switch {
    Cut(PinRef),
    Join(NetId, NetId),
}

/// A design with switches.
pub struct Switched {
    pub design: Design,
    pub switches: BTreeMap<Switch, String>,
    /// The nets on which cut pins are.
    pub loose: BTreeMap<PinRef, NetId>,
    /// The part that all switches are in, called `path`.
    pub part: PartId,
}

/// The device with a switch for each of these. As long as nobody turns one it does what it did.
pub fn switched(d: &Design, wanted: Vec<Switch>, path: &str) -> Switched {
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
                let over = design.nets[net].over;
                design.nets.push(Net { name, kind, volts, over, pins: goes, ..Net::default() });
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
        design.defs.push(extra_def("Switches", (0..pins.len()).map(|i| end(format!("E{i}"))).collect()));
        design.parts.push(Part {
            path: path.into(),
            refdes: path.into(),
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
    Switched { design, switches, loose, part }
}

/// Who plays the scenarios in which a pin comes off, see [`Design::torn_apart`].
const TORN: &str = "(cut)";

impl Design {
    /// All scenarios, those in which pins come off as well.
    pub fn stories(&self) -> impl Iterator<Item = &Scenario> {
        self.scenarios.iter().chain(&self.torn)
    }

    /// A device that can play the scenarios in which pins come off, and no other: each such pin on a net of its own, joined with
    /// the one it was on by a switch that the scenario opens. None without such scenarios.
    pub fn torn_apart(&self) -> Option<Design> {
        let mut wanted: Vec<Switch> = self.torn.iter().flat_map(|s| &s.cuts).map(|c| Switch::Cut(c.pin)).collect();
        if wanted.is_empty() {
            return None;
        }
        wanted.sort();
        wanted.dedup();
        let Switched { mut design, switches, part, .. } = switched(self, wanted, TORN);
        let closed = |name: &String| StimulusDef {
            name: name.clone(),
            default: Quantity::new(1.0, Unit::One),
            range: Some(Range { min: 0.0, max: 1.0 }),
            bench: None,
            passing: false,
            differs: false,
            instrument: true,
            aside: true,
            brief: String::new(),
            ask: None,
            hand: None,
        };
        let def = design.parts[part].def;
        design.defs[def].stimuli = switches.values().map(closed).collect();
        for e in &mut design.parts[part].elements {
            e.bind.insert("closed".into(), e.name.clone());
        }
        // It tells of scenarios that are not there.
        design.safety = None;
        design.scenarios = std::mem::take(&mut design.torn);
        for s in &mut design.scenarios {
            for c in std::mem::take(&mut s.cuts) {
                let stimulus = switches[&Switch::Cut(c.pin)].clone();
                let action = match c.hold {
                    Some(hold) => Action::Pulse { part, stimulus, value: 0.0, hold },
                    None => Action::Set { part, stimulus, value: 0.0, over: 0.0 },
                };
                s.steps.push(Step { at: c.at, node: c.node, action });
            }
            s.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        Some(design)
    }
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

/// Whether the bridge of a converter works on this pin. With a switch there its coil does not hang on it any more, and
/// each of its pulses has to be played: whatever shares the image would wait for that.
pub fn is_at_bridge(d: &Design, r: PinRef) -> bool {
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

/// A type of part that no source mentions and nobody buys.
pub fn extra_def(name: &str, pins: Vec<PinDef>) -> PartDef {
    PartDef {
        name: name.into(),
        package: String::new(),
        version: String::new(),
        brief: String::new(),
        class: PartClass::Harness,
        pins,
        ports: Vec::new(),
        functions: Vec::new(),
        footprints: Vec::new(),
        body: Body::default(),
        ratings: Ratings::default(),
        needs: Vec::new(),
        stimuli: Vec::new(),
        params: Vec::new(),
        behavior: None,
        through: None,
        drivers: Vec::new(),
        accessories: Vec::new(),
        mates: Vec::new(),
        off_board: false,
        plug: None,
        plug_pins: Vec::new(),
        plug_varies: None,
        analog: Vec::new(),
        mass_g: None,
        forgets: None,
        assumes: Vec::new(),
        fails: Vec::new(),
        tells_temperature: false,
        lens: None,
        screen: None,
        span: None,
    }
}
