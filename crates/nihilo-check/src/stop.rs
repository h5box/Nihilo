//! Whether a stop cuts what it says, whatever firmware does.
//!
//! For each net the highest and the lowest voltage is sought that it can have for good after the press, with
//! everything at its worst: a pin of a controller or of any other chip has the voltage that hurts most, other
//! contacts are open or closed, what a stimulus or nobody says has the worst value that its description allows, and a
//! transistor conducts until its gate is proved to be too near to its source, and stays proved for all the
//! others. Resistors are the only thing that divides a voltage, and what comes through a diode is shared like
//! that too. So a net that is found dead is dead, while one that is found alive may need several things to
//! come together.
//!
//! Everything is a bound: how far a node can be above a reference, or below it. The reference is ground,
//! or the source of a transistor. Upwards and downwards are the same circuit with its arrows turned.
//!
//! Voltages are those that stay: what capacitors still hold and how long that takes, and what a
//! motor feeds back while something turns it, is for the simulation. What leaks through open
//! contacts and transistors that are off is left out.

use crate::machine::{Wiring, contact};
use nihilo_ir::Unit;
use nihilo_ir::machine::{Machine, Stop, UnitId};
use nihilo_ir::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// A transistor is off below this share of the threshold in its model, which is a typical one. The least that
/// a datasheet in the registry allows is 0.39 of it (0.5 V for 1.263 V, AO3401A), and heat takes some more, 5 mV per
/// degree at most. Our own choice.
const SURELY_OFF: f64 = 0.25;
/// Volts below which no chip does anything. Our own choice, below the threshold of silicon.
const ASLEEP: f64 = 0.5;
/// What a diode lets back is the current of its model and grows with heat: twice as much every 10 degrees. Counted is a
/// board 20 degrees above the room. It passes through a resistance that would carry it at what the net behind is named for, or 1 V.
const WARM: f64 = 4.0;
/// Amperes below which it does not count: 50 mV at 5 megohms.
const LEAKS: f64 = 1e-8;
/// Volts between base and emitter below which a bipolar transistor carries nothing worth it: at 25 °C a hundredth of
/// a microampere, and a hundred times that at 100 °C. Our own choice.
const NO_BASE: f64 = 0.3;
/// Volts across the coil of a relay below which it has let go, where its package names contacts and no `releases`.
const LETS_GO: f64 = 0.1;
/// A resistance above it holds no gate against leakage. Our own choice.
const HOLDS_OHMS: f64 = 5e6;
/// A supply gives no more than so many times what the source says of its net.
const RAIL: f64 = 1.1;
/// A resistance of a chip, such as that of its output, lies between its value in the package and this share or
/// multiple of it. An estimate: datasheets often give a typical one only.
const SCATTERS: f64 = 2.0;
/// Up to these ohms a part in the line of a supply is a wire with a fuse, a bead or a shunt in it. Our own choice.
const IN_LINE_OHMS: f64 = 10.0;
/// Volts of the junction at so many amperes, ohms of what is in series. An estimate for a clamp in a chip.
const CLAMP: Drop = Drop { slope: THERMAL, amps: 1e-14, ohms: 0.0, cold: COLD_DROP };
/// kT/q at 25 °C.
const THERMAL: f64 = 0.0257;
/// What a drop grows by in the cold, 2 mV per degree down to -50 °C.
const COLD_DROP: f64 = 0.15;
/// Amperes at which the drop of a diode counts if nothing is in its way. An estimate.
const DROP_AMPS: f64 = 10.0;
/// Of a package: outputs that the chip holds low while an input is low.
const LOW_WHILE_LOW: &str = "low-while-low";
/// Of a package: outputs that the chip holds low while an input is high, and high while it is low.
const INVERTS: &str = "inverts";
/// Of a package: pins between which the chip conducts only while an input is high. What it has of diodes conducts all the same.
const OPEN_WHILE_LOW: &str = "open-while-low";
/// Of a package: contacts that are closed only while a coil has a voltage, and the volts below which it surely has let go.
const CONTACTS: &str = "contacts";
const RELEASES: &str = "releases";
/// Volts of something of which nobody says how much it gives: enough to be more than any limit.
const ANY_VOLTS: f64 = 1000.0;
/// Volts that count as the same.
const SAME: f64 = 1e-6;

/// Volts by which a node has to fall before all that hangs on it is looked at again.
const WORTH: f64 = 0.01;
/// Siemens of a diode that conducts: far more than any resistor beside it has.
const CONDUCTS: f64 = 1e3;
/// So often it is tried to find out which diodes conduct.
const ROUNDS: usize = 400;

/// So often what fell is looked at again: some fall by less and less.
const SHARES: usize = 20;

/// So often voltages may rise before what still rises counts as high as it can be.
const LIFTS: usize = 1000;

/// The ground of the board whose net is looked at.
const GROUND: usize = 0;

/// Up: how far above the reference a node can be. Down: how far below.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Up,
    Down,
}

/// A node that is no net.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Spot<'a> {
    /// A pin that is connected with nothing.
    Pin(UnitId, PartId, usize),
    Inside(UnitId, PartId, &'a str),
    /// Behind the resistance of an output, and behind the pull in the chip.
    Drives(UnitId, PartId, usize),
    Pulls(UnitId, PartId, usize),
}

/// Current can go this way: `to` can have the voltage of `from` plus `add`, and `from` can be as low as `to` without it.
struct Way {
    from: usize,
    to: usize,
    add: f64,
    part: (UnitId, PartId),
    /// Nothing but a diode, which gives no more than comes to it.
    diode: Option<Drop>,
    /// Conducts only if all of these valves do.
    valves: Vec<usize>,
    /// Conducts only if one of these has a voltage.
    fed: Vec<usize>,
}

/// A pin that a chip can put at any voltage up to that of its supply.
#[derive(Clone)]
struct Source {
    at: usize,
    pin: (UnitId, PinRef),
    /// What it has without anything that feeds it: what comes from outside. None for one that only pulls down.
    most: Option<f64>,
    /// Never more than this, whatever feeds it.
    cap: f64,
    /// How far below ground.
    least: f64,
    fed: Vec<usize>,
    /// It is low, whatever else goes on in the chip, while one of these is shut.
    low: Vec<usize>,
    /// It is high while one of these is shut.
    high: Vec<usize>,
    /// A linear regulator, which gives nothing while this is shut.
    valve: Option<usize>,
}

impl Way {
    /// A diode, forwards or where it breaks down. It takes a voltage away at most, and nothing opens or closes it.
    fn one_way(&self) -> bool {
        self.valves.is_empty() && (self.diode.is_some() || self.add < 0.0)
    }
}

/// The first pin of an element, to name it by.
fn at_pin(e: &Element) -> usize {
    e.nodes.iter().find_map(|n| if let Node::Pin(i) = n { Some(*i) } else { None }).unwrap_or(0)
}

impl Source {
    /// One that only pulls down.
    fn none(pin: (UnitId, PinRef)) -> Source {
        Source {
            at: GROUND,
            pin,
            most: None,
            cap: f64::INFINITY,
            least: 0.0,
            fed: Vec::new(),
            low: Vec::new(),
            high: Vec::new(),
            valve: None,
        }
    }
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
    /// Of a transistor; the other end of a coil. Of a chip its supply.
    source: usize,
    /// Of its board.
    ground: usize,
    /// Below it nothing conducts.
    threshold: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum ValveKind {
    /// Shut while the gate is hardly above the source: an N channel, an NPN transistor, an enable pin.
    Above,
    /// Shut while it is hardly below: a P channel, a PNP transistor.
    Below,
    /// Shut while both ends are nearly the same.
    Coil,
    /// The input of a chip that does something while it is low.
    LowInput,
    /// The same while it is high.
    HighInput,
}

struct Resistor {
    ends: [usize; 2],
    ohms: f64,
    part: (UnitId, PartId),
    /// Whether it is surely there, so that it can hold something.
    holds: bool,
    /// The output of a chip: there only while one of these is shut and the chip surely has its supply.
    low: Option<(Vec<usize>, usize)>,
}

/// One thing that does not work.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fault {
    /// The contacts of the button stay as they were.
    Button,
    Wire(usize, usize),
    /// A plug is pulled.
    Cable(usize),
    /// Two wires of a cable touch each other.
    Touch(usize, usize, usize),
    /// It conducts whatever its gate says.
    Valve(usize),
    /// The chip of this valve has no supply.
    Unfed(usize),
    /// A resistor breaks, or a diode conducts both ways.
    Part(UnitId, PartId),
}

impl Fault {
    /// Whether the circuit has other nodes or parts with it.
    fn rebuilds(self) -> bool {
        !matches!(self, Fault::Valve(_) | Fault::Unfed(_))
    }
}

struct Circuit {
    names: Vec<String>,
    /// Upwards, and the same downwards.
    ways: [Vec<Way>; 2],
    sources: Vec<Source>,
    valves: Vec<Valve>,
    resistors: Vec<Resistor>,
    /// Where each net is.
    nets: BTreeMap<(UnitId, NetId), usize>,
    /// Grounds that nothing joins with that of the board: nobody knows what they have against it.
    adrift: Vec<usize>,
    /// These have a voltage as long as somebody feeds the machine, whatever firmware does.
    sure: BTreeSet<usize>,
    /// Nothing can have more.
    most: f64,
    /// Parts of the world around the machine.
    outside: BTreeSet<(UnitId, PartId)>,
    /// Coils on the board: their ends, their first pin and their board.
    coils: Vec<([usize; 2], PinRef, UnitId)>,
    /// Chips that no program runs in, and that may pass on a supply or switch one.
    feeders: Vec<Feeder>,
    /// How many pins that are no inputs are at each node.
    drivers: BTreeMap<usize, usize>,
    /// Of the board whose parts are looked at.
    ground: usize,
    /// What the proof takes for granted of supplies.
    assumed: BTreeSet<String>,
}

/// A chip that does the same as long as its supply and its inputs are the same: a regulator, the driver of a transistor
/// in a supply. Whether it has reasons of its own to switch off, such as heat, is a matter of faults.
struct Feeder {
    part: (UnitId, PartId),
    fed: Vec<usize>,
    /// Where nothing but supplies, ground and resistors may be.
    inputs: Vec<usize>,
    /// Other pins that could be told something: nothing from another part may drive them.
    others: Vec<usize>,
    /// What it feeds.
    feeds: Vec<usize>,
    /// Outputs, which may hold a transistor.
    outputs: Vec<usize>,
}

