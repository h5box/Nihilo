//! Whether a stop cuts what it says, whatever firmware does.
//!
//! For each net the highest voltage is sought that it can have for good after the press, with
//! everything at its worst: a pin of a controller or of any other chip has the voltage that
//! hurts most, other contacts are open or closed, and a transistor conducts until its gate is
//! proved to be too low, and stays proved for all the others. Resistors are the only thing that
//! divides a voltage, and what comes through a diode is shared like that too. So a net that is found dead is dead, while one that is found alive may
//! need several things to come together.
//!
//! Voltages are those that stay: what capacitors still hold and how long that takes, and what a
//! motor feeds back while something turns it, is for the simulation. What leaks through open
//! contacts and transistors that are off is left out.

use crate::machine::{Wiring, contact};
use nihilo_ir::Unit;
use nihilo_ir::machine::{Machine, Stop, UnitId};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// A transistor is off below this share of the threshold in its model, which is a typical one:
/// it scatters and falls with heat. Our own choice.
const SURELY_OFF: f64 = 0.5;
/// Volts below which no chip does anything. Our own choice, below the threshold of silicon.
const ASLEEP: f64 = 0.5;
/// A resistance above it holds no gate against leakage. Our own choice.
const HOLDS_OHMS: f64 = 5e6;
/// A pin of a chip gives no more than so many times what the source says of its rail.
const RAIL: f64 = 1.1;
/// Of a package: outputs that the chip holds low while an input is low.
const LOW_WHILE_LOW: &str = "low-while-low";
/// Of a package: outputs that the chip holds low while an input is high, and high while it is low.
const INVERTS: &str = "inverts";
/// Volts that count as the same.
const SAME: f64 = 1e-6;

/// Volts by which a node has to fall before all that hangs on it is looked at again.
const WORTH: f64 = 0.01;
/// Siemens of a diode that conducts: far more than any resistor beside it has.
const CONDUCTS: f64 = 1e3;
/// So often it is tried to find out which diodes conduct.
const ROUNDS: usize = 400;

const GROUND: usize = 0;

/// A node that is no net.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Spot<'a> {
    /// A pin that is connected with nothing.
    Pin(UnitId, PartId, usize),
    Inside(UnitId, PartId, &'a str),
}

/// Current can go this way: `to` has at least the voltage of `from` plus `add`.
struct Way {
    from: usize,
    to: usize,
    add: f64,
    part: (UnitId, PartId),
    /// Nothing but a diode: it gives no more than comes to it.
    diode: bool,
    /// Conducts only if this valve does.
    valve: Option<usize>,
    /// Conducts only if one of these has a voltage.
    fed: Vec<usize>,
}

/// A pin that a chip can put at any voltage up to that of its supply.
struct Source {
    at: usize,
    pin: (UnitId, PinRef),
    /// Without anything that feeds it: what comes from outside.
    volts: f64,
    fed: Vec<usize>,
    /// It is low, whatever else goes on in the chip, while one of these is shut.
    low: Vec<usize>,
    /// It is high while one of these is shut.
    high: Vec<usize>,
}

/// What holds a pin while an input is where the stop puts it: valves that are shut then.
#[derive(Clone, Default)]
struct Held {
    low: Vec<usize>,
    high: Vec<usize>,
}

/// What gives a node its voltage and takes nothing back: a node before it, or something firm of so many volts.
struct Give {
    from: Result<usize, f64>,
    to: usize,
}

/// What a voltage opens and closes.
struct Valve {
    part: (UnitId, PartId),
    kind: ValveKind,
    gate: usize,
    /// Of a transistor. Of a chip its supply.
    source: usize,
    /// Below it nothing conducts.
    threshold: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum ValveKind {
    Element(ElementKind),
    /// The input of a chip that does something to an output while it is low.
    LowInput,
    /// The same while it is high.
    HighInput,
}

impl ValveKind {
    fn is_input(self) -> bool {
        matches!(self, ValveKind::LowInput | ValveKind::HighInput)
    }
}

struct Resistor {
    ends: [usize; 2],
    ohms: f64,
    part: (UnitId, PartId),
    /// The output of a chip: there only while one of these is shut.
    low: Option<Vec<usize>>,
}

impl Resistor {
    fn there(&self, open: &[bool]) -> bool {
        self.low.as_ref().is_none_or(|low| low.iter().any(|v| !open[*v]))
    }
}

/// One thing that does not work.
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    /// The contacts of the button stay as they were.
    Button,
    Wire(usize, usize),
    /// It conducts whatever its gate says.
    Valve(usize),
}

struct Circuit {
    names: Vec<String>,
    ways: Vec<Way>,
    sources: Vec<Source>,
    valves: Vec<Valve>,
    resistors: Vec<Resistor>,
    /// Where each net is.
    nets: BTreeMap<(UnitId, NetId), usize>,
    /// Volts that the sources say of rails.
    rails: BTreeMap<usize, f64>,
    /// Nothing can have more.
    most: f64,
    /// How many pins that are no inputs are at each node.
    drivers: BTreeMap<usize, usize>,
}

/// Why a node has its voltage.
#[derive(Clone, Copy)]
enum Cause {
    Nothing,
    Way(usize),
    Source(usize),
    Resistor(usize),
}

