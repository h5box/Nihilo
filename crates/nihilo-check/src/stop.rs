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

mod witness;

use crate::machine::{Wiring, contact};
use nihilo_ir::Unit;
use nihilo_ir::machine::{self, Cable, Machine, Stop, UnitId};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// So many capacitors a proof names one by one.
const FEW: usize = 3;

/// A transistor is off below this share of the threshold in its model, which is a typical one. The least that
/// a datasheet in the registry allows is 0.39 of it (0.5 V for 1.263 V, AO3401A), and heat takes some more, 5 mV per
/// degree at most. Our own choice.
const SURELY_OFF: f64 = 0.25;
/// And it is on above so many times that threshold. The most that a datasheet in the registry allows is 1.5 times the typical one, and
/// the cold adds less than half a volt. Our own choice.
const SURELY_ON: f64 = 2.0;
/// Solder joins pads that are no further apart, millimetres. An estimate for work by hand.
const SOLDER_MM: f64 = 1.0;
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
/// A full battery has no more than so many times what its net is named for: a lead one on its charger 14.4 V of 12 V.
const FULL: f64 = 1.2;
/// A pin that bears so many times what the supply of its chip does has no diode to it. Our own choice.
const FAR_ABOVE: f64 = 1.5;
/// A resistance of a chip, such as that of its output, lies between its value in the package and this share or
/// multiple of it. An estimate: datasheets often give a typical one only.
const SCATTERS: f64 = 2.0;
/// Up to these ohms a part in the line of a supply is a wire with a fuse, a bead or a shunt in it. Our own choice.
const IN_LINE_OHMS: f64 = 10.0;
/// Fuse, shunt, bead and diode in the line of a supply feed nothing for sure any more if so many times the current they are made for can be
/// drawn through them: they may burn. Our own choice.
const LINE_BURNS: f64 = 5.0;
/// Amperes that a chip draws from its supply at the most, where that line has some ohms. An estimate: with more, such ohms would be wrong there.
const CHIP_AMPS: f64 = 0.05;
/// So many times its amperes a supply outside gives at the most. Mean Well states 105 to 150 % for its desktop supplies GST60A and GST120A.
const SURGE: f64 = 1.5;
/// What a converter gives of the power that it takes, at the least. An estimate far below what datasheets show.
const CONVERTS: f64 = 0.5;
/// The least that a diode has in series. An estimate.
const DIODE_OHMS: f64 = 0.02;
/// A supply that loses more than this share of its volts is none any more. Our own choice; most chips bear a tenth.
const SAGS: f64 = 0.2;
/// And one behind diodes that take more than this share off it feeds no chip for sure: 5 V behind one of silicon do, behind two not. Our
/// own choice, for a gate made for 3.3 V that works from 1.65 V on.
const DROPS: f64 = 1.0 / 3.0;
/// At this current, in amperes, a diode in a supply is taken to lose its volts: more than any gate needs.
const FEEDS_AMPS: f64 = 0.01;
/// Volts of the junction at so many amperes, ohms of what is in series. An estimate for a clamp in a chip.
const CLAMP: Drop = Drop { slope: THERMAL, amps: 1e-14, ohms: 0.0, cold: COLD_DROP, tight: 0.0, guess: false };
/// The same where a part may have one and may have none.
const GUESS: Drop = Drop { guess: true, ..CLAMP };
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
/// The same for an input that opens it while it is high.
const OPEN_WHILE_HIGH: &str = "open-while-high";
/// Of a package: outputs of which the chip never has two high at once, and pins that end that if they are joined.
const KEEPS_APART: &str = "keeps-apart";
/// What stands between a driver and a gate, or between a pin and what sets it, at the most.
const GATE_OHMS: f64 = 1e3;
/// Of a package: contacts that are closed only while a coil has a voltage, and the volts below which it surely has let go.
const CONTACTS: &str = "contacts";
const RELEASES: &str = "releases";
/// Of a package: outputs that a pump in the chip lifts above another pin, the ends of the capacitors that it does it with, and
/// how far at the most.
const PUMPS: &str = "pumps";
const PUMPS_BY: &str = "pumps-by";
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
/// What a diode of a transistor leaves below ground while a coil draws through it. An estimate.
const BELOW_GROUND: f64 = 2.0;
/// Below this share of its breakdown voltage a diode only leaks. A choice of ours: a zener diode begins at far less than it is
/// sold for.
const KNEE: f64 = 0.1;
/// No diode loses as much forwards.
const COLD_BREAKS: f64 = 5.0;
/// So many supplies of a board that may go away are looked at one by one, there and gone: each doubles the work.
const RAILS: usize = 3;
/// A resistor of so few ohms to ground measures a current.
const SHUNT_OHMS: f64 = 0.1;
/// It is counted on that it never has more than so many times the power that it bears: fuse and board give way before. A choice
/// of ours, and J021 says so.
const BURNS: f64 = 100.0;
/// Whoever drives through less feeds something.
const FEW_OHMS: f64 = 10.0;
/// Up to so many nodes from which something lifts another one are looked at in all sets of them.
const SETS: usize = 7;
const SHARES: usize = 20;
/// With so many choices of diodes that may be there a group is looked at.
const GUESSES: usize = 200;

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
#[derive(Clone)]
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
    /// Not a pin that is made to measure, whatever may come out of it.
    pushes: bool,
    /// A linear regulator, which gives nothing while this is shut.
    valve: Option<usize>,
}

impl Way {
    /// A diode, forwards or where it breaks down. It takes a voltage away at most, and nothing opens or closes it.
    fn one_way(&self) -> bool {
        self.valves.is_empty() && (self.diode.is_some() || self.add < 0.0)
    }
}

/// The gate, and what is joined with it otherwise than by its source.
fn around(v: &Valve, joints: &[[usize; 2]]) -> BTreeSet<usize> {
    let mut round = BTreeSet::from([v.gate]);
    loop {
        let before = round.len();
        for [a, b] in joints.iter().filter(|ends| !ends.contains(&v.source)) {
            if round.contains(a) || round.contains(b) {
                round.extend([*a, *b]);
            }
        }
        if round.len() == before {
            return round;
        }
    }
}

/// Nodes that resistors join. The reference parts the network into small ones, and so does ground.
fn groups(fixed: usize, joined: &[Vec<(usize, usize)>]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; joined.len()];
    let mut groups = Vec::new();
    for start in 0..joined.len() {
        if seen[start] || start == fixed {
            continue;
        }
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
        // Those with few neighbours first: then taking them away joins few others.
        group.sort_by_key(|k| (joined[*k].len(), *k));
        groups.push(group);
    }
    groups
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
            pushes: true,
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

/// Two outputs of a chip that are never high together, unless the other two pins are joined.
#[derive(Clone)]
struct Apart {
    chip: (UnitId, PartId),
    pair: [usize; 2],
    unless: Option<[usize; 2]>,
}

/// What a voltage opens and closes.
#[derive(Clone)]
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
    /// Of a field-effect transistor.
    drain: Option<Drain>,
}