/// Why a node has its voltage.
#[derive(Clone, Copy)]
enum Cause {
    Nothing,
    Way(usize),
    Source(usize),
    Resistor(usize),
    /// Another ground.
    Adrift,
}

struct Levels {
    side: Side,
    volts: Vec<f64>,
    causes: Vec<Cause>,
    /// These would have more than [`Circuit::most`]: supplies lift each other in a ring.
    endless: Vec<bool>,
}

/// What a circuit has come to.
struct Settled {
    high: Levels,
    low: Levels,
    open: Vec<bool>,
}

/// Whether a net stays where the stop has to bring it. `..1V` without a lower end allows as much below ground.
fn too_far(cut: &nihilo_ir::machine::Cut, at: usize, s: &Settled) -> Option<Side> {
    let least = if cut.range.min.is_finite() { cut.range.min } else { -cut.range.max };
    match () {
        _ if s.high.volts[at] > cut.range.max + SAME => Some(Side::Up),
        _ if s.low.volts[at] > SAME - least => Some(Side::Down),
        _ => None,
    }
}

pub fn stops(m: &Machine, out: &mut Diags) {
    for s in &m.stops {
        let mut proved = true;
        // Voltages count against the ground of the board that has the net.
        let mut circuits: BTreeMap<UnitId, (Circuit, Settled)> = BTreeMap::new();
        for cut in &s.cuts {
            let (c, settled) = circuits.entry(cut.unit).or_insert_with(|| {
                let c = Circuit::new(m, s, None, cut.unit);
                let settled = c.settle(None);
                (c, settled)
            });
            let at = c.nets[&(cut.unit, cut.net)];
            let net = m.net_name(cut.unit, cut.net);
            if cut.range.min > SAME {
                let text = format!("nothing says that {net} still has {} after {}", format_si(cut.range.min, Unit::Volt), s.name);
                out.push(
                    told(m, s, Diag::error("J020", text)).help("a stop takes power away: `cuts` takes ranges that begin at 0V or below"),
                );
                proved = false;
            } else if let Some(side) = too_far(cut, at, settled) {
                proved = false;
                let levels = if side == Side::Up { &settled.high } else { &settled.low };
                let (way, start) = c.trace(m, levels, at);
                let volts = if side == Side::Up { levels.volts[at] } else { -levels.volts[at] };
                let text = match levels.endless[at] {
                    true => format!("nothing limits how high {net} is after {}, from {way}", s.name),
                    false => format!("{net} can still have {} after {}, from {way}", format_si(volts, Unit::Volt), s.name),
                };
                out.push(told(m, s, Diag::error("J020", text)).about(net).help(c.advice(m, settled, levels, at, start)));
            }
        }
        // Who finds no voltage before the press either has proved nothing by finding none after it.
        if proved && !dead_before(m, s, out) {
            out.push(rests_on(m, s, &circuits));
        }
    }
}

/// Plugs with a supply at a contact and neither a cable nor anything of the world outside in them.
fn empty_sockets(m: &Machine) -> Vec<String> {
    let mut empty = Vec::new();
    for unit in 0..m.units.len() {
        let d = m.design(unit);
        let outside = |net: NetId| {
            d.pins_on(net).any(|(r, _)| d.def(r.part).class == PartClass::Harness && !m.units[unit].replaced.contains(&r.part))
        };
        for (part, p) in d.parts.iter().enumerate().filter(|(i, _)| d.def(*i).class == PartClass::Connector) {
            let cabled = m.cables.iter().any(|c| [c.from, c.to].contains(&(unit, part)));
            let supplied = p.pins.iter().flatten().any(|n| d.nets[*n].kind != NetKind::Ground && d.nets[*n].volts.is_some());
            if supplied && !cabled && !p.pins.iter().flatten().any(|n| d.nets[*n].kind != NetKind::Ground && outside(*n)) {
                empty.push(m.part_name(unit, part));
            }
        }
    }
    empty
}

fn told(m: &Machine, s: &Stop, d: Diag) -> Diag {
    d.at_opt(s.origin.as_ref()).about(&s.name).about(m.part_name(s.unit, s.part))
}

/// A net that has nothing before the press either is hardly the one that somebody means.
fn dead_before(m: &Machine, s: &Stop, out: &mut Diags) -> bool {
    let mut dead = false;
    for cut in &s.cuts {
        let c = Circuit::new(m, s, Some(Fault::Button), cut.unit);
        if too_far(cut, c.nets[&(cut.unit, cut.net)], &c.settle(None)).is_none() {
            let net = m.net_name(cut.unit, cut.net);
            let text = format!("{net} has no more before {} than after it", s.name);
            dead = true;
            out.push(told(m, s, Diag::warning("J022", text)).about(net).help(
                "whatever firmware does, it stays within what `cuts` allows, so the stop takes nothing from it: is another net meant?",
            ));
        }
    }
    dead
}

/// Everything whose failure is looked at, and the board whose ground counts.
fn faults(m: &Machine, circuits: &BTreeMap<UnitId, (Circuit, Settled)>) -> Vec<(Fault, UnitId)> {
    let mut all = vec![Fault::Button];
    for unit in 0..m.units.len() {
        let parts = 0..m.design(unit).parts.len();
        all.extend(parts.filter(|p| !m.units[unit].replaced.contains(p)).map(|p| Fault::Part(unit, p)));
    }
    for (i, cable) in m.cables.iter().enumerate() {
        all.push(Fault::Cable(i));
        all.extend((0..cable.wires.len()).map(|w| Fault::Wire(i, w)));
        all.extend((0..cable.wires.len()).flat_map(|a| (a + 1..cable.wires.len()).map(move |b| Fault::Touch(i, a, b))));
    }
    all.retain(|f| !matches!(f, Fault::Part(unit, part) if !breaks_or_shorts(m, *unit, *part)));
    let mut faults: Vec<(Fault, UnitId)> = all.iter().flat_map(|f| circuits.keys().map(|unit| (*f, *unit))).collect();
    for (unit, (c, settled)) in circuits {
        for v in (0..c.valves.len()).filter(|v| !settled.open[*v]) {
            faults.push((Fault::Valve(v), *unit));
            if matches!(c.valves[v].kind, ValveKind::LowInput | ValveKind::HighInput) {
                faults.push((Fault::Unfed(v), *unit));
            }
        }
    }
    faults
}

/// Whether a part can fail in a way that is looked at: a resistor breaks, a diode shorts.
fn breaks_or_shorts(m: &Machine, unit: UnitId, part: PartId) -> bool {
    let d = m.design(unit);
    d.def(part).class == PartClass::Resistor || d.parts[part].elements.iter().any(|e| e.kind == ElementKind::Diode)
}

/// Asks the same of all, as many at a time as there are processors. The answers come in the order of the questions.
fn crowd<J: Sync>(jobs: &[J], f: impl Fn(&J) -> bool + Sync) -> Vec<bool> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get).min(jobs.len());
    let next = AtomicUsize::new(0);
    let (jobs, next, f) = (&jobs, &next, &f);
    let work = move || {
        let mine = || Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < jobs.len());
        std::iter::from_fn(mine).filter(|i| f(&jobs[*i])).collect::<Vec<usize>>()
    };
    let mut yes = vec![false; jobs.len()];
    thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        for one in all {
            match one.join() {
                Ok(found) => found.into_iter().for_each(|i| yes[i] = true),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    yes
}

/// The proof says on what it rests: everything that by failing alone keeps something alive.
fn rests_on(m: &Machine, s: &Stop, circuits: &BTreeMap<UnitId, (Circuit, Settled)>) -> Diag {
    let looked_at = |f: Fault, unit: UnitId| {
        let other;
        let c = match f.rebuilds() {
            false => &circuits[&unit].0,
            true => {
                other = Circuit::new(m, s, Some(f), unit);
                &other
            }
        };
        let settled = c.settle(Some(f));
        s.cuts.iter().any(|x| x.unit == unit && too_far(x, c.nets[&(x.unit, x.net)], &settled).is_some())
    };
    let faults = faults(m, circuits);
    let bad: BTreeSet<(Fault, UnitId)> =
        faults.iter().zip(crowd(&faults, |(f, unit)| looked_at(*f, *unit))).filter(|(_, bad)| *bad).map(|(f, _)| *f).collect();
    let fails = |f: Fault, unit: UnitId| bad.contains(&(f, unit));
    let anywhere = |f: Fault| circuits.keys().any(|unit| fails(f, *unit));
    let mut rests = Vec::new();
    if anywhere(Fault::Button) {
        rests.push(format!("the contacts of {}", m.part_name(s.unit, s.part)));
    }
    let mut parts = BTreeMap::new();
    for (unit, (c, settled)) in circuits {
        for v in (0..c.valves.len()).filter(|v| !settled.open[*v]) {
            let valve = &c.valves[v];
            let supply = fails(Fault::Unfed(v), *unit);
            if supply || fails(Fault::Valve(v), *unit) {
                *parts.entry(m.part_name(valve.part.0, valve.part.1)).or_insert(false) |= supply;
            }
        }
    }
    rests.extend(parts.into_iter().map(|(name, supply)| if supply { format!("{name} and its supply") } else { name }));
    for unit in 0..m.units.len() {
        let d = m.design(unit);
        for part in (0..d.parts.len()).filter(|p| !m.units[unit].replaced.contains(p)) {
            if anywhere(Fault::Part(unit, part)) {
                rests.push(m.part_name(unit, part));
            }
        }
    }
    for (i, cable) in m.cables.iter().enumerate() {
        let at = |w: usize| contact(m, cable.from, cable.wires[w].from);
        let broken: Vec<usize> = (0..cable.wires.len()).filter(|w| anywhere(Fault::Wire(i, *w))).collect();
        rests.extend(broken.iter().map(|w| format!("the wire of {} at {}", cable.name, at(*w))));
        if broken.is_empty() && anywhere(Fault::Cable(i)) {
            rests.push(format!("the plugs of {}", cable.name));
        }
        for a in 0..cable.wires.len() {
            for b in (a + 1..cable.wires.len()).filter(|b| anywhere(Fault::Touch(i, a, *b))) {
                rests.push(format!("the insulation of {} between {} and {}", cable.name, at(a), at(b)));
            }
        }
    }
    let cuts: Vec<String> = s.cuts.iter().map(|x| m.net_name(x.unit, x.net)).collect();
    let text = format!("{} cuts {} whatever firmware does", s.name, cuts.join(", "));
    let mut help = match rests.is_empty() {
        true => "no single part has to work for that: neither a contact, a transistor nor a wire".to_string(),
        false => format!("this rests on {}; if one of them fails, the stop does", rests.join(", ")),
    };
    let assumed: BTreeSet<&str> = circuits.values().flat_map(|(c, _)| c.assumed.iter().map(String::as_str)).collect();
    if !assumed.is_empty() {
        help += &format!("; counted is that {}", assumed.into_iter().collect::<Vec<_>>().join(" and "));
    }
    told(m, s, Diag::note("J021", text)).help(help)
}

/// The lowest and the highest that a parameter of an element can be.
fn limits(e: &Element, def: &PartDef, name: &str) -> (f64, f64) {
    let now = e.params.get(name).copied().unwrap_or(0.0);
    let Some(s) = e.bind.get(name).and_then(|s| def.stimuli.iter().find(|x| x.name == *s)) else { return (now, now) };
    s.range.map_or((-ANY_VOLTS, ANY_VOLTS), |r| (r.min.min(now), r.max.max(now)))
}

/// What a diode loses.
#[derive(Clone, Copy)]
struct Drop {
    slope: f64,
    amps: f64,
    ohms: f64,
    cold: f64,
}

impl Drop {
    const NONE: Drop = Drop { slope: 0.0, amps: 1.0, ohms: 0.0, cold: 0.0 };

    fn of(e: &Element) -> Drop {
        let value = |name: &str, other: f64| e.params.get(name).copied().unwrap_or(other);
        Drop { slope: value("n", 1.0) * THERMAL, amps: value("is", 1e-14).max(1e-30), ohms: value("rs", 0.0), cold: COLD_DROP }
    }

    fn volts(&self, amps: f64) -> f64 {
        self.slope * (amps / self.amps).ln_1p() + amps * self.ohms + self.cold
    }
}

/// The inputs of a chip that are valves already: pin and whether high.
type Inputs = BTreeMap<(usize, bool), usize>;

/// `param NAME text "Y: A B; Z: C"` of a package: pins before and after each colon.
fn listed(p: &Part, def: &PartDef, param: &str) -> Vec<(Vec<usize>, Vec<usize>)> {
    let pins = |names: &str| names.split_whitespace().filter_map(|n| def.pin(n)).collect::<Vec<_>>();
    let said = p.options.get(param).map_or("", String::as_str);
    said.split(';').filter_map(|x| x.split_once(':')).map(|(a, b)| (pins(a), pins(b))).collect()
}

/// Which valves are open.
struct State<'a> {
    open: &'a [bool],
    /// This chip has lost its supply.
    unfed: Option<(UnitId, PartId)>,
}