struct Levels {
    volts: Vec<f64>,
    causes: Vec<Cause>,
    /// These would have more than [`Circuit::most`]: supplies lift each other in a ring.
    endless: Vec<bool>,
}

pub fn stops(m: &Machine, out: &mut Diags) {
    for s in &m.stops {
        let c = Circuit::new(m, s, None);
        let (levels, open) = c.settle(None);
        let mut proved = true;
        for cut in &s.cuts {
            let at = c.nets[&(cut.unit, cut.net)];
            let net = m.net_name(cut.unit, cut.net);
            if cut.range.min > SAME {
                let text = format!("nothing says that {net} still has {} after {}", format_si(cut.range.min, Unit::Volt), s.name);
                out.push(
                    told(m, s, Diag::error("J020", text)).help("a stop takes power away: `cuts` takes ranges that begin at 0V or below"),
                );
                proved = false;
            } else if levels.volts[at] > cut.range.max + SAME {
                proved = false;
                let (way, start) = c.trace(m, &levels, at);
                let text = match levels.endless[at] {
                    true => format!("nothing limits how high {net} is after {}, from {way}", s.name),
                    false => format!("{net} can still have {} after {}, from {way}", format_si(levels.volts[at], Unit::Volt), s.name),
                };
                out.push(told(m, s, Diag::error("J020", text)).about(net).help(c.advice(m, &levels, &open, at, start)));
            }
        }
        if proved {
            out.push(rests_on(m, s, &c, &open));
        }
    }
}

fn told(m: &Machine, s: &Stop, d: Diag) -> Diag {
    d.at_opt(s.origin.as_ref()).about(&s.name).about(m.part_name(s.unit, s.part))
}

/// The proof says on what it rests: everything that by failing alone keeps something alive.
fn rests_on(m: &Machine, s: &Stop, c: &Circuit, open: &[bool]) -> Diag {
    let fails = |f: Fault| {
        let of_circuit = matches!(f, Fault::Valve(_)).then_some(c);
        let other;
        let c = match of_circuit {
            Some(c) => c,
            None => {
                other = Circuit::new(m, s, Some(f));
                &other
            }
        };
        let (levels, _) = c.settle(Some(f));
        s.cuts.iter().any(|x| levels.volts[c.nets[&(x.unit, x.net)]] > x.range.max + SAME)
    };
    let mut rests = Vec::new();
    if fails(Fault::Button) {
        rests.push(format!("the contacts of {}", m.part_name(s.unit, s.part)));
    }
    let shut = (0..c.valves.len()).filter(|v| !open[*v]);
    let parts: BTreeSet<String> = shut.filter(|v| fails(Fault::Valve(*v))).map(|v| c.valves[v].name(m)).collect();
    rests.extend(parts);
    for (i, cable) in m.cables.iter().enumerate() {
        let broken = (0..cable.wires.len()).filter(|w| fails(Fault::Wire(i, *w)));
        rests.extend(broken.map(|w| format!("the wire of {} at {}", cable.name, contact(m, cable.from, cable.wires[w].from))));
    }
    let cuts: Vec<String> = s.cuts.iter().map(|x| m.net_name(x.unit, x.net)).collect();
    let text = format!("{} cuts {} whatever firmware does", s.name, cuts.join(", "));
    let help = match rests.is_empty() {
        true => "no single part has to work for that: neither a contact, a transistor nor a wire".to_string(),
        false => format!("this rests on {}; if one of them fails, the stop does", rests.join(", ")),
    };
    told(m, s, Diag::note("J021", text)).help(help)
}

impl Valve {
    fn name(&self, m: &Machine) -> String {
        let name = m.part_name(self.part.0, self.part.1);
        // A chip holds nothing low without a supply.
        if self.kind.is_input() { format!("{name} and its supply") } else { name }
    }
}