/// The gate of a field-effect transistor hangs between two capacitors that it has inside.
#[derive(Clone, Copy)]
struct Drain {
    at: usize,
    /// So much of what happens between drain and source stands between gate and source as long as nothing else carries charge there.
    share: f64,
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

/// Two nodes that something joins while these valves are open.
type Joint = ([usize; 2], Vec<usize>);

#[derive(Clone)]
struct Resistor {
    ends: [usize; 2],
    ohms: f64,
    part: (UnitId, PartId),
    /// Whether it is surely there, so that it can hold something.
    holds: bool,
    /// The output of a chip: there only while one of these is shut and the chip surely has its supply.
    low: Option<(Vec<usize>, usize)>,
    /// An end that it cannot lift, because all that is at the other one comes from there.
    spares: Option<usize>,
    /// What a diode lets through against its direction.
    leaks: bool,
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
    /// A resistor breaks, or a diode or a capacitor conducts both ways.
    Part(UnitId, PartId),
    /// Solder joins two pins beside each other.
    Solder(UnitId, PartId, [usize; 2]),
}

impl Fault {
    /// Whether the circuit has other nodes or parts with it.
    fn rebuilds(self) -> bool {
        !matches!(self, Fault::Valve(_) | Fault::Unfed(_))
    }
}

#[derive(Clone)]
struct Circuit {
    /// Whether the small ways count as well: what chips have inside, leaks, what moves, gates in the air.
    small: bool,
    /// Whether a supply of which nobody can tell counts as gone, and what made it one.
    strict: bool,
    doubts: BTreeSet<String>,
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
    /// The same for as long as they are looked at.
    wound: Vec<([usize; 2], PinRef, UnitId)>,
    /// Nodes that were counted with no more than so many volts.
    counted: Vec<(usize, f64)>,
    /// The diodes of the weak feeds.
    feeds: BTreeSet<(UnitId, PartId)>,
    /// What the stop cuts.
    asked: BTreeSet<usize>,
    /// Capacitors: their ends and their part.
    stores: Vec<([usize; 2], (UnitId, PartId))>,
    /// The ends of coils: a few ohms, and yet nothing holds the far end still.
    windings: Vec<[usize; 2]>,
    /// The most that shunts to ground may have at their other end.
    shunts: BTreeMap<usize, f64>,
    /// What is taken as given of supplies that may go away, case by case; all others may be anywhere.
    cases: Vec<Rails>,
    /// The ends of supplies.
    rails: Vec<[usize; 2]>,
    /// What somebody outside sets, who may do so again and again.
    set: BTreeMap<usize, String>,
    /// How much less than its supply a node may have that hangs on it by a few ohms.
    lost: BTreeMap<usize, f64>,
    /// Amperes with which a part burns.
    lines: BTreeMap<(UnitId, PartId), f64>,
    /// Where a supply outside gives how many amperes.
    gives: Vec<(usize, f64, (UnitId, PartId))>,
    /// Amperes that can come to a node at the most, where a line is in between.
    bears: BTreeMap<usize, f64>,
    /// Where the supplies are that are off, and the far ends of lines that are.
    off: BTreeSet<usize>,
    /// Lines through which more can be drawn than they bear.
    burns: Parts,
    /// All that has a voltage by itself.
    powers: BTreeSet<(UnitId, PartId)>,
    /// The nodes within supplies outside.
    within: BTreeSet<usize>,
    /// Volts that the chips on a node need at the least.
    needs: BTreeMap<usize, f64>,
    /// What has too little left behind a diode.
    weak: BTreeSet<usize>,
    /// Where chips get their supply.
    living: Vec<(usize, (UnitId, PartId))>,
    /// What linear regulators make: that stands still.
    linear: BTreeSet<usize>,
    /// What the nets at a node are named for.
    named: BTreeMap<usize, f64>,
    /// Pins of converters at which a coil hangs: up and down without end.
    switching: BTreeSet<usize>,
    /// Converters whose coil is known, and the volts that they make.
    converters: BTreeMap<(UnitId, PartId), f64>,
    /// Converters behind whose coil no net says its voltage.
    nameless: BTreeSet<String>,
    /// Volts of a net that no source names, from where it is fed.
    has: BTreeMap<usize, f64>,
    /// What something moves without end.
    moving: BTreeSet<usize>,
    /// Where a pin or a contact moves something.
    shakers: Vec<(usize, Vec<usize>)>,
    /// For the gates of transistors whose sources move, by gate and source: what joins them with a capacitor, and through which valves.
    slow: BTreeMap<(usize, usize), Vec<Joint>>,
    /// Supplies that somebody can join with ground by hand. They have too little then for the chips that live on them, and
    /// yet some.
    shorted: BTreeSet<usize>,
    /// What something holds from both sides, so that nothing that switches moves it. A diode does not: it says how low a node
    /// is, and not how high.
    firm: BTreeSet<usize>,
    /// Nodes between which the capacitors belong to the pump of a chip whose package says what it makes.
    pumps: Vec<(BTreeSet<usize>, usize)>,
    /// Pins that such a pump lets go up and down.
    flying: Vec<BTreeSet<usize>>,
    /// The ends of contacts that somebody opens and closes, but for that of the button, with what feeds the chip that does it.
    contacts: Vec<([usize; 2], Vec<usize>)>,
    /// Volts that diodes take off a supply before it gets here.
    dropped: BTreeMap<usize, f64>,
    /// Between these a program lets through what it likes, and the bounds of ordinary parts leave it out.
    unknown: BTreeSet<[usize; 2]>,
    /// The ends of the contacts that the pressed button opens.
    let_go: BTreeSet<usize>,
    /// Pins of chips that only pull down, with what feeds the chip.
    drains: Vec<(usize, Vec<usize>)>,
    /// Chips that no program runs in, and that may pass on a supply or switch one.
    feeders: Vec<Feeder>,
    /// Pins that one chip never has high together, and two pins that end that where they are joined.
    apart: Vec<Apart>,
    /// How many pins that are no inputs are at each node.
    drivers: BTreeMap<usize, usize>,
    /// Of the board whose parts are looked at.
    ground: usize,
    /// What the proof takes for granted of supplies.
    assumed: BTreeSet<String>,
}

/// A chip that does the same as long as its supply and its inputs are the same: a regulator, the driver of a transistor
/// in a supply. Whether it has reasons of its own to switch off, such as heat, is a matter of faults.
#[derive(Clone)]
struct Feeder {
    part: (UnitId, PartId),
    fed: Vec<usize>,
    /// Where nothing but supplies, ground and resistors may be.
    inputs: Vec<usize>,
    /// From what on each of them is high.
    highs: Vec<Option<Threshold>>,
    /// Those that switch a regulator in it off while they are low.
    enables: Vec<usize>,
    /// Amperes that it gives at the most, as far as its package says.
    limit: f64,
    /// What it holds high while all these inputs are high, or, if it inverts, low.
    says: Vec<(usize, Vec<usize>, bool)>,
    /// Other pins that could be told something: nothing from another part may drive them.
    others: Vec<usize>,
    /// What it feeds.
    feeds: Vec<usize>,
    /// Outputs, which may hold a transistor.
    outputs: Vec<usize>,
}

/// Whether something is so whatever happens. A supply counts as there only if that can be told; where it cannot, the stop is looked at without
/// it as well, and what comes of that is a doubt.
enum Trust {
    Yes,
    /// If this is so, it is not.
    Doubt(String),
    No,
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
    /// Those that are open in each case.
    never: Vec<bool>,
    /// N channels that stay open while their gates stay where they are.
    calm: Vec<bool>,
}

type Parts = BTreeSet<(UnitId, PartId)>;

/// What a part in the line of a supply takes off it.
struct Loss {
    volts: f64,
    /// Amperes that can be behind it at the most.
    bears: f64,
    /// Itself, if firmware can burn it.
    burns: Option<(UnitId, PartId)>,
}

/// Whether a net stays where the stop has to bring it.
fn too_far(cut: &nihilo_ir::machine::Cut, at: usize, high: &Levels, low: &Levels) -> Option<Side> {
    match () {
        _ if high.volts[at] > cut.range.max + SAME => Some(Side::Up),
        _ if low.volts[at] > SAME - cut.range.min => Some(Side::Down),
        _ => None,
    }
}

/// The machine with this stop alone, and of that only what a proof reads: whoever changes a scenario, a joint or the place of a
/// part asks for the same proof.
pub fn read_by_a_proof(m: &Machine, stop: &Stop) -> Machine {
    let part = |p: &Part| Part { hints: Vec::new(), origin: None, ..p.clone() };
    let design = |d: &Design| Design {
        defs: d.defs.clone(),
        parts: d.parts.iter().map(part).collect(),
        nets: d.nets.clone(),
        ground: d.ground,
        ..Design::default()
    };
    let unit =
        |u: &machine::Unit| machine::Unit { defines: BTreeMap::new(), mount: None, mass_kg: None, held: None, origin: None, ..u.clone() };
    Machine {
        name: String::new(),
        version: String::new(),
        brief: String::new(),
        says: Vec::new(),
        designs: m.designs.iter().map(design).collect(),
        places: m.places.clone(),
        units: m.units.iter().map(unit).collect(),
        links: Vec::new(),
        body: None,
        loose: None,
        ground: None,
        scene: None,
        joints: Vec::new(),
        rods: Vec::new(),
        cables: m.cables.iter().map(|c| Cable { over: Vec::new(), origin: None, ..c.clone() }).collect(),
        stops: vec![Stop { origin: None, ..stop.clone() }],
        buses: Vec::new(),
        fed: Vec::new(),
        drops: Vec::new(),
        commands: None,
        scenarios: Vec::new(),
        limits: Default::default(),
    }
}

/// The machine with every part as its units set it.
fn as_it_is_set(m: &Machine) -> Machine {
    let mut m = m.clone();
    for unit in 0..m.units.len() {
        let set = std::mem::take(&mut m.units[unit].set);
        if set.is_empty() {
            continue;
        }
        let mut d = m.design(unit).clone();
        for s in set {
            let p = &mut d.parts[s.part];
            for e in &mut p.elements {
                let bound: Vec<String> = e.bind.iter().filter(|(_, by)| **by == s.stimulus).map(|(param, _)| param.clone()).collect();
                e.params.extend(bound.into_iter().map(|param| (param, s.value)));
            }
            // A supply whose program does it.
            if let Some(x) = d.defs[p.def].stimuli.iter().find(|x| x.name == s.stimulus && x.default.unit == Unit::Volt) {
                p.params.insert(s.stimulus.clone(), Quantity { value: s.value, ..x.default });
            }
        }
        m.units[unit].design = m.designs.len();
        m.designs.push(d);
    }
    m
}

/// Whether each stop does what it says: J020, J021, J022 or J024.
pub fn proof(m: &Machine) -> Diags {
    let mut out = Diags::default();
    let m = &as_it_is_set(m);
    stops(m, &mut out);
    out
}

fn stops(m: &Machine, out: &mut Diags) {
    for s in &m.stops {
        let mut proved = true;
        // Voltages count against the ground of the board that has the net.
        let judged = |unit: UnitId, small: bool, strict: bool, off: &Parts| {
            let c = Circuit::new(m, s, None, unit, small, strict, off);
            let settled = c.settle(None);
            let all = |c: &Circuit, settled: &Settled| {
                let mut of_unit = s.cuts.iter().filter(|x| x.unit == unit);
                of_unit.all(|x| too_far(x, c.nets[&(x.unit, x.net)], &settled.high, &settled.low).is_none())
            };
            if !all(&c, &settled) {
                let mut cases = Circuit::new(m, s, None, unit, small, strict, off);
                if cases.split_board(unit, &settled) {
                    let settled = cases.settle(None);
                    if all(&cases, &settled) {
                        return (cases, settled);
                    }
                }
            }
            (c, settled)
        };
        let units: BTreeSet<UnitId> = s.cuts.iter().map(|c| c.unit).collect();
        let mut sound: BTreeMap<UnitId, (Circuit, Settled)> = units.iter().map(|u| (*u, judged(*u, true, false, &Parts::new()))).collect();
        // A supply that firmware can pull down is there or it is not.
        let weak: Vec<_> = sound.values().flat_map(|(c, _)| c.overloaded()).collect::<Parts>().into_iter().collect();
        let all = 1usize << weak.len().min(RAILS);
        let of = |set: usize| weak.iter().enumerate().filter(|(i, _)| set >> i & 1 == 1).map(|(_, p)| *p).collect::<Parts>();
        let offs: Vec<Parts> = match weak.len() > RAILS {
            true => weak.iter().map(|p| Parts::from([*p])).chain([weak.iter().copied().collect()]).collect(),
            false => (1..all).map(of).collect(),
        };
        let mut told_of: BTreeSet<usize> = BTreeSet::new();
        for off in std::iter::once(Parts::new()).chain(offs) {
            let without: BTreeMap<UnitId, (Circuit, Settled)> = match off.is_empty() {
                true => BTreeMap::new(),
                false => units.iter().map(|u| (*u, judged(*u, true, false, &off))).collect(),
            };
            let circuits = if off.is_empty() { &sound } else { &without };
            let mut ordinary: BTreeMap<UnitId, (Circuit, Settled)> = BTreeMap::new();
            for (number, cut) in s.cuts.iter().enumerate().filter(|(i, _)| !told_of.contains(i)).collect::<Vec<_>>() {
                let (every, settled) = &circuits[&cut.unit];
                let node = |c: &Circuit| c.nets[&(cut.unit, cut.net)];
                let any = too_far(cut, node(every), &settled.high, &settled.low);
                let strong = any.map(|_| &*ordinary.entry(cut.unit).or_insert_with(|| judged(cut.unit, false, false, &off)));
                let strong = strong.and_then(|of| too_far(cut, node(&of.0), &of.1.high, &of.1.low).map(|side| (of, side)));
                // The bounds count every way as firm. In a small circuit it can be seen whether so much gets there.
                let seen = strong.and_then(|(of, side)| of.0.reached_by(m, node(&of.0), side));
                let stays = seen.filter(|volts| (cut.range.min - SAME..=cut.range.max + SAME).contains(volts));
                // An error only where ordinary parts lead to the net.
                let ((c, settled), any, small) = match strong {
                    Some((of, side)) => (of, Some(side), stays.is_some()),
                    None => (&circuits[&cut.unit], any, true),
                };
                let at = c.nets[&(cut.unit, cut.net)];
                let net = m.net_name(cut.unit, cut.net);
                if cut.range.min > SAME {
                    let text = format!("nothing says that {net} still has {} after {}", format_si(cut.range.min, Unit::Volt), s.name);
                    out.push(
                        told(m, s, Diag::error("J020", text))
                            .help("a stop takes power away: `cuts` takes ranges that begin at 0V or below"),
                    );
                    proved = false;
                    told_of.insert(number);
                } else if let Some(side) = any {
                    proved = false;
                    told_of.insert(number);
                    let levels = if side == Side::Up { &settled.high } else { &settled.low };
                    let (way, start) = c.trace(m, levels, at);
                    let volts = if side == Side::Up { levels.volts[at] } else { -levels.volts[at] };
                    let text = match levels.without_end(at) {
                        true => format!("nothing limits how high {net} is after {}, from {way}", s.name),
                        false => format!("{net} can still have {} after {}, from {way}", format_si(volts, Unit::Volt), s.name),
                    };
                    let names: Vec<String> = off.iter().map(|(u, p)| m.part_name(*u, *p)).collect();
                    let when = match names.is_empty() {
                        true => String::new(),
                        false => {
                            format!(
                                "this is so once {} gives nothing any more, for firmware can ask for more than it bears: ",
                                names.join(" and ")
                            )
                        }
                    };
                    let mut advice = when + &c.advice(m, settled, levels, at, start);
                    if small && !c.nameless.is_empty() {
                        let names: Vec<&str> = c.nameless.iter().map(String::as_str).collect();
                        let names = names.join(" and ");
                        advice += &format!(
                            "; no net behind the coil of {names} says what it has, so any voltage counts there: `net NAME 5V` between the coil and what follows tells it"
                        );
                    }
                    out.push(match small {
                        false => {
                            let (every, settled) = &circuits[&cut.unit];
                            let levels = if side == Side::Up { &settled.high } else { &settled.low };
                            let worst = levels.volts[node(every)];
                            let more = match () {
                                _ if levels.without_end(node(every)) => {
                                    "; with what is inside of chips, leaks or moves there is no limit".into()
                                }
                                _ if worst > volts.abs() * RAIL => {
                                    let worst = if side == Side::Up { worst } else { -worst };
                                    format!("; with what is inside of chips, leaks or moves it can have {}", format_si(worst, Unit::Volt))
                                }
                                _ => String::new(),
                            };
                            told(m, s, Diag::error("J020", text)).about(net).help(advice + &more)
                        }
                        true => {
                            let text = format!("nobody can tell whether {} cuts {net}: {text}", s.name);
                            let help = match stays {
                                Some(volts) => format!(
                                    "with every contact, pin and supply on or off it comes no further than {}, but nobody has looked at \
                                 what is between; nothing is stopped. Look at it with whoever knows safety",
                                    format_si(volts, Unit::Volt)
                                ),
                                None => {
                                    "only through what is inside of chips, what leaks or what somebody moves; so it may well cut it, and \
                                    nothing is stopped. Look at it with whoever knows safety"
                                        .into()
                                }
                            };
                            told(m, s, Diag::warning("J024", text)).about(net).help(format!("{advice}; {help}"))
                        }
                    });
                }
            }
        }
        // A supply of which nobody can tell whether it is there: without it, too, the stop has to cut.
        if proved && sound.values().any(|(c, _)| !c.doubts.is_empty()) {
            let without: BTreeMap<UnitId, _> = units.iter().map(|u| (*u, judged(*u, true, true, &Parts::new()))).collect();
            for cut in &s.cuts {
                let (c, settled) = &without[&cut.unit];
                let at = c.nets[&(cut.unit, cut.net)];
                let Some(side) = too_far(cut, at, &settled.high, &settled.low) else { continue };
                proved = false;
                let levels = if side == Side::Up { &settled.high } else { &settled.low };
                let (way, _) = c.trace(m, levels, at);
                let net = m.net_name(cut.unit, cut.net);
                let doubts: Vec<&str> = c.doubts.iter().map(String::as_str).collect();
                let text = format!("nobody can tell whether {} cuts {net}: it may stay alive after it, from {way}", s.name);
                let help = format!(
                    "a chip that should hold it has no supply if {}, and nobody here can tell; so the stop may well cut it, and nothing is stopped. \
                     Look at it with whoever knows safety",
                    doubts.join(", or if ")
                );
                out.push(told(m, s, Diag::warning("J024", text)).about(net).help(help));
            }
        }
        let names = weak
            .iter()
            .map(|(u, p)| format!("{} gives its volts or nothing, for firmware can ask for more than it bears", m.part_name(*u, *p)));
        sound.values_mut().for_each(|(c, _)| c.assumed.extend(names.clone()));
        let circuits = sound;
        // Who finds no voltage before the press either has proved nothing by finding none after it.
        if proved && !dead_before(m, s, out) {
            out.push(rests_on(m, s, &circuits));
        }
    }
}

/// Plugs without a cable, and with contacts that nothing of the world outside feeds either, with the nets at their contacts.
fn empty_sockets(m: &Machine) -> Vec<((UnitId, PartId), Vec<NetId>)> {
    let mut empty = Vec::new();
    for unit in 0..m.units.len() {
        let d = m.design(unit);
        let outside = |net: &NetId| {
            d.pins_on(*net).any(|(r, _)| d.def(r.part).class == PartClass::Harness && !m.units[unit].replaced.contains(&r.part))
        };
        for (part, p) in d.parts.iter().enumerate().filter(|(i, _)| d.def(*i).class == PartClass::Connector) {
            let cabled = m.cables.iter().any(|c| [&c.from, &c.to].iter().any(|e| e.has(unit, part)));
            let live: Vec<NetId> = p.pins.iter().flatten().copied().filter(|n| d.nets[*n].kind != NetKind::Ground).collect();
            if !live.is_empty() && !cabled && !live.iter().all(outside) {
                empty.push(((unit, part), live));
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
        let c = Circuit::new(m, s, Some(Fault::Button), cut.unit, true, false, &Parts::new());
        let settled = c.settle(None);
        if too_far(cut, c.nets[&(cut.unit, cut.net)], &settled.high, &settled.low).is_none() {
            let net = m.net_name(cut.unit, cut.net);
            let text = format!("{net} has no more before {} than after it", s.name);
            dead = true;
            let volts = m.design(cut.unit).nets[cut.net].volts.filter(|v| *v > cut.range.max || *v < cut.range.min);
            let unseen = volts.map_or(String::new(), |v| {
                format!(
                    "; it is drawn with {}, so either its supply is missing or nobody sees here how it gets there, and that no way was found after the press says nothing",
                    format_si(v, Unit::Volt)
                )
            });
            out.push(told(m, s, Diag::warning("J022", text)).about(net).help(format!(
                "whatever firmware does, it stays within what `cuts` allows, so the stop takes nothing from it: is another net meant?{unseen}"
            )));
        }
    }
    dead
}

/// Pairs of pins with their pads beside each other of which the button tells one something, each pair of nets once.
fn bridges(m: &Machine, circuits: &BTreeMap<UnitId, (Circuit, Settled)>) -> Vec<Fault> {
    let told: BTreeMap<UnitId, BTreeSet<usize>> = circuits.iter().map(|(unit, (c, _))| (*unit, c.told_by_the_button())).collect();
    let mut first: BTreeMap<Vec<[usize; 2]>, Fault> = BTreeMap::new();
    for unit in 0..m.units.len() {
        let d = m.design(unit);
        for part in
            (0..d.parts.len()).filter(|p| !m.units[unit].replaced.contains(p) && !d.def(*p).is_virtual() && d.def(*p).pins.len() > 2)
        {
            let (pins, pads) = (&d.def(part).pins, d.def(part).footprints.get(d.parts[part].footprint).map_or(&[][..], |f| &f.pads));
            let of = |pin: usize| pads.iter().filter(move |p| pins[pin].pads.contains(&p.num));
            for (a, b) in (0..pins.len()).flat_map(|a| (a + 1..pins.len()).map(move |b| (a, b))) {
                let (Some(x), Some(y)) = (d.parts[part].pins[a], d.parts[part].pins[b]) else { continue };
                let ends = |c: &Circuit| {
                    let [x, y] = [x, y].map(|n| c.nets[&(unit, n)]);
                    [x.min(y), x.max(y)]
                };
                let tells = circuits.iter().any(|(home, (c, _))| {
                    let ends = ends(c);
                    ends[0] != ends[1] && ends.iter().any(|k| told[home].contains(k))
                });
                if tells && of(a).any(|p| of(b).any(|q| gap_mm(p, q) <= SOLDER_MM)) {
                    first.entry(circuits.values().map(|(c, _)| ends(c)).collect()).or_insert(Fault::Solder(unit, part, [a, b]));
                }
            }
        }
    }
    first.into_values().collect()
}

/// Between two pads, as if they were rectangles.
fn gap_mm(a: &Pad, b: &Pad) -> f64 {
    let along = |from: f64, to: f64, wide: f64| ((from - to).abs() - wide / 2.0).max(0.0);
    let (x, y) = (along(a.x, b.x, a.w + b.w), along(a.y, b.y, a.h + b.h));
    (x * x + y * y).sqrt()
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
    all.extend(bridges(m, circuits));
    let mut faults: Vec<(Fault, UnitId)> = all.iter().flat_map(|f| circuits.keys().map(|unit| (*f, *unit))).collect();
    for (unit, (c, settled)) in circuits {
        for v in (0..c.valves.len()).filter(|v| c.matters(*v, settled)) {
            faults.push((Fault::Valve(v), *unit));
            if matches!(c.valves[v].kind, ValveKind::LowInput | ValveKind::HighInput) {
                faults.push((Fault::Unfed(v), *unit));
            }
        }
    }
    faults
}

fn is_capacitor(m: &Machine, unit: UnitId, part: PartId) -> bool {
    let elements = &m.design(unit).parts[part].elements;
    !elements.is_empty() && elements.iter().all(|e| e.kind == ElementKind::Capacitor)
}

/// Elements of a source of the world outside that hang together by nodes inside of it and come out at nothing but outputs of
/// power and ground. Its program opens and closes what it likes in there. Seen from outside it is a supply that is there or not.
struct Sealed {
    elements: BTreeSet<usize>,
    outputs: BTreeSet<usize>,
    ground: Option<usize>,
}

fn sealed(def: &PartDef, elements: &[Element]) -> Vec<Sealed> {
    let inside = |i: usize| elements[i].nodes.iter().filter_map(|n| if let Node::Internal(x) = n { Some(x.as_str()) } else { None });
    let mut left: BTreeSet<usize> = (0..elements.len()).collect();
    let mut groups = Vec::new();
    while let Some(first) = left.pop_first() {
        let mut group = BTreeSet::from([first]);
        let mut nodes: BTreeSet<&str> = inside(first).collect();
        while let Some(next) = left.iter().copied().find(|i| inside(*i).any(|x| nodes.contains(x))) {
            left.remove(&next);
            group.insert(next);
            nodes.extend(inside(next));
        }
        let pins: BTreeSet<usize> =
            group.iter().flat_map(|i| &elements[*i].nodes).filter_map(|n| if let Node::Pin(i) = n { Some(*i) } else { None }).collect();
        let outputs: BTreeSet<usize> = pins.iter().copied().filter(|i| def.pins[*i].kind == PinKind::PowerOut).collect();
        let ground = pins.iter().copied().find(|i| def.pins[*i].kind == PinKind::Ground);
        let source = group.iter().any(|i| matches!(elements[*i].kind, ElementKind::Supply | ElementKind::Battery));
        let hidden = !nodes.is_empty() && pins.iter().all(|i| matches!(def.pins[*i].kind, PinKind::PowerOut | PinKind::Ground));
        if source && hidden && !outputs.is_empty() {
            groups.push(Sealed { elements: group, outputs, ground });
        }
    }
    groups
}

/// Whether a part can fail in a way that is looked at: a resistor breaks, a diode or a capacitor shorts.
fn breaks_or_shorts(m: &Machine, unit: UnitId, part: PartId) -> bool {
    let d = m.design(unit);
    let elements = &d.parts[part].elements;
    d.def(part).class == PartClass::Resistor || elements.iter().any(|e| e.kind == ElementKind::Diode) || is_capacitor(m, unit, part)
}

/// Asks the same of all, as many at a time as there are processors. The answers come in the order of the questions.
fn crowd<J: Sync, T: Send>(jobs: &[J], f: impl Fn(&J) -> T + Sync) -> Vec<T> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get).min(jobs.len());
    let next = AtomicUsize::new(0);
    let (jobs, next, f) = (&jobs, &next, &f);
    let work = move || {
        let mine = || Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < jobs.len());
        std::iter::from_fn(mine).map(|i| (i, f(&jobs[i]))).collect::<Vec<(usize, T)>>()
    };
    let mut said = Vec::with_capacity(jobs.len());
    thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        for one in all {
            match one.join() {
                Ok(some) => said.extend(some),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    said.sort_by_key(|(i, _)| *i);
    said.into_iter().map(|(_, answer)| answer).collect()
}

/// The proof says on what it rests: everything that by failing alone keeps something alive.
fn rests_on(m: &Machine, s: &Stop, circuits: &BTreeMap<UnitId, (Circuit, Settled)>) -> Diag {
    let far = |c: &Circuit, unit: UnitId, f: Option<Fault>, only: Option<&Asked>| {
        let cuts: Vec<_> = s.cuts.iter().filter(|x| x.unit == unit).map(|x| (x, c.nets[&(x.unit, x.net)])).collect();
        let far = |high: &Levels, low: &Levels| cuts.iter().any(|(x, at)| too_far(x, *at, high, low).is_some());
        let settled = c.settle_until(f, only, &|[high, low]| !far(high, low));
        (far(&settled.high, &settled.low), settled)
    };
    // Most valves have nothing to do with a cut. Those that do are found once, and a fault that they stand needs no others.
    let units: Vec<UnitId> = circuits.keys().copied().collect();
    let needed = crowd(&units, |unit| {
        let (c, before) = &circuits[unit];
        // What did not shut without a fault hardly does with one.
        let valves: Vec<bool> = before.never.iter().map(|open| !open).collect();
        let pumps: BTreeSet<_> = c.ways[0].iter().filter(|w| w.add > 0.0).map(|w| w.part).collect();
        let parts: BTreeSet<(UnitId, PartId)> = c.valves.iter().map(|v| v.part).collect();
        let boards: BTreeSet<UnitId> = parts.iter().map(|p| p.0).collect();
        let few = |do_it: &dyn Fn(&Asked) -> bool| {
            let mut few = Asked { valves: valves.clone(), calm: before.calm.clone(), pumps: pumps.clone() };
            let mut without = |gone: &dyn Fn(&Valve) -> bool| {
                let mut less = few.calm.iter().zip(&c.valves).map(|(asked, v)| *asked && !gone(v)).collect();
                if less != few.calm {
                    std::mem::swap(&mut few.calm, &mut less);
                    if !do_it(&few) {
                        few.calm = less;
                    }
                }
            };
            without(&|_| true);
            boards.iter().for_each(|b| without(&|v| v.part.0 == *b));
            parts.iter().for_each(|p| without(&|v| v.part == *p));
            for k in &pumps {
                few.pumps.remove(k);
                if !do_it(&few) {
                    few.pumps.insert(*k);
                }
            }
            let mut without = |gone: &dyn Fn(&Valve) -> bool| {
                let mut less = few.valves.iter().zip(&c.valves).map(|(asked, v)| *asked && !gone(v)).collect();
                if less != few.valves {
                    std::mem::swap(&mut few.valves, &mut less);
                    if !do_it(&few) {
                        few.valves = less;
                    }
                }
            };
            boards.iter().for_each(|b| without(&|v| v.part.0 == *b));
            parts.iter().for_each(|p| without(&|v| v.part == *p));
            few
        };
        // Those that keep the net where it has to be, and those that make supplies go away for good.
        let rails = c.doubtful(*unit);
        let gone = |only: &Asked| {
            let settled = c.settle_with(None, &Rails::default(), Some(only), &|_| false);
            !rails.iter().any(|k| c.is_moved(*k, &settled))
        };
        let still = (!c.cases.is_empty()).then(|| few(&gone));
        (
            few(&|only| !far(c, *unit, None, Some(only)).0),
            still,
            Asked { valves: valves.clone(), calm: before.calm.clone(), pumps: pumps.clone() },
        )
    });
    let needed: BTreeMap<UnitId, (Asked, Option<Asked>, Asked)> = units.iter().copied().zip(needed).collect();
    let looked_at = |f: Fault, unit: UnitId| {
        let (sound, _) = &circuits[&unit];
        let (few, still, all) = &needed[&unit];
        let is_far = |c: &Circuit, same: bool| match same {
            false => far(c, unit, Some(f), None).0,
            true => far(c, unit, Some(f), Some(few)).0 && far(c, unit, Some(f), Some(all)).0,
        };
        if !f.rebuilds() {
            return is_far(sound, true);
        }
        let mut broken = Circuit::new(m, s, Some(f), unit, true, false, &Parts::new());
        let of = |v: &Valve| v.part;
        let same = sound.valves.iter().map(of).eq(broken.valves.iter().map(of));
        if still.is_none() {
            return is_far(&broken, same);
        }
        let first = broken.settle_with(Some(f), &Rails::default(), still.as_ref().filter(|_| same), &|_| false);
        if !broken.split_board(unit, &first) && same {
            let second = broken.settle_with(Some(f), &Rails::default(), Some(all), &|_| false);
            broken.split_board(unit, &second);
        }
        is_far(&broken, same)
    };
    let mut faults = faults(m, circuits);
    // A board has many capacitors side by side: what one of them does when it shorts, they all do.
    let mut twins: BTreeMap<Fault, Fault> = BTreeMap::new();
    let mut first: BTreeMap<Vec<[usize; 2]>, Fault> = BTreeMap::new();
    faults.retain(|(f, _)| {
        let Fault::Part(unit, part) = *f else { return true };
        let [Some(a), Some(b)] = m.design(unit).parts[part].pins[..] else { return true };
        if !is_capacitor(m, unit, part) {
            return true;
        }
        let ends = |(c, _): &(Circuit, Settled)| {
            let [a, b] = [a, b].map(|n| c.nets[&(unit, n)]);
            [a.min(b), a.max(b)]
        };
        let twin = *first.entry(circuits.values().map(ends).collect()).or_insert(*f);
        twins.insert(*f, twin);
        twin == *f
    });
    let bad: BTreeSet<(Fault, UnitId)> =
        faults.iter().zip(crowd(&faults, |(f, unit)| looked_at(*f, *unit))).filter(|(_, bad)| *bad).map(|(f, _)| *f).collect();
    let fails = |f: Fault, unit: UnitId| bad.contains(&(*twins.get(&f).unwrap_or(&f), unit));
    let anywhere = |f: Fault| circuits.keys().any(|unit| fails(f, *unit));
    let mut rests = Vec::new();
    if anywhere(Fault::Button) {
        rests.push(format!("the contacts of {}", m.part_name(s.unit, s.part)));
    }
    let mut parts = BTreeMap::new();
    for (unit, (c, settled)) in circuits {
        for v in (0..c.valves.len()).filter(|v| c.matters(*v, settled)) {
            let valve = &c.valves[v];
            let supply = fails(Fault::Unfed(v), *unit);
            if supply || fails(Fault::Valve(v), *unit) {
                *parts.entry(m.part_name(valve.part.0, valve.part.1)).or_insert(false) |= supply;
            }
        }
    }
    rests.extend(parts.into_iter().map(|(name, supply)| if supply { format!("{name} and its supply") } else { name }));
    let mut capacitors = Vec::new();
    for unit in 0..m.units.len() {
        let d = m.design(unit);
        for part in (0..d.parts.len()).filter(|p| !m.units[unit].replaced.contains(p)) {
            if anywhere(Fault::Part(unit, part)) {
                let list = if is_capacitor(m, unit, part) { &mut capacitors } else { &mut rests };
                list.push(m.part_name(unit, part));
            }
        }
    }
    if capacitors.len() <= FEW {
        rests.append(&mut capacitors);
    } else {
        let (named, more) = (capacitors[..FEW].join(", "), capacitors.len() - FEW);
        rests.push(format!("{} capacitors, each of which ends it by a short: {named} and {more} more", capacitors.len()));
    }
    for (i, cable) in m.cables.iter().enumerate() {
        let at = |w: usize| contact(m, (cable.from.unit, cable.wires[w].from.part), cable.wires[w].from.pin);
        let broken: Vec<usize> = (0..cable.wires.len()).filter(|w| anywhere(Fault::Wire(i, *w))).collect();
        rests.extend(broken.iter().map(|w| format!("the wire of {} at {}", cable.name, at(*w))));
        if broken.is_empty() && anywhere(Fault::Cable(i)) {
            let plugged = [&cable.from, &cable.to].iter().any(|e| e.parts.iter().any(|p| !m.design(e.unit).def(*p).takes_wires()));
            rests.push(format!("{} of {}", if plugged { "the plugs" } else { "the solder at an end" }, cable.name));
        }
        for a in 0..cable.wires.len() {
            for b in (a + 1..cable.wires.len()).filter(|b| anywhere(Fault::Touch(i, a, *b))) {
                rests.push(format!("the insulation of {} between {} and {}", cable.name, at(a), at(b)));
            }
        }
    }
    let solder: Vec<String> = faults
        .iter()
        .filter_map(|(f, unit)| match f {
            Fault::Solder(at, part, pins) if bad.contains(&(*f, *unit)) => {
                let name = |pin: usize| &m.design(*at).def(*part).pins[pin].name;
                Some(format!("{} and {} of {}", name(pins[0]), name(pins[1]), m.part_name(*at, *part)))
            }
            _ => None,
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let cuts: Vec<String> = s.cuts.iter().map(|x| m.net_name(x.unit, x.net)).collect();
    let (cuts, button) = (cuts.join(", "), m.part_name(s.unit, s.part));
    let text = format!(
        "no way found that keeps {cuts} alive after {} while {button} is pressed, in the circuit as it is drawn, whatever its pins do, with nothing broken and no two wires touching",
        s.name
    );
    let mut help = match rests.is_empty() {
        true => "no single part has to work for that: neither a contact, a transistor nor a wire".to_string(),
        false => format!("this rests on {}; if one of them fails, the stop does", rests.join(", ")),
    };
    if !solder.is_empty() {
        help += &format!("; solder between two pins that lie beside each other ends it as well: {}", solder.join(", "));
    }
    let grounds: Vec<String> = circuits.values().filter_map(|(c, settled)| c.far_grounds(m, settled)).collect();
    let near: Vec<(&Circuit, BTreeSet<usize>)> = circuits
        .iter()
        .map(|(unit, (c, _))| (c, c.around_cuts(s.cuts.iter().filter(|x| x.unit == *unit).map(|x| c.nets[&(x.unit, x.net)]))))
        .collect();
    let matters = |unit: UnitId, nets: &[NetId]| near.iter().any(|(c, near)| nets.iter().any(|n| near.contains(&c.nets[&(unit, *n)])));
    let empty: Vec<String> =
        empty_sockets(m).into_iter().filter(|((unit, _), nets)| matters(*unit, nets)).map(|((u, p), _)| m.part_name(u, p)).collect();
    let empty = (!empty.is_empty()).then(|| format!("nothing is put into {}", empty.join(", ")));
    let assumed = circuits.values().flat_map(|(c, _)| c.assumed.iter()).chain(&grounds).chain(&empty);
    let assumed: BTreeSet<&str> = assumed.map(String::as_str).collect();
    if !assumed.is_empty() {
        help += &format!("; counted is that {}", assumed.into_iter().collect::<Vec<_>>().join(" and "));
    }
    help += "; where `nihilo sim` shows something else (J023), believe that; what is never looked at stands in docs/DIAGNOSTICS.md, and somebody who knows safety has to look at it";
    told(m, s, Diag::note("J021", text)).help(help)
}

/// Whether the program of a chip changes a parameter of what is in it.
fn is_tuned(e: &Element, def: &PartDef, name: &str) -> bool {
    def.behavior.as_ref().is_some_and(|b| b.tunes.contains(&format!("{}.{name}", e.name)))
}

/// The lowest and the highest that a parameter of an element can be.
fn limits(e: &Element, def: &PartDef, name: &str) -> (f64, f64) {
    let now = e.params.get(name).copied().unwrap_or(0.0);
    // What heat takes from the threshold of a transistor is in `SURELY_OFF`. In a chip the program sets it for more than that.
    let warm = name == "vto" && def.class == PartClass::Transistor;
    if e.kind != ElementKind::Supply && !warm && is_tuned(e, def, name) {
        return (-ANY_VOLTS, ANY_VOLTS);
    }
    let Some(s) = e.bind.get(name).and_then(|s| def.stimuli.iter().find(|x| x.name == *s)) else { return (now, now) };
    s.range.map_or((-ANY_VOLTS, ANY_VOLTS), |r| (r.min.min(now), r.max.max(now)))
}

/// The circuit by node, for the coils in it.
struct Joints {
    /// What resistors, contacts and sure diodes join it with.
    held: Vec<BTreeSet<usize>>,
    /// What anything but a diode joins it with, coils and what a valve may shut as well.
    any: Vec<BTreeSet<usize>>,
    /// Where sure diodes lead from it.
    diodes: Vec<BTreeSet<usize>>,
    /// The valves that switch it, or None for a pin.
    switched: Vec<BTreeSet<Option<usize>>>,
}

/// What a coil hangs on that lifts nothing above its supply.
struct Bridged {
    supply: usize,
    lifts: Vec<Lift>,
    weak: Vec<Weak>,
}

/// What another supply gives through a diode and resistors.
struct Weak {
    /// Before the diode, with all that may feed it.
    before: BTreeSet<usize>,
    /// The supplies there, and the most volts that they were counted with.
    counted: Vec<(usize, f64)>,
    watts: f64,
    part: (UnitId, PartId),
}

/// An end of a coil that a zener diode keeps from going further than so many volts above the supply.
struct Lift {
    at: usize,
    volts: f64,
    /// The node before the supply on this way.
    last: usize,
}

/// What a diode loses.
#[derive(Clone, Copy)]
struct Drop {
    slope: f64,
    amps: f64,
    ohms: f64,
    cold: f64,
    /// Of one that is held against its direction: up to here it only leaks, volts.
    tight: f64,
    /// Nobody says that it is there: it lifts what is behind it, and holds nothing down before it.
    guess: bool,
}

impl Drop {
    const NONE: Drop = Drop { slope: 0.0, amps: 1.0, ohms: 0.0, cold: 0.0, tight: 0.0, guess: false };

    fn of(e: &Element) -> Drop {
        let value = |name: &str, other: f64| e.params.get(name).copied().unwrap_or(other);
        Drop {
            slope: value("n", 1.0) * THERMAL,
            amps: value("is", 1e-14).max(1e-30),
            ohms: value("rs", 0.0),
            cold: COLD_DROP,
            tight: 0.0,
            guess: false,
        }
    }

    fn volts(&self, amps: f64) -> f64 {
        self.slope * (amps / self.amps).ln_1p_() + amps * self.ohms + self.cold
    }
}

/// The inputs of a chip that are valves already: pin and whether high.
type Inputs = BTreeMap<(usize, bool), usize>;

/// Whether nothing but capacitors to ground hangs on a pin.
fn left_to_it(d: &Design, part: PartId, pin: usize) -> bool {
    let Some(net) = d.parts[part].pins[pin] else { return true };
    let grounded = |n: &Option<NetId>| n.is_some_and(|n| n == net || d.nets[n].kind == NetKind::Ground);
    let idle = |r: &PinRef| {
        r.part == part && r.pin == pin || d.def(r.part).class == PartClass::Capacitor && d.parts[r.part].pins.iter().all(grounded)
    };
    d.nets[net].pins.iter().all(idle)
}

/// `param NAME text "Y: A B; Z: C"` of a package: pins before and after each colon.
fn listed(p: &Part, def: &PartDef, param: &str) -> Vec<(Vec<usize>, Vec<usize>)> {
    let pins = |names: &str| names.split_whitespace().filter_map(|n| def.pin(n)).collect::<Vec<_>>();
    let said = p.options.get(param).map_or("", String::as_str);
    said.split(';').filter_map(|x| x.split_once(':')).map(|(a, b)| (pins(a), pins(b))).collect()
}

/// Which valves are open.
#[derive(Clone, Copy)]
struct State<'a> {
    open: &'a [bool],
    /// This chip has lost its supply.
    unfed: Option<(UnitId, PartId)>,
    /// This one conducts whatever its gate has.
    stuck: Option<usize>,
    rails: &'a Rails,
    /// Gates that nothing holds: they keep what they had, so nobody knows how high they are.
    loose: &'a BTreeSet<usize>,
    /// What moves the drain and the source of each transistor, as far as is known.
    swings: &'a [Swing],
}

/// Volts by which something else moves the drain and the source of a transistor that is off, None where nothing does.
type Swing = [Option<f64>; 2];

/// What a proof needs. The rest is not looked at.
struct Asked {
    valves: Vec<bool>,
    /// Those that stay open, of which it matters that their gate stays where it is.
    calm: Vec<bool>,
    /// Parts that lift voltages, which are asked how high they get.
    pumps: BTreeSet<(UnitId, PartId)>,
}

/// Of supplies that may go away with the stop: which are taken as there, and which as gone.
#[derive(Clone, Default)]
struct Rails {
    up: BTreeSet<usize>,
    gone: BTreeSet<usize>,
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

impl Levels {
    /// Whether nothing says how high a node can get: so many volts come only of `ANY_VOLTS`, which stands for what nobody knows.
    fn without_end(&self, node: usize) -> bool {
        self.endless[node] || self.volts[node] >= ANY_VOLTS
    }

    /// Of each node what is worse.
    fn worse(&mut self, other: &Levels) {
        for (k, volts) in other.volts.iter().enumerate().filter(|(k, _)| other.volts[*k] > self.volts[*k]).collect::<Vec<_>>() {
            (self.volts[k], self.causes[k], self.endless[k]) = (*volts, other.causes[k], other.endless[k]);
        }
    }
}

impl Look<'_> {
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
    /// Without the supplies that are `off`.
    fn new<'a>(m: &'a Machine, stop: &Stop, fault: Option<Fault>, home: UnitId, small: bool, strict: bool, off: &Parts) -> Circuit {
        let wiring = match fault {
            Some(Fault::Wire(cable, wire)) => Wiring::with(m, |i, k| (i, k) != (cable, wire), None),
            Some(Fault::Cable(cable)) => Wiring::with(m, |i, _| i != cable, None),
            Some(Fault::Touch(cable, a, b)) => Wiring::with(m, |_, _| true, Some((cable, a, b))),
            _ => Wiring::new(m, None),
        };
        let mut c = Circuit {
            small,
            strict,
            doubts: BTreeSet::new(),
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
            wound: Vec::new(),
            asked: BTreeSet::new(),
            counted: Vec::new(),
            feeds: BTreeSet::new(),
            stores: Vec::new(),
            pumps: Vec::new(),
            flying: Vec::new(),
            windings: Vec::new(),
            shunts: BTreeMap::new(),
            cases: Vec::new(),
            rails: Vec::new(),
            set: BTreeMap::new(),
            switching: BTreeSet::new(),
            converters: BTreeMap::new(),
            nameless: BTreeSet::new(),
            has: BTreeMap::new(),
            lost: BTreeMap::new(),
            lines: BTreeMap::new(),
            gives: Vec::new(),
            bears: BTreeMap::new(),
            off: BTreeSet::new(),
            burns: Parts::new(),
            powers: BTreeSet::new(),
            within: BTreeSet::new(),
            needs: BTreeMap::new(),
            weak: BTreeSet::new(),
            living: Vec::new(),
            linear: BTreeSet::new(),
            named: BTreeMap::new(),
            moving: BTreeSet::new(),
            shakers: Vec::new(),
            shorted: BTreeSet::new(),
            slow: BTreeMap::new(),
            firm: BTreeSet::new(),
            contacts: Vec::new(),
            dropped: BTreeMap::new(),
            unknown: BTreeSet::new(),
            let_go: BTreeSet::new(),
            drains: Vec::new(),
            apart: Vec::new(),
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
        for ((unit, net), node) in &c.nets {
            if let Some(volts) = m.design(*unit).nets[*net].volts {
                let most = c.named.entry(*node).or_insert(0.0);
                *most = most.max(volts.abs());
            }
        }
        for unit in 0..m.units.len() {
            for part in 0..m.design(unit).parts.len() {
                if !m.units[unit].replaced.contains(&part) && !off.contains(&(unit, part)) {
                    c.part(m, (unit, part), stop, fault, &mut spots);
                }
            }
        }
        for (unit, part) in off {
            c.off.extend(m.design(*unit).parts[*part].pins.iter().flatten().map(|n| c.nets[&(*unit, *n)]).filter(|k| *k != GROUND));
        }
        if !small {
            c.leave_out_what_nobody_says(m);
        }
        let (pumps, flying) = (std::mem::take(&mut c.pumps), std::mem::take(&mut c.flying));
        let of_a_pump = |ends: &[usize; 2]| {
            let within = |(of, above): &(BTreeSet<usize>, usize)| ends.iter().all(|k| of.contains(k) || k == above);
            pumps.iter().any(within) || flying.iter().any(|of| ends.iter().all(|k| of.contains(k)))
        };
        c.stores.retain(|(ends, _)| !of_a_pump(ends));
        c.windings = c.coils.iter().map(|(ends, ..)| *ends).collect();
        c.stand();
        c.regulated(m);
        if small {
            c.asked = stop.cuts.iter().map(|x| c.nets[&(x.unit, x.net)]).collect();
            c.boost(m);
        }
        c.feed_surely();
        // What a chip holds rests on its supply, so whoever reads the answer has to know which were taken as there.
        let known = c.sure.clone();
        c.feed_through_chips();
        if small {
            c.pump();
        }
        c.give_nothing_back();
        c.slow = c.slow();
        c.most = c.highest();
        c.ways[1] = (c.ways[0].iter())
            .map(|w| Way { from: w.to, to: w.from, add: w.add, part: w.part, diode: w.diode, valves: w.valves.clone(), fed: w.fed.clone() })
            .collect();
        // A chip that is fed at one pin does not push this pin below ground with what it makes from it.
        c.ways[1].iter_mut().filter(|w| w.add > 0.0 && w.from != w.to && w.fed.contains(&w.to)).for_each(|w| w.add = 0.0);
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
        self.highest_without(None)
    }

    /// The same without what this part gives.
    fn highest_without(&self, part: Option<(UnitId, PartId)>) -> f64 {
        let ways = || self.ways[0].iter().filter(|w| Some(w.part) != part);
        let sources = self.sources.iter().filter(|s| Some((s.pin.0, s.pin.1.part)) != part).map(|s| s.most.unwrap_or(0.0).max(s.least));
        if !self.adrift.is_empty() {
            return ways().map(|w| w.add.max(0.0)).chain(sources).sum::<f64>().max(1.0);
        }
        let mut lifts: BTreeMap<usize, f64> = BTreeMap::from([(GROUND, sources.fold(1.0, f64::max))]);
        for w in ways().filter(|w| w.add > 0.0) {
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

    /// A converter with a coil keeps what is behind the coil at the voltage that the net there is named for, as a linear one does,
    /// if nobody tells it anything at the pins that say how much. The pin that measures it gives nothing.
    fn regulated(&mut self, m: &Machine) {
        let mut kept = Vec::new();
        for (ends, coil, unit) in &self.coils {
            let coil = (*unit, coil.part);
            for (at, far) in [(ends[0], ends[1]), (ends[1], ends[0])] {
                let chips =
                    self.feeders.iter().filter(|f| f.feeds.contains(&at) && m.design(f.part.0).def(f.part.1).class == PartClass::Regulator);
                let quiet = |f: &&Feeder| f.others.iter().all(|n| self.only_looks(*n, f, Some(far)));
                // What measures its current may stand between the coil and the net.
                let few = self.resistors.iter().filter(|r| r.holds && r.ohms <= IN_LINE_OHMS && r.ends.contains(&far) && r.part != coil);
                let behind =
                    std::iter::once(far).chain(few.map(|r| r.ends[usize::from(r.ends[0] == far)]).filter(|k| *k != GROUND && *k != at));
                let volts = |k: usize| self.nets.iter().filter(|(_, n)| **n == k).find_map(|((u, net), _)| m.design(*u).nets[*net].volts);
                let named = behind.clone().find_map(volts);
                match (chips.clone().find(quiet), named) {
                    (Some(f), Some(volts)) if volts > 0.0 => kept.push((at, far, volts * RAIL, f.part, coil)),
                    (Some(f), None) => drop(self.nameless.insert(m.part_name(f.part.0, f.part.1))),
                    _ => {}
                }
            }
        }
        // Nothing makes more of what such a coil has.
        self.coils.retain(|(_, coil, unit)| !kept.iter().any(|k| k.4 == (*unit, coil.part)));
        for (at, far, cap, chip, coil) in kept {
            self.resistors.retain(|r| r.part != coil);
            let measures = self.feeders.iter().find(|f| f.part == chip).map_or_else(Vec::new, |f| f.others.clone());
            let measures: Vec<usize> = measures.into_iter().filter(|n| self.divides(*n, far)).collect();
            self.sources.retain(|s| (s.pin.0, s.pin.1.part) != chip || !measures.contains(&s.at));
            let out = m.design(chip.0).def(chip.1).pins.iter().position(|p| p.kind == PinKind::PowerOut).unwrap_or(0);
            let pin = (chip.0, PinRef { part: chip.1, pin: out });
            self.sources.push(Source { at: far, most: Some(0.0), cap, fed: vec![at], ..Source::none(pin) });
            self.way(far, at, 0.0, coil, &[]);
            self.switching.insert(at);
            self.converters.insert(chip, cap / RAIL);
            self.feeders.iter_mut().filter(|f| f.part == chip).for_each(|f| f.feeds.push(far));
            let net = &self.names[far];
            self.assumed.insert(format!("{} gives {net} no more than {}", m.part_name(chip.0, chip.1), format_si(cap, Unit::Volt)));
        }
    }

    /// Whether resistors lead from one node to another without coming to ground.
    fn divides(&self, from: usize, to: usize) -> bool {
        let mut seen: BTreeSet<usize> = self.adrift.iter().copied().chain([GROUND, from]).collect();
        let mut queue = vec![from];
        while let Some(n) = queue.pop() {
            for r in self.resistors.iter().filter(|r| r.ends.contains(&n)) {
                let other = r.ends[usize::from(r.ends[0] == n)];
                queue.extend(seen.insert(other).then_some(other));
            }
        }
        seen.contains(&to)
    }

    /// The supply of a coil that hangs on bridges alone: from each end where something switches it a diode of a transistor or a drawn one leads to that
    /// supply and one comes from ground, and nothing else brings current to it but what a resistor lets through.
    fn bridge(&self, m: &Machine, ends: &[usize; 2], joints: &Joints) -> Option<Bridged> {
        let hangs =
            |supply: usize| {
                let near = ends.iter().filter(|at| !self.stands(**at)).flat_map(|at| self.near_coil(*at, ends, Some(supply), joints));
                let (around, weak) = self.lives_on(supply, ends, joints)?;
                // What stands before a diode towards the coil gets nothing from it.
                let apart = |k: &usize| *k == supply || weak.iter().any(|w| w.before.contains(k));
                let switched: BTreeSet<usize> = near.filter(|k| !apart(k) && !joints.switched[*k].is_empty()).collect();
                let from_ground = |k: usize| around.iter().chain([&GROUND]).any(|of| joints.diodes[*of].contains(&k));
                let rests = |k: &usize| from_ground(*k) || self.moves_with(*k, supply) || self.ends_in_contacts(m, *k, supply, joints);
                let mut lifts = Vec::new();
                for k in switched.iter().filter(|k| !joints.diodes[**k].contains(&supply) && !self.moves_with(**k, supply)) {
                    match self.breaks_down(*k, supply, self.freed(*k, joints)) {
                        Some((volts, last)) => lifts.push(Lift { at: *k, volts, last }),
                        None if self.ends_in_contacts(m, *k, supply, joints) => {}
                        None => return None,
                    }
                }
                (!switched.is_empty() && switched.iter().all(rests) && (weak.is_empty() || self.pulled_down(supply) > 0.0))
                    .then_some(Bridged { supply, lifts, weak })
            };
        let near = ends.iter().flat_map(|at| self.near_coil(*at, ends, None, joints));
        let mut supplies: BTreeSet<usize> = near.flat_map(|k| joints.diodes[k].iter().copied()).collect();
        // Behind a zener diode there is one as well.
        let more: Vec<usize> = supplies.iter().flat_map(|k| self.after_diodes(*k)).collect();
        supplies.extend(more);
        supplies.into_iter().filter(|s| *s != GROUND).find_map(hangs)
    }

    /// Where diodes that are surely there let current through from a node, also those that break down on the way, with what each keeps back.
    fn diodes_from(&self, node: usize) -> impl Iterator<Item = (usize, Drop)> {
        let sure = move |w: &&Way| w.from == node && w.valves.is_empty() && w.fed.is_empty() && w.add == 0.0;
        self.ways[0].iter().filter(sure).filter_map(|w| w.diode.filter(|d| !d.guess).map(|d| (w.to, d)))
    }

    /// Whether nothing is at a node but diodes.
    fn between_diodes(&self, node: usize) -> bool {
        self.ways[0].iter().filter(|w| w.from == node || w.to == node).all(Way::one_way)
            && self.resistors.iter().filter(|r| r.ends.contains(&node)).all(|r| r.leaks)
            && !self.stores.iter().any(|(ends, _)| ends.contains(&node))
            && !self.contacts.iter().any(|(ends, _)| ends.contains(&node))
            && !self.wound.iter().any(|c| c.0.contains(&node))
            && !self.sources.iter().any(|s| s.at == node)
    }

    /// What diodes lead to from a node, with nothing but diodes in between.
    fn after_diodes(&self, node: usize) -> BTreeSet<usize> {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        while let Some(k) = queue.pop() {
            if !self.between_diodes(k) {
                continue;
            }
            queue.extend(self.diodes_from(k).map(|d| d.0).filter(|k| *k != GROUND && seen.insert(*k)));
        }
        seen
    }

    /// The most that a node can have above a supply while so many amperes leave it through diodes alone, one of which breaks down, and the
    /// last node before the supply. Nothing but these diodes may be in between, else the supply gets something there from elsewhere.
    fn breaks_down(&self, node: usize, supply: usize, amps: f64) -> Option<(f64, usize)> {
        let mut best = BTreeMap::from([(node, (0.0, node))]);
        let mut queue = vec![node];
        while let Some(k) = queue.pop() {
            for (to, d) in self.diodes_from(k).filter(|(to, _)| *to != GROUND) {
                let volts = best[&k].0 + d.volts(amps);
                if best.get(&to).is_none_or(|v| volts < v.0) {
                    best.insert(to, (volts, k));
                    // What comes after the supply is no way to it.
                    queue.extend((to != supply).then_some(to));
                }
            }
        }
        let (volts, last) = *best.get(&supply)?;
        let mut way = vec![supply, last];
        while way[way.len() - 1] != node {
            way.push(best[&way[way.len() - 1]].1);
        }
        let between = &way[1..way.len() - 1];
        let own = |ends: [usize; 2]| ends.iter().all(|k| way.contains(k));
        let bare = |k: &usize| {
            self.between_diodes(*k)
                && self.ways[0].iter().filter(|w| w.from == *k || w.to == *k).all(|w| own([w.from, w.to]))
                && self.resistors.iter().filter(|r| r.ends.contains(k)).all(|r| own(r.ends))
        };
        (volts < ANY_VOLTS && between.iter().all(bare)).then_some((volts, last))
    }

    /// The most that the coils around a node carry when something switches them off: all that there is, at their own resistance.
    fn freed(&self, node: usize, joints: &Joints) -> f64 {
        let near = reached(node, &joints.any);
        let highest = self.highest();
        let of = |(ends, pin, unit): &([usize; 2], PinRef, UnitId)| {
            let own = self.resistors.iter().filter(|r| r.part == (*unit, pin.part) && r.ends == *ends).map(|r| r.ohms);
            highest / own.fold(f64::INFINITY, f64::min).min(1e12)
        };
        self.wound.iter().filter(|c| c.0.iter().any(|k| near.contains(k))).map(of).sum()
    }

    /// Whether nothing is at a node but coils and contacts, each of which leads to ground, to this supply or to what has a diode to both. An
    /// open one leaves the node to its coil, and what that makes there reaches nobody.
    fn ends_in_contacts(&self, m: &Machine, node: usize, supply: usize, joints: &Joints) -> bool {
        let coils: Parts = self.wound.iter().filter(|c| c.0.contains(&node)).map(|(_, pin, unit)| (*unit, pin.part)).collect();
        let plain = |(unit, net): (UnitId, NetId)| {
            let d = m.design(unit);
            let here = |(_, p): &(usize, &Part)| p.pins.contains(&Some(net));
            d.parts.iter().enumerate().filter(here).all(|(part, _)| {
                let class = d.def(part).class;
                coils.contains(&(unit, part)) || [PartClass::Switch, PartClass::Connector].contains(&class)
            })
        };
        // A contact that leads nowhere is as good as none.
        let free = |k: usize| {
            self.ways[0].iter().filter(|w| w.from == k || w.to == k).all(|w| [w.from, w.to].contains(&node))
                && !self.resistors.iter().any(|r| r.ends.contains(&k))
                && !self.stores.iter().any(|(ends, _)| ends.contains(&k))
                && !self.wound.iter().any(|c| c.0.contains(&k))
                && !self.sources.iter().any(|s| s.at == k)
                && !self.valves.iter().any(|v| v.gate == k || v.source == k)
                && !self.asked.contains(&k)
                && self.nets.iter().filter(|(_, of)| **of == k).all(|(n, _)| plain(*n))
        };
        let clamped =
            |k: usize| [GROUND, supply].contains(&k) || joints.diodes[k].contains(&supply) && joints.diodes[GROUND].contains(&k) || free(k);
        let contact = |w: &Way| {
            let ends = [w.from, w.to];
            let other = ends[usize::from(ends[0] == node)];
            self.contacts.iter().any(|(of, _)| of.contains(&node) && of.contains(&other)) && clamped(other)
        };
        !self.asked.contains(&node)
            && self.nets.iter().filter(|(_, k)| **k == node).all(|(n, _)| plain(*n))
            && self.ways[0].iter().filter(|w| w.from == node || w.to == node).all(contact)
            && self.resistors.iter().filter(|r| r.ends.contains(&node)).all(|r| coils.contains(&r.part))
            && !self.stores.iter().any(|(ends, _)| ends.contains(&node))
            && !self.sources.iter().any(|s| s.at == node)
            && !self.drains.iter().any(|(k, _)| *k == node)
            && !self.valves.iter().any(|v| v.gate == node || v.source == node)
    }

    /// Siemens from a node to ground by resistors that are surely there.
    fn pulled_down(&self, node: usize) -> f64 {
        let to_ground = |r: &&Resistor| r.holds && !r.leaks && r.low.is_none() && r.ends.contains(&node) && r.ends.contains(&GROUND);
        self.resistors.iter().filter(to_ground).map(|r| 1.0 / r.ohms).sum()
    }

    /// What comes from another supply through a diode and resistors one behind the other, with nothing else at them: no more than half the
    /// voltage before the diode at half the current. That the supplies there have no more than they are named for is what `overrun` looks after.
    fn weak(&self, w: &Way) -> Option<Weak> {
        let own = |ends: [usize; 2]| ends == [w.from, w.to] || ends == [w.to, w.from];
        let alone = |at: usize| {
            self.ways[0].iter().filter(|o| o.from == at || o.to == at).all(|o| o.one_way() && own([o.from, o.to]))
                && !self.stores.iter().any(|(ends, _)| ends.contains(&at))
                && !self.contacts.iter().any(|(ends, _)| ends.contains(&at))
                && !self.wound.iter().any(|c| c.0.contains(&at))
                && !self.sources.iter().any(|o| o.at == at)
        };
        if w.diode.is_none() || !w.valves.is_empty() || !w.fed.is_empty() || !alone(w.to) {
            return None;
        }
        let (mut at, mut before, mut ohms) = (w.to, None, 0.0);
        while alone(at) {
            let on = |i: &usize| Some(*i) != before && !self.resistors[*i].leaks && self.resistors[*i].ends.contains(&at);
            let mut on = (0..self.resistors.len()).filter(on);
            let (Some(i), None) = (on.next(), on.next()) else { break };
            let r = &self.resistors[i];
            ohms += if r.holds { r.ohms } else { 0.0 };
            at = r.ends[usize::from(r.ends[0] == at)];
            before = Some(i);
        }
        // Before the diode: pins, resistors and supplies whose nets say what they have. What leaks there from the coil is its own.
        let mut before = BTreeSet::from([w.from]);
        let mut queue = vec![w.from];
        let mut supplies = BTreeSet::new();
        while let Some(k) = queue.pop() {
            if self.named.contains_key(&k) {
                supplies.insert(k);
                continue;
            }
            let into = |o: &&Way| o.to == k && !own([o.from, o.to]);
            let from = |o: &Way| if o.from == GROUND && o.add <= 0.0 { None } else { Some(o.from) };
            queue.extend(self.ways[0].iter().filter(into).filter_map(from).filter(|k| before.insert(*k)));
            let ends = self.resistors.iter().filter(|r| !r.leaks && r.ends.contains(&k)).flat_map(|r| r.ends);
            queue.extend(ends.filter(|k| *k != GROUND && before.insert(*k)));
            let coils = self.wound.iter().any(|c| c.0.contains(&k));
            let shaken = self.stores.iter().any(|(ends, _)| ends.contains(&k) && !ends.contains(&GROUND));
            let given = self.sources.iter().filter(|s| s.at == k && s.most.is_some());
            if coils
                || shaken
                || k == GROUND
                || self.sure.contains(&k)
                || self.adrift.contains(&k)
                || given.clone().any(|s| s.fed.is_empty())
            {
                return None;
            }
            supplies.extend(given.flat_map(|s| s.fed.iter().copied()));
        }
        let counted = supplies.into_iter().map(|k| Some((k, self.named.get(&k)? * RAIL))).collect::<Option<Vec<_>>>()?;
        let volts = counted.iter().map(|c| c.1).fold(0.0, f64::max);
        (ohms > 0.0 && volts > 0.0).then(|| Weak { before, counted, watts: volts * volts / (4.0 * ohms), part: w.part })
    }

    /// Whether a supply has more than it was counted with for what its pins give.
    fn overrun(&self, high: &Levels) -> bool {
        self.counted.iter().any(|(k, volts)| high.volts[*k] > volts + SAME)
    }

    /// The same without what comes back through the diodes of weak feeds. That comes from the coil, and lifting a supply with it costs more
    /// than the feed gives back. What may be open with it stays open.
    fn overrun_by_others(&self, fault: Option<Fault>, open: &[bool]) -> bool {
        let mut others = self.clone();
        for r in others.resistors.iter_mut().filter(|r| r.leaks && self.feeds.contains(&r.part)) {
            r.ends = [r.ends[0]; 2];
        }
        for w in others.ways[0].iter_mut().filter(|w| w.diode.is_some_and(|d| d.cold > COLD_BREAKS) && self.feeds.contains(&w.part)) {
            w.to = w.from;
        }
        let stuck = if let Some(Fault::Valve(v)) = fault { Some(v) } else { None };
        let unfed = if let Some(Fault::Unfed(v)) = fault { Some(self.valves[v].part) } else { None };
        let swings: Vec<Swing> = self.valves.iter().map(|v| if self.follows(v) { [Some(f64::INFINITY); 2] } else { [None; 2] }).collect();
        let caps = vec![f64::INFINITY; self.ways[0].len()];
        let none = BTreeSet::new();
        let there = Rails::default();
        let cases = if self.cases.is_empty() { std::slice::from_ref(&there) } else { &self.cases };
        cases.iter().any(|rails| {
            let mut state = State { open, unfed, stuck, rails, loose: &none, swings: &swings };
            let loose = others.loose(&state);
            state.loose = &loose;
            self.overrun(&others.bounds(Side::Up, GROUND, &state, None, &caps))
        })
    }

    /// Whether nothing but chips that live on this supply moves a node: what they put there comes from it.
    fn moves_with(&self, node: usize, supply: usize) -> bool {
        self.sources.iter().filter(|s| s.at == node && s.most.is_some()).all(|s| s.fed.contains(&supply))
            && self.contacts.iter().filter(|(ends, fed)| ends.contains(&node) && !fed.is_empty()).all(|(_, fed)| fed.contains(&supply))
            && self.ways[0].iter().filter(|w| w.from == node || w.to == node).all(|w| w.valves.is_empty())
    }

    /// What resistors, diodes and contacts join with one end of a coil, but for the other one, up to what stands still and to this supply.
    fn near_coil(&self, at: usize, ends: &[usize; 2], supply: Option<usize>, joints: &Joints) -> BTreeSet<usize> {
        let stops = |n: usize| self.stands(n) || ends.contains(&n) || supply == Some(n);
        let mut near = BTreeSet::from([at]);
        let mut queue = vec![at];
        while let Some(n) = queue.pop() {
            queue.extend(joints.held[n].iter().copied().filter(|k| !stops(*k) && near.insert(*k)));
        }
        near
    }

    /// What hangs together with a coil but for diodes, and what brings it a little from other supplies than this one. None if it gets more than
    /// that from anywhere else.
    fn lives_on(&self, supply: usize, ends: &[usize; 2], joints: &Joints) -> Option<(BTreeSet<usize>, Vec<Weak>)> {
        let passes = |k: &usize| ![GROUND, supply].contains(k);
        let mut near: BTreeSet<usize> = ends.iter().copied().filter(passes).collect();
        let mut queue: Vec<usize> = near.iter().copied().collect();
        while let Some(k) = queue.pop() {
            queue.extend(joints.any[k].iter().copied().filter(|k| passes(k) && near.insert(*k)));
        }
        // Everything that current may come from, but for what gives little. A diode that breaks down only gives back what came there.
        let (mut seen, mut queue, mut weak) = (near.clone(), near.iter().copied().collect::<Vec<_>>(), Vec::new());
        while let Some(k) = queue.pop() {
            let pushed = |s: &Source| s.at == k && s.most.is_some() && !s.fed.contains(&supply) && s.pushes;
            if self.sure.contains(&k) || self.adrift.contains(&k) || self.sources.iter().any(pushed) {
                return None;
            }
            let mut from = Vec::new();
            for w in self.ways[0].iter().filter(|w| w.to == k && w.from != supply && !seen.contains(&w.from)) {
                match self.weak(w) {
                    _ if w.from == GROUND && w.add > 0.0 => return None,
                    _ if w.from == GROUND => {}
                    Some(w) => weak.push(w),
                    None => from.push(w.from),
                }
            }
            let coils = self.wound.iter().map(|c| c.0);
            let joined = self.resistors.iter().filter(|r| !r.leaks).map(|r| r.ends).chain(coils).filter(|ends| ends.contains(&k)).flatten();
            queue.extend(from.into_iter().chain(joined.filter(passes)).filter(|k| seen.insert(*k)));
        }
        Some((near, weak))
    }

    /// What `boost` asks of the circuit again and again, by node.
    fn joints(&self, coils: &[([usize; 2], PinRef, UnitId)]) -> Joints {
        let none = || vec![BTreeSet::new(); self.names.len()];
        let mut j = Joints { held: none(), any: none(), diodes: none(), switched: vec![BTreeSet::new(); self.names.len()] };
        let join = |to: &mut Vec<BTreeSet<usize>>, [a, b]: [usize; 2]| {
            to[a].insert(b);
            to[b].insert(a);
        };
        for w in &self.ways[0] {
            if w.valves.is_empty() && w.diode.is_none_or(|d| !d.guess && d.cold <= COLD_DROP) && w.add == 0.0 {
                join(&mut j.held, [w.from, w.to]);
            }
            match w.diode {
                None => join(&mut j.any, [w.from, w.to]),
                Some(d) if !d.guess && d.cold <= COLD_DROP => drop(j.diodes[w.from].insert(w.to)),
                Some(_) => {}
            }
            if let Some(valve) = w.valves.first().filter(|_| !self.regulates(w.part)) {
                j.switched[w.from].insert(Some(*valve));
                j.switched[w.to].insert(Some(*valve));
            }
        }
        for r in self.resistors.iter().filter(|r| !r.leaks) {
            join(&mut j.held, r.ends);
            join(&mut j.any, r.ends);
        }
        coils.iter().for_each(|(ends, ..)| join(&mut j.any, *ends));
        let regulates = |s: &Source| self.feeders.iter().any(|f| f.part == (s.pin.0, s.pin.1.part) && f.feeds.contains(&s.at));
        let pins = self.sources.iter().filter(|s| s.most.is_some() && !regulates(s)).map(|s| s.at);
        // The switches in a chip.
        let contacts = self.contacts.iter().filter(|(_, fed)| !fed.is_empty()).flat_map(|(ends, _)| *ends);
        for k in pins.chain(contacts) {
            // What nobody can shut is there whatever else is.
            j.switched[k] = BTreeSet::from([None]);
        }
        j
    }

    /// Who switches one end of a coil makes any voltage with it: a transistor, or a pin that is not one of a chip that only
    /// regulates.
    fn boost(&mut self, m: &Machine) {
        let coils = std::mem::take(&mut self.coils);
        if coils.is_empty() {
            return;
        }
        let joints = self.joints(&coils);
        let switched: Vec<Vec<(usize, Vec<Option<usize>>)>> = coils
            .iter()
            .map(|(ends, ..)| ends.iter().map(|at| (*at, self.switches(*at, ends, &joints))).filter(|(_, by)| !by.is_empty()).collect())
            .collect();
        self.wound = coils.clone();
        let bridged: Vec<Option<Bridged>> = coils.iter().map(|(ends, ..)| self.bridge(m, ends, &joints)).collect();
        // Transistors that switch without end carry what a weak feed gives to the supply, all of it at the worst, and only what draws there ends that.
        let mut weak: BTreeMap<usize, BTreeMap<(UnitId, PartId), &Weak>> = BTreeMap::new();
        for b in bridged.iter().flatten().filter(|b| !b.weak.is_empty()) {
            weak.entry(b.supply).or_default().extend(b.weak.iter().map(|w| (w.part, w)));
        }
        for (supply, by) in weak {
            let volts = (by.values().map(|w| w.watts).sum::<f64>() / self.pulled_down(supply)).sqrt();
            let names: Vec<String> = by.keys().map(|(u, p)| m.part_name(*u, *p)).collect();
            let text = format!(
                "what comes through {} lifts {} to no more than {}",
                names.join(" and "),
                self.names[supply],
                format_si(volts, Unit::Volt)
            );
            self.assumed.insert(text);
            self.feeds.extend(by.keys());
            self.counted.extend(by.values().flat_map(|w| w.counted.iter().copied()));
            for (unit, part) in by.keys() {
                let pin = (*unit, PinRef { part: *part, pin: 0 });
                self.sources.push(Source { at: supply, most: Some(volts), cap: volts, ..Source::none(pin) });
            }
        }
        for (((ends, pin, unit), switched), supply) in coils.into_iter().zip(switched).zip(bridged) {
            // The body diodes end at the supply and at ground, and there the voltage of the coil ends too.
            if let Some(Bridged { supply, lifts, .. }) = supply {
                let part = (unit, pin.part);
                for Lift { at: to, volts: add, last } in lifts {
                    // What comes back there is what the supply has given.
                    self.ways[0].retain(|w| (w.from, w.to) != (last, supply) || w.diode.is_none());
                    self.resistors.retain(|r| !r.leaks || r.ends != [last, supply]);
                    self.ways[0].push(Way { from: supply, to, add, part, diode: None, valves: Vec::new(), fed: vec![supply] });
                }
                let name = &self.names[supply];
                self.assumed.insert(format!("what a motor or another coil gives back does not lift {name}"));
                for at in ends {
                    self.sources.push(Source { at, least: BELOW_GROUND, fed: ends.to_vec(), ..Source::none((unit, pin)) });
                }
                continue;
            }
            for (at, valves) in switched {
                let other = ends[usize::from(ends[0] == at)];
                for valve in valves {
                    // It gives nothing where nothing has a voltage without it.
                    let (part, valves) = ((unit, pin.part), valve.into_iter().collect());
                    self.ways[0].push(Way { from: other, to: at, add: ANY_VOLTS, part, diode: None, valves, fed: vec![other] });
                    self.sources.push(Source { at, least: ANY_VOLTS, valve, fed: ends.to_vec(), ..Source::none((unit, pin)) });
                }
            }
        }
    }

    /// What turns the current of a coil on and off at an end of it, be it behind resistors, diodes or contacts: transistors, or a pin (None).
    /// Where a supply stands nothing does.
    fn switches(&self, at: usize, ends: &[usize; 2], joints: &Joints) -> Vec<Option<usize>> {
        if self.stands(at) {
            return Vec::new();
        }
        let near = self.near_coil(at, ends, None, joints);
        let found: BTreeSet<Option<usize>> = near.into_iter().flat_map(|n| joints.switched[n].iter().copied()).collect();
        if found.contains(&None) { vec![None] } else { found.into_iter().collect() }
    }

    /// Nodes whose voltage nothing that switches changes.
    fn stands(&self, node: usize) -> bool {
        node == GROUND || self.firm.contains(&node) || self.adrift.contains(&node)
    }

    /// A pin that goes up and down without end moves the other end of a capacitor by as much, and a diode there makes a lasting
    /// voltage of it. So a capacitor between two nodes that something moves lifts and lowers each by the highest voltage
    /// there is, on top of what it has without it.
    fn pump(&mut self) {
        let highest = self.highest();
        let moved = self.moved();
        self.moving = (0..moved.len()).filter(|k| !moved[*k].is_empty()).collect();
        let pins = self.sources.iter().filter(|s| s.most.is_some()).map(|s| (s.at, s.fed.clone()));
        let contacts = self.contacts.iter().flat_map(|(ends, fed)| ends.map(|at| (at, fed.clone())));
        self.shakers = pins.chain(contacts).chain(self.drains.iter().cloned()).filter(|(k, _)| !self.stands(*k)).collect();
        self.shorted = self.contacts.iter().filter(|(ends, _)| ends.contains(&GROUND)).flat_map(|(ends, _)| *ends).collect();
        for [a, b] in self.stores.iter().map(|(ends, _)| *ends) {
            for (at, other) in [(a, b), (b, a)] {
                if let Some(name) = self.set.get(&at).filter(|_| !self.stands(other)) {
                    self.assumed.insert(format!("{name} gives a voltage that stands still"));
                }
            }
        }
        let mut all = Vec::new();
        for (ends, part) in self.stores.iter().filter(|(ends, _)| self.floats(ends)) {
            // Whoever moves them needs a supply for it, but for a hand.
            let by: BTreeSet<Option<usize>> = ends.iter().flat_map(|n| moved[*n].iter().copied()).collect();
            if by.is_empty() {
                continue;
            }
            let swing = self.swing(ends).map_or(highest, |v| v.min(highest));
            let fed: Vec<usize> = if by.contains(&None) { Vec::new() } else { by.into_iter().flatten().collect() };
            let lifts = ends.map(|n| Way { from: n, to: n, add: swing, part: *part, diode: None, valves: Vec::new(), fed: fed.clone() });
            all.extend(lifts);
        }
        self.ways[0].extend(all);
    }

    /// Whether a resistor leaves an end of it alone in this direction.
    fn spares(&self, r: &Resistor, side: Side, at: usize) -> bool {
        // What a diode may let through lifts what is behind it, and holds nothing down before it.
        r.spares == Some(at) || r.leaks && at == r.ends[side as usize]
    }

    /// What two nodes that hang on pins alone go up and down by, as those of a crystal do: no more than these pins bear.
    fn swing(&self, ends: &[usize; 2]) -> Option<f64> {
        // Behind its resistance a pin stands on a node of its own.
        let mut group: BTreeSet<usize> = ends.iter().copied().collect();
        for r in self.resistors.iter().filter(|r| r.ends.iter().any(|k| ends.contains(k))) {
            group.extend(r.ends);
        }
        group.remove(&GROUND);
        let within = |of: &[usize; 2]| of.iter().all(|k| group.contains(k) || *k == GROUND);
        let touches = |of: &[usize; 2]| of.iter().any(|k| group.contains(k));
        let alone = self.ways[0].iter().filter(|w| group.contains(&w.to)).all(|w| within(&[w.from, w.to]) && w.add == 0.0)
            && self.resistors.iter().map(|r| &r.ends).filter(|of| touches(of)).all(within)
            && self.stores.iter().map(|(of, _)| of).filter(|of| touches(of)).all(within);
        let caps = self.sources.iter().filter(|s| group.contains(&s.at) && s.most.is_some()).map(|s| s.cap);
        Some(caps.fold(0.0, f64::max)).filter(|v| v.is_finite() && alone)
    }

    fn floats(&self, ends: &[usize; 2]) -> bool {
        ends[0] != ends[1] && !ends.iter().any(|n| self.stands(*n))
    }

    /// The nodes that something other than a leak can bring above ground while every transistor conducts and nothing has more
    /// than so many volts.
    fn live(&self, most: f64) -> BTreeSet<usize> {
        let mut next: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.names.len()];
        let mut from: BTreeSet<usize> = self.sure.iter().chain(&self.adrift).copied().collect();
        for w in &self.ways[0] {
            // A diode does not break down below its voltage.
            if w.diode.is_some_and(|d| d.cold >= most) {
                continue;
            }
            if w.from != GROUND {
                next[w.from].insert(w.to);
            } else if w.add > 0.0 {
                from.insert(w.to);
            }
        }
        for [a, b] in self.resistors.iter().filter(|r| !r.leaks).map(|r| r.ends).chain(self.stores.iter().map(|(ends, _)| *ends)) {
            next[a].insert(b);
            next[b].insert(a);
        }
        for s in &self.sources {
            s.fed.iter().for_each(|k| {
                next[*k].insert(s.at);
            });
            if s.fed.is_empty() && s.most.is_some() {
                from.insert(s.at);
            }
        }
        next[GROUND].clear();
        from.into_iter().flat_map(|k| reached(k, &next)).collect()
    }

    /// For each node the supplies of the chips whose pins move it, through resistors, capacitors and transistors and by the
    /// gates of these. None stands for a contact and for transistors that keep each other going: that takes a
    /// capacitor and, beside it, another one, a coil or a second transistor.
    fn moved(&self) -> Vec<BTreeSet<Option<usize>>> {
        let n = self.names.len();
        let mut next: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
        let of_parts = self.ways[0].iter().map(|w| [w.from, w.to]).chain(self.resistors.iter().map(|r| r.ends));
        for [a, b] in of_parts.chain(self.stores.iter().map(|(ends, _)| *ends)).filter(|ends| self.floats(ends)) {
            next[a].insert(b);
            next[b].insert(a);
        }
        let mut gates = BTreeSet::new();
        // Those side by side are one.
        let places: BTreeSet<[usize; 2]> = self.stores.iter().map(|([a, b], _)| [*a.min(b), *a.max(b)]).collect();
        let most = self.highest() * (places.len() + 1) as f64;
        let live = self.live(most);
        // An N channel at ground stays off for good when nothing but leaks lifts its gate, and all of them together do not get
        // it to its threshold through its resistor to ground.
        let leaks: f64 = self.resistors.iter().filter(|r| r.leaks).map(|r| most / r.ohms).sum();
        let stays = |v: &Valve| {
            let held = |r: &&Resistor| !r.leaks && r.low.is_none() && r.ends.contains(&GROUND) && r.ends.contains(&v.gate);
            let ohms = self.resistors.iter().filter(held).map(|r| r.ohms).fold(f64::INFINITY, f64::min);
            v.kind == ValveKind::Above && v.source == GROUND && !live.contains(&v.gate) && leaks * ohms < v.threshold
        };
        for w in &self.ways[0] {
            for v in w.valves.iter().map(|v| &self.valves[*v]).filter(|v| !v.is_input() && !self.stands(v.gate) && !stays(v)) {
                for end in [w.from, w.to].into_iter().filter(|k| !self.stands(*k)) {
                    next[v.gate].insert(end);
                    gates.insert(v.gate);
                }
            }
        }
        let mut moved: Vec<BTreeSet<Option<usize>>> = vec![BTreeSet::new(); n];
        let pins = self.sources.iter().filter(|s| s.most.is_some()).map(|s| (s.at, &s.fed));
        let contacts = self.contacts.iter().flat_map(|(ends, fed)| ends.map(|at| (at, fed)));
        for (at, fed) in pins.chain(contacts).chain(self.drains.iter().map(|(at, fed)| (*at, fed))).filter(|(at, _)| !self.stands(*at)) {
            match fed.is_empty() {
                true => moved[at].extend([None]),
                false => moved[at].extend(fed.iter().map(|k| Some(*k))),
            }
        }
        let rounds: BTreeMap<usize, BTreeSet<usize>> = gates.into_iter().map(|gate| (gate, reached(gate, &next))).collect();
        for (gate, round) in &rounds {
            let stores = places.iter().filter(|ends| self.floats(ends) && round.contains(&ends[0])).count();
            let coil = self.ways[0].iter().any(|w| w.add >= ANY_VOLTS && (round.contains(&w.from) || round.contains(&w.to)));
            let second = rounds.iter().any(|(other, back)| other != gate && round.contains(other) && back.contains(gate));
            if stores > 1 || stores > 0 && (coil || second) {
                moved[*gate].insert(None);
            }
        }
        let supplies: BTreeSet<Option<usize>> = moved.iter().flatten().copied().collect();
        let mut found = moved.clone();
        for supply in supplies {
            let from = (0..n).filter(|k| moved[*k].contains(&supply));
            all_reached(from, &next).into_iter().for_each(|other| _ = found[other].insert(supply));
        }
        found
    }

    /// What lives on one supply alone cannot lift it: coils and capacitors give back no more than they took. Takes away the ways
    /// from such nodes to their supply.
    fn give_nothing_back(&mut self) {
        let n = self.names.len();
        let mut near: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
        let of_ways = self.ways[0].iter().filter(|w| w.diode.is_none()).map(|w| [w.from, w.to]);
        for [a, b] in of_ways.chain(self.resistors.iter().map(|r| r.ends)).chain(self.stores.iter().map(|(ends, _)| *ends)) {
            if self.floats(&[a, b]) {
                near[a].insert(b);
                near[b].insert(a);
            }
        }
        let lifted: Vec<usize> =
            self.ways[0].iter().filter(|w| w.from == w.to || w.add >= ANY_VOLTS).map(|w| w.to).filter(|k| !self.stands(*k)).collect();
        let mut done = BTreeSet::new();
        for start in lifted {
            if done.contains(&start) {
                continue;
            }
            let group = reached(start, &near);
            // What feeds it, None for something outside.
            let mut fed: BTreeSet<Option<usize>> = BTreeSet::new();
            for w in self.ways[0].iter().filter(|w| group.contains(&w.to) && !group.contains(&w.from)) {
                if w.from != GROUND || w.add > 0.0 && w.add < ANY_VOLTS {
                    fed.insert(Some(w.from).filter(|k| *k != GROUND));
                }
            }
            for r in &self.resistors {
                let outside = r.ends.iter().filter(|k| !group.contains(k) && **k != GROUND);
                fed.extend(outside.filter(|_| r.ends.iter().any(|k| group.contains(k))).map(|k| Some(*k)));
            }
            for s in self.sources.iter().filter(|s| group.contains(&s.at) && s.most.is_some()) {
                fed.extend(s.fed.iter().map(|k| Some(*k)));
                fed.extend(s.most.filter(|v| *v > 0.0).map(|_| None));
            }
            if let [Some(supply)] = fed.into_iter().collect::<Vec<_>>()[..] {
                self.ways[0].retain(|w| !(group.contains(&w.from) && w.to == supply));
                for r in self.resistors.iter_mut().filter(|r| r.ends.contains(&supply) && r.ends.iter().any(|k| group.contains(k))) {
                    r.spares = Some(supply);
                }
            }
            done.extend(group);
        }
    }

    fn regulates(&self, part: (UnitId, PartId)) -> bool {
        self.feeders.iter().any(|f| f.part == part && !f.feeds.is_empty())
    }

    /// What draws current from a node, in siemens, and how many chips live there. All that no resistor parts from it counts as one with it.
    /// Behind `past` lies the supply. Something that comes to ground without any ohms draws without end.
    /// `by`: the chip that feeds it, and then only what one transistor or contact alone brings to ground counts. Two in a row are a bridge,
    /// which would blow up; with `rows` they count as well, but for those that a chip with several such outputs drives, which keeps them apart.
    fn drawn(&self, node: usize, past: usize, by: Option<(UnitId, PartId)>, rows: bool) -> (f64, f64) {
        // How many transistors lie before each, and how much of its current comes to the node: a converter to fewer volts takes less than it gives.
        let mut one = BTreeMap::from([(node, (0, 1.0))]);
        let mut queue = vec![node];
        // A chip does not join its supply with ground by itself, only through a motor between its outputs.
        let mut to_ground = false;
        let strong = |k: usize| k == GROUND || self.adrift.contains(&k) || self.rails.iter().any(|ends| ends.contains(&k));
        // What a supply outside has within it is no load of it.
        let gives = |part: (UnitId, PartId)| self.gives.iter().any(|(.., of)| *of == part);
        while let Some(n) = queue.pop() {
            let (before, share): (usize, f64) = one[&n];
            let share_of = |part: (UnitId, PartId)| {
                let fed = self.feeders.iter().any(|f| f.part == part && f.fed.contains(&n));
                let volts = self.converters.get(&part).zip(self.named.get(&n)).filter(|_| fed);
                volts.map_or(share, |(out, volts)| share * (out / (volts * CONVERTS)).min(1.0))
            };
            let mut next: Vec<(usize, usize, f64)> = Vec::new();
            for w in self.ways[0].iter().filter(|w| (w.from == n || w.to == n) && by != Some(w.part) && !gives(w.part)) {
                // The way of the supply itself, one that something only might be, and one that nothing breaks through.
                let volts = self.volts_at(node);
                let shut = w.diode.is_some_and(|d| d.guess || w.from != n || d.cold >= volts) || w.diode.is_none() && w.add != 0.0;
                let of_chip = w.diode.is_none() && self.living.iter().any(|(_, part)| *part == w.part);
                if rows && (of_chip || w.valves.iter().any(|v| self.kept_apart(*v))) {
                    continue;
                }
                let k = w.from + w.to - n;
                if of_chip && k == GROUND {
                    to_ground |= !self.converters.contains_key(&w.part);
                } else if !shut {
                    next.push((k, before + usize::from(of_chip || !w.valves.is_empty()), share_of(w.part)));
                }
            }
            for ends in self.windings.iter().filter(|ends| ends.contains(&n)) {
                next.push((ends[0] + ends[1] - n, before, share));
            }
            for f in self.feeders.iter().filter(|f| f.fed.contains(&n)) {
                next.extend(f.feeds.iter().map(|k| (*k, before, share_of(f.part))));
            }
            for (k, many, share) in next {
                if k == past
                    || self.within.contains(&k)
                    || by.is_some() && !rows && many > 1
                    || one.get(&k).is_some_and(|known| known.0 <= many && known.1 >= share)
                {
                    continue;
                }
                if strong(k) {
                    return (f64::INFINITY, 0.0);
                }
                let known = one.get(&k).copied().unwrap_or((many, share));
                one.insert(k, (known.0.min(many), known.1.max(share)));
                queue.push(k);
            }
        }
        let makes = |k: &usize| self.feeders.iter().any(|f| f.feeds.contains(k)) || self.gives.iter().any(|(at, ..)| at == k);
        let coil = || {
            let ours = self.windings.iter().filter(|ends| !ends.iter().any(|k| self.within.contains(k)));
            ours.flatten().any(|k| one.contains_key(k))
        };
        if by.is_none() && to_ground && coil() || by.is_none() && self.drains.iter().any(|(k, _)| one.contains_key(k) && !makes(k)) {
            return (f64::INFINITY, 0.0);
        }
        let outward = self.resistors.iter().filter(|r| !r.leaks && !gives(r.part) && !self.windings.contains(&r.ends));
        let outward = outward.filter(|r| one.contains_key(&r.ends[0]) != one.contains_key(&r.ends[1]) && !r.ends.contains(&past));
        let siemens: f64 = outward.map(|r| r.ends.iter().filter_map(|k| one.get(k)).map(|(_, share)| share / r.ohms).sum::<f64>()).sum();
        let mut chips: BTreeMap<_, f64> = BTreeMap::new();
        for (k, part) in &self.living {
            if let Some((_, share)) = one.get(k) {
                let most = chips.entry(*part).or_insert(0.0);
                *most = most.max(*share);
            }
        }
        (siemens, chips.values().sum())
    }

    /// Whether this transistor is one of two in a row that are never on together, because the package of the chip that drives both says so.
    /// What else is switched to the place between the two ends that.
    fn kept_apart(&self, valve: usize) -> bool {
        // Never both high says nothing of a transistor that opens at a low gate, and nothing of a gate that something else moves as well.
        let alone_at = |v: &Valve, pin: usize, chip: (UnitId, PartId)| {
            let lifts = |w: &Way| w.to == v.gate && w.from != v.gate && w.from != v.source && w.from != GROUND && w.from != pin;
            let other = |r: &Resistor| {
                let far = r.ends[usize::from(r.ends[0] == v.gate)];
                r.ends.contains(&v.gate) && far != pin && self.apart.iter().any(|a| a.chip == chip && a.pair.contains(&far))
            };
            !self.driven_far(v.gate, chip)
                && self.still(v.gate, chip, &[v.source])
                && !self.ways[0].iter().any(|w| w.one_way() && w.part != chip && lifts(w))
                && !self.resistors.iter().any(other)
        };
        let gate_of = |v: usize, pin: usize, chip: (UnitId, PartId)| {
            let v = &self.valves[v];
            let through = |r: &Resistor| r.ends.contains(&v.gate) && r.ends.contains(&pin) && r.ohms <= GATE_OHMS;
            v.kind == ValveKind::Above && (v.gate == pin || self.resistors.iter().any(through)) && alone_at(v, pin, chip)
        };
        let ways = |v: usize| self.ways[0].iter().filter(move |w| w.valves[..] == [v]).flat_map(|w| [w.from, w.to]);
        self.apart.iter().filter(|a| !a.unless.is_some_and(|[a, b]| self.joined(a, b))).any(|Apart { pair, chip, .. }| {
            let ours = |v: usize| pair.iter().any(|pin| gate_of(v, *pin, *chip));
            let Some(other) = pair.iter().position(|pin| gate_of(valve, *pin, *chip)).map(|i| pair[1 - i]) else { return false };
            let ends: BTreeSet<usize> = ways(valve).filter(|k| *k != GROUND && !self.sure.contains(k)).collect();
            let between = (0..self.valves.len()).filter(|v| *v != valve && gate_of(*v, other, *chip)).flat_map(ways);
            let alone = |k: usize| self.ways[0].iter().filter(|w| w.from == k || w.to == k).all(|w| w.valves.iter().all(|v| ours(*v)));
            between.into_iter().any(|k| ends.contains(&k) && alone(k))
        })
    }

    /// Whether two nodes are one, or a resistor so small that it counts as a wire lies between them.
    fn joined(&self, a: usize, b: usize) -> bool {
        a == b || self.resistors.iter().any(|r| r.ohms <= GATE_OHMS && r.ends.contains(&a) && r.ends.contains(&b))
    }

    fn volts_at(&self, node: usize) -> f64 {
        let has = || self.has.get(&node).copied().unwrap_or_else(|| self.highest());
        self.named.get(&node).map_or_else(has, |v| v * RAIL)
    }

    /// Volts that are lost between a supply and what hangs on it through a part of so many ohms, and whether that counts on the part to give way.
    fn loses(&self, from: usize, to: usize, ohms: f64, part: (UnitId, PartId)) -> Loss {
        let (siemens, chips) = self.drawn(to, from, None, false);
        let volts = if from == GROUND { self.volts_at(to) } else { self.volts_at(from) };
        let load = if siemens.is_finite() { volts * siemens / (1.0 + ohms * siemens) } else { f64::INFINITY };
        // What lies before it has given way before.
        let gives = self.bears.get(&from).copied().unwrap_or_else(|| self.outside_gives());
        let bears = self.lines.get(&part).copied().unwrap_or(f64::INFINITY).min(gives);
        let amps = load + CHIP_AMPS * chips;
        let volts = if amps.min(bears).is_infinite() { volts } else { (amps.min(bears) * ohms).min(volts) };
        Loss { volts, bears, burns: (bears < gives && bears < amps).then_some(part) }
    }

    /// Amperes that all supplies outside together can give; without a limit if one of them does not say.
    fn outside_gives(&self) -> f64 {
        let of = |part: &(UnitId, PartId)| self.gives.iter().find(|(.., of)| of == part).map_or(f64::INFINITY, |(_, amps, _)| SURGE * amps);
        self.powers.iter().map(of).sum()
    }

    /// Supplies outside that pins and firmware can short, or ask for more than they are made for, and lines that they can burn.
    fn overloaded(&self) -> BTreeSet<(UnitId, PartId)> {
        let weak = |(node, amps, _): &&(usize, f64, _)| {
            let (siemens, chips) = self.drawn(*node, usize::MAX, None, false);
            siemens * self.volts_at(*node) + CHIP_AMPS * chips > *amps
        };
        self.gives.iter().filter(weak).map(|(.., part)| *part).chain(self.burns.iter().copied()).collect()
    }

    /// What has a voltage whatever firmware does: the way from a supply outside goes through nothing that switches, and nothing draws so much
    /// that too little is left.
    fn feed_surely(&mut self) {
        loop {
            let mut found = Vec::new();
            let enough = |from: usize, to: usize, ohms: f64, part: (UnitId, PartId)| {
                let lost = self.loses(from, to, ohms, part);
                (lost.volts <= SAGS * self.volts_at(from)).then_some(([from, to], self.dropped(from), Some(lost)))
            };
            let new =
                |from: usize, to: usize| self.sure.contains(&from) && !self.sure.contains(&to) && !self.weak.contains(&to) && to != GROUND;
            for r in self.resistors.iter().filter(|r| r.holds && r.low.is_none() && r.ohms <= IN_LINE_OHMS) {
                for (from, to) in [(r.ends[0], r.ends[1]), (r.ends[1], r.ends[0])] {
                    if new(from, to) {
                        found.extend(enough(from, to, r.ohms, r.part));
                    }
                }
            }
            for w in self.ways[0].iter().filter(|w| w.valves.is_empty() && new(w.from, w.to)) {
                match w.diode {
                    // One that may be there feeds nothing for sure, and neither does one that has to break down first.
                    Some(d) if d.guess || d.cold > COLD_DROP => {}
                    // Nor one within a chip that passes on its supply: a datasheet that names it promises nothing of what comes through.
                    Some(_) if self.feeders.iter().any(|f| f.part == w.part) => {}
                    Some(d) => {
                        let gone = self.dropped(w.from) + d.volts(FEEDS_AMPS);
                        let left = enough(w.from, w.to, d.ohms.max(DIODE_OHMS), w.part).filter(|_| gone <= DROPS * self.volts_at(w.from));
                        found.extend(left.map(|(ends, _, lost)| (ends, gone, lost)));
                    }
                    None if self.outside.contains(&w.part) => found.push(([w.from, w.to], self.dropped(w.from), None)),
                    None => {}
                }
            }
            if found.is_empty() {
                return self.stand();
            }
            for ([from, at], gone, lost) in found {
                let volts = self.volts_at(from);
                // Behind a diode the chips have to have enough for what their packages say of them.
                if gone > 0.0 && volts / RAIL - gone < self.needs.get(&at).copied().unwrap_or(0.0) {
                    self.weak.insert(at);
                    continue;
                }
                self.has.entry(at).or_insert(volts);
                self.dropped.entry(at).or_insert(gone);
                let bears = lost.as_ref().map(|l| l.bears).or_else(|| self.bears.get(&from).copied());
                if let Some(bears) = bears.filter(|_| !self.bears.contains_key(&at)) {
                    self.bears.insert(at, bears);
                }
                self.burns.extend(lost.and_then(|l| l.burns));
                self.sure.insert(at);
            }
        }
    }

    /// What diodes have taken off the supply of a node on the way to it.
    fn dropped(&self, node: usize) -> f64 {
        self.dropped.get(&node).copied().unwrap_or(0.0)
    }

    /// What has another voltage because the button is pressed: the wire that it opens, and all that hangs on that by resistors, by
    /// transistors and by the inputs of chips, up to supplies and ground.
    fn told_by_the_button(&self) -> BTreeSet<usize> {
        let ends = |k: usize| k == GROUND || self.stands(k) || self.sure.contains(&k);
        let mut told: BTreeSet<usize> = self.let_go.iter().copied().filter(|k| !ends(*k)).collect();
        loop {
            let hears = |v: &usize| told.contains(&self.valves[*v].gate);
            let by_resistors = self.resistors.iter().filter(|r| r.ends.iter().any(|k| told.contains(k))).flat_map(|r| r.ends);
            let by_ways = self.ways[0].iter().filter(|w| w.valves.iter().any(&hears)).flat_map(|w| [w.from, w.to]);
            let by_chips = self.sources.iter().filter(|s| s.low.iter().chain(&s.high).chain(&s.valve).any(&hears)).map(|s| s.at);
            let more: Vec<usize> = by_resistors.chain(by_ways).chain(by_chips).filter(|k| !ends(*k) && !told.contains(k)).collect();
            if more.is_empty() {
                return told;
            }
            told.extend(more);
        }
    }

    /// Whether the button lets go of a node.
    fn is_let_go(&self, node: usize) -> bool {
        if node == GROUND || self.sure.contains(&node) {
            return false;
        }
        let near = self.beside(node, |k| self.sure.contains(&k) || k == GROUND, &[]);
        near.iter().any(|k| self.let_go.contains(k) && *k != GROUND && !self.sure.contains(k))
    }

    /// A chip with an input that the button lets go of may well be off then, although its package has no word for that. So what it gives
    /// makes no error, but a doubt.
    fn leave_out_what_nobody_says(&mut self, m: &Machine) {
        let switched = |f: &&Feeder| {
            let p = &m.design(f.part.0).parts[f.part.1];
            let words = p.options.keys().any(|k| [LOW_WHILE_LOW, INVERTS, OPEN_WHILE_LOW, OPEN_WHILE_HIGH].contains(&k.as_str()));
            let said = words || p.elements.iter().any(|e| e.kind == ElementKind::Ldo && matches!(e.nodes[3], Node::Pin(_)));
            // A pin at the same wire is stronger than what the button leaves.
            !said && f.inputs.iter().any(|n| self.is_let_go(*n) && !self.driven_far(*n, f.part))
        };
        let off: BTreeSet<(UnitId, PartId)> = self.feeders.iter().filter(switched).map(|f| f.part).collect();
        self.ways[0].retain(|w| w.add <= 0.0 || !off.contains(&w.part));
        self.sources.retain(|s| s.most.is_none() || !off.contains(&(s.pin.0, s.pin.1.part)));
        self.unknown.extend(
            self.feeders
                .iter()
                .filter(|f| off.contains(&f.part))
                .flat_map(|f| f.outputs.iter().chain(&f.feeds).chain(&f.others))
                .map(|k| [*k; 2]),
        );
    }

    /// What supplies hold, and what is joined with it by wires and by a few ohms at which next to nothing is lost.
    fn stand(&mut self) {
        loop {
            let mut found = Vec::new();
            let lost =
                |k: usize| if k == GROUND { Some(0.0) } else { self.firm.contains(&k).then(|| self.lost.get(&k).copied().unwrap_or(0.0)) };
            let wires =
                self.ways[0].iter().filter(|w| self.outside.contains(&w.part) && w.diode.is_none() && w.valves.is_empty() && w.add == 0.0);
            for [a, b] in self.rails.iter().copied().chain(wires.map(|w| [w.from, w.to])) {
                for (from, to) in [(a, b), (b, a)] {
                    if let (Some(before), None) = (lost(from), lost(to)) {
                        found.push((to, before));
                    }
                }
            }
            let few =
                self.resistors.iter().filter(|r| r.holds && r.low.is_none() && r.ohms <= IN_LINE_OHMS && !self.windings.contains(&r.ends));
            for r in few {
                for (from, to) in [(r.ends[0], r.ends[1]), (r.ends[1], r.ends[0])] {
                    if let (Some(before), None) = (lost(from), lost(to)) {
                        // What a shunt to ground never has more of is known, and J021 tells it.
                        let shunt = self.shunts.get(&to).filter(|_| from == GROUND).copied().unwrap_or(f64::INFINITY);
                        let more = self.loses(from, to, r.ohms, r.part).volts.min(shunt);
                        if before + more <= ASLEEP {
                            found.push((to, before + more));
                        }
                    }
                }
            }
            if found.is_empty() {
                return;
            }
            for (at, lost) in found {
                if self.firm.insert(at) {
                    self.lost.insert(at, lost);
                }
            }
        }
    }

    /// What regulators and transistors pass on whose inputs nothing moves.
    fn feed_through_chips(&mut self) {
        loop {
            let before = (self.sure.len(), self.firm.len());
            let doubts = RefCell::new(BTreeSet::new());
            let trusted = |t: Trust| match t {
                Trust::Yes => true,
                Trust::Doubt(why) => {
                    doubts.borrow_mut().insert(why);
                    !self.strict
                }
                Trust::No => false,
            };
            let steady: Vec<&Feeder> = self.feeders.iter().filter(|f| self.steady(f)).collect();
            // One whose inputs keep it off holds nothing, and then such a pin moves what it feeds.
            let alive = |f: &Feeder, n: usize| {
                !self.sure.contains(&n) && !self.driven(n, f) && trusted(self.is_on(f)) && trusted(self.bears_it(n, f.part, f.limit))
            };
            let fed: Vec<usize> = steady.iter().flat_map(|f| f.feeds.iter().copied().filter(|n| alive(f, *n))).collect();
            let mut more = fed.clone();
            let on = |w: &Way| {
                let v = &self.valves[w.valves[0]];
                let drives = |f: &&&Feeder| f.outputs.contains(&v.gate) && self.left_alone(v.gate, f.part);
                self.conducts_surely(v, w.from) || steady.iter().find(drives).is_some_and(|f| trusted(self.opens(f, v, w.from)))
            };
            let transistor = |w: &&Way| matches!(w.valves[..], [v] if matches!(self.valves[v].kind, ValveKind::Above | ValveKind::Below));
            let passes = |w: &&Way| {
                w.diode.is_none()
                    && self.sure.contains(&w.from)
                    && !(self.sure.contains(&w.to) && self.firm.contains(&w.to))
                    && transistor(w)
                    && self.fed_by_one(w.to, w.part)
                    && on(w)
                    && trusted(self.bears_it(w.to, w.part, f64::INFINITY))
            };
            let passed: Vec<&Way> = self.ways[0].iter().filter(passes).collect();
            more.extend(passed.iter().map(|w| w.to));
            let holds = |w: &&&Way| self.firm.contains(&w.from) && self.calm(w.to, w.part).is_some();
            let mut firm: Vec<usize> = passed.iter().filter(holds).map(|w| w.to).collect();
            // Whatever is not known to be linear switches.
            firm.extend(fed.into_iter().filter(|k| self.linear.contains(k) && !self.switching.contains(k)));
            self.doubts.extend(doubts.into_inner());
            self.firm.extend(firm);
            self.sure.extend(more.into_iter().filter(|n| *n != GROUND));
            self.feed_surely();
            if (self.sure.len(), self.firm.len()) == before {
                return;
            }
        }
    }

    /// The least that a node has which supplies and resistors set.
    fn at_least(&self, node: usize, part: (UnitId, PartId)) -> Option<f64> {
        self.rests(node, part, |k| self.volts_at(k) / RAIL - self.dropped(k))
    }

    /// Whether an input of a chip has at least what its package calls high.
    fn hears_high(&self, f: &Feeder, input: usize) -> bool {
        let supply = f.fed.iter().map(|n| self.volts_at(*n)).fold(0.0, f64::max);
        let mut asks = f.inputs.iter().zip(&f.highs).filter(|(n, _)| **n == input).filter_map(|(_, high)| *high).peekable();
        match self.at_least(input, f.part) {
            Some(volts) if asks.peek().is_some() => asks.all(|high| volts >= high.at(supply)),
            // Something that nobody has worked out sets it as well, a diode that conducts for instance: that may be too little.
            None if asks.peek().is_some() => false,
            _ => self.surely_high(input),
        }
    }

    /// Whether what sets the inputs of a chip switches it on.
    fn is_on(&self, f: &Feeder) -> Trust {
        for n in &f.inputs {
            let volts = self.at_least(*n, f.part);
            let is_high = self.hears_high(f, *n);
            if !is_high && f.enables.contains(n) && volts.is_some_and(|v| v < ASLEEP) {
                return Trust::No;
            }
            if !is_high {
                let what = f.feeds.first().map_or("a gate", |k| &self.names[*k]);
                let why =
                    if *n == GROUND { "with an input at ground".into() } else { format!("while {} is not surely high", self.names[*n]) };
                return Trust::Doubt(format!("the chip that feeds {what} is off {why}"));
            }
        }
        Trust::Yes
    }

    /// Whether what a chip gives to a gate opens the transistor behind it, which has its source or its supply at `from`.
    fn opens(&self, f: &Feeder, v: &Valve, from: usize) -> Trust {
        let enough = |volts: f64| if volts > SURELY_ON / SURELY_OFF * v.threshold { Trust::Yes } else { Trust::No };
        let above = v.kind == ValveKind::Above;
        let high = |n: &usize| self.hears_high(f, *n);
        let source = self.volts_at(from);
        let gives = f.fed.iter().map(|n| self.volts_at(*n) / RAIL - self.dropped(*n)).fold(f64::INFINITY, f64::min);
        match f.says.iter().find(|(out, ..)| *out == v.gate) {
            Some((_, inputs, true)) if inputs.iter().all(high) => {
                if above {
                    Trust::No
                } else {
                    enough(source / RAIL - self.dropped(from))
                }
            }
            Some((_, inputs, true)) if inputs.iter().all(|n| self.rests_at(*n, f.part).is_some_and(|v| v < ASLEEP)) => {
                if above {
                    enough(gives - source)
                } else {
                    Trust::No
                }
            }
            Some((_, inputs, false)) if inputs.iter().any(|n| self.rests_at(*n, f.part).is_some_and(|v| v < ASLEEP)) => {
                if above {
                    Trust::No
                } else {
                    enough(source / RAIL - self.dropped(from))
                }
            }
            Some((_, _, false)) if f.inputs.iter().all(high) => {
                if above {
                    enough(gives - source)
                } else {
                    Trust::No
                }
            }
            Some(_) => Trust::No,
            None if !f.inputs.iter().all(high) => Trust::No,
            // A pump that the package tells of is there for such a gate.
            None if above && self.ways[0].iter().any(|w| w.part == f.part && w.to == v.gate && w.add > 0.0) => Trust::Yes,
            None => Trust::Doubt(format!("the chip at {} does not open the transistor there", self.names[v.gate])),
        }
    }

    /// Whether what feeds a node, and gives so many amperes at the most, can bear all that firmware can switch to it.
    fn bears_it(&self, node: usize, part: (UnitId, PartId), limit: f64) -> Trust {
        if node == GROUND {
            return Trust::Yes;
        }
        if self.drawn(node, usize::MAX, Some(part), false).0.is_infinite() {
            return Trust::No;
        }
        let (siemens, _) = self.drawn(node, usize::MAX, Some(part), true);
        if siemens.is_infinite() {
            return Trust::Doubt(format!("transistors in a row join {} with ground", self.names[node]));
        }
        let amps = siemens * self.volts_at(node);
        if amps > limit {
            let (amps, limit) = (format_si(amps, Unit::Ampere), format_si(limit, Unit::Ampere));
            return Trust::Doubt(format!("{} has to give {amps} and what feeds it no more than {limit}", self.names[node]));
        }
        Trust::Yes
    }

    /// Whether something other than this chip moves what it feeds: a pin of another one right there, and, unless the chip surely is on, one behind
    /// resistors as well.
    fn driven(&self, node: usize, f: &Feeder) -> bool {
        let joined = |at: usize| at == node || self.resistors.iter().any(|r| !r.holds && r.ends.contains(&at) && r.ends.contains(&node));
        let pins = self.sources.iter().filter(|s| s.pushes && s.most == Some(0.0) && (s.pin.0, s.pin.1.part) != f.part);
        pins.into_iter().any(|s| joined(s.at)) || !f.inputs.iter().all(|n| self.surely_high(*n)) && self.driven_far(node, f.part)
    }

    /// Whether a pin of another part or a transistor brings a node a voltage, through resistors too.
    fn driven_far(&self, node: usize, part: (UnitId, PartId)) -> bool {
        let near = self.beside(node, |n| self.stands(n) || self.sure.contains(&n), &[]);
        // Who lives on it alone does not bring it back.
        let other = |s: &&Source| s.pushes && s.most.is_some() && (s.pin.0, s.pin.1.part) != part && s.fed != [node];
        // Neither does a transistor to ground.
        let open = |n: usize| near.contains(&n) && (n == node || !self.stands(n) && !self.sure.contains(&n));
        let lifts = |w: &&Way| !w.valves.is_empty() && w.part != part && open(w.to) && w.from != GROUND && !near.contains(&w.from);
        self.sources.iter().filter(other).any(|s| near.contains(&s.at)) || self.ways[0].iter().any(|w| lifts(&w))
    }

    /// Whether resistors hold a node at supplies that are there, and none at ground.
    fn surely_high(&self, node: usize) -> bool {
        let near = self.beside(node, |n| self.sure.contains(&n) || n == GROUND, &[]);
        self.sure.contains(&node) || !near.contains(&GROUND) && near.iter().any(|n| self.sure.contains(n))
    }

    /// All that resistors, whatever they have, and ways that nothing shuts join with a node, up to those where it ends.
    fn beside(&self, node: usize, ends: impl Fn(usize) -> bool, without: &[usize]) -> BTreeSet<usize> {
        let mut near = BTreeSet::from([node]);
        let mut queue = vec![node];
        let known = |w: &&Way| w.valves.is_empty() && w.diode.is_none_or(|d| !d.guess && d.cold <= COLD_DROP) && w.add == 0.0;
        while let Some(n) = queue.pop() {
            let ways = self.ways[0].iter().filter(known).map(|w| [w.from, w.to]);
            let joined = ways.chain(self.resistors.iter().filter(|r| !r.leaks).map(|r| r.ends));
            let joined = joined.filter(|of| of.contains(&n) && !(without.len() == 2 && of.iter().all(|k| without.contains(k))));
            for k in joined.map(|of| of[usize::from(of[0] == n)]).collect::<Vec<_>>() {
                if near.insert(k) && !ends(k) {
                    queue.push(k);
                }
            }
        }
        near
    }

    fn steady(&self, f: &Feeder) -> bool {
        f.fed.iter().all(|n| self.sure.contains(n))
            // What the button lets go of may be what switches it off.
            && !f.inputs.iter().chain(&f.others).any(|n| self.is_let_go(*n))
            && f.inputs.iter().all(|n| self.settled(*n, f.part))
            && f.others.iter().all(|n| self.only_looks(*n, f, None))
    }

    /// Whether no capacitor brings a node what something else does, but for this part and what it knows.
    fn still(&self, node: usize, part: (UnitId, PartId), known: &[usize]) -> bool {
        let quiet = |other: usize| self.stands(other) || known.contains(&other);
        let at = self.stores.iter().filter(|(ends, of)| *of != part && ends[0] != ends[1] && ends.contains(&node));
        at.map(|(ends, _)| ends[usize::from(ends[0] == node)]).all(quiet)
    }

    /// Whether no other part than this one drives a node or switches something to it.
    fn left_alone(&self, node: usize, part: (UnitId, PartId)) -> bool {
        let moves = |w: &Way| (w.from == node || w.to == node) && w.part != part && !self.leads_to_rest(w, node);
        self.sure.contains(&node) || node == GROUND || self.untouched(node, part) && !self.ways[0].iter().any(moves)
    }

    /// Whether what is behind a diode stays where it is, so that nothing comes through it that moves a node.
    fn leads_to_rest(&self, w: &Way, node: usize) -> bool {
        let other = if w.from == node { w.to } else { w.from };
        w.one_way() && (other == GROUND || self.sure.contains(&other))
    }

    /// What nothing but resistors, supplies that are there and ground give a node. None if something else has a say.
    fn rests_at(&self, node: usize, part: (UnitId, PartId)) -> Option<f64> {
        self.rests(node, part, |k| self.volts_at(k))
    }

    /// The same with so many volts at each supply.
    fn rests(&self, node: usize, part: (UnitId, PartId), supply: impl Fn(usize) -> f64) -> Option<f64> {
        let held = |k: usize| if k == GROUND { Some(0.0) } else { self.sure.contains(&k).then(|| supply(k)) };
        if let Some(volts) = held(node) {
            return Some(volts);
        }
        self.settled(node, part).then_some(())?;
        let there = |r: &&Resistor| r.holds && r.low.is_none();
        let mut near = vec![node];
        let mut i = 0;
        while let Some(n) = near.get(i).copied() {
            for r in self.resistors.iter().filter(there).filter(|r| r.ends.contains(&n)) {
                let other = r.ends[usize::from(r.ends[0] == n)];
                if held(other).is_none() && !near.contains(&other) {
                    near.push(other);
                }
            }
            i += 1;
        }
        let mut net = Net::new(near.len());
        let place = |k: usize| near.iter().position(|n| *n == k);
        for r in self.resistors.iter().filter(there).filter(|r| r.ends[0] != r.ends[1]) {
            let siemens = 1.0 / r.ohms.max(1e-3);
            match (place(r.ends[0]), place(r.ends[1])) {
                (Some(a), Some(b)) => [(a, b), (b, a)].into_iter().for_each(|(a, b)| net.join(a, b, siemens)),
                (Some(a), None) => net.hold(a, held(r.ends[1])?, siemens),
                (None, Some(b)) => net.hold(b, held(r.ends[0])?, siemens),
                (None, None) => {}
            }
        }
        let volts = net.volts()?;
        let at = |k: usize| place(k).map(|i| volts[i]).or(held(k));
        let conducts = |w: &&Way| {
            let drop = w.diode.map_or(-w.add, |d| d.cold);
            at(w.from).zip(at(w.to)).is_some_and(|(from, to)| from - to > drop)
        };
        let touches = |w: &&Way| w.one_way() && (near.contains(&w.from) || near.contains(&w.to));
        (!self.ways[0].iter().filter(touches).any(|w| conducts(&w))).then_some(volts[0])
    }

    /// Whether a transistor passes on all that comes to it, as far as resistors and supplies tell.
    fn conducts_surely(&self, v: &Valve, from: usize) -> bool {
        let Some((gate, least)) = self.rests_at(v.gate, v.part).zip(self.at_least(v.gate, v.part)) else { return false };
        let source = self.volts_at(from);
        // Either may hang on its supply through diodes, and then nobody knows how much of that they take.
        let above = match v.kind {
            ValveKind::Above => (gate - source).min(least - source / RAIL),
            _ => (source - gate).min(source / RAIL - self.dropped(from) - least),
        };
        above > SURELY_ON / SURELY_OFF * v.threshold
    }

    /// Whether nothing but this part gives a node anything or pulls at it. The supply pin of a chip does neither, and what the
    /// node gives to others counts as its load elsewhere.
    fn fed_by_one(&self, node: usize, part: (UnitId, PartId)) -> bool {
        let pulls = self.drains.iter().any(|(k, _)| *k == node);
        let idle = |s: &Source| s.most.is_none() && s.least == 0.0 && !pulls;
        self.still(node, part, &[])
            && self.sources.iter().all(|s| s.at != node || (s.pin.0, s.pin.1.part) == part || idle(s))
            && self.ways[0].iter().all(|w| w.to != node || w.part == part || w.one_way())
    }

    /// The same of a node that is fed already.
    fn untouched(&self, node: usize, part: (UnitId, PartId)) -> bool {
        self.still(node, part, &[])
            && self.sources.iter().all(|s| s.at != node || (s.pin.0, s.pin.1.part) == part)
            && self.ways[0].iter().all(|w| w.from != node && w.to != node || w.part == part || w.one_way())
    }

    /// Whether nobody tells a chip anything at such a pin: no other pin gives it a voltage, not through resistors either, and
    /// no transistor pulls at it but those that it holds itself. What the chip makes, and `end`, it knows anyway.
    fn only_looks(&self, node: usize, f: &Feeder, end: Option<usize>) -> bool {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        while let Some(n) = queue.pop() {
            if self.sure.contains(&n) || n == GROUND || Some(n) == end || f.feeds.contains(&n) {
                continue;
            }
            let own = |w: &Way| {
                w.part == f.part
                    || self.leads_to_rest(w, n)
                    || w.one_way() && f.feeds.contains(&if w.from == n { w.to } else { w.from })
                    || !w.valves.is_empty() && w.valves.iter().all(|v| f.outputs.contains(&self.valves[*v].gate))
            };
            let known: Vec<usize> = f.feeds.iter().copied().chain(end).collect();
            if !self.still(n, f.part, &known)
                || self.sources.iter().any(|s| s.at == n && (s.pin.0, s.pin.1.part) != f.part)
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
        self.calm(node, part) == Some(true)
    }

    /// None if something but supplies that are there, ground, resistors and this part sets a node, and else whether one of these does.
    fn calm(&self, node: usize, part: (UnitId, PartId)) -> Option<bool> {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        let mut fed = false;
        while let Some(n) = queue.pop() {
            if self.sure.contains(&n) || n == GROUND {
                fed = true;
                continue;
            }
            if !self.left_alone(n, part) {
                return None;
            }
            for r in self.resistors.iter().filter(|r| r.ends.contains(&n)) {
                // One that may be there or not is moved by something.
                if !r.holds || r.low.is_some() {
                    let still = r.low.is_none() && r.ends.iter().any(|e| *e != n && (self.sure.contains(e) || *e == GROUND));
                    if r.part == part || still {
                        continue;
                    }
                    return None;
                }
                let other = r.ends[usize::from(r.ends[0] == n)];
                if seen.insert(other) {
                    queue.push(other);
                }
            }
        }
        Some(fed)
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
        // A chip looks at everything from its own ground pin, and that one may hang on something that a contact opens.
        let feet: BTreeSet<usize> = (0..pins.len()).filter(|i| def.pins[*i].kind == PinKind::Ground).map(|i| pins[i]).collect();
        let feet: Vec<usize> = feet.into_iter().filter(|n| *n != ground).collect();
        let ground = feet.first().copied().unwrap_or(ground);
        self.ground = ground;
        let mut inputs = BTreeMap::new();
        let held = self.held(p, def, id, &pins, |i| supplies[i].or(only), &mut inputs);
        let between = self.between(p, def, id, &pins, |i| supplies[i].or(only), &mut inputs);
        let before = self.pumps.len();
        let pumped = self.pumped(m, p, def, id, &pins, &fed);
        let lifted: Vec<(BTreeSet<usize>, usize)> = self.pumps[before..].to_vec();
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
        let sealed = if def.class == PartClass::Harness { sealed(def, &p.elements) } else { Vec::new() };
        for source in &sealed {
            let battery = source.elements.iter().any(|i| p.elements[*i].kind == ElementKind::Battery);
            for pin in &source.outputs {
                touched.insert(*pin);
                // What it is bought for or set to may be more than its net is named for.
                let said = p.params.values().filter(|q| q.unit == Unit::Volt).map(|q| q.value).fold(0.0, f64::max);
                let volts = p.pins[*pin].and_then(|n| d.nets[n].volts).map(|v| if v < 0.0 { v } else { v.max(said) });
                let volts = volts.or(def.pins[*pin].operating.map(|r| r.max));
                let most = volts.map_or(ANY_VOLTS, |v| v * if battery { FULL } else { RAIL });
                if volts.is_some() {
                    let text = format!("{} gives no more than {}", m.part_name(unit, part), format_si(most, Unit::Volt));
                    self.assumed.insert(text);
                }
                let below = source.ground.map_or(ground, |i| pins[i]);
                let least = if volts.is_some() { most.min(0.0) } else { -ANY_VOLTS };
                self.supply(m, [pins[*pin], below], (least, most.max(0.0)), id, &[], [true, true]);
            }
        }
        if let Some(Fault::Solder(u, p, [a, b])) = fault
            && (u, p) == id
        {
            self.both(pins[a], pins[b], id, &[]);
        }
        let sealed: BTreeSet<usize> = sealed.into_iter().flat_map(|source| source.elements).collect();
        for e in p.elements.iter().enumerate().filter(|(i, _)| !sealed.contains(i)).map(|(_, e)| e) {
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
            if broken && matches!(e.kind, ElementKind::Diode | ElementKind::Capacitor) {
                self.both(ends[0], ends[1], id, &[]);
            }
            let bound = e.bind.get("closed").is_some_and(|s| s == "pressed");
            let first = self.ways[0].len();
            let sourced = self.sources.len();
            // What drives a pin that has a supply of its own has that one.
            let own = e.nodes.first().and_then(|n| if let Node::Pin(i) = n { supplies[*i] } else { None });
            let fed = own.map_or_else(|| fed.clone(), |n| vec![n]);
            self.element(m, e, &ends, id, &fed, pressed.filter(|_| hands <= 1 || bound));
            // What the package says about two pins is true for all that joins them, but for diodes, and for a transistor whose gate comes
            // out of the chip and has something on it that may be stronger than the chip.
            let gate = matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos).then(|| &e.nodes[1]);
            let beyond =
                |k: usize| gate.is_some_and(|g| matches!(g, Node::Pin(i) if pins[*i] != self.valves[k].gate && !left_to_it(d, part, *i)));
            for (joined, valve) in &between {
                // Another contact between the same nets is another one.
                let between = joined.iter().all(|pin| e.nodes.iter().any(|n| matches!(n, Node::Pin(i) if i == pin)));
                if !between || beyond(*valve) {
                    continue;
                }
                let [a, b] = joined.map(|pin| pins[pin]);
                if e.kind == ElementKind::Ldo && BTreeSet::from([ends[0], ends[1]]) == BTreeSet::from([a, b]) {
                    self.sources[sourced..].iter_mut().for_each(|s| s.low.push(*valve));
                }
                let joins = |w: &Way| w.diode.is_none() && BTreeSet::from([w.from, w.to]) == BTreeSet::from([a, b]);
                self.ways[0][first..].iter_mut().filter(|w| joins(w)).for_each(|w| w.valves.push(*valve));
            }
        }
        // A pump takes more from what it lives on than it gives, so nothing of it lifts that. A resistor in the chip that its program changes
        // stands here as a wire, and is no pump.
        let of = |e: &Element| {
            let at = |n: &Node| match n {
                Node::Pin(i) => Some(pins[*i]),
                Node::Internal(x) => spots.get(&Spot::Inside(unit, part, x)).copied(),
            };
            let wire = e.kind == ElementKind::Resistor
                && !lifted.iter().any(|(outputs, _)| e.nodes.iter().filter_map(at).any(|k| outputs.contains(&k)));
            if let ([a, b], true) = (&e.nodes[..], wire) { at(a).zip(at(b)) } else { None }
        };
        let wires: BTreeSet<[usize; 2]> = p.elements.iter().filter_map(of).flat_map(|(a, b)| [[a, b], [b, a]]).collect();
        for (outputs, above) in &lifted {
            let own = |k: &usize| outputs.contains(k) || !pins.contains(k);
            self.ways[0]
                .retain(|w| w.part != id || w.to != *above || w.diode.is_some() || !own(&w.from) || wires.contains(&[w.from, w.to]));
            self.resistors.retain(|r| r.part != id || !r.ends.contains(above) || !r.ends.iter().any(|k| outputs.contains(k)));
        }
        if def.class == PartClass::Resistor
            && let ([a, b], Some(watts)) = (&pins[..], def.ratings.watts)
            && let Some(far) = [(a, b), (b, a)].into_iter().find(|(near, _)| **near == GROUND).map(|(_, far)| *far)
        {
            let ohms: f64 = p.elements.iter().filter(|e| e.kind == ElementKind::Resistor).filter_map(|e| e.params.get("ohms")).sum();
            if ohms > 0.0 && ohms <= SHUNT_OHMS && !broken && far != GROUND {
                let volts = (BURNS * watts * ohms).sqrt();
                self.shunts.insert(far, volts);
                let (name, volts) = (m.part_name(id.0, id.1), format_si(volts, Unit::Volt));
                self.assumed.insert(format!("no more than {volts} ever stand across {name}, {BURNS} times the power that it bears"));
            }
        }
        self.living.extend(fed.iter().map(|k| (*k, id)));
        for (pin, node) in def.pins.iter().zip(&pins).filter(|(pin, _)| pin.kind == PinKind::PowerIn && def.class != PartClass::Harness) {
            let least = self.needs.entry(*node).or_insert(0.0);
            *least = pin.operating.map_or(*least, |r| least.max(r.min));
        }
        let ohms = |e: &Element| ["ohms", "dcr", "rs"].iter().find_map(|x| e.params.get(*x)).copied().unwrap_or(0.0);
        let ohms = p.elements.iter().map(ohms).fold(0.0, f64::max).max(DIODE_OHMS * f64::from(u8::from(def.class == PartClass::Diode)));
        let by_heat = def.ratings.watts.filter(|_| ohms > 0.0).map(|w| (w / ohms).sqrt());
        if let Some(amps) = def.ratings.amps.or(by_heat) {
            self.lines.insert(id, LINE_BURNS * amps);
        }
        // A plug of the world outside counts as put in, as a supply counts as switched on.
        if def.class == PartClass::Harness {
            self.outside.insert(id);
            if let Some(amps) = p.params.get("amps").map(|q| q.value).filter(|_| !broken) {
                let gives = (0..pins.len()).filter(|i| def.pins[*i].kind == PinKind::PowerOut && pins[*i] != ground);
                self.gives.extend(gives.map(|i| (pins[i], amps, id)));
                let within = |s: &Spot| matches!(s, Spot::Inside(u, p, _) if (*u, *p) == id);
                self.within.extend(spots.iter().filter(|(s, _)| within(s)).map(|(_, node)| *node));
            }
        } else if !matches!(def.class, PartClass::Mcu | PartClass::Connector | PartClass::Module) && !fed.is_empty() && !broken {
            let ldos = || p.elements.iter().filter(|e| e.kind == ElementKind::Ldo);
            let words = [(LOW_WHILE_LOW, false), (INVERTS, true)].into_iter();
            let words = words.flat_map(|(word, inverts)| listed(p, def, word).into_iter().map(move |(out, of)| (out, of, inverts)));
            let says = words
                .flat_map(|(outputs, inputs, inverts)| {
                    let inputs: Vec<usize> = inputs.into_iter().map(|i| pins[i]).collect();
                    outputs.into_iter().map(|o| (pins[o], inputs.clone(), inverts)).collect::<Vec<_>>()
                })
                .collect();
            let of = |kinds: &[PinKind]| (0..pins.len()).filter(|i| kinds.contains(&def.pins[*i].kind)).map(|i| pins[i]).collect();
            for pair in p.options.get(KEEPS_APART).map_or("", String::as_str).split(';') {
                let two = |names: &str| {
                    let at: Vec<usize> = names.split_whitespace().filter_map(|n| def.pin(n)).map(|i| pins[i]).collect();
                    <[usize; 2]>::try_from(at).ok()
                };
                let (pair, unless) = pair.split_once(':').unwrap_or((pair, ""));
                self.apart.extend(two(pair).map(|pair| Apart { chip: id, pair, unless: two(unless) }));
            }
            self.feeders.push(Feeder {
                part: id,
                fed: fed.clone(),
                inputs: of(&[PinKind::Input]),
                highs: def.pins.iter().filter(|pin| pin.kind == PinKind::Input).map(|pin| pin.vih).collect(),
                enables: ldos().filter_map(|e| if let Node::Pin(i) = e.nodes[3] { Some(pins[i]) } else { None }).collect(),
                limit: ldos().filter_map(|e| e.params.get("limit")).copied().reduce(f64::min).or(def.ratings.amps).unwrap_or(f64::INFINITY),
                says,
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
            let silent = self.small
                && pin.kind == PinKind::Passive
                && !def.turns(i)
                && !touched.contains(&i)
                && !fed.is_empty()
                && !matches!(def.class, PartClass::Connector | PartClass::Mcu);
            let gives = match pin.kind {
                _ if pumped.contains(&i) => false,
                PinKind::Output | PinKind::Bidir => true,
                PinKind::Analog => !touched.contains(&i) && (self.small || def.class == PartClass::Mcu),
                PinKind::PowerOut => !touched.contains(&i),
                _ => silent,
            };
            // It gives no more than it bears itself, and an output no more than its datasheet says.
            let bears = pin.absolute.map_or(f64::INFINITY, |r| r.max);
            let made =
                pin.operating.filter(|_| matches!(pin.kind, PinKind::Output | PinKind::Bidir)).map_or(f64::INFINITY, |r| r.max * RAIL);
            let cap = if feet.is_empty() { bears.min(made) } else { f64::INFINITY };
            let source = Source { at: pins[i], cap, pushes: pin.kind != PinKind::Analog, ..Source::none((unit, r)) };
            // The output of an isolated converter on ground: its own ground is as far below. The net of the output has no volts to say
            // how far, so the package has to.
            if pin.kind == PinKind::PowerOut && pins[i] == GROUND {
                let volts = pin.operating.or(pin.absolute).map_or(ANY_VOLTS, |r| r.max) * RAIL;
                for foot in &feet {
                    let (from, to, fed) = (*foot, GROUND, fed.clone());
                    self.ways[0].push(Way { from, to, add: volts, part: id, diode: None, valves: Vec::new(), fed });
                }
            }
            // What lifts the ground of a chip lifts its pins: through a diode, or because it drives them low.
            let lifted_by = if self.small && pin.kind != PinKind::Ground { &feet[..] } else { &[] };
            for foot in lifted_by {
                match pin.kind {
                    PinKind::Input | PinKind::PowerIn => self.diode(*foot, pins[i], id, GUESS),
                    PinKind::PowerOut => {
                        let volts = p.pins[i].and_then(|n| d.nets[n].volts).or(pin.operating.map(|r| r.max)).unwrap_or(ANY_VOLTS);
                        self.way(*foot, pins[i], volts.max(0.0) * RAIL, id, &[]);
                    }
                    _ => self.way(*foot, pins[i], 0.0, id, &[]),
                }
            }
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
                        self.resistors.push(Resistor {
                            ends: [at, pins[i]],
                            ohms: ohms / SCATTERS,
                            part: id,
                            holds: false,
                            low: None,
                            spares: None,
                            leaks: false,
                        });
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
                    self.resistors.push(Resistor { ends, ohms: ohms * SCATTERS, part: id, holds: true, low, spares: None, leaks: false });
                }
            } else if pin.kind == PinKind::PowerOut {
                // The end of a coil at a converter.
                let fed = of_chip(self);
                self.drains.push((pins[i], fed));
            } else if matches!(pin.kind, PinKind::OpenDrain | PinKind::PowerIn) {
                if pin.kind == PinKind::OpenDrain {
                    let fed = of_chip(self);
                    self.drains.push((pins[i], fed));
                }
                self.sources.push(Source { ..source });
            }
            // A pull in the chip goes up or down, and is there or not.
            if let (Some(ohms), false) = (pin.pull_ohms.filter(|x| *x > 0.0 && self.small), gives) {
                let at = self.node(spots, Spot::Pulls(unit, part, i), contact(m, id, i));
                self.resistors.push(Resistor {
                    ends: [at, pins[i]],
                    ohms: ohms / SCATTERS,
                    part: id,
                    holds: false,
                    low: None,
                    spares: None,
                    leaks: false,
                });
                let fed = of_chip(self);
                self.sources.push(Source { at, most: Some(0.0), fed, ..Source::none((unit, r)) });
            }
            // The clamps in the chip feed it from any pin, and any pin from ground.
            // Of several supplies any may be the one, unless the package says which. What a pump lifts above them
            // has none, and neither has a pin to a supply that bears less than it.
            if (pin.kind.is_digital() || pin.kind == PinKind::Analog) && !pumped.contains(&i) {
                let most = |i: usize| def.pins[i].absolute.map(|r| r.max);
                let bears_more = |to: usize| most(i).zip(most(to)).is_some_and(|(pin, supply)| pin > supply);
                let any = (0..pins.len()).filter(|to| def.pins[*to].kind == PinKind::PowerIn && (fed.len() == 1 || !bears_more(*to)));
                let far_above = |to: usize| most(i).zip(most(to)).is_some_and(|(pin, supply)| pin > FAR_ABOVE * supply);
                let any = any.filter(|to| !far_above(*to));
                let to: BTreeSet<usize> = own.map_or_else(|| any.map(|to| pins[to]).collect(), |own| BTreeSet::from([own]));
                to.into_iter().for_each(|to| self.diode(pins[i], to, id, GUESS));
            }
            // A regulator lets current back when it has no input: most have a diode there, some are one. A chip that makes
            // a voltage for itself has it towards the supply that it makes it from; which of several that is nobody says.
            if pin.kind == PinKind::PowerOut && (fed.len() == 1 || def.class == PartClass::Regulator) {
                fed.iter().for_each(|to| self.diode(pins[i], *to, id, GUESS));
            }
            // Nobody has told what is in it, so it may be a piece of wire.
            let unknown = self.small && pin.kind == PinKind::Passive && !touched.contains(&i) && !def.turns(i);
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
                drain: None,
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

    /// Pins that are joined only while an input is high, only while it is low, or while a coil has a voltage: `param open-while-low
    /// text "VIN VOUT: ON"`, `open-while-high` and `param contacts text "COM NO: COIL1 COIL2"` in the package.
    fn between(
        &mut self,
        p: &Part,
        def: &PartDef,
        id: (UnitId, PartId),
        pins: &[usize],
        supply: impl Fn(usize) -> Option<usize>,
        seen: &mut Inputs,
    ) -> Vec<([usize; 2], usize)> {
        let mut between = Vec::new();
        for (param, high) in [(OPEN_WHILE_LOW, false), (OPEN_WHILE_HIGH, true)] {
            for (ends, inputs) in listed(p, def, param) {
                if let [a, b] = ends[..] {
                    for input in inputs {
                        between.push(([a, b], self.input(id, pins, supply(input), input, high, seen)));
                    }
                }
            }
        }
        for (ends, coil) in listed(p, def, CONTACTS) {
            if let ([a, b], [from, to]) = (&ends[..], &coil[..]) {
                let threshold = p.params.get(RELEASES).map_or(LETS_GO, |q| q.value);
                between.push(([*a, *b], self.valve(id, ValveKind::Coil, pins[*from], pins[*to], threshold)));
            }
        }
        between
    }

    /// Pins that a pump of the chip lifts, and how far: `param pumps text "VCP: VM CPL CPH"` and `param pumps-by voltage 13.5V` in the
    /// package.
    fn pumped(&mut self, m: &Machine, p: &Part, def: &PartDef, id: (UnitId, PartId), pins: &[usize], fed: &[usize]) -> BTreeSet<usize> {
        let mut pumped = BTreeSet::new();
        let Some(add) = p.params.get(PUMPS_BY).map(|q| q.value) else { return pumped };
        for (outputs, others) in listed(p, def, PUMPS) {
            let Some((above, flying)) = others.split_first() else { continue };
            for o in &outputs {
                self.ways[0].push(Way {
                    from: pins[*above],
                    to: pins[*o],
                    add,
                    part: id,
                    diode: None,
                    valves: Vec::new(),
                    // It lives on what it lifts from as well, and pushes nothing below that.
                    fed: fed.iter().copied().chain([pins[*above]]).collect(),
                });
                let (name, volts) = (m.part_name(id.0, id.1), format_si(add, Unit::Volt));
                self.assumed.insert(format!("{name} lifts {} no more than {volts} above {}", def.pins[*o].name, def.pins[*above].name));
            }
            self.pumps.push((outputs.iter().map(|i| pins[*i]).collect(), pins[*above]));
            self.flying.push(flying.iter().map(|i| pins[*i]).collect());
            pumped.extend(outputs);
        }
        pumped
    }

    fn node<'a>(&mut self, spots: &mut BTreeMap<Spot<'a>, usize>, s: Spot<'a>, name: String) -> usize {
        *spots.entry(s).or_insert_with(|| {
            self.names.push(name);
            self.names.len() - 1
        })
    }

    fn valve(&mut self, part: (UnitId, PartId), kind: ValveKind, gate: usize, source: usize, threshold: f64) -> usize {
        self.valves.push(Valve { part, kind, gate, source, ground: self.ground, threshold, drain: None });
        self.valves.len() - 1
    }

    /// `pressed` for a contact of the button that is pressed, and whether that is stuck.
    fn element(&mut self, m: &Machine, e: &Element, ends: &[usize], id: (UnitId, PartId), fed: &[usize], pressed: Option<bool>) {
        let value = |name: &str| e.params.get(name).copied().unwrap_or(0.0);
        let def = m.design(id.0).def(id.1);
        // A resistance that something from outside sets may be none at all, and holds nothing.
        let known = |name: &str| !e.bind.contains_key(name) && !is_tuned(e, def, name);
        match e.kind {
            ElementKind::Capacitor => self.stores.push(([ends[0], ends[1]], id)),
            ElementKind::Resistor if known("ohms") => self.resistor(ends, value("ohms"), id),
            ElementKind::Dcmotor => {
                match known("ohms") {
                    true => self.resistor(ends, value("ohms"), id),
                    false => self.both(ends[0], ends[1], id, &[]),
                }
                self.coils.push(([ends[0], ends[1]], PinRef { part: id.1, pin: at_pin(e) }, id.0));
            }
            ElementKind::Resistor => self.both(ends[0], ends[1], id, &[]),
            ElementKind::Inductor => {
                self.resistor(ends, value("dcr"), id);
                // Those of the world outside are its wires.
                if def.class != PartClass::Harness {
                    self.coils.push(([ends[0], ends[1]], PinRef { part: id.1, pin: at_pin(e) }, id.0));
                }
            }
            ElementKind::Diode => {
                self.diode(ends[0], ends[1], id, Drop::of(e));
                let leaks = def.ratings.leaks_amps.map(|r| r.min);
                // A datasheet that says what comes through backwards and up to what voltage the diode may be used: up to there it
                // does nothing else. The resistor below lets through more at a higher voltage, a diode hardly any more.
                let rated = leaks.and(def.ratings.volts).unwrap_or(0.0);
                // Microamperes come through far below the voltage it is sold for, and nothing here says how small a load is. So
                // it takes nothing off what is behind it, and may keep back all of it and a tenth more.
                if value("bv") > 0.0 && !self.small {
                    let (from, to) = (ends[1], ends[0]);
                    self.ways[0].push(Way { from, to, add: -value("bv"), part: id, diode: None, valves: Vec::new(), fed: Vec::new() });
                } else if value("bv") > 0.0 {
                    let of = Drop::of(e);
                    // One that a program or a hand sets may keep back anything.
                    let (least, most) = limits(e, def, "bv");
                    let cold = most * RAIL + of.cold;
                    let tight = (least.max(0.0) * KNEE).max(rated);
                    self.diode(ends[1], ends[0], id, Drop { cold, tight, ..of });
                }
                let leaked = leaks.unwrap_or(0.0).max(value("is")) * WARM;
                if leaked > LEAKS && self.small {
                    let behind = e.nodes.get(1).and_then(|n| if let Node::Pin(i) = n { m.design(id.0).parts[id.1].pins[*i] } else { None });
                    let volts = behind.and_then(|n| m.design(id.0).nets[n].volts).map_or(1.0, |v| v.abs().max(1.0));
                    let ohms = volts / leaked;
                    self.resistors.push(Resistor {
                        ends: [ends[1], ends[0]],
                        ohms,
                        part: id,
                        holds: false,
                        low: None,
                        spares: None,
                        leaks: true,
                    });
                }
            }
            ElementKind::Nmos | ElementKind::Pmos => {
                let [drain, gate, source] = [ends[0], ends[1], ends[2]];
                let (kind, body) = match e.kind {
                    ElementKind::Nmos => (ValveKind::Above, (source, drain)),
                    _ => (ValveKind::Below, (drain, source)),
                };
                let valve = self.valve(id, kind, gate, source, SURELY_OFF * limits(e, def, "vto").0.max(0.0));
                // Without a number the gate follows its drain all the way.
                let [cgs, cgd] = ["cgs", "cgd"].map(value);
                self.valves[valve].drain = Some(Drain { at: drain, share: if cgs > 0.0 && cgd > 0.0 { cgd / (cgs + cgd) } else { 1.0 } });
                self.both(drain, source, id, &[valve]);
                self.diode(body.0, body.1, id, CLAMP);
            }
            ElementKind::Ldo => {
                let valve = self.valve(id, ValveKind::Above, ends[3], ends[2], SURELY_OFF * limits(e, def, "en_volts").0.max(0.0));
                // It lets through what comes to it, and no more than it is made for.
                let pin = PinRef { part: id.1, pin: at_pin(e) };
                let cap = if ends[2] == GROUND { limits(e, def, "volts").1 * RAIL } else { f64::INFINITY };
                let (at, fed) = (ends[1], vec![ends[0]]);
                // It counts from its third pin, whatever that one has.
                if ends[2] != GROUND {
                    let add = limits(e, def, "volts").1 * RAIL;
                    self.ways[0].push(Way { from: ends[2], to: at, add, part: id, diode: None, valves: vec![valve], fed: fed.clone() });
                }
                self.sources.push(Source { at, most: Some(0.0), cap, fed, valve: Some(valve), ..Source::none((id.0, pin)) });
                self.linear.insert(at);
                // Many have a diode from the output to the input, and most datasheets do not say so.
                self.diode(ends[1], ends[0], id, GUESS);
            }
            ElementKind::Switch => match pressed {
                // A contact of a button is in its other place while somebody presses it.
                Some(stuck) => {
                    if (value("closed") >= 0.5) == stuck {
                        self.resistor(ends, value("ron"), id);
                    } else {
                        self.let_go.extend([ends[0], ends[1]]);
                    }
                }
                None => {
                    self.contacts.push(([ends[0], ends[1]], fed.to_vec()));
                    self.both(ends[0], ends[1], id, &[]);
                }
            },
            ElementKind::Supply | ElementKind::Battery => {
                let (least, most) = match e.kind {
                    ElementKind::Supply => self.supplies(m, e, id),
                    // How many cells a pack has only its program knows. Full it has more than its name: a lead one on its charger
                    // 14.4 V, six cells of 22.2 V 25.2 V.
                    _ if def.behavior.is_some() => {
                        let d = m.design(id.0);
                        let net = e.nodes.first().and_then(|n| if let Node::Pin(i) = n { d.parts[id.1].pins[*i] } else { None });
                        (0.0, net.and_then(|n| d.nets[n].volts).map_or(ANY_VOLTS, |v| v * FULL))
                    }
                    _ => (0.0, e.params.iter().filter(|(k, _)| k.starts_with('v')).map(|(_, v)| *v).fold(0.0, f64::max)),
                };
                // One that a program sets, and that does not stand on ground, gives what a pin of it bears: below ground, or on top of a
                // supply if the package does not say how far it lifts it. So does one on ground whose pin has no supply of the chip as its
                // own: a pump makes more there than the chip is fed with.
                let bears = |i: usize, below: bool| match e.nodes.get(i) {
                    Some(Node::Pin(i)) => def.pins[*i].absolute.map_or(ANY_VOLTS, |r| if below { -r.min } else { r.max }),
                    _ => ANY_VOLTS,
                };
                let own_volts = !fed.is_empty()
                    && matches!(e.nodes.first(), Some(Node::Pin(i)) if def.pins[*i].kind == PinKind::Analog && def.pins[*i].supply.is_none());
                // What a motor makes while it turns is with its coils.
                let set = is_tuned(e, def, "volts")
                    && def.class != PartClass::Motor
                    && (ends[1] != self.ground || own_volts)
                    && !self.pumps.iter().any(|(of, _)| of.contains(&ends[0]));
                let most = if set { most.max(bears(usize::from(ends[0] == self.ground), ends[0] == self.ground)) } else { most };
                self.supply(
                    m,
                    [ends[0], ends[1]],
                    (least, most),
                    id,
                    fed,
                    [value("ohms") <= IN_LINE_OHMS, def.class == PartClass::Harness || !is_tuned(e, def, "volts")],
                );
                // The program of a chip sets some of them, a converter to analog for example: up to its supply.
                if !fed.is_empty() && def.behavior.is_some() {
                    let pin = PinRef { part: id.1, pin: at_pin(e) };
                    self.sources.push(Source { at: ends[0], most: Some(0.0), fed: fed.to_vec(), ..Source::none((id.0, pin)) });
                }
            }
            // How much a program lets through a part without a supply, such as a coupler, the package does not say: from nothing to all
            // that comes.
            ElementKind::Load if is_tuned(e, def, "amps") && fed.is_empty() && !self.small => {
                self.unknown.insert([ends[0], ends[1]]);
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
                    self.contacts.push(([ends[*a], ends[*b]], fed.to_vec()));
                    self.both(ends[*a], ends[*b], id, &[]);
                }
            }
            ElementKind::Pmsm => {
                for (a, b) in e.kind.ways() {
                    self.resistor(&[ends[*a], ends[*b]], 2.0 * value("ohms"), id);
                    self.coils.push(([ends[*a], ends[*b]], PinRef { part: id.1, pin: at_pin(e) }, id.0));
                }
            }
        }
    }

    /// One that is switched off or not plugged in gives nothing. `strong`: it holds what it is joined with. `there`: no program takes its volts away.
    fn supply(
        &mut self,
        m: &Machine,
        ends: [usize; 2],
        (least, most): (f64, f64),
        id: (UnitId, PartId),
        fed: &[usize],
        [strong, there]: [bool; 2],
    ) {
        for (from, to, add) in [(ends[1], ends[0], most.max(0.0)), (ends[0], ends[1], -least.min(0.0))] {
            self.ways[0].push(Way { from, to, add, part: id, diode: None, valves: Vec::new(), fed: fed.to_vec() });
        }
        if there && fed.is_empty() && most > ASLEEP && ends[0] != GROUND {
            self.sure.insert(ends[0]);
            self.has.insert(ends[0], most);
            self.powers.insert(id);
        }
        if fed.is_empty() && least < most {
            let name = m.part_name(id.0, id.1);
            self.set.extend(ends.iter().filter(|k| **k != GROUND).map(|k| (*k, name.clone())));
        }
        if fed.is_empty() && strong {
            self.rails.push(ends);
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
        if from != to && (self.small || !drop.guess) {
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
            self.resistors.push(Resistor {
                ends: [ends[0], ends[1]],
                ohms: ohms.max(1e-3),
                part,
                holds: true,
                low: None,
                spares: None,
                leaks: false,
            });
        }
    }

    /// Whether something still keeps a supply that may go away with the stop between there and gone, once these valves are all
    /// that is open: firmware that tells a chip or a transistor on the way of its current what to do, or feeds it
    /// from a pin. What comes through more than a few ohms or a diode is a leak; that nobody has looked at it is said.
    fn is_moved(&self, rail: usize, settled: &Settled) -> bool {
        let open = &settled.open;
        let fixed = |n: usize| n == GROUND || self.sure.contains(&n);
        let conducts = |w: &&Way| w.valves.iter().all(|v| open[*v]);
        // Current comes to a node from where it gets without it. No chip feeds others through what it has inside.
        let chips: BTreeSet<_> = self.feeders.iter().map(|f| f.part).collect();
        let carries = |w: &&Way| !w.one_way() && !(w.valves.is_empty() && chips.contains(&w.part)) && conducts(w);
        let gets_to = |from: usize, past: usize| {
            let mut seen = BTreeSet::from([from, past]);
            let mut queue = vec![from];
            while let Some(n) = queue.pop() {
                if self.sure.contains(&n) {
                    return true;
                }
                let ways = self.ways[0].iter().filter(|w| w.to == n && n != GROUND).filter(carries).map(|w| w.from);
                let far = self.resistors.iter().filter(|r| r.ends.contains(&n) && n != GROUND).map(|r| r.ends[usize::from(r.ends[0] == n)]);
                let chips = self.feeders.iter().filter(|f| f.feeds.contains(&n)).flat_map(|f| f.fed.iter().copied());
                queue.extend(ways.chain(far).chain(chips).filter(|k| seen.insert(*k)));
            }
            false
        };
        let mut power = BTreeSet::from([rail]);
        let mut told = Vec::new();
        let mut queue = vec![rail];
        while let Some(n) = queue.pop() {
            // Nothing feeds what it lives on itself.
            let feeders = self.feeders.iter().filter(|f| f.feeds.contains(&n) && !f.fed.contains(&n));
            let mut next: Vec<usize> = feeders.clone().flat_map(|f| f.fed.iter().copied()).collect();
            told.extend(feeders.flat_map(|f| f.inputs.iter().chain(&f.others)));
            for w in self.ways[0].iter().filter(|w| w.to == n && !w.valves.is_empty() && gets_to(w.from, n)).filter(conducts) {
                next.push(w.from);
                told.extend(w.valves.iter().map(|v| self.valves[*v].gate));
            }
            // A shunt, a fuse, a bead or a coil in the line is a piece of it.
            let pieces = self.resistors.iter().filter(|r| r.holds && r.low.is_none() && r.ohms <= IN_LINE_OHMS && r.ends.contains(&n));
            next.extend(pieces.map(|r| r.ends[usize::from(r.ends[0] == n)]).filter(|k| *k != GROUND && gets_to(*k, n)));
            // Behind a supply that is off there is nothing, and nobody makes it something.
            if next.is_empty() && !self.is_behind_the_off(n) {
                return true;
            }
            queue.extend(next.into_iter().filter(|k| !fixed(*k) && power.insert(*k)));
        }
        // Firmware moves what it likes, a chip only what it is told to. Who lives on a supply does not lift it.
        let puts = |s: &&Source, n: usize| s.at == n && s.most.is_some() && s.pushes && s.fed != [n];
        let drives = |s: &&Source, n: usize| puts(s, n) && !chips.contains(&(s.pin.0, s.pin.1.part)) && s.valve.is_none_or(|v| open[v]);
        let strong = |r: &&Resistor| r.ohms < FEW_OHMS;
        let beside = |n: usize| self.resistors.iter().filter(strong).filter(move |r| r.ends.contains(&n)).flat_map(|r| r.ends);
        if power.iter().flat_map(|n| beside(*n).chain([*n])).any(|n| self.sources.iter().any(|s| drives(&s, n))) {
            return true;
        }
        let mut seen: BTreeSet<usize> = told.iter().copied().collect();
        let mut queue = told;
        while let Some(n) = queue.pop() {
            // Whoever stays at ground says one thing only.
            if fixed(n) || power.contains(&n) || settled.high.volts[n] < SAME {
                continue;
            }
            if self.sources.iter().any(|s| drives(&s, n)) {
                return true;
            }
            let ways = self.ways[0].iter().filter(|w| w.to == n).filter(conducts);
            let gates = ways.clone().flat_map(|w| w.valves.iter().map(|v| self.valves[*v].gate));
            // What a chip puts there is what it is told.
            let makes = |f: &&Feeder| {
                f.outputs.contains(&n)
                    || self.ways[0].iter().any(|w| w.to == n && w.part == f.part)
                    || self.sources.iter().any(|s| puts(&s, n) && (s.pin.0, s.pin.1.part) == f.part)
            };
            let chips = self.feeders.iter().filter(makes).flat_map(|f| f.inputs.iter().chain(&f.others).copied());
            let far = self.resistors.iter().filter(|r| r.ends.contains(&n)).map(|r| r.ends[usize::from(r.ends[0] == n)]);
            let next: Vec<usize> = ways.map(|w| w.from).chain(gates).chain(chips).chain(far).filter(|k| seen.insert(*k)).collect();
            queue.extend(next);
        }
        false
    }

    /// The supplies of chips on this board that may go away with the stop.
    fn doubtful(&self, unit: UnitId) -> Vec<usize> {
        let nets: BTreeSet<usize> = self.nets.iter().filter(|((of, _), _)| *of == unit).map(|(_, node)| *node).collect();
        let used = self.resistors.iter().filter_map(|r| r.low.as_ref().map(|low| low.1));
        used.filter(|k| *k != GROUND && !self.sure.contains(k) && nets.contains(k)).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Whether a node had its voltage from a supply that is off.
    fn is_behind_the_off(&self, node: usize) -> bool {
        let mut seen = BTreeSet::from([node]);
        let mut queue = vec![node];
        while let Some(n) = queue.pop() {
            if self.off.contains(&n) {
                return true;
            }
            let ways = self.ways[0].iter().filter(|w| w.to == n && w.add == 0.0).map(|w| w.from);
            let pieces = self.resistors.iter().filter(|r| r.holds && r.low.is_none() && r.ohms <= IN_LINE_OHMS && r.ends.contains(&n));
            let far = pieces.map(|r| r.ends[usize::from(r.ends[0] == n)]);
            queue.extend(ways.chain(far).filter(|k| *k != GROUND && !self.sure.contains(k) && seen.insert(*k)));
        }
        false
    }

    /// Takes these supplies one by one as there and as gone. `false` if there are none, or too many, or one that somebody may
    /// keep between the two.
    fn split_board(&mut self, unit: UnitId, settled: &Settled) -> bool {
        let doubtful = self.doubtful(unit);
        if doubtful.is_empty() || doubtful.len() > RAILS || doubtful.iter().any(|k| self.is_moved(*k, settled)) {
            return false;
        }
        let of = |set: usize, bit: usize| (0..doubtful.len()).filter(|i| set >> i & 1 == bit).map(|i| doubtful[i]).collect();
        self.cases = (0..1 << doubtful.len()).map(|set| Rails { up: of(set, 0), gone: of(set, 1) }).collect();
        let names = doubtful
            .iter()
            .map(|k| format!("{} is either high enough for the chips on it or gone, whatever leaks into it", self.names[*k]));
        self.assumed.extend(names);
        true
    }

    /// The worst of all cases.
    fn settle(&self, fault: Option<Fault>) -> Settled {
        self.settle_until(fault, None, &|_| false)
    }

    /// The same, but it may end as soon as somebody has seen enough: from round to round voltages only fall. It may ask for
    /// some valves and pumps only; all others count as open, and as without a limit.
    fn settle_until(&self, fault: Option<Fault>, only: Option<&Asked>, enough: &dyn Fn(&[&Levels; 2]) -> bool) -> Settled {
        let mut all = self.cases.iter().map(|rails| self.settle_with(fault, rails, only, enough));
        let first = all.next().unwrap_or_else(|| self.settle_with(fault, &Rails::default(), only, enough));
        let mut worst = all.fold(first, |mut worst, other| {
            worst.high.worse(&other.high);
            worst.low.worse(&other.low);
            worst.open.iter_mut().zip(&other.open).for_each(|(a, b)| *a |= b);
            worst.calm.iter_mut().zip(&other.calm).for_each(|(a, b)| *a |= b);
            worst.never.iter_mut().zip(&other.never).for_each(|(a, b)| *a &= b);
            worst
        });
        if self.overrun(&worst.high) && self.overrun_by_others(fault, &worst.open) {
            // What a coil lifts was reckoned with less than there is, so nothing is known.
            worst.high.volts.iter_mut().skip(1).for_each(|v| *v = f64::INFINITY);
        }
        worst
    }

    /// Voltages with every valve open that is not proved to be shut, and which are open.
    fn settle_with(&self, fault: Option<Fault>, rails: &Rails, only: Option<&Asked>, enough: &dyn Fn(&[&Levels; 2]) -> bool) -> Settled {
        let mut open = vec![true; self.valves.len()];
        let stuck = if let Some(Fault::Valve(v)) = fault { Some(v) } else { None };
        let unfed = match fault {
            Some(Fault::Unfed(v)) => Some(self.valves[v].part),
            _ => None,
        };
        // To find what charge pumps give at the most takes long, and often it does not matter: first they give any voltage. What
        // was found with more valves open is not wrong with fewer, only higher, so it is looked for again only at the end.
        let mut caps = vec![f64::INFINITY; self.ways[0].len()];
        let mut stale = true;
        // The same with the volts by which something moves the ends of a transistor.
        let mut swings: Vec<Swing> =
            self.valves.iter().map(|v| if self.follows(v) { [Some(f64::INFINITY); 2] } else { [None; 2] }).collect();
        let mut old_swings = true;
        loop {
            let none = BTreeSet::new();
            let before = swings.clone();
            let mut state = State { open: &open, unfed, stuck, rails, loose: &none, swings: &before };
            let loose = self.loose(&state);
            state.loose = &loose;
            let high = self.bounds(Side::Up, GROUND, &state, None, &caps);
            let low = self.bounds(Side::Down, GROUND, &state, Some([&high, &high]), &[]);
            if enough(&[&high, &low]) && !self.overrun(&high) {
                return Settled { high, low, never: open.clone(), calm: self.calm_ones(&state), open };
            }
            // Many gates are looked at from the same place.
            let known = RefCell::new(BTreeMap::new());
            let far = |side: Side, from: usize, node: usize| {
                let caps = if from == GROUND && side == Side::Up { &caps[..] } else { &[] };
                let new = || self.bounds(side, from, &state, Some([&high, &low]), caps).volts;
                known.borrow_mut().entry((side as usize, from)).or_insert_with(new)[node]
            };
            let looked_at = |i: usize| open[i] && fault != Some(Fault::Valve(i)) && only.is_none_or(|only| only.valves[i]);
            let shut = |state: &State| -> Vec<usize> {
                (0..self.valves.len()).filter(|i| looked_at(*i) && self.is_shut(*i, &far, state)).collect()
            };
            let mut found = shut(&state);
            if found.is_empty() && old_swings {
                old_swings = false;
                let none = vec![[None; 2]; before.len()];
                let calm = State { swings: &none, ..state };
                let asked = |i: usize| {
                    let v = &self.valves[i];
                    // How many volts it is matters only where nothing else keeps it open, and a gate that nothing holds is lost whatever moves
                    // the rest.
                    let asks = open[i] && only.is_none_or(|only| only.valves[i] || only.calm[i]);
                    if !asks || before[i] == [None; 2] {
                        return before[i];
                    }
                    let shuts = looked_at(i) && self.is_shut(i, &far, &calm);
                    let looks = shuts || v.kind == ValveKind::Above && self.is_held(v, &state);
                    if looks { self.swung(i, &state, &high, shuts) } else { before[i] }
                };
                let again: Vec<Swing> = (0..before.len()).map(asked).collect();
                let new = State { swings: &again, ..state };
                found = shut(&new);
                let falls = self.loose(&new) != loose;
                swings = again;
                if found.is_empty() && falls {
                    continue;
                }
            }
            let shut = found;
            if shut.is_empty() {
                let again = if stale { self.lifts(&state, only) } else { caps.clone() };
                stale = false;
                if again.iter().zip(&caps).all(|(new, old)| new == old || *new > old - SAME) {
                    return Settled { high, low, never: open.clone(), calm: self.calm_ones(&state), open };
                }
                caps = again;
                old_swings = true;
                continue;
            }
            shut.iter().for_each(|i| open[*i] = false);
            stale = true;
            old_swings = true;
        }
    }

    /// `beyond`: how far a node can be above or below another one.
    fn is_shut(&self, index: usize, beyond: &impl Fn(Side, usize, usize) -> f64, state: &State) -> bool {
        let v = &self.valves[index];
        let far = |side: Side| beyond(side, v.source, v.gate);
        let held = |to: &[usize]| !self.small || self.holds(v.gate, to, state);
        match v.kind {
            ValveKind::Above | ValveKind::Below => {
                let (to, side) =
                    if v.kind == ValveKind::Above { (&[v.source, v.ground][..], Side::Up) } else { (&[v.source][..], Side::Down) };
                let jolt = jolt(v, state.swings[index]);
                jolt < v.threshold && held(to) && !self.lags(index, state) && far(side) + jolt < v.threshold
            }
            ValveKind::Coil => {
                self.alone(v, state) || self.gets_little(v, state) || far(Side::Up) < v.threshold && far(Side::Down) < v.threshold
            }
            ValveKind::LowInput => held(&[v.ground]) && beyond(Side::Up, v.ground, v.gate) < v.threshold,
            ValveKind::HighInput => self.is_high(v, state),
        }
    }

    /// Whether a capacitor keeps a gate where it was while its source goes up and down, be it through resistors.
    fn lags(&self, index: usize, state: &State) -> bool {
        let v = &self.valves[index];
        self.slow.get(&(v.gate, v.source)).is_some_and(|joints| {
            let near = joints.iter().filter(|(_, valves)| valves.iter().all(|v| state.open[*v])).map(|(ends, _)| *ends);
            self.keeps(v, &around(v, &near.collect::<Vec<_>>())) && (v.kind == ValveKind::Below || state.swings[index][1].is_some())
        })
    }

    /// Whether the gate of a transistor is free to go along with its other ends.
    fn follows(&self, v: &Valve) -> bool {
        self.small && v.drain.is_some() && !self.stands(v.gate)
    }

    /// What else moves the ends of a transistor, once it is off. `above`: no less than what every node has. `exact`: by how many volts, and
    /// otherwise no more than whether.
    fn swung(&self, index: usize, state: &State, above: &Levels, exact: bool) -> Swing {
        let v = &self.valves[index];
        let mut open = state.open.to_vec();
        open[index] = false;
        let ends = [v.drain.map_or(v.source, |d| d.at), v.source];
        let moved = ends.map(|k| self.is_shaken(k, &open, above));
        if moved == [false; 2] {
            return [None; 2];
        }
        let state = State { open: &open, ..*state };
        let high = self.bounds(Side::Up, GROUND, &state, None, &[]);
        let moved = [0, 1].map(|i| moved[i] && self.is_shaken(ends[i], &open, &high));
        if moved == [false; 2] || !exact {
            return moved.map(|m| m.then_some(f64::INFINITY));
        }
        let low = self.bounds(Side::Down, GROUND, &state, Some([&high, &high]), &[]);
        [0, 1].map(|i| moved[i].then(|| high.volts[ends[i]] + low.volts[ends[i]]))
    }

    /// Whether a pin, a contact or a transistor that is open moves a node. Only what still has a supply does.
    fn is_shaken(&self, node: usize, open: &[bool], high: &Levels) -> bool {
        let alive = |k: usize| high.volts[k] > ASLEEP;
        let mut near = BTreeSet::from([node]);
        let mut queue = vec![node];
        while let Some(n) = queue.pop() {
            if self.stands(n) {
                continue;
            }
            if self.shakers.iter().any(|(k, fed)| *k == n && (fed.is_empty() || fed.iter().any(|k| alive(*k)))) {
                return true;
            }
            let ways = self.ways[0].iter().filter(|w| [w.from, w.to].contains(&n) && w.valves.iter().all(|v| open[*v]));
            if ways.clone().flat_map(|w| &w.valves).map(|v| self.valves[*v].gate).any(|gate| self.moving.contains(&gate) && alive(gate)) {
                return true;
            }
            let joined = ways.map(|w| [w.from, w.to]).chain(self.resistors.iter().filter(|r| !r.leaks).map(|r| r.ends));
            let joined = joined.chain(self.stores.iter().map(|(ends, _)| *ends));
            queue.extend(joined.filter(|of| of.contains(&n)).map(|of| of[usize::from(of[0] == n)]).filter(|k| near.insert(*k)));
        }
        false
    }

    /// Whether a capacitor joins one of these nodes with something else than the source.
    fn keeps(&self, v: &Valve, round: &BTreeSet<usize>) -> bool {
        let ends = self.stores.iter().map(|(ends, _)| ends).filter(|ends| ends[0] != ends[1] && !ends.contains(&v.source));
        ends.into_iter().any(|ends| ends.iter().any(|n| round.contains(n)))
    }

    fn slow(&self) -> BTreeMap<(usize, usize), Vec<Joint>> {
        let mut slow = BTreeMap::new();
        let hung = self
            .valves
            .iter()
            .filter(|v| !v.is_input() && v.kind != ValveKind::Coil && self.moving.contains(&v.source))
            .collect::<Vec<_>>();
        if hung.is_empty() {
            return slow;
        }
        let of_ways = self.ways[0].iter().map(|w| ([w.from, w.to], w.valves.clone()));
        let joints = of_ways.chain(self.resistors.iter().filter(|r| !r.leaks).map(|r| (r.ends, Vec::new())));
        let joints: Vec<_> = joints.filter(|(ends, _)| ends[0] != ends[1] && !ends.iter().any(|n| self.stands(*n))).collect();
        let all: Vec<[usize; 2]> = joints.iter().map(|(ends, _)| *ends).collect();
        for v in hung {
            let round = around(v, &all);
            if self.keeps(v, &round) {
                let near = joints.iter().filter(|(ends, _)| ends.iter().any(|n| round.contains(n)));
                slow.insert((v.gate, v.source), near.cloned().collect());
            }
        }
        slow
    }

    /// Whether one end of a coil hangs on nothing but this coil and what lies beside it, such as its diode. Then no current has a
    /// way through it for long, whatever the other end has.
    fn alone(&self, v: &Valve, state: &State) -> bool {
        let hangs = |from: usize, other: usize| {
            let mut seen = BTreeSet::from([from]);
            let mut queue = vec![from];
            while let Some(n) = queue.pop() {
                if n == GROUND || self.adrift.contains(&n) || self.sources.iter().any(|s| s.at == n) {
                    return false;
                }
                let mut near = Vec::new();
                for w in self.ways[0].iter().filter(|w| [w.from, w.to].contains(&n) && w.valves.iter().all(|v| state.open[*v])) {
                    if w.add > 0.0 {
                        return false;
                    }
                    near.extend([w.from, w.to]);
                }
                let of_parts = self.resistors.iter().map(|r| r.ends).chain(self.stores.iter().map(|(ends, _)| *ends));
                near.extend(of_parts.filter(|ends| ends.contains(&n)).flatten());
                queue.extend(near.into_iter().filter(|k| *k != other && seen.insert(*k)));
            }
            true
        };
        v.gate != v.source && (hangs(v.gate, v.source) || hangs(v.source, v.gate))
    }

    /// Whether nothing but resistors far above that of a coil lead to one end of it, a divider that watches its voltage for instance: a
    /// diode beside the coil itself takes voltage away at most, and what the coil gives back comes only once it lets go.
    fn gets_little(&self, v: &Valve, state: &State) -> bool {
        let coil = |ends: &[usize; 2]| ends.contains(&v.gate) && ends.contains(&v.source);
        let own = self.resistors.iter().filter(|r| r.part == v.part && coil(&r.ends)).map(|r| r.ohms).fold(0.0, f64::max);
        let most = self.highest_without(Some(v.part));
        let little = |end: usize| {
            let other_way = |w: &Way| [w.from, w.to].contains(&end) && !((w.one_way() || w.part == v.part) && coil(&[w.from, w.to]));
            if self.stands(end)
                || self.sources.iter().any(|s| s.at == end && (s.pin.0, s.pin.1.part) != v.part)
                || self.ways[0].iter().any(|w| other_way(w) && w.valves.iter().all(|v| state.open[*v]))
                || self.stores.iter().any(|(ends, _)| ends.contains(&end) && !coil(ends))
            {
                return false;
            }
            let others = self.resistors.iter().filter(|r| r.ends.contains(&end) && !coil(&r.ends));
            let share = SCATTERS * own * others.map(|r| 1.0 / r.ohms).sum::<f64>();
            2.0 * most * share / (1.0 + share) < v.threshold
        };
        own > 0.0 && v.gate != v.source && (little(v.gate) || little(v.source))
    }

    /// Whether an input surely is as high as its supply. If the supply fails, both chips are off.
    fn is_high(&self, v: &Valve, state: &State) -> bool {
        self.lifter(v).is_some_and(|s| s.high.iter().any(|v| !state.open[*v])) || self.is_pulled_high(v, state)
    }

    /// Whether nothing but resistors to the supply of the chip itself set an input, and leave it at what its package calls high.
    fn is_pulled_high(&self, v: &Valve, state: &State) -> bool {
        let there = |supply: usize| {
            self.sure.contains(&supply) && !state.rails.gone.contains(&supply) && !(self.small && self.shorted.contains(&supply))
        };
        let near = self.beside(v.gate, |k| self.sure.contains(&k) || k == GROUND, &[]);
        let of_others = near.iter().any(|k| self.sure.contains(k) && *k != v.source);
        let hears =
            |f: &Feeder| f.inputs.iter().zip(&f.highs).any(|(n, high)| *n == v.gate && high.is_some()) && self.hears_high(f, v.gate);
        v.gate != v.source
            && there(v.source)
            && !of_others
            && self.holds(v.gate, &[v.source], state)
            && self.feeders.iter().any(|f| f.part == v.part && hears(f))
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
        let fed = |supply: &usize| {
            (self.sure.contains(supply) || state.rails.up.contains(supply))
                && !state.rails.gone.contains(supply)
                && !(self.small && self.shorted.contains(supply))
        };
        r.low.as_ref().is_none_or(|(low, supply)| state.unfed != Some(r.part) && fed(supply) && low.iter().any(|v| !state.open[*v]))
    }

    /// The gates of N channels that no resistor holds, neither at ground or their source nor at a supply, and those that a capacitor takes
    /// along with something that goes up and down.
    fn loose(&self, state: &State) -> BTreeSet<usize> {
        let above = self.valves.iter().enumerate().filter(|(i, v)| self.small && state.open[*i] && v.kind == ValveKind::Above);
        let follows = |i: usize| state.swings[i][0].is_some() || self.lags(i, state);
        above.filter(|(i, v)| !self.is_held(v, state) || follows(*i)).map(|(_, v)| v.gate).collect()
    }

    /// The N channels that stay open and whose gates are not lost.
    fn calm_ones(&self, state: &State) -> Vec<bool> {
        let valves = self.valves.iter().enumerate();
        valves.map(|(i, v)| state.open[i] && v.kind == ValveKind::Above && !state.loose.contains(&v.gate)).collect()
    }

    /// Whether resistors hold the gate of a transistor at something that is there.
    fn is_held(&self, v: &Valve, state: &State) -> bool {
        self.holds(v.gate, &self.sure.iter().copied().chain([v.source, v.ground]).collect::<Vec<_>>(), state)
    }

    /// Whether resistors keep a node at the voltage of one of these while nothing else does.
    fn holds(&self, node: usize, to: &[usize], state: &State) -> bool {
        // With how many ohms each node hangs on this one, all in a row together.
        let mut near = BTreeMap::from([(node, 0.0)]);
        let mut queue = vec![node];
        while let Some(n) = queue.pop() {
            if to.contains(&n) {
                return true;
            }
            // Ground holds, but not something else by being between them.
            if n == GROUND {
                continue;
            }
            let before = near[&n];
            for r in
                self.resistors.iter().filter(|r| r.holds && before + r.ohms <= HOLDS_OHMS && r.ends.contains(&n) && self.there(r, state))
            {
                let other = r.ends[usize::from(r.ends[0] == n)];
                if near.get(&other).is_none_or(|ohms| before + r.ohms < *ohms) {
                    near.insert(other, before + r.ohms);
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
    fn lifts(&self, state: &State, only: Option<&Asked>) -> Vec<f64> {
        let adds = |w: &Way| w.add > 0.0 && ![w.from, w.to].contains(&GROUND) && w.valves.iter().all(|v| state.open[*v]);
        let next = self.onward(state);
        // What does not come back to where it is lifted from has an end by itself.
        let mut back: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        let mut from = BTreeSet::new();
        for w in self.ways[0].iter().filter(|w| adds(w) && only.is_none_or(|only| only.pumps.contains(&w.part))) {
            if w.from == w.to || back.entry(w.to).or_insert_with(|| reached(w.to, &next)).contains(&w.from) {
                from.insert(w.from);
            }
        }
        let reach: BTreeMap<usize, BTreeSet<usize>> =
            from.iter().map(|k| (*k, reached(*k, &next).intersection(&from).copied().collect())).collect();
        // Those that lift each other are looked at together, after all that lift them.
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for k in &from {
            if !groups.iter().flatten().any(|other| other == k) {
                groups.push(reach[k].iter().copied().filter(|other| reach[other].contains(k)).collect());
            }
        }
        groups.sort_by_key(|g| from.iter().filter(|k| reach[*k].contains(&g[0])).count());
        let mut caps = vec![f64::INFINITY; self.ways[0].len()];
        // Every set of them is looked at once: too many are left without a limit of their own.
        for group in groups.iter().filter(|g| g.len() <= SETS) {
            self.lift(state, group, &mut caps);
        }
        caps
    }

    /// The same for the ways that begin at nodes of a group, of which each may lift each other one.
    fn lift(&self, state: &State, group: &[usize], caps: &mut [f64]) {
        let most = vec![self.most; self.names.len()];
        // For each set, a bit for each node: what they have where nothing goes on from any of the set.
        let mut found: Vec<Vec<f64>> = vec![Vec::new(); 1 << group.len()];
        let capped = |set: usize, found: &[Vec<f64>], caps: &mut [f64]| {
            for (cap, w) in caps.iter_mut().zip(&self.ways[0]).filter(|(_, w)| w.add > 0.0) {
                let Some(i) = group.iter().position(|k| *k == w.from).filter(|i| set & 1 << i == 0) else { continue };
                *cap = found[set | 1 << i][i] + w.add;
            }
        };
        for set in (1..1usize << group.len()).rev() {
            let ends: BTreeSet<usize> = group.iter().enumerate().filter(|(i, _)| set & 1 << i != 0).map(|(_, k)| *k).collect();
            let mut within = caps.to_vec();
            capped(set, &found, &mut within);
            let look = Look { side: Side::Up, from: GROUND, state, abs: None, ends: &ends, caps: &within };
            let levels = self.with_most(&look, &most);
            found[set] = group.iter().map(|k| levels.volts[*k]).collect();
        }
        capped(0, &found, caps);
    }

    /// For each node those that get something from it.
    fn onward(&self, state: &State) -> Vec<BTreeSet<usize>> {
        let mut next: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.names.len()];
        for w in self.ways[0].iter().filter(|w| w.valves.iter().all(|v| state.open[*v])) {
            next[w.from].insert(w.to);
        }
        for r in &self.resistors {
            next[r.ends[0]].insert(r.ends[1]);
            next[r.ends[1]].insert(r.ends[0]);
        }
        for s in &self.sources {
            for k in &s.fed {
                next[*k].insert(s.at);
            }
        }
        next.iter_mut().for_each(|next| _ = next.remove(&GROUND));
        next
    }

    /// All that is joined with the nets that a stop cuts, but through ground: by parts, by the gates of transistors and by what
    /// feeds a chip.
    fn around_cuts(&self, cuts: impl Iterator<Item = usize>) -> BTreeSet<usize> {
        let mut next: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.names.len()];
        let mut join = |a: usize, b: usize| {
            if a != GROUND && b != GROUND {
                next[a].insert(b);
                next[b].insert(a);
            }
        };
        for w in &self.ways[0] {
            join(w.from, w.to);
            w.valves.iter().map(|v| &self.valves[*v]).for_each(|v| [w.from, w.to].into_iter().for_each(|k| join(k, v.gate)));
            w.fed.iter().for_each(|k| join(w.to, *k));
        }
        for s in &self.sources {
            s.fed.iter().for_each(|k| join(s.at, *k));
            s.low.iter().chain(&s.high).chain(&s.valve).for_each(|v| join(s.at, self.valves[*v].gate));
        }
        for r in &self.resistors {
            join(r.ends[0], r.ends[1]);
            r.low.iter().flat_map(|(low, _)| low).for_each(|v| r.ends.iter().for_each(|k| join(*k, self.valves[*v].gate)));
        }
        self.stores.iter().for_each(|(ends, _)| join(ends[0], ends[1]));
        cuts.flat_map(|k| reached(k, &next)).collect()
    }

    /// What the grounds of boards may differ by where one of them holds a gate or an input of another one: a wire that carries
    /// current has some volts, and those are not in the proof.
    fn far_grounds(&self, m: &Machine, s: &Settled) -> Option<String> {
        let mut next: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.names.len()];
        let ways = self.ways[0].iter().filter(|w| w.diode.is_none()).map(|w| [w.from, w.to]);
        for [a, b] in ways.chain(self.resistors.iter().map(|r| r.ends)) {
            if a != GROUND && b != GROUND {
                next[a].insert(b);
                next[b].insert(a);
            }
        }
        let mut units: Vec<BTreeSet<UnitId>> = vec![BTreeSet::new(); self.names.len()];
        self.nets.iter().filter(|(_, node)| **node != GROUND).for_each(|((unit, _), node)| _ = units[*node].insert(*unit));
        let mut boards = BTreeSet::new();
        let mut least = f64::INFINITY;
        let to_ground = |v: &Valve| v.gate != GROUND && (v.is_input() || v.source == GROUND);
        for v in self.valves.iter().enumerate().filter(|(i, v)| !s.open[*i] && to_ground(v)).map(|(_, v)| v) {
            let others: BTreeSet<UnitId> = reached(v.gate, &next).into_iter().flat_map(|k| units[k].iter().copied()).collect();
            if others.len() > 1 {
                boards.extend(others);
                least = least.min(v.threshold);
            }
        }
        let names: Vec<&str> = boards.into_iter().map(|unit| m.units[unit].name.as_str()).collect();
        let volts = format_si(least, Unit::Volt);
        (!names.is_empty()).then(|| format!("the grounds of {} differ by less than {volts}", names.join(" and ")))
    }

    /// Whether a proof may rest on a valve: it is shut in one of the cases, or keeps what it lets through below what comes to it.
    fn matters(&self, v: usize, s: &Settled) -> bool {
        let valve = &self.valves[v];
        let volts = &s.high.volts;
        let keeps = |w: &Way| w.valves.contains(&v) && w.to == valve.source && volts[w.from] + w.add > volts[valve.gate] - valve.threshold;
        !s.never[v] || valve.kind == ValveKind::Above && self.ways[0].iter().any(keeps)
    }

    /// What a way carries on. The source of an N channel comes no higher than its gate less a threshold: there it shuts.
    fn carried(&self, look: &Look, i: usize, w: &Way, volts: &[f64]) -> f64 {
        let v = (volts[w.from] + w.add).min(look.caps.get(i).copied().unwrap_or(f64::INFINITY));
        let gates = w
            .valves
            .iter()
            .filter(|v| look.state.stuck != Some(**v))
            .map(|v| &self.valves[*v])
            .filter(|v| v.kind == ValveKind::Above && v.source == w.to);
        match look.side {
            Side::Up => {
                gates.filter(|g| !look.state.loose.contains(&g.gate)).map(|g| (volts[g.gate] - g.threshold).max(0.0)).fold(v, f64::min)
            }
            Side::Down => v,
        }
    }

    fn conducts(&self, w: &Way, look: &Look, volts: &[f64]) -> bool {
        !look.ends.contains(&w.from) && w.valves.iter().all(|v| look.state.open[*v]) && look.awake(w.part, &w.fed, volts)
    }

    /// What a pin puts on its net. None if it does nothing in this direction.
    fn given_by(&self, s: &Source, look: &Look, volts: &[f64]) -> Option<f64> {
        let ground = look.ground();
        if look.side == Side::Down {
            let alive = s.least == 0.0 || look.awake((s.pin.0, s.pin.1.part), &s.fed, volts);
            return (alive && s.valve.is_none_or(|v| look.state.open[v])).then_some(ground + s.least);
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

    /// The bounds where nobody looks at how much a diode can give: the lowest voltages that are not below any floor and that
    /// resistors agree with. Floors follow the voltages, and both only rise. No node has more than its `most`.
    fn with_most(&self, look: &Look, most: &[f64]) -> Levels {
        let n = self.names.len();
        let mut volts = vec![0.0; n];
        let mut causes = vec![Cause::Nothing; n];
        let mut joined: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        let loose = |r: &Resistor| r.ends.iter().any(|n| look.ends.contains(n));
        for (i, r) in self.resistors.iter().enumerate().filter(|(_, r)| self.there(r, look.state) && !loose(r)) {
            for (at, other) in [(r.ends[0], r.ends[1]), (r.ends[1], r.ends[0])] {
                if !self.spares(r, look.side, at) {
                    joined[at].push((other, i));
                }
            }
        }
        let mut floor = volts.clone();
        let mut endless = vec![false; n];
        // What is gone has none, and voltages of shunts count against ground.
        let shunts: Vec<f64> = (0..n)
            .map(|k| match look.state.rails.gone.contains(&k) {
                _ if look.from != GROUND => f64::INFINITY,
                true => 0.0,
                false => self.shunts.get(&k).copied().unwrap_or(f64::INFINITY),
            })
            .collect();
        let open = |w: &Way| !look.ends.contains(&w.from) && w.valves.iter().all(|v| look.state.open[*v]);
        let ways: Vec<(usize, &Way)> = self.ways[look.side as usize].iter().enumerate().filter(|(_, w)| open(w)).collect();
        // Where nothing goes on nothing hangs either: it has all that is at the other end.
        let mut hangs = Vec::new();
        for (i, r) in self.resistors.iter().enumerate().filter(|(_, r)| loose(r) && self.there(r, look.state)) {
            for (to, other) in [(r.ends[0], r.ends[1]), (r.ends[1], r.ends[0])] {
                if look.ends.contains(&to) && !look.ends.contains(&other) {
                    hangs.push((to, other, i));
                }
            }
        }
        // Everything that lifts something, in the order in which it is asked, with the nodes on whose voltage its answer rests:
        // as long as those stay, so does that.
        let of_ways = ways.iter().map(|(_, w)| {
            let gates = w.valves.iter().map(|v| &self.valves[*v]).filter(|v| v.source == w.to).map(|v| v.gate);
            [w.from].into_iter().chain(w.fed.iter().copied()).chain(gates).collect::<Vec<usize>>()
        });
        let of_hangs = hangs.iter().map(|(_, other, _)| vec![*other]);
        let of_sources = self.sources.iter().map(|s| s.fed.clone());
        let mut hears: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut lifters = 0;
        for nodes in of_ways.chain(of_hangs).chain(of_sources) {
            nodes.into_iter().for_each(|k| hears[k].push(lifters));
            lifters += 1;
        }
        let mut asked = vec![true; lifters];
        let groups = groups(look.from, &joined);
        // Whose floors have changed since resistors were asked.
        let mut moved = vec![true; n];
        let grounds = self.grounds(look);
        let mut round = 0;
        loop {
            // First as far as ways alone lead: to divide takes longer.
            let mut rose = false;
            loop {
                let mut more = false;
                let mut raise = |node: usize, wanted: f64, cause: Cause, volts: &mut [f64], asked: &mut [bool]| {
                    let v = wanted.min(most[node]).min(shunts[node]);
                    endless[node] |= wanted > self.cap(look.from) + SAME;
                    if node != look.from && v > floor[node] + SAME {
                        // Two that lift each other by less and less get all that there is: no proof hangs on the rest of it.
                        let v = if round < LIFTS { v } else { most[node].min(shunts[node]) };
                        floor[node] = v;
                        moved[node] = true;
                        if v > volts[node] {
                            volts[node] = v;
                            hears[node].iter().for_each(|i| asked[*i] = true);
                        }
                        causes[node] = cause;
                        more = true;
                    }
                };
                if round == 0 {
                    for (node, wanted, cause) in &grounds {
                        raise(*node, *wanted, *cause, &mut volts, &mut asked);
                    }
                }
                for at in 0..lifters {
                    if !std::mem::take(&mut asked[at]) {
                        continue;
                    }
                    if let Some((i, w)) = ways.get(at) {
                        if look.awake(w.part, &w.fed, &volts) {
                            raise(w.to, self.carried(look, *i, w, &volts), Cause::Way(*i), &mut volts, &mut asked);
                        }
                    } else if let Some((to, other, i)) = hangs.get(at - ways.len()) {
                        raise(*to, volts[*other], Cause::Resistor(*i), &mut volts, &mut asked);
                    } else {
                        let i = at - ways.len() - hangs.len();
                        if let Some(given) = self.given_by(&self.sources[i], look, &volts) {
                            raise(self.sources[i].at, given, Cause::Source(i), &mut volts, &mut asked);
                        }
                    }
                }
                round += 1;
                if !more {
                    break;
                }
                rose = true;
            }
            if !rose {
                break;
            }
            // Of a group in which no floor has changed everything is known.
            for group in groups.iter().filter(|g| g.iter().any(|k| moved[*k])) {
                let before: Vec<f64> = group.iter().map(|k| volts[*k]).collect();
                self.divide(group, &floor, &joined, &mut volts);
                for (k, before) in group.iter().zip(before) {
                    volts[*k] = volts[*k].min(most[*k]);
                    if volts[*k] != before {
                        hears[*k].iter().for_each(|i| asked[*i] = true);
                    }
                }
            }
            moved.fill(false);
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
        // So far below its breakdown it lets nothing through but its leakage, which is a resistor of its own.
        let blocks = |w: &Way| w.diode.is_some_and(|d| d.cold > COLD_BREAKS && volts[w.from] <= d.tight);
        let conducting = self.ways[look.side as usize].iter().enumerate().filter(|(_, w)| self.conducts(w, look, volts));
        let (blocked, conducting): (Vec<_>, Vec<_>) = conducting.partition(|(_, w)| blocks(w));
        // Taken to have what is on the other side of the diode, and has less even if nothing else comes to it but resistors.
        let too_high: BTreeSet<usize> = blocked.into_iter().map(|(_, w)| w.to).collect();
        let (diodes, others): (Vec<_>, Vec<_>) = conducting.into_iter().partition(|(_, w)| w.diode.is_some());
        let diodes: Vec<&Way> = diodes.into_iter().map(|(_, w)| w).collect();
        let of_ways = others.iter().map(|(i, w)| (w.to, self.carried(look, *i, w, volts)));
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
            for (at, other) in [(r.ends[0], r.ends[1]), (r.ends[1], r.ends[0])] {
                if !self.spares(r, look.side, at) {
                    joined[at].push((other, 1.0 / r.ohms));
                }
            }
        }
        let mut near: Vec<Vec<usize>> = joined.iter().map(|j| j.iter().map(|(k, _)| *k).collect()).collect();
        for w in &diodes {
            near[w.from].push(w.to);
            near[w.to].push(w.from);
        }
        // Which of `gives` begin or end at a node.
        let mut touch: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, (g, _)) in gives.iter().enumerate() {
            touch[g.to].push(i);
            g.from.iter().for_each(|from| touch[*from].push(i));
        }
        // What a diode loses into something firm lifts what is before it, and much less what hangs on that through resistors.
        // The second time these nodes stand at the highest voltage they can have, and lift nothing. Both answers hold.
        let mut place = vec![None; n];
        let mut before = Vec::new();
        let mut fell = Vec::new();
        let mut left = 2;
        while left > 0 {
            left -= 1;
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
                let of_group: BTreeSet<usize> = group.iter().flat_map(|k| &touch[*k]).copied().collect();
                let of_group: Vec<&(Give, Drop)> = of_group.into_iter().map(|i| &gives[i]).collect();
                if of_group.iter().all(|(g, _)| given[g.to]) && !group.iter().any(|k| too_high.contains(k)) {
                    continue;
                }
                place.fill(None);
                group.iter().enumerate().for_each(|(i, k)| place[*k] = Some(i));
                let of_diodes: Vec<&Give> = of_group.iter().map(|(g, _)| g).collect();
                let guesses: Vec<bool> = of_group.iter().map(|(_, drop)| drop.guess).collect();
                let Some(found) = highest(&group, &place, &joined, &of_diodes, &guesses, volts) else {
                    // Too much at once. The one on which most hangs keeps what it has, and what is left are smaller groups.
                    let most = group.iter().filter(|k| !given[**k]).max_by_key(|k| (near[**k].len(), Reverse(**k)));
                    if let Some(k) = most.filter(|_| group.len() > 1) {
                        given[*k] = true;
                        left = left.max(1);
                    }
                    continue;
                };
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

    /// Voltages of the resistors between nodes that have a floor, endless where they are not found out.
    fn divide(&self, group: &[usize], floor: &[f64], joined: &[Vec<(usize, usize)>], volts: &mut [f64]) {
        // Whoever would fall below its floor is held there, and let go once the others lift it.
        let mut held: Vec<bool> = group.iter().map(|k| floor[*k] > 0.0 || *k == GROUND).collect();
        for _ in 0..=group.len() {
            let Some(found) = self.linear(group, &held, floor, joined, volts) else { break };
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
                return;
            }
        }
        // What is not found out may be anything.
        group.iter().filter(|k| **k != GROUND).for_each(|k| volts[*k] = f64::INFINITY);
    }

    /// Current into a node at 0 V and what it is divided by to have none.
    fn around(&self, node: usize, joined: &[Vec<(usize, usize)>], volts: &[f64]) -> (f64, f64) {
        joined[node].iter().fold((0.0, 0.0), |(sum, all), (other, r)| {
            let g = 1.0 / self.resistors[*r].ohms;
            (sum + g * volts[*other], all + g)
        })
    }

    /// Voltages of a group in which nobody has a floor but those that are held at it. None if a number is none.
    fn linear(&self, group: &[usize], held: &[bool], floor: &[f64], joined: &[Vec<(usize, usize)>], volts: &[f64]) -> Option<Vec<f64>> {
        let place: BTreeMap<usize, usize> = group.iter().enumerate().map(|(i, k)| (*k, i)).collect();
        let mut net = Net::new(group.len());
        for (i, k) in group.iter().enumerate() {
            if held[i] || joined[*k].is_empty() {
                net.hold(i, floor[*k], 1.0);
                continue;
            }
            for (other, r) in &joined[*k] {
                let siemens = 1.0 / self.resistors[*r].ohms;
                match place.get(other) {
                    Some(j) => net.join(i, *j, siemens),
                    None => net.hold(i, volts[*other], siemens),
                }
            }
        }
        net.volts()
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
        let state = State {
            open: &s.open,
            unfed: None,
            stuck: None,
            rails: &Rails::default(),
            loose: &BTreeSet::new(),
            swings: &vec![[None; 2]; self.valves.len()],
        };
        let abs = [&s.high, &s.low];
        // The valves on this way, and what keeps each of them open.
        for (_, cause) in self.back(levels, node) {
            let valve = match cause {
                Cause::Way(w) => self.ways[0][w].valves.first().copied(),
                // What a regulator looks at inside may be the opposite of its pin, and only that one can be helped.
                Cause::Source(s) => self.sources[s].valve.map(|own| {
                    let turned = |v: &&usize| self.valves[**v].kind == ValveKind::HighInput;
                    self.sources[s].low.iter().find(turned).copied().unwrap_or(own)
                }),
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
                "an input of {chip} may be low: on {} there has to be the output of an inverter with the same supply and beside it only inputs, or nothing but a resistor to that supply",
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
        let caps = if to == GROUND && side == Side::Up { self.lifts(state, None) } else { Vec::new() };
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

/// Volts between gate and source that the capacitors in a transistor make while its drain or its source goes up and down.
fn jolt(v: &Valve, swing: Swing) -> f64 {
    v.drain.map_or(0.0, |d| swing.iter().flatten().sum::<f64>() * d.share)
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

/// A node and all that are joined with it, one after the other.
fn reached(from: usize, next: &[BTreeSet<usize>]) -> BTreeSet<usize> {
    all_reached([from], next)
}

fn all_reached(from: impl IntoIterator<Item = usize>, next: &[BTreeSet<usize>]) -> BTreeSet<usize> {
    let mut seen: BTreeSet<usize> = from.into_iter().collect();
    let mut queue: Vec<usize> = seen.iter().copied().collect();
    while let Some(n) = queue.pop() {
        queue.extend(next[n].iter().filter(|k| seen.insert(**k)));
    }
    seen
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

/// The highest voltages of a group of nodes, whichever of the diodes that are only guessed are there. None if nobody knows.
fn highest(
    group: &[usize],
    place: &[Option<usize>],
    joined: &[Vec<(usize, f64)>],
    diodes: &[&Give],
    guesses: &[bool],
    volts: &[f64],
) -> Option<Vec<f64>> {
    let all = vec![true; diodes.len()];
    let mut seen = BTreeSet::from([all.clone()]);
    let mut queue = vec![all];
    let mut most = vec![0.0f64; group.len()];
    while let Some(there) = queue.pop() {
        let (found, on) = shared(group, place, joined, diodes, &there, volts)?;
        most.iter_mut().zip(found).for_each(|(most, v)| *most = most.max(v));
        // Without one that carries nothing it is the same.
        for i in (0..diodes.len()).filter(|i| guesses[*i] && on[*i]) {
            let mut less = there.clone();
            less[i] = false;
            if seen.insert(less.clone()) {
                queue.push(less);
            }
        }
        if seen.len() > GUESSES {
            return None;
        }
    }
    Some(most)
}

/// Voltages of a group of nodes between others that keep theirs, and which of the diodes that are there conduct. None if it is
/// not found out.
fn shared(
    group: &[usize],
    place: &[Option<usize>],
    joined: &[Vec<(usize, f64)>],
    diodes: &[&Give],
    there: &[bool],
    volts: &[f64],
) -> Option<(Vec<f64>, Vec<bool>)> {
    let mut on = vec![false; diodes.len()];
    for round in 0..ROUNDS {
        let mut net = Net::new(group.len());
        let of_resistors = group.iter().flat_map(|a| joined[*a].iter().map(move |(b, g)| (*a, Ok(*b), *g)));
        let conducting = diodes.iter().zip(&on).filter(|(_, on)| **on);
        let of_diodes = conducting.flat_map(|(d, _)| {
            let back = d.from.ok().map(|from| (from, Ok(d.to), CONDUCTS));
            [Some((d.to, d.from, CONDUCTS)), back].into_iter().flatten()
        });
        for (a, b, siemens) in of_resistors.chain(of_diodes) {
            let Some(i) = place[a] else { continue };
            match b.and_then(|b| place[b].ok_or(volts[b])) {
                Ok(j) => net.join(i, j, siemens),
                Err(volts) => net.hold(i, volts, siemens),
            }
        }
        let found = net.volts()?;
        let at = |k: usize| place[k].map_or(volts[k], |i| found[i]);
        let wrong = |i: &usize| {
            let (from, to) = (diodes[*i].from.map_or_else(|volts| volts, at), at(diodes[*i].to));
            there[*i] && if on[*i] { from < to - 1e-12 } else { from > to + SAME }
        };
        let turn: Vec<usize> = (0..diodes.len()).filter(wrong).collect();
        if turn.is_empty() {
            return Some((found, on));
        }
        // All at once is fast; one after the other, the first one first, cannot go in circles.
        let few = if round < ROUNDS / 4 { turn.len() } else { 1 };
        turn[..few].iter().for_each(|i| on[*i] = !on[*i]);
    }
    None
}

/// Nodes with resistors between them and to voltages that somebody holds. Nothing here is ever subtracted, so a fuse of
/// milliohms beside a gigaohm costs no digit, and what hangs on nothing is known to.
struct Net {
    /// For each node what joins it with each other one, in siemens.
    joins: Vec<Vec<f64>>,
    /// For each node what joins it with held voltages, and the current from there while it is at 0 V.
    held: Vec<(f64, f64)>,
}

impl Net {
    fn new(n: usize) -> Net {
        Net { joins: vec![vec![0.0; n]; n], held: vec![(0.0, 0.0); n] }
    }

    fn join(&mut self, a: usize, b: usize, siemens: f64) {
        if a != b {
            self.joins[a][b] += siemens;
        }
    }

    fn hold(&mut self, a: usize, volts: f64, siemens: f64) {
        self.held[a].0 += siemens;
        self.held[a].1 += siemens * volts;
    }

    /// One node after the other is taken away and its neighbours joined instead (Grassmann, Taksar and Heyman, 1985). What hangs
    /// on nothing is at 0 V. None if a number is none.
    fn volts(mut self) -> Option<Vec<f64>> {
        let n = self.held.len();
        for k in 0..n {
            let (before, rest) = self.joins.split_at_mut(k + 1);
            let own = &before[k];
            let all = self.held[k].0 + own[k + 1..].iter().sum::<f64>();
            for (i, row) in rest.iter_mut().enumerate().filter(|(_, row)| row[k] != 0.0) {
                let i = i + k + 1;
                if all == 0.0 {
                    self.held[i].0 += row[k];
                    continue;
                }
                let part = row[k] / all;
                (k + 1..n).filter(|j| *j != i).for_each(|j| row[j] += part * own[j]);
                self.held[i].0 += part * self.held[k].0;
                self.held[i].1 += part * self.held[k].1;
            }
        }
        let mut volts = vec![0.0; n];
        for k in (0..n).rev() {
            let own = &self.joins[k][k + 1..];
            let all = self.held[k].0 + own.iter().sum::<f64>();
            let amps = self.held[k].1 + own.iter().zip(&volts[k + 1..]).map(|(g, v)| g * v).sum::<f64>();
            volts[k] = if all == 0.0 { 0.0 } else { amps / all };
        }
        volts.iter().all(|v| v.is_finite()).then_some(volts)
    }
}