/// Which bound is looked for.
struct Look<'a> {
    side: Side,
    from: usize,
    state: &'a State<'a>,
    /// How far above and how far below ground everything can be.
    abs: Option<[&'a Levels; 2]>,
    /// Nothing goes on from here: how high these get by themselves is asked.
    ends: &'a BTreeSet<usize>,
    /// What each way gives at the most.
    caps: &'a [f64],
}

impl Look<'_> {
    /// What a way carries on.
    fn carried(&self, i: usize, w: &Way, volts: &[f64]) -> f64 {
        (volts[w.from] + w.add).min(self.caps.get(i).copied().unwrap_or(f64::INFINITY))
    }

    /// Ground, seen from the reference.
    fn ground(&self) -> f64 {
        match self.abs {
            Some([high, low]) if self.from != GROUND => if self.side == Side::Up { low } else { high }.volts[self.from],
            _ => 0.0,
        }
    }

    /// Whether a part may have a supply, or needs none.
    fn awake(&self, part: (UnitId, PartId), fed: &[usize], volts: &[f64]) -> bool {
        let volts = self.abs.map_or(volts, |[high, _]| &high.volts);
        let there = |n: &usize| volts[*n] > ASLEEP || self.ends.contains(n);
        fed.is_empty() || self.state.unfed != Some(part) && fed.iter().any(there)
    }
}

impl Valve {
    fn is_input(&self) -> bool {
        matches!(self.kind, ValveKind::LowInput | ValveKind::HighInput)
    }
}

/// Which grounds are one: boards whose grounds a wire joins, and all grounds of a board. For each unit its number.
fn grounds(m: &Machine, wiring: &Wiring) -> Vec<usize> {
    let mut one: Vec<usize> = (0..m.units.len()).collect();
    for g in &wiring.groups {
        let of: BTreeSet<usize> = g.iter().filter(|(u, n)| m.design(*u).nets[*n].kind == NetKind::Ground).map(|(u, _)| one[*u]).collect();
        if let Some(first) = of.first() {
            one.iter_mut().filter(|x| of.contains(x)).for_each(|x| *x = *first);
        }
    }
    one
}