impl Circuit {
    fn new<'a>(m: &'a Machine, stop: &Stop, fault: Option<Fault>) -> Circuit {
        let mut c = Circuit {
            names: vec!["ground".into()],
            ways: Vec::new(),
            sources: Vec::new(),
            valves: Vec::new(),
            resistors: Vec::new(),
            nets: BTreeMap::new(),
            rails: BTreeMap::new(),
            most: 0.0,
            drivers: BTreeMap::new(),
        };
        let without = match fault {
            Some(Fault::Wire(cable, wire)) => Some((cable, wire)),
            _ => None,
        };
        for g in &Wiring::new(m, without).groups {
            let grounded = g.iter().any(|(u, n)| m.design(*u).nets[*n].kind == NetKind::Ground);
            let node = if grounded { GROUND } else { c.names.len() };
            if !grounded {
                c.names.extend(g.iter().next().map(|(u, n)| m.net_name(*u, *n)));
            }
            c.nets.extend(g.iter().map(|p| (*p, node)));
        }
        let mut spots: BTreeMap<Spot<'a>, usize> = BTreeMap::new();
        for unit in 0..m.units.len() {
            let d = m.design(unit);
            for (n, net) in d.nets.iter().enumerate() {
                let next = c.names.len();
                let node = *c.nets.entry((unit, n)).or_insert(if net.kind == NetKind::Ground { GROUND } else { next });
                if node == next {
                    c.names.push(m.net_name(unit, n));
                }
                if let (NetKind::Power, Some(volts)) = (net.kind, net.volts) {
                    let rail = c.rails.entry(node).or_insert(volts);
                    *rail = rail.max(volts);
                }
            }
        }
        for unit in 0..m.units.len() {
            for part in 0..m.design(unit).parts.len() {
                if !m.units[unit].replaced.contains(&part) {
                    c.part(m, (unit, part), stop, fault, &mut spots);
                }
            }
        }
        // As if all supplies were on top of each other.
        let supplies = c.ways.iter().map(|w| w.add.max(0.0)).chain(c.sources.iter().map(|s| s.volts));
        c.most = supplies.sum::<f64>().max(1.0);
        c
    }

    fn part<'a>(&mut self, m: &'a Machine, id: (UnitId, PartId), stop: &Stop, fault: Option<Fault>, spots: &mut BTreeMap<Spot<'a>, usize>) {
        let (unit, part) = id;
        let d = m.design(unit);
        let (p, def) = (&d.parts[part], d.def(part));
        let pins: Vec<usize> = (0..def.pins.len())
            .map(|i| match p.pins[i] {
                Some(net) => self.nets[&(unit, net)],
                None => self.node(spots, Spot::Pin(unit, part, i), contact(m, id, i)),
            })
            .collect();
        let fed: Vec<usize> = (0..pins.len()).filter(|i| def.pins[*i].kind == PinKind::PowerIn).map(|i| pins[i]).collect();
        let mut touched = BTreeSet::new();
        for e in &p.elements {
            let ends: Vec<usize> = (e.nodes.iter())
                .map(|n| match n {
                    Node::Pin(i) => {
                        // What only holds charge does not say what a pin does.
                        if e.kind != ElementKind::Capacitor {
                            touched.insert(*i);
                        }
                        pins[*i]
                    }
                    Node::Internal(x) => self.node(spots, Spot::Inside(unit, part, x), format!("{} in {}", x, m.part_name(unit, part))),
                })
                .collect();
            self.element(e, &ends, id, &fed, (id == (stop.unit, stop.part)).then_some(fault == Some(Fault::Button)));
        }
        let supplies: Vec<_> = (0..pins.len()).map(|pin| d.supply_net(PinRef { part, pin }).map(|n| self.nets[&(unit, n)])).collect();
        let only = Some(&fed[..]).filter(|fed| fed.len() == 1).map(|fed| fed[0]);
        let held = self.held(p, def, id, &pins, |i| supplies[i].or(only));
        for (i, pin) in def.pins.iter().enumerate() {
            let r = PinRef { part, pin: i };
            let own = supplies[i];
            if pin.kind != PinKind::Input {
                *self.drivers.entry(pins[i]).or_default() += 1;
            }
            let gives = match pin.kind {
                PinKind::Output | PinKind::Bidir => true,
                PinKind::Analog | PinKind::PowerOut => !touched.contains(&i),
                _ => false,
            };
            if gives {
                let said = p.params.get("volts").filter(|q| q.unit == Unit::Volt).map(|q| q.value);
                let nominal = p.pins[i].and_then(|n| d.nets[n].volts);
                let volts = match pin.kind {
                    PinKind::PowerOut => nominal.or(said),
                    _ if own.is_some() || !fed.is_empty() => None,
                    _ => said.or(nominal),
                };
                let fed = if pin.kind == PinKind::PowerOut { fed.clone() } else { own.map_or_else(|| fed.clone(), |n| vec![n]) };
                self.sources.push(Source {
                    at: pins[i],
                    pin: (unit, r),
                    volts: volts.unwrap_or(0.0),
                    fed,
                    low: held[i].low.clone(),
                    high: held[i].high.clone(),
                });
                if let (Some(ohms), false) = (pin.drive_ohms, held[i].low.is_empty()) {
                    let ends = [pins[i], GROUND];
                    self.resistors.push(Resistor { ends, ohms, part: id, low: Some(held[i].low.clone()) });
                }
            }
            // The clamp in the chip feeds it from any pin.
            if let (true, Some(to)) = (pin.kind.is_digital(), own) {
                self.way(pins[i], to, 0.0, id, None);
            }
            // Nobody has told what is in it, so it may be a piece of wire.
            if pin.kind == PinKind::Passive && !touched.contains(&i) && !matches!(def.class, PartClass::Connector | PartClass::Mcu) {
                for (j, _) in def.pins.iter().enumerate().filter(|(j, x)| *j != i && x.kind == PinKind::Passive) {
                    self.both(pins[i], pins[j], id, None);
                }
            }
        }
    }

    /// For each pin what holds it: `param low-while-low text "Y: A B"` or `param inverts text "Y: A"` in the package.
    /// `supply` is the node that feeds a pin.
    fn held(
        &mut self,
        p: &Part,
        def: &PartDef,
        id: (UnitId, PartId),
        pins: &[usize],
        supply: impl Fn(usize) -> Option<usize>,
    ) -> Vec<Held> {
        let mut held = vec![Held::default(); pins.len()];
        let mut valves: BTreeMap<(usize, bool), usize> = BTreeMap::new();
        for (param, inverts) in [(LOW_WHILE_LOW, false), (INVERTS, true)] {
            let said = p.options.get(param).map_or("", String::as_str);
            for (outputs, by) in said.split(';').filter_map(|x| x.split_once(':')) {
                for input in by.split_whitespace().filter_map(|n| def.pin(n)) {
                    let mut valve = |high: bool| {
                        *valves.entry((input, high)).or_insert_with(|| {
                            let kind = if high { ValveKind::HighInput } else { ValveKind::LowInput };
                            let source = supply(input).unwrap_or(GROUND);
                            self.valves.push(Valve { part: id, kind, gate: pins[input], source, threshold: ASLEEP });
                            self.valves.len() - 1
                        })
                    };
                    let (while_low, while_high) = (valve(false), inverts.then(|| valve(true)));
                    for o in outputs.split_whitespace().filter_map(|n| def.pin(n)) {
                        match while_high {
                            Some(while_high) => {
                                held[o].low.push(while_high);
                                held[o].high.push(while_low);
                            }
                            None => held[o].low.push(while_low),
                        }
                    }
                }
            }
        }
        held
    }

    fn node<'a>(&mut self, spots: &mut BTreeMap<Spot<'a>, usize>, s: Spot<'a>, name: String) -> usize {
        *spots.entry(s).or_insert_with(|| {
            self.names.push(name);
            self.names.len() - 1
        })
    }

    /// `pressed` for a contact of the button that is pressed, and whether that is stuck.
    fn element(&mut self, e: &Element, ends: &[usize], id: (UnitId, PartId), fed: &[usize], pressed: Option<bool>) {
        let value = |name: &str| e.params.get(name).copied().unwrap_or(0.0);
        match e.kind {
            ElementKind::Capacitor => {}
            ElementKind::Resistor => self.resistor(ends, value("ohms"), id),
            ElementKind::Inductor => self.resistor(ends, value("dcr"), id),
            ElementKind::Diode => {
                self.diode(ends[0], ends[1], id);
                if value("bv") > 0.0 {
                    self.way(ends[1], ends[0], -value("bv"), id, None);
                }
            }
            ElementKind::Nmos | ElementKind::Pmos => {
                let [drain, gate, source] = [ends[0], ends[1], ends[2]];
                let valve = self.valves.len();
                self.valves.push(Valve { part: id, kind: ValveKind::Element(e.kind), gate, source, threshold: SURELY_OFF * value("vto") });
                self.both(drain, source, id, Some(valve));
                let body = if e.kind == ElementKind::Nmos { (source, drain) } else { (drain, source) };
                self.diode(body.0, body.1, id);
            }
            ElementKind::Ldo => {
                let valve = self.valves.len();
                self.valves.push(Valve {
                    part: id,
                    kind: ValveKind::Element(e.kind),
                    gate: ends[3],
                    source: ends[2],
                    threshold: SURELY_OFF * value("en_volts"),
                });
                self.way(ends[0], ends[1], 0.0, id, Some(valve));
            }
            ElementKind::Switch => match pressed {
                // A contact of a button is in its other place while somebody presses it.
                Some(stuck) => {
                    if (value("closed") >= 0.5) == stuck {
                        self.resistor(ends, value("ron"), id);
                    }
                }
                None => self.both(ends[0], ends[1], id, None),
            },
            ElementKind::Supply | ElementKind::Battery => {
                for (from, to, add) in [(ends[1], ends[0], value("volts")), (ends[0], ends[1], -value("volts"))] {
                    self.ways.push(Way { from, to, add, part: id, diode: false, valve: None, fed: fed.to_vec() });
                }
            }
            ElementKind::Load => self.way(ends[0], ends[1], 0.0, id, None),
            // What turns these off is not looked at, so they conduct from everywhere to everywhere.
            ElementKind::Npn
            | ElementKind::Pnp
            | ElementKind::Opamp
            | ElementKind::Sense
            | ElementKind::Bridge
            | ElementKind::Pmsm
            | ElementKind::Dcmotor => {
                for (i, a) in ends.iter().enumerate() {
                    ends[i + 1..].iter().for_each(|b| self.both(*a, *b, id, None));
                }
            }
        }
    }

    fn way(&mut self, from: usize, to: usize, add: f64, part: (UnitId, PartId), valve: Option<usize>) {
        if from != to {
            self.ways.push(Way { from, to, add, part, diode: false, valve, fed: Vec::new() });
        }
    }

    fn diode(&mut self, from: usize, to: usize, part: (UnitId, PartId)) {
        if from != to {
            self.ways.push(Way { from, to, add: 0.0, part, diode: true, valve: None, fed: Vec::new() });
        }
    }

    fn both(&mut self, a: usize, b: usize, part: (UnitId, PartId), valve: Option<usize>) {
        self.way(a, b, 0.0, part, valve);
        self.way(b, a, 0.0, part, valve);
    }

    fn resistor(&mut self, ends: &[usize], ohms: f64, part: (UnitId, PartId)) {
        if ends[0] != ends[1] {
            // Even a wire has some, and nothing here divides by less.
            self.resistors.push(Resistor { ends: [ends[0], ends[1]], ohms: ohms.max(1e-3), part, low: None });
        }
    }

    /// Voltages with every valve open that is not proved to be shut, and which are open.
    fn settle(&self, fault: Option<Fault>) -> (Levels, Vec<bool>) {
        let mut open = vec![true; self.valves.len()];
        loop {
            let levels = self.highest(&open);
            let mut shut = false;
            for (i, v) in self.valves.iter().enumerate() {
                if open[i] && fault != Some(Fault::Valve(i)) && self.is_shut(v, &levels, &open) {
                    open[i] = false;
                    shut = true;
                }
            }
            if !shut {
                return (levels, open);
            }
        }
    }

    fn is_shut(&self, v: &Valve, levels: &Levels, open: &[bool]) -> bool {
        match v.kind {
            // The source is never below ground.
            ValveKind::Element(ElementKind::Pmos) => {
                self.holds(v.gate, v.source, open) && self.below(v, levels, open).volts[v.gate] < v.threshold
            }
            ValveKind::HighInput => self.is_high(v, open),
            _ => self.holds(v.gate, GROUND, open) && levels.volts[v.gate] < v.threshold,
        }
    }

    /// Whether an input surely is as high as its supply. If the supply fails, both chips are off.
    fn is_high(&self, v: &Valve, open: &[bool]) -> bool {
        self.lifter(v).is_some_and(|s| s.high.iter().any(|v| !open[*v]))
    }

    /// The output that can surely lift an input: of a chip with the same supply, and with nothing but inputs beside it.
    fn lifter(&self, v: &Valve) -> Option<&Source> {
        let alone = self.drivers.get(&v.gate) == Some(&1)
            && !self.resistors.iter().any(|r| r.ends.contains(&v.gate) && r.low.is_none())
            && self.ways.iter().all(|w| w.from != v.gate || w.to == v.source);
        let same = |s: &&Source| s.at == v.gate && s.fed == [v.source] && !s.high.is_empty();
        self.sources.iter().find(same).filter(|_| alone && v.source != GROUND)
    }

    /// Whether resistors keep a node at the voltage of another one while nothing else does.
    fn holds(&self, node: usize, to: usize, open: &[bool]) -> bool {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        while let Some(n) = queue.pop() {
            for r in self.resistors.iter().filter(|r| r.there(open) && r.ohms <= HOLDS_OHMS && r.ends.contains(&n)) {
                let other = r.ends[usize::from(r.ends[0] == n)];
                if other != GROUND && seen.insert(other) {
                    queue.push(other);
                }
                if other == to {
                    return true;
                }
            }
        }
        node == to
    }

    fn conducts(&self, w: &Way, open: &[bool], volts: &[f64]) -> bool {
        w.valve.is_none_or(|v| open[v]) && awake(&w.fed, volts)
    }

    /// The most that a pin puts on its net.
    fn given_by(&self, s: &Source, volts: &[f64]) -> f64 {
        let rail = |n: &usize| self.rails.get(n).map_or(volts[*n], |r| volts[*n].min(r * RAIL));
        s.fed.iter().map(rail).fold(s.volts, f64::max)
    }

    /// The highest voltage of every node.
    fn highest(&self, open: &[bool]) -> Levels {
        let mut most = vec![self.most; self.names.len()];
        loop {
            let mut levels = self.with_most(open, &most);
            if !self.share(open, &mut levels) {
                return levels;
            }
            // What hangs on those that fell falls as well.
            most.iter_mut().zip(&levels.volts).for_each(|(most, volts)| *most = most.min(*volts));
        }
    }

    /// The same, where nobody looks at how much a diode can give.
    fn with_most(&self, open: &[bool], most: &[f64]) -> Levels {
        self.solve(open, most, BTreeMap::from([(GROUND, 0.0)]), |volts| {
            let ways = self.ways.iter().enumerate().filter(|(_, w)| self.conducts(w, open, volts));
            let mut floors: Vec<(usize, f64, Cause)> = ways.map(|(i, w)| (w.to, volts[w.from] + w.add, Cause::Way(i))).collect();
            for (i, s) in self.sources.iter().enumerate().filter(|(_, s)| s.low.iter().all(|v| open[*v]) && awake(&s.fed, volts)) {
                floors.push((s.at, self.given_by(s, volts), Cause::Source(i)));
            }
            floors
        })
    }

    /// How far every node can be below the source of a transistor. What may be low is as low as
    /// ground, for nobody knows how high a supply is at that moment.
    fn below(&self, v: &Valve, levels: &Levels, open: &[bool]) -> Levels {
        let most = levels.volts[v.source];
        self.solve(open, &vec![self.most; self.names.len()], BTreeMap::from([(v.source, 0.0)]), |sag| {
            let mut floors = vec![(GROUND, most, Cause::Nothing)];
            for (i, w) in self.ways.iter().enumerate().filter(|(_, w)| self.conducts(w, open, &levels.volts)) {
                floors.push((w.from, if w.add > 0.0 { most } else { sag[w.to] + w.add }, Cause::Way(i)));
                if w.add > 0.0 {
                    floors.push((w.to, most, Cause::Way(i)));
                }
            }
            floors.extend(self.sources.iter().enumerate().map(|(i, s)| (s.at, most, Cause::Source(i))));
            floors
        })
    }

    /// The lowest voltages that are not below any floor and that resistors agree with. Floors
    /// follow the voltages, and both only rise.
    /// No node has more than its `most`.
    fn solve(
        &self,
        open: &[bool],
        most: &[f64],
        fixed: BTreeMap<usize, f64>,
        floors: impl Fn(&[f64]) -> Vec<(usize, f64, Cause)>,
    ) -> Levels {
        let n = self.names.len();
        let mut volts = vec![0.0; n];
        let mut causes = vec![Cause::Nothing; n];
        fixed.iter().for_each(|(k, v)| volts[*k] = *v);
        let mut joined: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for (i, r) in self.resistors.iter().enumerate().filter(|(_, r)| r.there(open)) {
            joined[r.ends[0]].push((r.ends[1], i));
            joined[r.ends[1]].push((r.ends[0], i));
        }
        let mut floor = volts.clone();
        let mut endless = vec![false; n];
        loop {
            let mut rose = false;
            for (node, wanted, cause) in floors(&volts) {
                let v = wanted.min(most[node]);
                endless[node] |= wanted > self.most + SAME;
                if !fixed.contains_key(&node) && v > floor[node] + SAME {
                    floor[node] = v;
                    causes[node] = cause;
                    rose = true;
                }
            }
            if !rose {
                break;
            }
            self.divide(&fixed, &floor, &joined, &mut volts);
            volts.iter_mut().zip(most).for_each(|(v, most)| *v = v.min(*most));
        }
        for node in (0..n).filter(|k| volts[*k] > floor[*k] + SAME) {
            let higher = joined[node].iter().max_by(|a, b| volts[a.0].total_cmp(&volts[b.0]));
            causes[node] = higher.map_or(Cause::Nothing, |(_, r)| Cause::Resistor(*r));
        }
        // Whoever has as much got it from there.
        let endless = volts.iter().map(|v| endless.contains(&true) && *v > self.most - SAME).collect();
        Levels { volts, causes, endless }
    }

    /// Lowers what gets its voltage through diodes only. Each was taken to give all that is before it, however
    /// little comes there; here the current through it loads that side as well. Around these nodes everything keeps the
    /// highest voltage that it can have, and in a net of resistors and diodes no voltage rises when another
    /// one falls, so what is found is still the highest. Says whether anything fell.
    fn share(&self, open: &[bool], levels: &mut Levels) -> bool {
        let n = self.names.len();
        let volts = &levels.volts;
        let (diodes, others): (Vec<&Way>, Vec<&Way>) = self.ways.iter().filter(|w| self.conducts(w, open, volts)).partition(|w| w.diode);
        let of_ways = others.iter().map(|w| (w.to, volts[w.from] + w.add));
        let active = self.sources.iter().filter(|s| s.low.iter().all(|v| open[*v]) && awake(&s.fed, volts));
        // Who has its voltage from something firm keeps it. Something firm of less volts is like a diode before it.
        let mut given = vec![false; n];
        given[GROUND] = true;
        let mut gives: Vec<Give> = diodes.iter().map(|w| Give { from: Ok(w.from), to: w.to }).collect();
        for (to, most) in of_ways.chain(active.map(|s| (s.at, self.given_by(s, volts)))).filter(|(_, most)| *most > SAME) {
            match most < volts[to] - WORTH {
                true => gives.push(Give { from: Err(most), to }),
                false => given[to] = true,
            }
        }

        // A diode that conducts is a small resistor.
        let mut joined: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for r in self.resistors.iter().filter(|r| r.there(open)) {
            joined[r.ends[0]].push((r.ends[1], 1.0 / r.ohms));
            joined[r.ends[1]].push((r.ends[0], 1.0 / r.ohms));
        }
        let mut near: Vec<Vec<usize>> = joined.iter().map(|j| j.iter().map(|(k, _)| *k).collect()).collect();
        for w in &diodes {
            near[w.from].push(w.to);
            near[w.to].push(w.from);
        }
        let mut fell = false;
        let mut seen = given.clone();
        for start in 0..n {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let mut group = vec![start];
            let mut next = 0;
            while next < group.len() {
                for other in &near[group[next]] {
                    if !std::mem::replace(&mut seen[*other], true) {
                        group.push(*other);
                    }
                }
                next += 1;
            }
            let of_group: Vec<&Give> =
                gives.iter().filter(|g| group.contains(&g.to) || g.from.is_ok_and(|from| group.contains(&from))).collect();
            if of_group.iter().all(|g| given[g.to]) {
                continue;
            }
            let Some(found) = shared(&group, &joined, &of_group, &levels.volts) else { continue };
            for (k, v) in group.iter().zip(found) {
                if v < levels.volts[*k] - WORTH {
                    levels.volts[*k] = v;
                    levels.endless[*k] = false;
                    fell = true;
                }
            }
        }
        fell
    }

    /// Voltages of the resistors between nodes that have a floor.
    fn divide(&self, fixed: &BTreeMap<usize, f64>, floor: &[f64], joined: &[Vec<(usize, usize)>], volts: &mut [f64]) {
        let mut seen = vec![false; volts.len()];
        for start in 0..volts.len() {
            if seen[start] || fixed.contains_key(&start) {
                continue;
            }
            // Nodes with a fixed voltage part the network into small ones.
            let mut group = vec![start];
            seen[start] = true;
            let mut next = 0;
            while next < group.len() {
                for (other, _) in &joined[group[next]] {
                    if !fixed.contains_key(other) && !std::mem::replace(&mut seen[*other], true) {
                        group.push(*other);
                    }
                }
                next += 1;
            }
            // Whoever would fall below its floor is held there, and let go once the others lift it.
            let mut held: Vec<bool> = group.iter().map(|k| floor[*k] > 0.0).collect();
            for _ in 0..=group.len() {
                let found = self.linear(&group, &held, floor, joined, volts);
                let mut changed = false;
                for (i, k) in group.iter().enumerate() {
                    volts[*k] = found[i].max(floor[*k]);
                }
                for (i, k) in group.iter().enumerate() {
                    let (sum, all) = self.around(*k, joined, volts);
                    let lifted = all > 0.0 && sum / all > floor[*k] + SAME;
                    if held[i] == lifted && (lifted || found[i] < floor[*k] - SAME) {
                        held[i] = !lifted;
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }
    }

    /// Current into a node at 0 V and what it is divided by to have none.
    fn around(&self, node: usize, joined: &[Vec<(usize, usize)>], volts: &[f64]) -> (f64, f64) {
        joined[node].iter().fold((0.0, 0.0), |(sum, all), (other, r)| {
            let g = 1.0 / self.resistors[*r].ohms;
            (sum + g * volts[*other], all + g)
        })
    }

    /// Voltages of a group in which nobody has a floor but those that are held at it.
    fn linear(&self, group: &[usize], held: &[bool], floor: &[f64], joined: &[Vec<(usize, usize)>], volts: &[f64]) -> Vec<f64> {
        let place: BTreeMap<usize, usize> = group.iter().enumerate().map(|(i, k)| (*k, i)).collect();
        let n = group.len();
        let mut rows = vec![vec![0.0; n + 1]; n];
        for (i, k) in group.iter().enumerate() {
            let row = &mut rows[i];
            if held[i] || joined[*k].is_empty() {
                row[i] = 1.0;
                row[n] = floor[*k];
                continue;
            }
            // Far less than any resistor: what hangs on nothing is at 0 V.
            row[i] = 1e-15;
            for (other, r) in &joined[*k] {
                let g = 1.0 / self.resistors[*r].ohms;
                row[i] += g;
                match place.get(other) {
                    Some(j) => row[*j] -= g,
                    None => row[n] += g * volts[*other],
                }
            }
        }
        eliminated(rows)
    }

    /// The parts on the way to a node, from where the voltage comes, and that source if it is
    /// the pin of a chip.
    fn trace(&self, m: &Machine, levels: &Levels, node: usize) -> (String, Option<usize>) {
        let mut names: Vec<String> = Vec::new();
        let mut seen = BTreeSet::new();
        let (mut at, mut start) = (node, None);
        while seen.insert(at) {
            let (part, next) = match levels.causes[at] {
                Cause::Nothing => break,
                Cause::Way(w) => (self.ways[w].part, self.ways[w].from),
                Cause::Resistor(r) => {
                    let r = &self.resistors[r];
                    (r.part, r.ends[usize::from(r.ends[0] == at)])
                }
                Cause::Source(s) => {
                    let (unit, pin) = self.sources[s].pin;
                    names.push(contact(m, (unit, pin.part), pin.pin));
                    start = Some(s);
                    break;
                }
            };
            names.push(m.part_name(part.0, part.1));
            at = next;
        }
        names.reverse();
        names.dedup();
        (names.join(" through "), start)
    }

    /// What to do about a way that is still there.
    fn advice(&self, m: &Machine, levels: &Levels, open: &[bool], node: usize, start: Option<usize>) -> String {
        // The valves on this way, and what keeps each of them open.
        let (mut at, mut seen) = (node, BTreeSet::new());
        while seen.insert(at) {
            at = match levels.causes[at] {
                Cause::Way(w) => {
                    let w = &self.ways[w];
                    if let Some(v) = w.valve {
                        let v = &self.valves[v];
                        return format!("{} may stay on: {}", v.name(m), self.why_open(m, v, levels, open));
                    }
                    w.from
                }
                Cause::Resistor(r) => {
                    let r = &self.resistors[r];
                    r.ends[usize::from(r.ends[0] == at)]
                }
                Cause::Source(_) | Cause::Nothing => break,
            };
        }
        match start {
            // Of several inputs that would each do, the one is explained that misses least.
            Some(s) if !self.sources[s].low.is_empty() => {
                let near = |v: &usize| (!self.holds(self.valves[*v].gate, GROUND, open), levels.volts[self.valves[*v].gate]);
                let nearest = self.sources[s].low.iter().min_by(|a, b| near(a).partial_cmp(&near(b)).unwrap_or(std::cmp::Ordering::Equal));
                let v = &self.valves[*nearest.unwrap_or(&self.sources[s].low[0])];
                self.why_not(m, v, levels, open)
            }
            Some(s) => {
                let (unit, pin) = self.sources[s].pin;
                format!(
                    "{} may put it there: a resistor to ground holds it down, or allow that voltage",
                    contact(m, (unit, pin.part), pin.pin)
                )
            }
            None => "the button interrupts nothing on this way: put its contact or a transistor that it turns off into it".into(),
        }
    }

    /// Why the input of a chip is not proved to be where it holds the output.
    fn why_not(&self, m: &Machine, v: &Valve, levels: &Levels, open: &[bool]) -> String {
        let chip = m.part_name(v.part.0, v.part.1);
        if v.kind != ValveKind::HighInput {
            return format!("an input of {chip} may be high: {}", self.why_open(m, v, levels, open));
        }
        match self.lifter(v) {
            // An input decides over one output here, so the way back ends.
            Some(s) => self.why_not(m, &self.valves[s.high[0]], levels, open),
            None => format!(
                "an input of {chip} may be low: on {} there has to be the output of an inverter with the same supply, and beside it only inputs",
                self.names[v.gate]
            ),
        }
    }

    fn why_open(&self, m: &Machine, v: &Valve, levels: &Levels, open: &[bool]) -> String {
        let gate = match v.kind {
            ValveKind::LowInput | ValveKind::HighInput => "input",
            ValveKind::Element(ElementKind::Ldo) => "enable",
            _ => "gate",
        };
        let to = if v.kind == ValveKind::Element(ElementKind::Pmos) { v.source } else { GROUND };
        if !self.holds(v.gate, to, open) {
            return format!("no resistor holds its {gate} at {} when nothing else does", self.names[to]);
        }
        let sag;
        let (levels, does) = if v.kind == ValveKind::Element(ElementKind::Pmos) {
            sag = self.below(v, levels, open);
            (&sag, "pull down")
        } else {
            (levels, "lift")
        };
        // In the other direction the way ends at whatever pulls.
        let (mut at, mut seen, mut who) = (v.gate, BTreeSet::new(), String::new());
        while seen.insert(at) {
            let (name, next) = match levels.causes[at] {
                Cause::Nothing => break,
                Cause::Way(w) => {
                    let w = &self.ways[w];
                    (m.part_name(w.part.0, w.part.1), if w.from == at { w.to } else { w.from })
                }
                Cause::Resistor(r) => {
                    let r = &self.resistors[r];
                    (m.part_name(r.part.0, r.part.1), r.ends[usize::from(r.ends[0] == at)])
                }
                Cause::Source(s) => {
                    let (unit, pin) = self.sources[s].pin;
                    who = contact(m, (unit, pin.part), pin.pin);
                    break;
                }
            };
            who = name;
            at = next;
        }
        format!("{who} can {does} its {gate}, and the button does not prevent it")
    }
}

/// Whether a part has a supply, or needs none.
fn awake(fed: &[usize], volts: &[f64]) -> bool {
    fed.is_empty() || fed.iter().any(|n| volts[*n] > ASLEEP)
}

/// Voltages of a group of nodes between others that keep theirs. None if it is not found out which diodes conduct.
fn shared(group: &[usize], joined: &[Vec<(usize, f64)>], diodes: &[&Give], volts: &[f64]) -> Option<Vec<f64>> {
    let place: BTreeMap<usize, usize> = group.iter().enumerate().map(|(i, k)| (*k, i)).collect();
    let mut on = vec![false; diodes.len()];
    for round in 0..ROUNDS {
        let n = group.len();
        let mut rows = vec![vec![0.0; n + 1]; n];
        // What hangs on nothing is at 0 V.
        rows.iter_mut().enumerate().for_each(|(i, row)| row[i] = 1e-15);
        let of_resistors = group.iter().flat_map(|a| joined[*a].iter().map(move |(b, g)| (*a, Ok(*b), *g)));
        let conducting = diodes.iter().zip(&on).filter(|(_, on)| **on);
        let of_diodes = conducting.flat_map(|(d, _)| {
            let back = d.from.ok().map(|from| (from, Ok(d.to), CONDUCTS));
            [Some((d.to, d.from, CONDUCTS)), back].into_iter().flatten()
        });
        for (a, b, siemens) in of_resistors.chain(of_diodes) {
            let Some(i) = place.get(&a) else { continue };
            rows[*i][*i] += siemens;
            match b.map(|b| place.get(&b).ok_or(volts[b])).and_then(|b| b) {
                Ok(j) => rows[*i][*j] -= siemens,
                Err(volts) => rows[*i][n] += siemens * volts,
            }
        }
        let found = eliminated(rows);
        let at = |k: usize| place.get(&k).map_or(volts[k], |i| found[*i]);
        let wrong = |i: &usize| {
            let (from, to) = (diodes[*i].from.map_or_else(|volts| volts, at), at(diodes[*i].to));
            if on[*i] { from < to - 1e-12 } else { from > to + SAME }
        };
        let turn: Vec<usize> = (0..diodes.len()).filter(wrong).collect();
        if turn.is_empty() {
            return Some(found);
        }
        // All at once is fast; one after the other, the first one first, cannot go in circles.
        let few = if round < ROUNDS / 4 { turn.len() } else { 1 };
        turn[..few].iter().for_each(|i| on[*i] = !on[*i]);
    }
    None
}

/// Gauss's elimination; the matrix is dominated by its diagonal and needs no pivots.
fn eliminated(mut rows: Vec<Vec<f64>>) -> Vec<f64> {
    let n = rows.len();
    for i in 0..n {
        let (above, rest) = rows.split_at_mut(i + 1);
        let pivot = &above[i];
        for row in rest.iter_mut().filter(|r| r[i] != 0.0) {
            let f = row[i] / pivot[i];
            (i..=n).for_each(|j| row[j] -= f * pivot[j]);
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        x[i] = (rows[i][n] - (i + 1..n).map(|j| rows[i][j] * x[j]).sum::<f64>()) / rows[i][i];
    }
    x
}