impl Circuit {
    /// `home`: voltages count against the ground of this board.
    fn new<'a>(m: &'a Machine, stop: &Stop, fault: Option<Fault>, home: UnitId) -> Circuit {
        let wiring = match fault {
            Some(Fault::Wire(cable, wire)) => Wiring::with(m, |i, k| (i, k) != (cable, wire), None),
            Some(Fault::Cable(cable)) => Wiring::with(m, |i, _| i != cable, None),
            Some(Fault::Touch(cable, a, b)) => Wiring::with(m, |_, _| true, Some((cable, a, b))),
            _ => Wiring::new(m, None),
        };
        let mut c = Circuit {
            names: vec!["ground".into()],
            ways: [Vec::new(), Vec::new()],
            sources: Vec::new(),
            valves: Vec::new(),
            resistors: Vec::new(),
            nets: BTreeMap::new(),
            adrift: Vec::new(),
            sure: BTreeSet::new(),
            most: 0.0,
            outside: BTreeSet::new(),
            coils: Vec::new(),
            feeders: Vec::new(),
            drivers: BTreeMap::new(),
            ground: GROUND,
            assumed: BTreeSet::new(),
        };
        let one = grounds(m, &wiring);
        let mut ground: BTreeMap<usize, usize> = BTreeMap::from([(one[home], GROUND)]);
        for (unit, of) in one.iter().enumerate() {
            if m.design(unit).nets.iter().any(|n| n.kind == NetKind::Ground) && !ground.contains_key(of) {
                ground.insert(*of, c.names.len());
                c.adrift.push(c.names.len());
                c.names.push(format!("the ground of {}", m.units[unit].name));
            }
        }
        let is_ground = |(u, n): &(UnitId, NetId)| m.design(*u).nets[*n].kind == NetKind::Ground;
        for g in &wiring.groups {
            let node = match g.iter().find(|p| is_ground(p)) {
                Some((unit, _)) => ground[&one[*unit]],
                None => c.names.len(),
            };
            if node == c.names.len() {
                c.names.extend(g.iter().next().map(|(u, n)| m.net_name(*u, *n)));
            }
            c.nets.extend(g.iter().map(|p| (*p, node)));
        }
        let mut spots: BTreeMap<Spot<'a>, usize> = BTreeMap::new();
        for unit in 0..m.units.len() {
            for (n, net) in m.design(unit).nets.iter().enumerate() {
                let next = c.names.len();
                let node = *c.nets.entry((unit, n)).or_insert(if net.kind == NetKind::Ground { ground[&one[unit]] } else { next });
                if node == next {
                    c.names.push(m.net_name(unit, n));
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
        c.boost();
        c.most = c.highest();
        c.ways[1] = (c.ways[0].iter())
            .map(|w| Way { from: w.to, to: w.from, add: w.add, part: w.part, diode: w.diode, valves: w.valves.clone(), fed: w.fed.clone() })
            .collect();
        // A chip that is fed at one pin does not push this pin below ground with what it makes from it.
        c.ways[1].iter_mut().filter(|w| w.add > 0.0 && w.fed.contains(&w.to)).for_each(|w| w.add = 0.0);
        c.assumed.extend(empty_sockets(m).into_iter().map(|name| format!("nothing feeds {name}")));
        c.feed_surely();
        // What a chip holds rests on its supply, so whoever reads the answer has to know which were taken as there.
        let known = c.sure.clone();
        c.feed_through_chips();
        let used: BTreeSet<usize> = c.resistors.iter().filter_map(|r| r.low.as_ref().map(|l| l.1)).collect();
        let taken: Vec<String> = c.sure.iter().filter(|n| used.contains(n) && !known.contains(n)).map(|n| c.names[*n].clone()).collect();
        c.assumed.extend(taken.iter().map(|n| format!("{n} is there")));
        c
    }

    /// What no node can have more of against ground. Whatever feeds a node gets its current from ground on a way that comes to no
    /// node twice: it leaves ground once, with the highest voltage that begins there, and each other node from which something
    /// lifts it further, a charge pump on its supply for instance, once as well. Against a ground that hangs in the air nobody
    /// knows; there everything counts on top of everything else.
    fn highest(&self) -> f64 {
        let sources = self.sources.iter().map(|s| s.most.unwrap_or(0.0).max(s.least));
        if !self.adrift.is_empty() {
            return self.ways[0].iter().map(|w| w.add.max(0.0)).chain(sources).sum::<f64>().max(1.0);
        }
        let mut lifts: BTreeMap<usize, f64> = BTreeMap::from([(GROUND, sources.fold(1.0, f64::max))]);
        for w in self.ways[0].iter().filter(|w| w.add > 0.0) {
            // Downwards the same way is gone the other way round.
            for end in [w.from, w.to] {
                let most = lifts.entry(end).or_default();
                *most = most.max(w.add);
            }
        }
        lifts.values().sum()
    }

    /// How far a node can be from the reference before anything is known.
    fn cap(&self, from: usize) -> f64 {
        if from == GROUND { self.most } else { 2.0 * self.most }
    }

    /// Who switches one end of a coil makes any voltage with it: a transistor, or a pin that is not one of a chip that only
    /// regulates.
    fn boost(&mut self) {
        for (ends, pin, unit) in std::mem::take(&mut self.coils) {
            for at in ends {
                let lifts = Source { at, most: Some(ANY_VOLTS), least: ANY_VOLTS, ..Source::none((unit, pin)) };
                let regulates = |s: &Source| self.feeders.iter().any(|f| f.part == (s.pin.0, s.pin.1.part) && f.feeds.contains(&at));
                let pushed = self.sources.iter().any(|s| s.at == at && s.most.is_some() && !regulates(s));
                let mut valves: BTreeSet<usize> = BTreeSet::new();
                for w in self.ways[0].iter().filter(|w| (w.from == at || w.to == at) && !self.regulates(w.part)) {
                    valves.extend(w.valves.first());
                }
                if pushed {
                    self.sources.push(lifts);
                } else {
                    self.sources.extend(valves.into_iter().map(|v| Source { valve: Some(v), ..lifts.clone() }));
                }
            }
        }
    }

    fn regulates(&self, part: (UnitId, PartId)) -> bool {
        self.feeders.iter().any(|f| f.part == part && !f.feeds.is_empty())
    }

    /// What has a voltage whatever firmware does: the way from a supply outside goes through nothing that switches.
    fn feed_surely(&mut self) {
        loop {
            let before = self.sure.len();
            for r in self.resistors.iter().filter(|r| r.holds && r.low.is_none() && r.ohms <= IN_LINE_OHMS) {
                if r.ends.iter().any(|n| self.sure.contains(n)) && !r.ends.contains(&GROUND) {
                    self.sure.extend(r.ends);
                }
            }
            let passes =
                |w: &&Way| (w.diode.is_some() || self.outside.contains(&w.part)) && w.valves.is_empty() && self.sure.contains(&w.from);
            let behind: Vec<usize> = self.ways[0].iter().filter(passes).map(|w| w.to).collect();
            self.sure.extend(behind.into_iter().filter(|n| *n != GROUND));
            if self.sure.len() == before {
                return;
            }
        }
    }

    /// What regulators and transistors pass on whose inputs nothing moves.
    fn feed_through_chips(&mut self) {
        loop {
            let before = self.sure.len();
            let steady: Vec<&Feeder> = self.feeders.iter().filter(|f| self.steady(f)).collect();
            let mut more: Vec<usize> = steady.iter().flat_map(|f| f.feeds.iter().copied()).collect();
            let on = |v: usize| {
                let gate = self.valves[v].gate;
                let by_chip = steady.iter().any(|f| f.outputs.contains(&gate) && self.left_alone(gate, f.part));
                by_chip || self.settled(gate, self.valves[v].part)
            };
            let transistor = |w: &&Way| matches!(w.valves[..], [v] if matches!(self.valves[v].kind, ValveKind::Above | ValveKind::Below));
            let passes = self.ways[0].iter().filter(|w| w.diode.is_none() && self.sure.contains(&w.from)).filter(transistor);
            more.extend(passes.filter(|w| on(w.valves[0])).map(|w| w.to));
            self.sure.extend(more.into_iter().filter(|n| *n != GROUND));
            self.feed_surely();
            if self.sure.len() == before {
                return;
            }
        }
    }

    fn steady(&self, f: &Feeder) -> bool {
        f.fed.iter().all(|n| self.sure.contains(n))
            && f.inputs.iter().all(|n| self.settled(*n, f.part))
            && f.others.iter().all(|n| self.only_looks(*n, f))
    }

    /// Whether no other part than this one drives a node or switches something to it.
    fn left_alone(&self, node: usize, part: (UnitId, PartId)) -> bool {
        self.sure.contains(&node)
            || node == GROUND
            || self.sources.iter().all(|s| s.at != node || (s.pin.0, s.pin.1.part) == part)
                && self.ways[0].iter().all(|w| w.from != node && w.to != node || w.part == part || w.one_way())
    }

    /// Whether nobody tells a chip anything at such a pin: no other pin gives it a voltage, not through resistors either, and
    /// no transistor pulls at it but those that it holds itself.
    fn only_looks(&self, node: usize, f: &Feeder) -> bool {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        while let Some(n) = queue.pop() {
            if self.sure.contains(&n) || n == GROUND {
                continue;
            }
            let own = |w: &Way| {
                w.part == f.part
                    || w.one_way()
                    || !w.valves.is_empty() && w.valves.iter().all(|v| f.outputs.contains(&self.valves[*v].gate))
            };
            if self.sources.iter().any(|s| s.at == n && (s.pin.0, s.pin.1.part) != f.part)
                || self.ways[0].iter().any(|w| (w.from == n || w.to == n) && !own(w))
            {
                return false;
            }
            queue.extend(
                self.resistors
                    .iter()
                    .filter(|r| r.ends.contains(&n))
                    .map(|r| r.ends[usize::from(r.ends[0] == n)])
                    .filter(|n| seen.insert(*n)),
            );
        }
        true
    }

    /// Whether nothing but supplies that are there, ground and resistors set a node.
    fn settled(&self, node: usize, part: (UnitId, PartId)) -> bool {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        let mut fed = false;
        while let Some(n) = queue.pop() {
            if self.sure.contains(&n) || n == GROUND {
                fed = true;
                continue;
            }
            if !self.left_alone(n, part) {
                return false;
            }
            for r in self.resistors.iter().filter(|r| r.ends.contains(&n)) {
                // One that may be there or not is moved by something.
                if !r.holds || r.low.is_some() {
                    let still = r.low.is_none() && r.ends.iter().any(|e| *e != n && (self.sure.contains(e) || *e == GROUND));
                    if r.part == part || still {
                        continue;
                    }
                    return false;
                }
                let other = r.ends[usize::from(r.ends[0] == n)];
                if seen.insert(other) {
                    queue.push(other);
                }
            }
        }
        fed
    }

    fn part<'a>(&mut self, m: &'a Machine, id: (UnitId, PartId), stop: &Stop, fault: Option<Fault>, spots: &mut BTreeMap<Spot<'a>, usize>) {
        let (unit, part) = id;
        let d = m.design(unit);
        let (p, def) = (&d.parts[part], d.def(part));
        let ground = d.nets.iter().position(|n| n.kind == NetKind::Ground).map_or(GROUND, |n| self.nets[&(unit, n)]);
        self.ground = ground;
        let pins: Vec<usize> = (0..def.pins.len())
            // A shaft turns another one and carries no current.
            .map(|i| match p.pins[i].filter(|_| !def.turns(i)) {
                Some(net) => self.nets[&(unit, net)],
                None => self.node(spots, Spot::Pin(unit, part, i), contact(m, id, i)),
            })
            .collect();
        let fed: Vec<usize> = (0..pins.len()).filter(|i| def.pins[*i].kind == PinKind::PowerIn).map(|i| pins[i]).collect();
        let supplies: Vec<_> = (0..pins.len()).map(|pin| d.supply_net(PinRef { part, pin }).map(|n| self.nets[&(unit, n)])).collect();
        let only = Some(&fed[..]).filter(|fed| fed.len() == 1).map(|fed| fed[0]);
        let mut inputs = BTreeMap::new();
        let held = self.held(p, def, id, &pins, |i| supplies[i].or(only), &mut inputs);
        let between = self.between(p, def, id, &pins, |i| supplies[i].or(only), &mut inputs);
        // Nothing but charge between its pins.
        let stores = def.behavior.is_none()
            && !p.elements.is_empty()
            && p.elements.iter().all(|e| e.kind == ElementKind::Capacitor)
            && def.pins.iter().all(|x| x.kind == PinKind::Passive);
        let broken = fault == Some(Fault::Part(unit, part));
        let pressed = (id == (stop.unit, stop.part)).then_some(fault == Some(Fault::Button));
        // Something else may move other contacts of the button: what else is on or off in it.
        let hands =
            def.stimuli.iter().filter(|s| s.range.is_some_and(|r| (r.min, r.max) == (0.0, 1.0)) && s.default.unit == Unit::One).count();
        let mut touched = BTreeSet::new();
        for e in &p.elements {
            let ends: Vec<usize> = (e.nodes.iter())
                .map(|n| match n {
                    Node::Pin(i) => {
                        // What only holds charge does not say what a pin does.
                        if e.kind != ElementKind::Capacitor || stores {
                            touched.insert(*i);
                        }
                        pins[*i]
                    }
                    Node::Internal(x) => self.node(spots, Spot::Inside(unit, part, x), format!("{} in {}", x, m.part_name(unit, part))),
                })
                .collect();
            if broken && e.kind == ElementKind::Resistor && def.class == PartClass::Resistor {
                continue;
            }
            if broken && e.kind == ElementKind::Diode {
                self.both(ends[0], ends[1], id, &[]);
            }
            let bound = e.bind.get("closed").is_some_and(|s| s == "pressed");
            let first = self.ways[0].len();
            // What drives a pin that has a supply of its own has that one.
            let own = e.nodes.first().and_then(|n| if let Node::Pin(i) = n { supplies[*i] } else { None });
            let fed = own.map_or_else(|| fed.clone(), |n| vec![n]);
            self.element(m, e, &ends, id, &fed, pressed.filter(|_| hands <= 1 || bound));
            // What the package says about two pins is true for all that joins them, but for diodes.
            for (a, b, valve) in &between {
                let joins = |w: &Way| w.diode.is_none() && BTreeSet::from([w.from, w.to]) == BTreeSet::from([*a, *b]);
                self.ways[0][first..].iter_mut().filter(|w| joins(w)).for_each(|w| w.valves.push(*valve));
            }
        }
        // A plug of the world outside counts as put in, as a supply counts as switched on.
        if def.class == PartClass::Harness {
            self.outside.insert(id);
        } else if !matches!(def.class, PartClass::Mcu | PartClass::Connector | PartClass::Module) && !fed.is_empty() && !broken {
            let of = |kinds: &[PinKind]| (0..pins.len()).filter(|i| kinds.contains(&def.pins[*i].kind)).map(|i| pins[i]).collect();
            self.feeders.push(Feeder {
                part: id,
                fed: fed.clone(),
                inputs: of(&[PinKind::Input]),
                others: of(&[PinKind::Bidir, PinKind::Analog]),
                feeds: of(&[PinKind::PowerOut]),
                outputs: of(&[PinKind::Output]),
            });
        }
        for (i, pin) in def.pins.iter().enumerate() {
            let r = PinRef { part, pin: i };
            let own = supplies[i];
            if pin.kind != PinKind::Input {
                *self.drivers.entry(pins[i]).or_default() += 1;
            }
            let of_chip =
                |c: &Circuit| own.map_or_else(|| fed.clone(), |n| vec![n]).into_iter().filter(|n| *n < c.names.len()).collect::<Vec<_>>();
            // A passive pin of a chip of which nobody tells more has any voltage that the chip has.
            let silent = pin.kind == PinKind::Passive
                && !def.turns(i)
                && !touched.contains(&i)
                && !fed.is_empty()
                && !matches!(def.class, PartClass::Connector | PartClass::Mcu);
            let gives = match pin.kind {
                PinKind::Output | PinKind::Bidir => true,
                PinKind::Analog | PinKind::PowerOut => !touched.contains(&i),
                _ => silent,
            };
            let source = Source { at: pins[i], ..Source::none((unit, r)) };
            if gives {
                let said = p.params.get("volts").filter(|q| q.unit == Unit::Volt).map(|q| q.value);
                let nominal = p.pins[i].and_then(|n| d.nets[n].volts).or(said);
                let (most, fed) = match pin.kind {
                    PinKind::PowerOut => (nominal.map(|v| v * RAIL).or(pin.operating.map(|r| r.max)).unwrap_or(0.0), fed.clone()),
                    _ if own.is_some() || !fed.is_empty() => (0.0, of_chip(self)),
                    _ => (nominal.unwrap_or(0.0) * RAIL, Vec::new()),
                };
                // Against a resistor or the contact of a button the output loses some of it.
                let at = match pin.drive_ohms.filter(|x| *x > 0.0) {
                    Some(ohms) => {
                        let at = self.node(spots, Spot::Drives(unit, part, i), contact(m, id, i));
                        self.resistors.push(Resistor { ends: [at, pins[i]], ohms: ohms / SCATTERS, part: id, holds: false, low: None });
                        at
                    }
                    None => pins[i],
                };
                let least = nominal.filter(|_| pin.kind == PinKind::PowerOut).map_or(0.0, |v| (-v * RAIL).max(0.0));
                self.sources.push(Source {
                    at,
                    most: Some(most),
                    least,
                    fed,
                    low: held[i].low.clone(),
                    high: held[i].high.clone(),
                    ..source
                });
                if let (Some(ohms), false, Some(supply)) = (pin.drive_ohms, held[i].low.is_empty(), own.or(only)) {
                    let ends = [pins[i], ground];
                    let low = Some((held[i].low.clone(), supply));
                    self.resistors.push(Resistor { ends, ohms: ohms * SCATTERS, part: id, holds: true, low });
                }
            } else if matches!(pin.kind, PinKind::OpenDrain | PinKind::PowerIn) {
                self.sources.push(Source { ..source });
            }
            // A pull in the chip goes up or down, and is there or not.
            if let (Some(ohms), false) = (pin.pull_ohms.filter(|x| *x > 0.0), gives) {
                let at = self.node(spots, Spot::Pulls(unit, part, i), contact(m, id, i));
                self.resistors.push(Resistor { ends: [at, pins[i]], ohms: ohms / SCATTERS, part: id, holds: false, low: None });
                let fed = of_chip(self);
                self.sources.push(Source { at, most: Some(0.0), fed, ..Source::none((unit, r)) });
            }
            // The clamps in the chip feed it from any pin, and any pin from ground.
            if pin.kind.is_digital() || pin.kind == PinKind::Analog {
                if let Some(to) = own.or(only) {
                    self.diode(pins[i], to, id, CLAMP);
                }
            }
            // A regulator lets current back when it has no input: most have a diode there, some are one. A chip that makes
            // a voltage for itself has it towards the supply that it makes it from; which of several that is nobody says.
            if pin.kind == PinKind::PowerOut && (fed.len() == 1 || def.class == PartClass::Regulator) {
                fed.iter().for_each(|to| self.diode(pins[i], *to, id, CLAMP));
            }
            // Nobody has told what is in it, so it may be a piece of wire.
            let unknown = pin.kind == PinKind::Passive && !touched.contains(&i) && !def.turns(i);
            if unknown && !matches!(def.class, PartClass::Connector | PartClass::Mcu) {
                for (j, _) in def.pins.iter().enumerate().filter(|(j, x)| *j != i && x.kind == PinKind::Passive && !def.turns(*j)) {
                    self.both(pins[i], pins[j], id, &[]);
                }
            }
        }
    }

    /// The valve that the input of a chip is, for each of its two states.
    fn input(&mut self, id: (UnitId, PartId), pins: &[usize], supply: Option<usize>, input: usize, high: bool, seen: &mut Inputs) -> usize {
        *seen.entry((input, high)).or_insert_with(|| {
            let kind = if high { ValveKind::HighInput } else { ValveKind::LowInput };
            self.valves.push(Valve {
                part: id,
                kind,
                gate: pins[input],
                source: supply.unwrap_or(GROUND),
                ground: self.ground,
                threshold: ASLEEP,
            });
            self.valves.len() - 1
        })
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
        seen: &mut Inputs,
    ) -> Vec<Held> {
        let mut held = vec![Held::default(); pins.len()];
        for (param, inverts) in [(LOW_WHILE_LOW, false), (INVERTS, true)] {
            for (outputs, inputs) in listed(p, def, param) {
                for input in inputs {
                    let while_low = self.input(id, pins, supply(input), input, false, seen);
                    let while_high = inverts.then(|| self.input(id, pins, supply(input), input, true, seen));
                    for o in &outputs {
                        match while_high {
                            Some(while_high) => {
                                held[*o].low.push(while_high);
                                held[*o].high.push(while_low);
                            }
                            None => held[*o].low.push(while_low),
                        }
                    }
                }
            }
        }
        held
    }

    /// Pins that are joined only while an input is high, or while a coil has a voltage: `param open-while-low text
    /// "VIN VOUT: ON"` and `param contacts text "COM NO: COIL1 COIL2"` in the package.
    fn between(
        &mut self,
        p: &Part,
        def: &PartDef,
        id: (UnitId, PartId),
        pins: &[usize],
        supply: impl Fn(usize) -> Option<usize>,
        seen: &mut Inputs,
    ) -> Vec<(usize, usize, usize)> {
        let mut between = Vec::new();
        for (ends, inputs) in listed(p, def, OPEN_WHILE_LOW) {
            if let [a, b] = ends[..] {
                for input in inputs {
                    between.push((pins[a], pins[b], self.input(id, pins, supply(input), input, false, seen)));
                }
            }
        }
        for (ends, coil) in listed(p, def, CONTACTS) {
            if let ([a, b], [from, to]) = (&ends[..], &coil[..]) {
                let threshold = p.params.get(RELEASES).map_or(LETS_GO, |q| q.value);
                between.push((pins[*a], pins[*b], self.valve(id, ValveKind::Coil, pins[*from], pins[*to], threshold)));
            }
        }
        between
    }

    fn node<'a>(&mut self, spots: &mut BTreeMap<Spot<'a>, usize>, s: Spot<'a>, name: String) -> usize {
        *spots.entry(s).or_insert_with(|| {
            self.names.push(name);
            self.names.len() - 1
        })
    }

    fn valve(&mut self, part: (UnitId, PartId), kind: ValveKind, gate: usize, source: usize, threshold: f64) -> usize {
        self.valves.push(Valve { part, kind, gate, source, ground: self.ground, threshold });
        self.valves.len() - 1
    }

    /// `pressed` for a contact of the button that is pressed, and whether that is stuck.
    fn element(&mut self, m: &Machine, e: &Element, ends: &[usize], id: (UnitId, PartId), fed: &[usize], pressed: Option<bool>) {
        let value = |name: &str| e.params.get(name).copied().unwrap_or(0.0);
        let def = m.design(id.0).def(id.1);
        // A resistance that something from outside sets may be none at all, and holds nothing.
        let known = |name: &str| !e.bind.contains_key(name);
        match e.kind {
            ElementKind::Capacitor => {}
            ElementKind::Resistor if known("ohms") => self.resistor(ends, value("ohms"), id),
            ElementKind::Dcmotor if known("ohms") => self.resistor(ends, value("ohms"), id),
            ElementKind::Resistor | ElementKind::Dcmotor => self.both(ends[0], ends[1], id, &[]),
            ElementKind::Inductor => {
                self.resistor(ends, value("dcr"), id);
                if def.class == PartClass::Inductor {
                    self.coils.push(([ends[0], ends[1]], PinRef { part: id.1, pin: at_pin(e) }, id.0));
                }
            }
            ElementKind::Diode => {
                self.diode(ends[0], ends[1], id, Drop::of(e));
                if value("bv") > 0.0 {
                    self.way(ends[1], ends[0], -value("bv"), id, &[]);
                }
                if value("is") * WARM > LEAKS {
                    let behind = e.nodes.get(1).and_then(|n| if let Node::Pin(i) = n { m.design(id.0).parts[id.1].pins[*i] } else { None });
                    let volts = behind.and_then(|n| m.design(id.0).nets[n].volts).map_or(1.0, |v| v.abs().max(1.0));
                    let ohms = volts / (value("is") * WARM);
                    self.resistors.push(Resistor { ends: [ends[1], ends[0]], ohms, part: id, holds: false, low: None });
                }
            }
            ElementKind::Nmos | ElementKind::Pmos => {
                let [drain, gate, source] = [ends[0], ends[1], ends[2]];
                let (kind, body) = match e.kind {
                    ElementKind::Nmos => (ValveKind::Above, (source, drain)),
                    _ => (ValveKind::Below, (drain, source)),
                };
                let valve = self.valve(id, kind, gate, source, SURELY_OFF * limits(e, def, "vto").0.max(0.0));
                self.both(drain, source, id, &[valve]);
                self.diode(body.0, body.1, id, CLAMP);
            }
            ElementKind::Ldo => {
                let valve = self.valve(id, ValveKind::Above, ends[3], ends[2], SURELY_OFF * value("en_volts"));
                // It lets through what comes to it, and no more than it is made for.
                let pin = PinRef { part: id.1, pin: at_pin(e) };
                let cap = limits(e, def, "volts").1 * RAIL;
                let (at, fed) = (ends[1], vec![ends[0]]);
                self.sources.push(Source { at, most: Some(0.0), cap, fed, valve: Some(valve), ..Source::none((id.0, pin)) });
                // Many have a diode from the output to the input, and most datasheets do not say so.
                self.diode(ends[1], ends[0], id, CLAMP);
            }
            ElementKind::Switch => match pressed {
                // A contact of a button is in its other place while somebody presses it.
                Some(stuck) => {
                    if (value("closed") >= 0.5) == stuck {
                        self.resistor(ends, value("ron"), id);
                    }
                }
                None => self.both(ends[0], ends[1], id, &[]),
            },
            ElementKind::Supply | ElementKind::Battery => {
                let (least, most) = match e.kind {
                    ElementKind::Supply => self.supplies(m, e, id),
                    _ => (0.0, e.params.iter().filter(|(k, _)| k.starts_with('v')).map(|(_, v)| *v).fold(0.0, f64::max)),
                };
                // One that is switched off or not plugged in gives nothing.
                for (from, to, add) in [(ends[1], ends[0], most.max(0.0)), (ends[0], ends[1], -least.min(0.0))] {
                    self.ways[0].push(Way { from, to, add, part: id, diode: None, valves: Vec::new(), fed: fed.to_vec() });
                }
                if fed.is_empty() && most > ASLEEP {
                    self.sure.insert(ends[0]);
                }
                // The program of a chip sets some of them, a converter to analog for example: up to its supply.
                if !fed.is_empty() && def.behavior.is_some() {
                    let pin = PinRef { part: id.1, pin: at_pin(e) };
                    self.sources.push(Source { at: ends[0], most: Some(0.0), fed: fed.to_vec(), ..Source::none((id.0, pin)) });
                }
            }
            ElementKind::Load => self.way(ends[0], ends[1], 0.0, id, &[]),
            ElementKind::Npn | ElementKind::Pnp => {
                let [collector, base, emitter] = [ends[0], ends[1], ends[2]];
                for (other, end) in [(collector, emitter), (emitter, collector)] {
                    match e.kind {
                        ElementKind::Npn => {
                            let valve = self.valve(id, ValveKind::Above, base, end, NO_BASE);
                            self.way(other, end, 0.0, id, &[valve]);
                            self.diode(base, end, id, CLAMP);
                        }
                        _ => {
                            let valve = self.valve(id, ValveKind::Below, base, end, NO_BASE);
                            self.way(end, other, 0.0, id, &[valve]);
                            self.diode(end, base, id, CLAMP);
                        }
                    }
                }
            }
            // Nobody has looked at what holds these open, so they count as closed.
            ElementKind::Opamp | ElementKind::Sense => {
                for rail in &ends[ends.len() - 2..] {
                    self.both(*rail, ends[2], id, &[]);
                }
            }
            ElementKind::Bridge => {
                for (a, b) in e.kind.ways() {
                    self.both(ends[*a], ends[*b], id, &[]);
                }
            }
            ElementKind::Pmsm => {
                for (a, b) in e.kind.ways() {
                    self.resistor(&[ends[*a], ends[*b]], 2.0 * value("ohms"), id);
                }
            }
        }
    }

    /// What a supply may have at the least and at the most. One that somebody sets has what the net is named for, and a
    /// tenth more; without such a number whatever its package allows.
    fn supplies(&mut self, m: &Machine, e: &Element, id: (UnitId, PartId)) -> (f64, f64) {
        let d = m.design(id.0);
        let def = d.def(id.1);
        // One in the world outside may be a program that sets it, such as that of a charger.
        let set = def.behavior.is_some() && def.class == PartClass::Harness;
        let (least, most) = if set { (-ANY_VOLTS, ANY_VOLTS) } else { limits(e, def, "volts") };
        if least == most {
            return (least, most);
        }
        let now = e.params.get("volts").copied().unwrap_or(0.0);
        let named = |i: usize| match e.nodes[i] {
            Node::Pin(pin) => d.parts[id.1].pins[pin].and_then(|n| d.nets[n].volts),
            Node::Internal(_) => None,
        };
        let Some(volts) = named(0).or(named(1).map(|v| -v)) else { return (least, most) };
        let (least, most) = ((volts * RAIL).min(now).min(0.0).max(least), (volts * RAIL).max(now).max(0.0).min(most));
        let worst = if most > -least { most } else { least };
        self.assumed.insert(format!("{} gives no more than {}", m.part_name(id.0, id.1), format_si(worst, Unit::Volt)));
        (least, most)
    }

    fn way(&mut self, from: usize, to: usize, add: f64, part: (UnitId, PartId), valves: &[usize]) {
        if from != to {
            self.ways[0].push(Way { from, to, add, part, diode: None, valves: valves.to_vec(), fed: Vec::new() });
        }
    }

    fn diode(&mut self, from: usize, to: usize, part: (UnitId, PartId), drop: Drop) {
        if from != to {
            self.ways[0].push(Way { from, to, add: 0.0, part, diode: Some(drop), valves: Vec::new(), fed: Vec::new() });
        }
    }

    fn both(&mut self, a: usize, b: usize, part: (UnitId, PartId), valves: &[usize]) {
        self.way(a, b, 0.0, part, valves);
        self.way(b, a, 0.0, part, valves);
    }

    fn resistor(&mut self, ends: &[usize], ohms: f64, part: (UnitId, PartId)) {
        if ends[0] != ends[1] {
            // Even a wire has some, and nothing here divides by less.
            self.resistors.push(Resistor { ends: [ends[0], ends[1]], ohms: ohms.max(1e-3), part, holds: true, low: None });
        }
    }

    /// Voltages with every valve open that is not proved to be shut, and which are open.
    fn settle(&self, fault: Option<Fault>) -> Settled {
        let mut open = vec![true; self.valves.len()];
        let unfed = match fault {
            Some(Fault::Unfed(v)) => Some(self.valves[v].part),
            _ => None,
        };
        loop {
            let state = State { open: &open, unfed };
            let caps = self.lifts(&state);
            let high = self.bounds(Side::Up, GROUND, &state, None, &caps);
            let low = self.bounds(Side::Down, GROUND, &state, Some([&high, &high]), &[]);
            // Many gates are looked at from the same place.
            let known = RefCell::new(BTreeMap::new());
            let far = |side: Side, from: usize, node: usize| {
                let caps = if from == GROUND && side == Side::Up { &caps[..] } else { &[] };
                let new = || self.bounds(side, from, &state, Some([&high, &low]), caps).volts;
                known.borrow_mut().entry((side as usize, from)).or_insert_with(new)[node]
            };
            let shut: Vec<usize> = (self.valves.iter().enumerate())
                .filter(|(i, v)| open[*i] && fault != Some(Fault::Valve(*i)) && self.is_shut(v, &far, &state))
                .map(|(i, _)| i)
                .collect();
            if shut.is_empty() {
                return Settled { high, low, open };
            }
            shut.iter().for_each(|i| open[*i] = false);
        }
    }

    /// `beyond`: how far a node can be above or below another one.
    fn is_shut(&self, v: &Valve, beyond: &impl Fn(Side, usize, usize) -> f64, state: &State) -> bool {
        let far = |side: Side| beyond(side, v.source, v.gate);
        match v.kind {
            ValveKind::Above => self.holds(v.gate, &[v.source, v.ground], state) && far(Side::Up) < v.threshold,
            ValveKind::Below => self.holds(v.gate, &[v.source], state) && far(Side::Down) < v.threshold,
            ValveKind::Coil => far(Side::Up) < v.threshold && far(Side::Down) < v.threshold,
            ValveKind::LowInput => self.holds(v.gate, &[v.ground], state) && beyond(Side::Up, v.ground, v.gate) < v.threshold,
            ValveKind::HighInput => self.is_high(v, state),
        }
    }

    /// Whether an input surely is as high as its supply. If the supply fails, both chips are off.
    fn is_high(&self, v: &Valve, state: &State) -> bool {
        self.lifter(v).is_some_and(|s| s.high.iter().any(|v| !state.open[*v]))
    }

    /// The output that can surely lift an input: of a chip with the same supply, and with nothing but inputs beside it.
    fn lifter(&self, v: &Valve) -> Option<&Source> {
        // The output itself stands behind its own resistance.
        let own = |r: &&Resistor| r.low.is_some() || !r.holds && self.sources.iter().any(|s| !s.high.is_empty() && r.ends.contains(&s.at));
        let alone = self.drivers.get(&v.gate) == Some(&1)
            && self.resistors.iter().filter(|r| r.ends.contains(&v.gate)).all(|r| own(&r))
            && self.ways[0].iter().all(|w| w.from != v.gate || w.to == v.source);
        let same = |s: &&Source| {
            let joined = self.resistors.iter().any(|r| !r.holds && r.ends.contains(&s.at) && r.ends.contains(&v.gate));
            (s.at == v.gate || joined) && s.fed == [v.source] && !s.high.is_empty()
        };
        self.sources.iter().find(same).filter(|_| alone && v.source != GROUND)
    }

    fn there(&self, r: &Resistor, state: &State) -> bool {
        r.low
            .as_ref()
            .is_none_or(|(low, supply)| state.unfed != Some(r.part) && self.sure.contains(supply) && low.iter().any(|v| !state.open[*v]))
    }

    /// Whether resistors keep a node at the voltage of one of these while nothing else does.
    fn holds(&self, node: usize, to: &[usize], state: &State) -> bool {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        while let Some(n) = queue.pop() {
            if to.contains(&n) {
                return true;
            }
            // Ground holds, but not something else by being between them.
            if n == GROUND {
                continue;
            }
            for r in self.resistors.iter().filter(|r| r.holds && r.ohms <= HOLDS_OHMS && r.ends.contains(&n) && self.there(r, state)) {
                let other = r.ends[usize::from(r.ends[0] == n)];
                if seen.insert(other) {
                    queue.push(other);
                }
            }
        }
        false
    }

    /// How far every node can be above or below the reference. `abs`: how far above and below ground, once that is known.
    /// `caps`: what `lifts` found, upwards from ground.
    fn bounds(&self, side: Side, from: usize, state: &State, abs: Option<[&Levels; 2]>, caps: &[f64]) -> Levels {
        let mut most = match (abs, side) {
            (Some([high, low]), Side::Up) if from != GROUND => high.volts.iter().map(|v| v + low.volts[from]).collect(),
            (Some([high, low]), Side::Down) if from != GROUND => low.volts.iter().map(|v| v + high.volts[from]).collect(),
            _ => vec![self.cap(from); self.names.len()],
        };
        let ends = BTreeSet::new();
        let look = Look { side, from, state, abs, ends: &ends, caps };
        let mut round = 0;
        loop {
            round += 1;
            let mut levels = self.with_most(&look, &most);
            // Every round ends with voltages that nothing passes, so that it may be the last one.
            if !self.share(&look, &mut levels) || round == SHARES {
                return levels;
            }
            // What hangs on those that fell falls as well.
            most.iter_mut().zip(&levels.volts).for_each(|(most, volts)| *most = most.min(*volts));
        }
    }

    /// What each way that adds something to a voltage gives at the most against ground. The current that lifts a node comes from
    /// ground on a way that meets no node twice. So a charge pump adds its volts to what its supply has without it, and not
    /// to what it has made of that supply before.
    fn lifts(&self, state: &State) -> Vec<f64> {
        let adds = |w: &Way| w.add > 0.0 && w.from != GROUND && w.valves.iter().all(|v| state.open[*v]);
        let from: BTreeSet<usize> = self.ways[0].iter().filter(|w| adds(w)).map(|w| w.from).collect();
        let mut caps = vec![f64::INFINITY; self.ways[0].len()];
        // More of them ask for too many looks.
        if from.len() <= 4 {
            self.lift(state, &from, &BTreeSet::new(), &mut caps);
        }
        caps
    }

    /// The same for the ways that begin at `from`, but for those that begin at `ends`, where nothing goes on.
    fn lift(&self, state: &State, from: &BTreeSet<usize>, ends: &BTreeSet<usize>, caps: &mut [f64]) {
        for node in from.difference(ends) {
            let mut further = ends.clone();
            further.insert(*node);
            let mut within = vec![f64::INFINITY; caps.len()];
            self.lift(state, from, &further, &mut within);
            let look = Look { side: Side::Up, from: GROUND, state, abs: None, ends: &further, caps: &within };
            let most = vec![self.most; self.names.len()];
            let volts = self.with_most(&look, &most).volts[*node];
            for (cap, w) in caps.iter_mut().zip(&self.ways[0]).filter(|(_, w)| w.from == *node && w.add > 0.0) {
                *cap = volts + w.add;
            }
        }
    }

    fn conducts(&self, w: &Way, look: &Look, volts: &[f64]) -> bool {
        !look.ends.contains(&w.from) && w.valves.iter().all(|v| look.state.open[*v]) && look.awake(w.part, &w.fed, volts)
    }

    /// What a pin puts on its net. None if it does nothing in this direction.
    fn given_by(&self, s: &Source, look: &Look, volts: &[f64]) -> Option<f64> {
        let ground = look.ground();
        if look.side == Side::Down {
            return s.valve.is_none_or(|v| look.state.open[v]).then_some(ground + s.least);
        }
        let alive = s.low.iter().chain(&s.valve).all(|v| look.state.open[*v]) && look.awake((s.pin.0, s.pin.1.part), &s.fed, volts);
        let outside = s.most.filter(|_| alive)?;
        let outside = if outside > 0.0 { ground + outside } else { 0.0 };
        Some(s.fed.iter().filter(|n| !look.ends.contains(n)).map(|n| volts[*n]).fold(outside, f64::max).min(ground + s.cap))
    }

    /// Grounds, as far as they are not the reference.
    fn grounds(&self, look: &Look) -> Vec<(usize, f64, Cause)> {
        let adrift = self.adrift.iter().map(|n| (*n, self.cap(look.from), Cause::Adrift));
        adrift.chain([(GROUND, look.ground(), Cause::Nothing)]).filter(|(n, ..)| *n != look.from).collect()
    }

    /// The bounds where nobody looks at how much a diode can give.
    fn with_most(&self, look: &Look, most: &[f64]) -> Levels {
        self.solve(look, most, |volts| {
            let ways = self.ways[look.side as usize].iter().enumerate().filter(|(_, w)| self.conducts(w, look, volts));
            let mut floors = self.grounds(look);
            floors.extend(ways.map(|(i, w)| (w.to, look.carried(i, w, volts), Cause::Way(i))));
            // Where nothing goes on nothing hangs either: it has all that is at the other end.
            let hangs = self.resistors.iter().enumerate().filter(|_| !look.ends.is_empty()).filter(|(_, r)| self.there(r, look.state));
            for (i, r) in hangs {
                for (to, other) in [(r.ends[0], r.ends[1]), (r.ends[1], r.ends[0])] {
                    if look.ends.contains(&to) && !look.ends.contains(&other) {
                        floors.push((to, volts[other], Cause::Resistor(i)));
                    }
                }
            }
            floors.extend(
                self.sources.iter().enumerate().filter_map(|(i, s)| Some((s.at, self.given_by(s, look, volts)?, Cause::Source(i)))),
            );
            floors
        })
    }

    /// The lowest voltages that are not below any floor and that resistors agree with. Floors
    /// follow the voltages, and both only rise. No node has more than its `most`.
    fn solve(&self, look: &Look, most: &[f64], floors: impl Fn(&[f64]) -> Vec<(usize, f64, Cause)>) -> Levels {
        let n = self.names.len();
        let mut volts = vec![0.0; n];
        let mut causes = vec![Cause::Nothing; n];
        let mut joined: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        let loose = |r: &Resistor| r.ends.iter().any(|n| look.ends.contains(n));
        for (i, r) in self.resistors.iter().enumerate().filter(|(_, r)| self.there(r, look.state) && !loose(r)) {
            joined[r.ends[0]].push((r.ends[1], i));
            joined[r.ends[1]].push((r.ends[0], i));
        }
        let mut floor = volts.clone();
        let mut endless = vec![false; n];
        for round in 0.. {
            let mut rose = false;
            for (node, wanted, cause) in floors(&volts) {
                let v = wanted.min(most[node]);
                endless[node] |= wanted > self.cap(look.from) + SAME;
                if node != look.from && v > floor[node] + SAME {
                    // Two that lift each other by less and less get all that there is: no proof hangs on the rest of it.
                    let v = if round < LIFTS { v } else { most[node] };
                    floor[node] = v;
                    causes[node] = cause;
                    rose = true;
                }
            }
            if !rose {
                break;
            }
            self.divide(look.from, &floor, &joined, &mut volts);
            volts.iter_mut().zip(most).for_each(|(v, most)| *v = v.min(*most));
        }
        for node in (0..n).filter(|k| volts[*k] > floor[*k] + SAME) {
            let higher = joined[node].iter().max_by(|a, b| volts[a.0].total_cmp(&volts[b.0]));
            causes[node] = higher.map_or(Cause::Nothing, |(_, r)| Cause::Resistor(*r));
        }
        // Whoever has as much got it from there.
        let endless = volts.iter().map(|v| endless.contains(&true) && *v > self.cap(look.from) - SAME).collect();
        Levels { side: look.side, volts, causes, endless }
    }

    /// Lowers what gets its voltage through diodes only. Each was taken to give all that is before it, however
    /// little comes there; here the current through it loads that side as well. Around these nodes everything keeps the
    /// highest voltage that it can have, and in a net of resistors and diodes no voltage rises when another
    /// one falls, so what is found is still the highest. Says whether anything fell.
    ///
    /// The diodes lose nothing here. What they lose in truth lowers what lies behind them and lifts what lies before,
    /// each by no more than its drop: a source of so many volts in a net of resistors moves no node by more.
    fn share(&self, look: &Look, levels: &mut Levels) -> bool {
        let n = self.names.len();
        let volts = &levels.volts;
        let conducting = self.ways[look.side as usize].iter().enumerate().filter(|(_, w)| self.conducts(w, look, volts));
        let (diodes, others): (Vec<_>, Vec<_>) = conducting.partition(|(_, w)| w.diode.is_some());
        let diodes: Vec<&Way> = diodes.into_iter().map(|(_, w)| w).collect();
        let of_ways = others.iter().map(|(i, w)| (w.to, look.carried(*i, w, volts)));
        let of_sources = self.sources.iter().filter_map(|s| Some((s.at, self.given_by(s, look, volts)?)));
        let of_grounds = self.grounds(look).into_iter().map(|(n, v, _)| (n, v));
        // Who has its voltage from something firm keeps it. Something firm of less volts is like a diode before it.
        let mut given = vec![false; n];
        given[look.from] = true;
        given[GROUND] = true;
        let mut gives: Vec<(Give, Drop)> = diodes.iter().filter_map(|w| Some((Give { from: Ok(w.from), to: w.to }, w.diode?))).collect();
        for (to, most) in of_ways.chain(of_sources).chain(of_grounds).filter(|(_, most)| *most > SAME) {
            match most < volts[to] - WORTH {
                true => gives.push((Give { from: Err(most), to }, Drop::NONE)),
                false => given[to] = true,
            }
        }

        let mut joined: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for r in self.resistors.iter().filter(|r| self.there(r, look.state)) {
            joined[r.ends[0]].push((r.ends[1], 1.0 / r.ohms));
            joined[r.ends[1]].push((r.ends[0], 1.0 / r.ohms));
        }
        let mut near: Vec<Vec<usize>> = joined.iter().map(|j| j.iter().map(|(k, _)| *k).collect()).collect();
        for w in &diodes {
            near[w.from].push(w.to);
            near[w.to].push(w.from);
        }
        // What a diode loses into something firm lifts what is before it, and much less what hangs on that through resistors.
        // The second time these nodes stand at the highest voltage they can have, and lift nothing. Both answers hold.
        let mut place = vec![None; n];
        let mut before = Vec::new();
        let mut fell = Vec::new();
        for _ in 0..2 {
            before.drain(..).for_each(|k: usize| given[k] = true);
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
                place.fill(None);
                group.iter().enumerate().for_each(|(i, k)| place[*k] = Some(i));
                let inside = |g: &Give| place[g.to].is_some() || g.from.is_ok_and(|from| place[from].is_some());
                let of_group: Vec<&(Give, Drop)> = gives.iter().filter(|(g, _)| inside(g)).collect();
                if of_group.iter().all(|(g, _)| given[g.to]) {
                    continue;
                }
                let of_diodes: Vec<&Give> = of_group.iter().map(|(g, _)| g).collect();
                let Some(found) = shared(&group, &place, &joined, &of_diodes, volts) else { continue };
                // No diode carries more than comes to it through resistors, unless something firm stands on the way, and no more
                // than leaves the group.
                let firm_out = of_group.iter().any(|(g, _)| given[g.to]);
                let leaves = |a: &usize| joined[*a].iter().filter(|(b, _)| given[*b]).map(|(_, siemens)| volts[*a] * siemens).sum::<f64>();
                let out = if firm_out { DROP_AMPS } else { group.iter().map(leaves).sum() };
                let mut lifted = found.clone();
                let mut on = vec![false; of_group.len()];
                loop {
                    let mut more = false;
                    for (i, (g, drop)) in of_group.iter().enumerate() {
                        let Ok(from) = g.from else { continue };
                        let Some(at) = place[from] else { continue };
                        // One against something firm that has more carries nothing.
                        if on[i] || given[g.to] && lifted[at] < volts[g.to] - WORTH {
                            continue;
                        }
                        on[i] = true;
                        more = true;
                        let amps = arrives(from, i, &of_group, &joined, &given, volts).min(out).min(DROP_AMPS);
                        // Only what the current reaches without the diode.
                        for k in beside(at, g.to, &group, &place, &near) {
                            lifted[k] += drop.volts(amps);
                        }
                    }
                    if !more {
                        break;
                    }
                }
                let lost = of_group.iter().zip(&on).filter(|((g, _), on)| **on && given[g.to]);
                before.extend(lost.filter_map(|((g, _), _)| g.from.ok()));
                for (k, v) in group.iter().zip(lifted) {
                    if v < volts[*k] - WORTH {
                        fell.push((*k, v));
                    }
                }
            }
        }
        for (k, v) in &fell {
            levels.volts[*k] = levels.volts[*k].min(*v);
            levels.endless[*k] = false;
        }
        !fell.is_empty()
    }

    /// Voltages of the resistors between nodes that have a floor.
    fn divide(&self, fixed: usize, floor: &[f64], joined: &[Vec<(usize, usize)>], volts: &mut [f64]) {
        let mut seen = vec![false; volts.len()];
        for start in 0..volts.len() {
            if seen[start] || start == fixed {
                continue;
            }
            // The reference parts the network into small ones, and so does ground.
            let mut group = vec![start];
            seen[start] = true;
            let mut next = 0;
            while next < group.len() {
                for (other, _) in &joined[group[next]] {
                    if *other != fixed && !std::mem::replace(&mut seen[*other], true) {
                        group.push(*other);
                    }
                }
                next += 1;
            }
            // Whoever would fall below its floor is held there, and let go once the others lift it.
            let mut held: Vec<bool> = group.iter().map(|k| floor[*k] > 0.0 || *k == GROUND).collect();
            for _ in 0..=group.len() {
                let found = self.linear(&group, &held, floor, joined, volts);
                let mut changed = false;
                for (i, k) in group.iter().enumerate() {
                    volts[*k] = found[i].max(floor[*k]);
                }
                for (i, k) in group.iter().enumerate().filter(|(_, k)| **k != GROUND) {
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
        let mut start = None;
        for (at, cause) in self.back(levels, node) {
            match cause {
                Cause::Nothing => {}
                Cause::Way(w) => names.push(self.name(m, self.ways[0][w].part)),
                Cause::Resistor(r) => names.push(self.name(m, self.resistors[r].part)),
                Cause::Adrift => names.push(format!("{}, which no wire joins with that of the other board,", self.names[at])),
                Cause::Source(s) if self.sources[s].valve.is_some() && !self.sources[s].fed.is_empty() => {
                    let (unit, pin) = self.sources[s].pin;
                    names.push(self.name(m, (unit, pin.part)));
                }
                Cause::Source(s) => {
                    let (unit, pin) = self.sources[s].pin;
                    // The resistance of the output belongs to it.
                    names.pop_if(|last| *last == m.part_name(unit, pin.part));
                    names.push(contact(m, (unit, pin.part), pin.pin));
                    start = Some(s);
                }
            }
        }
        names.reverse();
        names.dedup();
        (names.join(" through "), start)
    }

    fn name(&self, m: &Machine, part: (UnitId, PartId)) -> String {
        m.part_name(part.0, part.1)
    }

    /// The nodes from one back to where its voltage comes from, each with why it has its own.
    fn back(&self, levels: &Levels, node: usize) -> Vec<(usize, Cause)> {
        let (mut at, mut seen, mut found) = (node, BTreeSet::new(), Vec::new());
        while seen.insert(at) {
            let cause = levels.causes[at];
            found.push((at, cause));
            at = match cause {
                // What a regulator gives comes from its input.
                Cause::Source(s) if self.sources[s].valve.is_some() && !self.sources[s].fed.is_empty() => self.sources[s].fed[0],
                Cause::Nothing | Cause::Source(_) | Cause::Adrift => break,
                Cause::Way(w) => self.ways[levels.side as usize][w].from,
                Cause::Resistor(r) => self.resistors[r].ends[usize::from(self.resistors[r].ends[0] == at)],
            };
        }
        found
    }

    /// What to do about a way that is still there.
    fn advice(&self, m: &Machine, s: &Settled, levels: &Levels, node: usize, start: Option<usize>) -> String {
        let state = State { open: &s.open, unfed: None };
        let abs = [&s.high, &s.low];
        // The valves on this way, and what keeps each of them open.
        for (_, cause) in self.back(levels, node) {
            let valve = match cause {
                Cause::Way(w) => self.ways[0][w].valves.first().copied(),
                Cause::Source(s) => self.sources[s].valve,
                _ => None,
            };
            if let Some(v) = valve {
                let v = &self.valves[v];
                let name = m.part_name(v.part.0, v.part.1);
                return match v.is_input() {
                    true => self.why_not(m, v, abs, &state),
                    false => format!("{name} may stay on: {}", self.why_open(m, v, abs, &state)),
                };
            }
        }
        match start {
            // Of several inputs that would each do, the one is explained that misses least.
            Some(s) if !self.sources[s].low.is_empty() => {
                let near =
                    |v: &usize| (!self.holds(self.valves[*v].gate, &[self.valves[*v].ground], &state), abs[0].volts[self.valves[*v].gate]);
                let nearest = self.sources[s].low.iter().min_by(|a, b| near(a).partial_cmp(&near(b)).unwrap_or(std::cmp::Ordering::Equal));
                self.why_not(m, &self.valves[*nearest.unwrap_or(&self.sources[s].low[0])], abs, &state)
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
    fn why_not(&self, m: &Machine, v: &Valve, abs: [&Levels; 2], state: &State) -> String {
        let chip = m.part_name(v.part.0, v.part.1);
        if v.kind != ValveKind::HighInput {
            return format!("an input of {chip} may be high: {}", self.why_open(m, v, abs, state));
        }
        match self.lifter(v) {
            // An input decides over one output here, so the way back ends.
            Some(s) => self.why_not(m, &self.valves[s.high[0]], abs, state),
            None => format!(
                "an input of {chip} may be low: on {} there has to be the output of an inverter with the same supply, and beside it only inputs",
                self.names[v.gate]
            ),
        }
    }

    fn why_open(&self, m: &Machine, v: &Valve, abs: [&Levels; 2], state: &State) -> String {
        let (gate, to, side) = match v.kind {
            ValveKind::Coil => return "nothing keeps the voltage from its coil".into(),
            ValveKind::LowInput | ValveKind::HighInput => ("input", v.ground, Side::Up),
            ValveKind::Above => ("gate", v.source, Side::Up),
            ValveKind::Below => ("gate", v.source, Side::Down),
        };
        let held = if side == Side::Up { vec![to, v.ground] } else { vec![to] };
        if !self.holds(v.gate, &held, state) {
            return format!("no resistor holds its {gate} at {} when nothing else does", self.names[to]);
        }
        let caps = if to == GROUND && side == Side::Up { self.lifts(state) } else { Vec::new() };
        let levels = self.bounds(side, to, state, Some(abs), &caps);
        let does = if side == Side::Up { "lift" } else { "pull down" };
        // The way ends at whatever does it.
        let who = self.back(&levels, v.gate).into_iter().rev().find_map(|(at, cause)| match cause {
            Cause::Nothing => None,
            Cause::Way(w) => Some(self.name(m, self.ways[0][w].part)),
            Cause::Resistor(r) => Some(self.name(m, self.resistors[r].part)),
            Cause::Adrift => Some(self.names[at].clone()),
            Cause::Source(s) => {
                let (unit, pin) = self.sources[s].pin;
                Some(contact(m, (unit, pin.part), pin.pin))
            }
        });
        format!("{} can {does} its {gate}, and the button does not prevent it", who.unwrap_or_else(|| "what holds it".into()))
    }
}

/// The places in the group that current reaches from a node without passing another one.
fn beside(from: usize, without: usize, group: &[usize], place: &[Option<usize>], near: &[Vec<usize>]) -> Vec<usize> {
    let mut found = vec![from];
    let mut seen = vec![false; group.len()];
    seen[from] = true;
    let mut next = 0;
    while next < found.len() {
        for other in near[group[found[next]]].iter().filter(|other| **other != without) {
            if let Some(i) = place[*other].filter(|i| !std::mem::replace(&mut seen[*i], true)) {
                found.push(i);
            }
        }
        next += 1;
    }
    found
}

/// The highest current that comes to a node through resistors and through other diodes than the one that is left out.
fn arrives(node: usize, without: usize, gives: &[&(Give, Drop)], joined: &[Vec<(usize, f64)>], given: &[bool], volts: &[f64]) -> f64 {
    let gives_to = |n: usize| gives.iter().enumerate().any(|(i, (g, _))| i != without && g.to == n);
    // No more than its own resistors let through from the highest voltages at their other ends.
    let own = joined[node].iter().map(|(other, siemens)| volts[*other] * siemens).sum::<f64>();
    let own = if gives_to(node) { f64::INFINITY } else { own };
    let mut seen = BTreeSet::from([node]);
    let mut queue = vec![node];
    let mut amps = 0.0;
    while let Some(n) = queue.pop() {
        for (other, siemens) in &joined[n] {
            match given[*other] {
                true => amps += volts[*other] * siemens,
                false => queue.extend(seen.insert(*other).then_some(*other)),
            }
        }
        for (_, (g, _)) in gives.iter().enumerate().filter(|(i, (g, _))| *i != without && g.to == n) {
            match g.from {
                Ok(from) if !given[from] => queue.extend(seen.insert(from).then_some(from)),
                _ => return own,
            }
        }
    }
    amps.min(own)
}

/// Voltages of a group of nodes between others that keep theirs. None if it is not found out which diodes conduct.
fn shared(group: &[usize], place: &[Option<usize>], joined: &[Vec<(usize, f64)>], diodes: &[&Give], volts: &[f64]) -> Option<Vec<f64>> {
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
            let Some(i) = place[a] else { continue };
            rows[i][i] += siemens;
            match b.and_then(|b| place[b].ok_or(volts[b])) {
                Ok(j) => rows[i][j] -= siemens,
                Err(volts) => rows[i][n] += siemens * volts,
            }
        }
        let found = eliminated(rows);
        let at = |k: usize| place[k].map_or(volts[k], |i| found[i]);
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
