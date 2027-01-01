//! Which unknowns are solved together, and where everything lies in memory.
//!
//! The nets and the nodes inside the parts are taken apart into clusters that
//! share no unknown. Everything that touches a supply net sees it as a fixed
//! voltage, see `rt/analog.md`; the supply nets themselves form the first clusters.

use super::solver::WRITTEN_OUT;
use crate::number::Numbers;
use nihilo_ir::bus::{PIN_FARADS, TRACE_FARADS_PER_PIN};
use nihilo_ir::{Design, Element, ElementKind, Interface, NetKind, Node, PartClass, PartId, PinDef, PinKind, PinRef, WIRE_OHMS};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// A net, or behind them all a node inside a part.
pub type NodeId = usize;

/// Most voltages that have a closed solution together, `NH_STATES` in `rt/circuit_tables.h`.
pub const STATES: usize = 8;

pub struct Plan<'d> {
    pub design: &'d Design,
    pub numbers: Numbers,
    pub ground: NodeId,
    /// Name of every node, for messages.
    pub names: Vec<String>,
    /// The first `supplies` hold the supply nets: one for a device, which may be empty, and one for each
    /// part of a machine that only cables join to the others.
    pub clusters: Vec<Cluster>,
    pub supplies: usize,
    /// In the order of their clusters.
    pub elements: Vec<PlacedElement>,
    pub pins: Vec<PlacedPin>,
    pub watches: Vec<Watch>,
    pub ties: Vec<Tie>,
    pub loads: Vec<Load>,
    pub pairs: Vec<Pair>,
    /// Transistors one above the other between a supply and ground, by number, the upper one first,
    /// in the order of the clusters.
    pub stacks: Vec<[usize; 2]>,
    /// In the order of the clusters as well.
    pub gates: Vec<Gate>,
    /// Transistors whose heat is looked at window by window, by number, in the order of the clusters.
    pub strains: Vec<usize>,
    pub meters: Vec<Meter>,
    /// Supply nodes that others draw from.
    pub taps: Vec<NodeId>,
    /// Cluster and place in it of every free node; `None` for ground.
    home: Vec<Option<(usize, usize)>>,
    /// Whether supplies are parted where no cable keeps them apart.
    parted: bool,
    /// Whether it is for the small form.
    small: bool,
}

/// Unknowns that are solved together.
#[derive(Default)]
pub struct Cluster {
    /// First position in the vector of all unknowns.
    pub at: usize,
    /// In the order of elimination. The first `linear` of them meet nothing whose
    /// characteristic bends.
    pub nodes: Vec<NodeId>,
    pub linear: usize,
    /// Elements, by number, whose currents are unknown, once for each current.
    pub coils: Vec<usize>,
    /// Supply nodes seen as fixed voltages.
    pub rails: Vec<NodeId>,
    pub elements: std::ops::Range<usize>,
    pub ties: std::ops::Range<usize>,
    pub meters: std::ops::Range<usize>,
    pub watches: std::ops::Range<usize>,
    /// Digital and analog pins on its nets, by number, those with protection first.
    pub pins: Vec<usize>,
    /// A single net that has a closed solution.
    pub simple: bool,
    /// Several voltages that have one together: those of its nets, and those inside its
    /// capacitors if these have series resistance. 0 for every other cluster.
    pub states: usize,
    /// It is solved, and has come to rest, when no voltage in it moves by more, V.
    pub still: f64,
}

/// `NH_STILL` in `rt/circuit_tables.h`.
pub const STILL: f64 = 10e-6;
/// Less than this share of what a pin tells apart, and never less than so much, V: of a net at 10 V
/// a number has 15 digits.
const UNTOLD: f64 = 0.1;
const FINEST: f64 = 1e-9;
/// F. An input with so much at it is meant to turn late, as the one for a reset or that of a key: 1 mV that its supply is off, with which
/// a net may reckon otherwise, are 20 us there, half a period of a control loop. It hears of a tenth.
const LATE_FARADS: f64 = 10e-9;
/// F. A capacitor with less than this holds nothing that somebody would miss.
const KEPT_FARADS: f64 = 90e-9;
/// Ohm, and s together with what the supply has of its own: up to there a capacitor behind a resistor damps it, see `dampers`.
const DAMPING_OHMS: f64 = 10.0;
const DAMPING_SECONDS: f64 = 10e-6;
/// Share of what a supply has: with less a pump does not move it, see `pumped`.
const PUMPED_SHARE: f64 = 0.1;
const LATE_STILL: f64 = 0.9 * STILL;

impl Cluster {
    pub fn positions(&self) -> usize {
        self.nodes.len() + self.coils.len() + self.rails.len()
    }
    /// Numbers that describe its meters in closed form: for each a constant, a factor for
    /// each of what dies away, and one for each product of two of these.
    pub fn terms(&self) -> usize {
        let n = self.states;
        if n == 0 { 0 } else { self.meters.len() * (1 + n + n * (n + 1) / 2) }
    }
}

pub struct PlacedElement {
    pub part: PartId,
    /// Index in `Part::elements`.
    pub index: usize,
    pub kind: ElementKind,
    pub harness: bool,
    /// A source of the harness that feeds the device: what it gives is what the device draws.
    pub feeds: bool,
    pub nodes: Vec<NodeId>,
    /// `None` for one between grounded nodes, which carries no current unless it is a motor.
    pub cluster: Option<usize>,
    /// The one whose voltage is that of its part.
    pub measured: bool,
    /// Its current is one of those that make up that of its part, and whether it counts from its second terminal
    /// to its first.
    pub counted: Option<bool>,
    /// What keeps the current of a bridge flowing: a coil or a motor, by number. Of such a one:
    /// the first bridge that leads to it.
    pub choke: Option<usize>,
    /// A switch that lets no more than some current through.
    pub limited: bool,
    /// The terminal of the choke on the side of the bridge, which may lie behind a resistor.
    pub choke_end: usize,
    /// Of a bridge whose coil meets others in a star: how many they are. 0: it does not.
    pub arms: usize,
    /// Of a supply: the coil behind which it stands. The rest of the circuit sees what it does as the
    /// slope of a current only.
    pub behind: Option<usize>,
    /// The next bridge with the same choke, round in a ring.
    pub mate: Option<usize>,
    /// Another transistor, diode or contact of a part of several, by its number among these: it bears what the first bears.
    /// Or the way of a converter to its coil: what a converter may give is said for there, not for what it takes.
    pub beside: Option<usize>,
    /// It stands for these two transistors while their driver says how they switch, and is in no
    /// design.
    pub pair: Option<usize>,
    /// Of a diode that charges the floating supply of a driver: the bridge, by number, whose middle that supply stands on.
    pub boots: Option<usize>,
    /// In no design: it carries on the average what a diode on the board carries while the switch of a converter is open.
    pub stands: Option<Stand>,
}

/// Elements by number.
#[derive(Clone, Copy)]
pub struct Stand {
    /// The bridge of the converter, below whose low side it lies.
    pub bridge: usize,
    /// The diode on the board, whose part and numbers it has.
    pub diode: usize,
}

/// What measures the current of a diode in series with it is no larger.
const SHUNT_OHMS: f64 = 1.0;

/// To both rails and to both of the other phases. `NH_CONTACTS` in `rt/circuit_tables.h`.
pub const CONTACTS: usize = 4;

/// Two transistors between a supply and something, with a coil or a motor at their middle, whose
/// gates one part drives. Elements are given by number.
pub struct Pair {
    pub bridge: usize,
    /// The upper one and the lower one, here and below.
    pub fets: [usize; 2],
    /// Of the driver.
    pub pins: [PinRef; 2],
    /// In series with the gate.
    pub resistors: [Option<usize>; 2],
    /// The resistor between the lower transistor and ground.
    pub shunt: Option<usize>,
    /// Lead from the middle to something else, such as a wire that may touch it.
    pub contacts: [Option<usize>; CONTACTS],
    /// Where the coil lies behind contacts, these: one of them has to be closed.
    pub series: [Option<usize>; CONTACTS],
}

/// A field-effect transistor whose gate no resistor holds, and what may hold it at times.
pub struct Gate {
    pub element: usize,
    /// Elements over which its net goes on, and loads of models.
    pub links: Vec<usize>,
    /// Pins on the way, by number.
    pub pins: Vec<usize>,
    /// Nodes on the way whose voltage does not depend on the gate.
    pub anchors: Vec<NodeId>,
}

pub struct PlacedPin {
    pub r: PinRef,
    pub net: NodeId,
    /// Nets of the pins its output stage switches to.
    pub high: Option<NodeId>,
    pub low: NodeId,
    /// `high` is the supply pin at which the current of the part is measured.
    pub enters: bool,
    /// Nominal voltage of its supply.
    pub volts: f64,
    pub guard: Guard,
    pub lenient: bool,
    /// Its part tells voltages there finer than 100 uV, or against it, as a reference.
    pub measured: bool,
    pub farads: f64,
}

/// Where the protection of a pin leads.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Guard {
    None,
    /// To ground from below, nothing above.
    Below,
    /// And to the supply above it.
    Supply,
    /// And to ground above this voltage.
    Fixed(f64),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum WatchKind {
    /// Input cell of this pin.
    Cell(usize),
    /// Power-up of this part.
    Powered(PartId),
    /// Enable of this regulator, an element by number.
    Enable(usize),
}

/// Something that switches when a voltage crosses a level.
pub struct Watch {
    pub kind: WatchKind,
    pub cluster: Option<usize>,
    pub at: NodeId,
    pub ground: NodeId,
    pub supply: NodeId,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum TieKind {
    High,
    Low,
    Load,
    /// Two supply nodes that another cluster connects.
    Joint,
}

/// A path between two nodes of the same cluster: through a pin, or through a cluster
/// that takes its steps with the supplies.
pub struct Tie {
    pub cluster: usize,
    pub kind: TieKind,
    /// `None` if it is [`TieKind::Joint`].
    pub pin: Option<usize>,
    pub from: NodeId,
    pub to: NodeId,
}

/// A supply pin that a model may load.
pub struct Load {
    pub pin: usize,
    pub part: PartId,
    pub from: NodeId,
    pub to: NodeId,
    /// Meters, by number, of its current and heat.
    pub amps: Option<usize>,
    pub heat: Option<usize>,
}

/// In the order in which the meters of a cluster stand.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum MeterKind {
    /// Through the elements of a part that count, unless they are steep.
    Through(PartId),
    /// Through another element of its kind, by number, unless that is steep.
    Beside(usize),
    /// Into its supply pin.
    Amps(PartId),
    /// Through the output stage of a pin, by number.
    Stage(usize),
    /// Current and power delivered by the supplies of the harness.
    Source,
    Power,
    Heat(PartId),
    /// What `Steep` shows of a transistor whose bridge goes by its mean and what does not flow on
    /// the average, by number of the element.
    Idle(usize),
    /// Through an element that is steep, by number.
    Steep(usize),
    Volts(PartId),
    /// Across an element beside the first, by number.
    VoltsBeside(usize),
    /// Between gate and source, by number of the element.
    Gate(usize),
    /// Current out of a supply node.
    Draw(NodeId),
}

impl MeterKind {
    /// Added up by the formula for charge.
    pub fn is_current(self) -> bool {
        self < MeterKind::Heat(0)
    }
    /// Its element, if it has one, is not steep.
    pub fn is_gentle(self) -> bool {
        self < MeterKind::Steep(0)
    }
    /// Added up over time.
    pub fn is_summed(self) -> bool {
        self < MeterKind::Volts(0)
    }
}

pub struct Meter {
    /// `None` for a load on a supply node, which is a time of its own.
    pub cluster: Option<usize>,
    pub kind: MeterKind,
}

struct Groups(Vec<usize>);

impl Groups {
    fn find(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// A net with so much to ground hardly moves within a step, whatever draws from it, F.
const FIRM: f64 = 10e-6;

/// So many boards on one line are solved with it, as those of any machine are.
const FEW_BOARDS: usize = 3;

/// s. What a coil with its resistance and the capacitor at its end take less than to settle is one with that end.
const TIED: f64 = 1e-3;

/// A net with less goes wherever the coil of a cable pulls it, F.
const LOOSE: f64 = 1e-6;

/// s that a voltage has to last to count at a pin that nothing protects. What is shorter is the charge of the node itself:
/// the inductance of a millimetre of track, 1 nH, already keeps it from flowing so fast. An estimate.
pub const BRIEF: f64 = 10e-9;

/// s that it has to last where a chip ends the current itself. It is blind for the first microseconds and then takes some to
/// switch off, 3 us in an A4950 and for the short circuit of a DRV8825, while the current goes on beyond what it is set to.
/// Their makers let it be set to the very voltage that the pin bears for good (A4950: 5 V / 10 of 0.5 V). An estimate.
pub const REACTS: f64 = 5e-6;

/// Whether the current of a chip's own transistors leaves it here for a resistor, over which it measures it: a passive pin
/// that bears no more than a volt.
pub fn ends_itself(d: &Design, r: PinRef) -> bool {
    use ElementKind::{Bridge, Nmos, Switch};
    let pin = &d.def(r.part).pins[r.pin];
    let mut own = d.parts[r.part].elements.iter().filter(|e| matches!(e.kind, Switch | Nmos | Bridge));
    pin.kind == PinKind::Passive && pin.absolute.is_some_and(|a| a.max <= 1.0) && own.any(|e| e.nodes.contains(&Node::Pin(r.pin)))
}

/// Who draws from whom, by number.
type Draws = BTreeSet<(usize, usize)>;

/// Whether one draws from the other, be it through others.
fn reaches(draws: &Draws, one: usize, other: usize) -> bool {
    let mut seen = vec![one];
    let mut next = 0;
    while let Some(at) = seen.get(next).copied() {
        next += 1;
        for (_, from) in draws.range((at, 0)..=(at, usize::MAX)) {
            if !seen.contains(from) {
                seen.push(*from);
            }
        }
    }
    seen.contains(&other)
}

/// Puts everybody behind those he draws from and changes nothing else in the order, also in the numbers of who draws.
/// None if they draw in a circle.
fn in_order(mut supplies: Vec<Vec<NodeId>>, draws: &Draws) -> Option<(Vec<Vec<NodeId>>, Draws)> {
    let mut order: Vec<usize> = Vec::new();
    while order.len() < supplies.len() {
        let ready = |k: &usize| !order.contains(k) && draws.iter().all(|(who, from)| who != k || order.contains(from));
        order.push((0..supplies.len()).find(ready)?);
    }
    let place = |k: &usize| order.iter().position(|o| o == k);
    let draws = draws.iter().filter_map(|(who, from)| Some((place(who)?, place(from)?))).collect();
    Some((order.iter().map(|k| std::mem::take(&mut supplies[*k])).collect(), draws))
}

/// A node with more neighbours is not eliminated ahead of its turn.
const CROWD: usize = 4;

impl<'d> Plan<'d> {
    pub fn of(design: &'d Design) -> Plan<'d> {
        Plan::with(design, false, false)
    }

    /// For the small form. `parted`: supplies with much to ground go apart on every board, as they do between the parts of a machine.
    pub fn small(design: &'d Design, parted: bool) -> Plan<'d> {
        Plan::with(design, true, parted)
    }

    fn with(design: &'d Design, small: bool, parted: bool) -> Plan<'d> {
        let numbers = Numbers::of(design);
        let mut plan = Plan {
            design,
            ground: design.ground,
            names: Vec::new(),
            clusters: Vec::new(),
            elements: Vec::new(),
            pins: Vec::new(),
            watches: Vec::new(),
            ties: Vec::new(),
            loads: Vec::new(),
            pairs: Vec::new(),
            stacks: Vec::new(),
            gates: Vec::new(),
            strains: Vec::new(),
            meters: Vec::new(),
            supplies: 1,
            taps: Vec::new(),
            home: Vec::new(),
            numbers,
            small,
            parted,
        };
        plan.names = net_names(design, &plan.numbers);
        plan.place_elements();
        plan.stand_in();
        plan.find_pairs();
        plan.place_pins();
        plan.find_loads();
        plan.form_clusters();
        plan.assign();
        plan
    }

    /// Cluster and place in it of a free node.
    pub fn home(&self, n: NodeId) -> Option<(usize, usize)> {
        self.home[n]
    }
    /// Supply nodes: the free nodes of the supply clusters.
    pub fn is_supply(&self, n: NodeId) -> bool {
        self.home[n].is_some_and(|(k, _)| k < self.supplies)
    }
    /// The supply cluster with which a cluster can take its steps: that of all its rails, or itself.
    pub fn home_of(&self, cluster: usize) -> Option<usize> {
        if cluster < self.supplies {
            return Some(cluster);
        }
        let mut homes = self.clusters[cluster].rails.iter().filter_map(|n| self.home[*n]).map(|(k, _)| k);
        let first = homes.next()?;
        homes.all(|k| k == first).then_some(first)
    }
    /// Position of a node as a cluster sees it: its own, a copy, or 0 for ground.
    pub fn position(&self, cluster: usize, n: NodeId) -> usize {
        let c = &self.clusters[cluster];
        match self.home[n] {
            None => 0,
            Some((home, i)) if home == cluster => c.at + i,
            Some(_) => c.at + c.nodes.len() + c.coils.len() + c.rails.iter().position(|r| *r == n).expect("a rail of the cluster"),
        }
    }
    /// The nodes that ring with a coil and nothing but the few picofarads that every net has, while what leads there is
    /// open: its ends, and what lies behind a resistor or a source there. A capacitor holds a node, and where somebody
    /// looks at the level every swing counts.
    pub fn ringing(&self) -> Vec<NodeId> {
        let held = |n: NodeId| {
            n == self.ground
                || self.taps.contains(&n)
                || self.elements.iter().any(|e| e.kind == ElementKind::Capacitor && e.nodes.contains(&n))
                || self.watches.iter().any(|w| [w.at, w.ground, w.supply].contains(&n))
        };
        let coil = |e: &&PlacedElement| [ElementKind::Inductor, ElementKind::Pmsm, ElementKind::Dcmotor].contains(&e.kind);
        let mut found: Vec<NodeId> = Vec::new();
        let mut next: Vec<NodeId> = self.elements.iter().filter(coil).flat_map(|e| e.nodes.iter().copied()).collect();
        while let Some(n) = next.pop() {
            if held(n) || found.contains(&n) {
                continue;
            }
            found.push(n);
            let leads = |e: &&PlacedElement| [ElementKind::Resistor, ElementKind::Supply].contains(&e.kind) && e.nodes.contains(&n);
            next.extend(self.elements.iter().filter(leads).flat_map(|e| e.nodes.iter().copied()));
        }
        found
    }
    pub fn definition(&self, e: &PlacedElement) -> &'d Element {
        &self.design.parts[e.part].elements[e.index]
    }
    pub fn pin_def(&self, r: PinRef) -> &'d PinDef {
        &self.design.def(r.part).pins[r.pin]
    }
    /// The supply pin of a part with a behavioural supply.
    fn behaviour_supply(&self, part: PartId) -> Option<usize> {
        self.design.def(part).behavior.as_ref()?.supply
    }
    fn fed_at(&self, part: PartId) -> Option<usize> {
        super::fed_at(self.design, part)
    }
    fn takes_at(&self, part: PartId, pin: usize) -> bool {
        super::takes_at(self.design, part, pin)
    }
    /// Current into this end of an element enters its part at a supply pin.
    pub fn is_supply_terminal(&self, e: &PlacedElement, terminal: usize) -> bool {
        e.pair.is_none() && matches!(self.definition(e).nodes[terminal], Node::Pin(pin) if self.takes_at(e.part, pin))
    }

    /// The elements whose currents together are that of a part without a supply pin, see [`PlacedElement::counted`]: all
    /// that hang at one end of a part with two ends, of others the first one.
    fn counted(&self, part: PartId) -> Vec<Option<bool>> {
        let elements = &self.design.parts[part].elements;
        let mut out = vec![None; elements.len()];
        if elements.is_empty() || self.fed_at(part).is_some() {
            return out;
        }
        let ends: BTreeSet<usize> =
            elements.iter().flat_map(|e| &e.nodes).filter_map(|n| if let Node::Pin(i) = n { Some(*i) } else { None }).collect();
        let end = ends.first().map(|end| Node::Pin(*end)).filter(|_| ends.len() == 2);
        let here = |e: &nihilo_ir::Element| end.as_ref().is_some_and(|end| e.nodes.contains(end));
        if end.is_none() || elements.iter().any(|e| here(e) && e.nodes.len() != 2) {
            // One that was left out carries nothing.
            if let Some(first) = elements.iter().position(|e| !e.is_left_out()) {
                out[first] = Some(false);
            }
            return out;
        }
        for (out, e) in out.iter_mut().zip(elements).filter(|(_, e)| here(e) && e.nodes[0] != e.nodes[1]) {
            *out = Some(Some(&e.nodes[0]) != end.as_ref());
        }
        out
    }

    /// Whether a part that is nothing but some transistors, diodes or contacts has a limit for each of them, and this is one
    /// that stands beside the first.
    fn is_beside(&self, part: PartId, index: usize) -> bool {
        use ElementKind::*;
        let (def, elements) = (self.design.def(part), &self.design.parts[part].elements);
        if super::way_to_coil(self.design, part) == Some(index) {
            return true;
        }
        let single = matches!(def.class, PartClass::Diode | PartClass::Led | PartClass::Transistor | PartClass::Switch | PartClass::Relay);
        let family = |kind| match kind {
            Nmos | Pmos => Some(0),
            Npn | Pnp => Some(1),
            Diode => Some(2),
            Switch => Some(3),
            _ => None,
        };
        let outside = |e: &nihilo_ir::Element| e.nodes.iter().all(|n| matches!(n, Node::Pin(_)));
        single
            && index > 0
            && self.fed_at(part).is_none()
            && def.pins.len() > 2
            && family(elements[index].kind).is_some_and(|x| Some(x) == family(elements[0].kind))
            && outside(&elements[index])
    }

    fn place_elements(&mut self) {
        let feeders = super::feeders(self.design);
        let mut others = 0;
        for (part, p) in self.design.parts.iter().enumerate() {
            let mut inner: BTreeMap<&str, NodeId> = BTreeMap::new();
            let counted = self.counted(part);
            for (index, e) in p.elements.iter().enumerate() {
                let nodes = e
                    .nodes
                    .iter()
                    .map(|n| match n {
                        Node::Pin(pin) => self.numbers.net(PinRef { part, pin: *pin }),
                        // Between grounded nodes it belongs to no cluster, and whatever sets its parameters changes nothing.
                        Node::Internal(_) if e.is_left_out() => self.ground,
                        Node::Internal(name) => *inner.entry(name).or_insert_with(|| {
                            self.names.push(format!("{}.{name}", p.path));
                            self.names.len() - 1
                        }),
                    })
                    .collect();
                let measured = index == 0 && self.fed_at(part).is_none();
                let harness = !self.design.def(part).on_board();
                let beside = (counted[index].is_none() && self.is_beside(part, index)).then(|| {
                    others += 1;
                    others - 1
                });
                let feeds = matches!(e.kind, ElementKind::Supply | ElementKind::Battery) && feeders.contains(&part);
                self.elements.push(PlacedElement {
                    part,
                    index,
                    kind: e.kind,
                    harness,
                    feeds,
                    nodes,
                    cluster: None,
                    measured,
                    counted: counted[index],
                    limited: e.kind == ElementKind::Switch
                        && ["limit", "arc"].iter().any(|x| e.params.get(*x).is_some_and(|v| *v != 0.0) || e.bind.contains_key(*x)),
                    choke: None,
                    choke_end: 0,
                    arms: 0,
                    behind: None,
                    mate: None,
                    beside,
                    pair: None,
                    boots: None,
                    stands: None,
                });
            }
        }
    }

    /// A converter without a second switch needs a diode on the board. The mean of a bridge knows nothing of it, so a source
    /// in the package gives the low side its volts. Where that diode is there, it gives them itself, and with them goes the
    /// heat: one with its numbers takes the place of the source. Without it the source stays.
    fn stand_in(&mut self) {
        use ElementKind::*;
        let (count, inside) = (self.elements.len(), self.numbers.net_count());
        let bridges: Vec<usize> = (0..count).filter(|i| self.elements[*i].kind == Bridge).collect();
        for bridge in bridges {
            let part = self.elements[bridge].part;
            let (middle, foot) = (self.elements[bridge].nodes[1], self.elements[bridge].nodes[2]);
            // Only a node inside the part lies apart from the ground of the board.
            let own = |e: &PlacedElement| e.part == part && e.kind == Supply && e.nodes[1] == foot && e.nodes[0] < inside;
            let source = (foot >= inside).then(|| self.elements.iter().position(own)).flatten();
            let Some(source) = source else { continue };
            let (low, high) = (self.close_to(self.elements[source].nodes[0]), self.close_to(middle));
            let is_it = |e: &PlacedElement| e.part != part && e.kind == Diode && low.contains(&e.nodes[0]) && high.contains(&e.nodes[1]);
            let diodes: Vec<usize> = (0..count).filter(|i| is_it(&self.elements[*i])).collect();
            if !diodes.is_empty() {
                // Between grounded nodes it carries nothing.
                self.elements[source].nodes = vec![self.ground; 2];
                for diode in diodes {
                    let e = &self.elements[diode];
                    let (nodes, stands) = (vec![e.nodes[0], foot], Some(Stand { bridge, diode }));
                    let (part, index, harness, counted) = (e.part, e.index, e.harness, e.counted);
                    self.elements.push(PlacedElement {
                        part,
                        index,
                        kind: Diode,
                        harness,
                        feeds: false,
                        nodes,
                        cluster: None,
                        measured: false,
                        counted,
                        beside: None,
                        limited: false,
                        choke: None,
                        choke_end: 0,
                        arms: 0,
                        behind: None,
                        mate: None,
                        pair: None,
                        boots: None,
                        stands,
                    });
                }
            }
        }
    }

    /// A node and those behind what measures a current.
    fn close_to(&self, node: NodeId) -> BTreeSet<NodeId> {
        let small = |e: &&PlacedElement| {
            e.kind == ElementKind::Resistor && self.definition(e).params.get("ohms").is_some_and(|ohms| *ohms <= SHUNT_OHMS)
        };
        let (mut found, mut next) = (BTreeSet::new(), vec![node]);
        while let Some(n) = next.pop() {
            if found.insert(n) {
                next.extend(self.elements.iter().filter(small).filter(|e| e.nodes.contains(&n)).flat_map(|e| e.nodes.iter().copied()));
            }
        }
        found
    }

    /// Only where the mean over a period says all: a second transistor beside one of them, a
    /// capacitor that is charged with every edge or a gate that opens and closes in different
    /// ways leaves the two as they are.
    fn find_pairs(&mut self) {
        use ElementKind::*;
        let count = self.elements.len();
        let at = |n: NodeId, terminal: usize| -> Vec<usize> {
            (0..count).filter(|i| self.elements[*i].kind == Nmos && self.elements[*i].nodes[terminal] == n).collect()
        };
        let mut found = Vec::new();
        for low in (0..count).filter(|i| self.elements[*i].kind == Nmos) {
            let (middle, source) = (self.elements[low].nodes[0], self.elements[low].nodes[2]);
            let [high] = at(middle, 2)[..] else { continue };
            let rail = self.elements[high].nodes[0];
            if middle == self.ground || at(middle, 0).len() != 1 || [rail, source].contains(&middle) || rail == source {
                continue;
            }
            let Some(shunt) = self.shunt_of(source) else { continue };
            let boots = self.boots(middle);
            if (shunt.is_some() && at(source, 2).len() != 1) || (boots.is_none() && self.is_charged(middle)) || self.is_counted(middle) {
                continue;
            }
            let own = [high, low].iter().any(|i| self.behaviour_supply(self.elements[*i].part).is_some());
            let Some((pins, resistors)) = self.gate_driver([high, low]) else { continue };
            let own_parts = [pins[0].part, self.elements[high].part, self.elements[low].part];
            if shunt.is_some_and(|i| self.is_measured(source, &[&own_parts[..], &[self.elements[i].part]].concat())) {
                continue;
            }
            let Some([contacts, series]) = self.contacts_at([rail, middle, source], pins[0]) else { continue };
            if !own {
                found.push((
                    Pair { bridge: 0, fets: [high, low], pins, resistors, shunt, contacts, series },
                    vec![rail, middle, source],
                    boots,
                ));
            }
        }
        for (pair, nodes, boots) in found {
            if let Some(diode) = boots {
                self.elements[diode].boots = Some(self.elements.len());
            }
            self.elements.push(PlacedElement {
                part: self.elements[pair.fets[0]].part,
                index: usize::MAX,
                kind: Bridge,
                harness: false,
                feeds: false,
                nodes,
                cluster: None,
                measured: false,
                counted: None,
                beside: None,
                limited: false,
                choke: None,
                choke_end: 0,
                arms: 0,
                behind: None,
                mate: None,
                pair: Some(self.pairs.len()),
                boots: None,
                stands: None,
            });
            self.pairs.push(Pair { bridge: self.elements.len() - 1, ..pair });
        }
    }

    /// The ripple is that of one coil. Others are allowed behind contacts that are open, and so is anything that hangs
    /// on a contact at the middle itself. What the driver holds the upper gate down with, from its pin `gate` to the middle, is none. Returns these contacts, and those that lie between the middle and its coil.
    fn contacts_at(&self, bridge: [NodeId; 3], gate: PinRef) -> Option<[[Option<usize>; CONTACTS]; 2]> {
        let list = |of: Vec<usize>| (of.len() <= CONTACTS).then(|| std::array::from_fn(|i| of.get(i).copied()));
        let (coils, mut contacts) = self.coils_and_contacts(bridge);
        let gate_node = self.numbers.net(gate);
        let holds = |i: &usize| self.elements[*i].part == gate.part && self.elements[*i].nodes.contains(&gate_node);
        contacts.extend(self.switches_at(bridge[1]).filter(|i| !holds(i)));
        let mut series = Vec::new();
        if let ([], Some((node, _, between))) = (&coils[..], self.behind_contacts(bridge)) {
            contacts.extend(self.coils_and_contacts([bridge[0], node, bridge[2]]).1);
            contacts.extend(self.switches_at(node));
            series = between;
        } else if coils.len() != 1 {
            return None;
        }
        contacts.retain(|i| !series.contains(i));
        contacts.sort();
        contacts.dedup();
        Some([list(contacts)?, list(series)?])
    }

    fn switches_at(&self, n: NodeId) -> impl Iterator<Item = usize> {
        (0..self.elements.len()).filter(move |i| self.elements[*i].kind == ElementKind::Switch && self.elements[*i].nodes.contains(&n))
    }

    /// The coils and motors at the middle of a bridge, and the contacts at the far ends of further ones, which carry
    /// nothing while these are open.
    fn coils_and_contacts(&self, bridge: [NodeId; 3]) -> (Vec<(usize, usize)>, Vec<usize>) {
        let behind = |(coil, end): (usize, usize)| {
            let e = &self.elements[coil];
            let far = (e.kind == ElementKind::Inductor).then(|| e.nodes[1 - end])?;
            // The losses of a wire are a resistor beside it.
            let beside = |x: &PlacedElement| x.kind == ElementKind::Resistor && x.nodes.iter().all(|n| e.nodes.contains(n));
            let ends_there = |x: &PlacedElement| x.nodes.contains(&far) && !beside(x);
            let mut there = (0..self.elements.len()).filter(|i| *i != coil && ends_there(&self.elements[*i]));
            there.next().filter(|i| self.elements[*i].kind == ElementKind::Switch && there.next().is_none())
        };
        let (wires, coils): (Vec<_>, Vec<_>) = self.find_chokes(bridge).into_iter().partition(|c| behind(*c).is_some());
        (coils, wires.into_iter().filter_map(behind).collect())
    }

    /// The only coil or motor of a bridge if none hangs on its middle itself, but one behind contacts that all lead to one
    /// node, as those of a relay between a bridge and its motor do; with this node and these contacts.
    fn behind_contacts(&self, bridge: [NodeId; 3]) -> Option<(NodeId, (usize, usize), Vec<usize>)> {
        if !self.coils_and_contacts(bridge).0.is_empty() {
            return None;
        }
        let far = |i: usize| self.elements[i].nodes.iter().copied().find(|n| *n != self.ground && !bridge.contains(n));
        let ways: Vec<(usize, NodeId)> = self.switches_at(bridge[1]).filter_map(|i| Some((i, far(i)?))).collect();
        let nodes: BTreeSet<NodeId> = ways.iter().map(|(_, n)| *n).collect();
        let coils_at = |n: NodeId| (n, self.coils_and_contacts([bridge[0], n, bridge[2]]).0);
        let mut found = nodes.into_iter().map(coils_at).filter(|(_, coils)| !coils.is_empty());
        let (node, coils) = found.next().filter(|_| found.next().is_none())?;
        let [coil] = coils[..] else { return None };
        // What must not be at the middle must not be there either.
        let between = || ways.into_iter().filter(|(_, n)| *n == node).map(|(i, _)| i).collect();
        (!self.is_charged(node) && !self.is_counted(node)).then(|| (node, coil, between()))
    }

    /// What may hold the gate of a transistor on the board. `None` for one that something holds always.
    fn loose_gate(&self, element: usize) -> Option<Gate> {
        use ElementKind::*;
        /// More is no connection, ohm.
        const LEAKS: f64 = 100e6;
        let e = &self.elements[element];
        let k = e.cluster.filter(|_| matches!(e.kind, Nmos | Pmos))?;
        if !matches!(self.definition(e).nodes[1], Node::Pin(_)) {
            return None;
        }
        let anchored = |n: NodeId| {
            let holds = |e: &PlacedElement| {
                let ends = |at: &[usize]| at.iter().any(|i| e.nodes[*i] == n);
                match e.kind {
                    Nmos | Pmos => ends(&[0, 2]),
                    Supply | Ldo | Battery | Opamp | Sense | Bridge | Npn | Pnp => e.nodes.contains(&n),
                    _ => false,
                }
            };
            // Of a part without a model and without elements nobody knows what it does to its pins.
            let unknown = |p: &PlacedPin| {
                let (part, def) = (&self.design.parts[p.r.part], self.design.def(p.r.part));
                p.net == n && def.behavior.is_none() && part.elements.is_empty() && !matches!(def.class, nihilo_ir::PartClass::Connector)
            };
            n == self.ground
                || self.home[n].is_none_or(|(home, _)| home != k)
                || self.design.nets.get(n).is_some_and(|n| n.kind != NetKind::Signal)
                || self.elements.iter().any(holds)
                || self.pins.iter().any(unknown)
        };
        let mut gate = Gate { element, links: Vec::new(), pins: Vec::new(), anchors: Vec::new() };
        // Nodes, and whether nothing but resistance lies before them.
        let (mut reached, mut todo) = (BTreeMap::from([(e.nodes[1], true)]), vec![(e.nodes[1], true)]);
        while let Some((n, solid)) = todo.pop() {
            if anchored(n) {
                if solid {
                    return None;
                }
                gate.anchors.push(n);
                continue;
            }
            for (i, e) in self.elements.iter().enumerate().filter(|(_, e)| e.nodes.contains(&n)) {
                let goes = match e.kind {
                    Resistor => self.definition(e).params["ohms"] < LEAKS,
                    Inductor | Pmsm | Dcmotor => true,
                    Switch => false,
                    Load => {
                        gate.links.push(i);
                        continue;
                    }
                    _ => continue,
                };
                gate.links.push(i);
                for other in e.nodes.iter().filter(|o| **o != n) {
                    let now = solid && goes;
                    if reached.get(other).is_none_or(|before| now && !before) {
                        reached.insert(*other, now);
                        todo.push((*other, now));
                    }
                }
            }
        }
        gate.links.sort();
        gate.links.dedup();
        gate.anchors.sort();
        gate.anchors.dedup();
        gate.pins = (0..self.pins.len()).filter(|i| reached.contains_key(&self.pins[*i].net)).collect();
        Some(gate)
    }

    fn find_stacks(&self) -> Vec<[usize; 2]> {
        use ElementKind::*;
        /// A resistor up to here only measures what flows, ohm.
        const MEASURES: f64 = 1.0;
        let behind = |n: NodeId, fits: &dyn Fn(NodeId) -> bool| {
            let shunts = self.elements.iter().filter(|e| e.kind == Resistor && self.definition(e).params["ohms"] <= MEASURES);
            fits(n) || shunts.into_iter().any(|e| e.nodes.contains(&n) && e.nodes.iter().any(|o| fits(*o)))
        };
        let fed = |n: NodeId| self.design.nets.get(n).is_some_and(|n| n.kind == NetKind::Power);
        // Terminals on the side of the supply and on that of ground.
        let ends = |i: usize| match self.elements[i].kind {
            Nmos => Some((self.elements[i].nodes[0], self.elements[i].nodes[2])),
            Pmos => Some((self.elements[i].nodes[2], self.elements[i].nodes[0])),
            _ => None,
        };
        let all: Vec<(usize, (NodeId, NodeId))> = (0..self.elements.len()).filter_map(|i| Some((i, ends(i)?))).collect();
        let mut out = Vec::new();
        for (upper, (top, middle)) in &all {
            if fed(*middle) || *middle == self.ground || !behind(*top, &fed) {
                continue;
            }
            let below = all.iter().filter(|(_, (from, to))| from == middle && to != top && behind(*to, &|n| n == self.ground));
            out.extend(below.map(|(lower, _)| [*upper, *lower]));
        }
        out.sort();
        out
    }

    /// What lies between the lower transistor and ground: nothing, one resistor, or something else.
    fn shunt_of(&self, source: NodeId) -> Option<Option<usize>> {
        if source == self.ground {
            return Some(None);
        }
        let to_ground = |e: &PlacedElement| e.kind == ElementKind::Resistor && e.nodes.contains(&source) && e.nodes.contains(&self.ground);
        let found: Vec<usize> = (0..self.elements.len()).filter(|i| to_ground(&self.elements[*i])).collect();
        if let [one] = found[..] { Some(Some(one)) } else { None }
    }

    /// Somebody but these parts, the bridge and its driver, looks at the shunt below it, through whatever resistors: an amplifier, or a chip that measures while the
    /// lower transistor conducts. The mean of a period has the mean of that shunt, in which the upper half counts as nothing. A driver
    /// that measures there itself asks for the current with `nh_half_bridge_now`.
    fn is_measured(&self, shunt: NodeId, own: &[PartId]) -> bool {
        use ElementKind::*;
        let mut nodes = vec![shunt];
        let mut next = 0;
        while let Some(n) = nodes.get(next).copied() {
            next += 1;
            for e in self.elements.iter().filter(|e| !own.contains(&e.part) && e.nodes.contains(&n)) {
                match e.kind {
                    Opamp | Sense => return true,
                    Resistor => {
                        let fed = |n: NodeId| self.design.nets.get(n).is_some_and(|n| n.kind != NetKind::Signal);
                        let more: Vec<NodeId> =
                            e.nodes.iter().copied().filter(|n| !fed(*n) && *n != self.ground && !nodes.contains(n)).collect();
                        nodes.extend(more);
                    }
                    _ => {}
                }
            }
        }
        let looks =
            |part: PartId| (0..self.design.parts[part].pins.len()).any(|pin| nodes.contains(&self.numbers.net(PinRef { part, pin })));
        (0..self.design.parts.len()).any(|part| !own.contains(&part) && self.design.def(part).behavior.is_some() && looks(part))
    }

    /// The diode that charges a floating supply on this node. Nothing but that may hang on the node through capacitors, and at the other end
    /// of those nothing but the diode, and what one part, the driver, has between there, the gate and the node. Then the supply goes up
    /// and down with the node, and the diode sees both ends of it while the lower transistor conducts.
    fn boots(&self, middle: NodeId) -> Option<usize> {
        use ElementKind::*;
        let on = |n: NodeId| self.elements.iter().enumerate().filter(move |(_, e)| e.nodes.contains(&n));
        let far = |e: &PlacedElement| e.nodes.iter().copied().find(|n| *n != middle);
        let mut tops: Vec<NodeId> = on(middle).filter(|(_, e)| e.kind == Capacitor).filter_map(|(_, e)| far(e)).collect();
        tops.dedup();
        let [top] = tops[..] else { return None };
        if top == self.ground || self.design.nets.get(top).is_some_and(|n| n.kind != NetKind::Signal) {
            return None;
        }
        // Another capacitor behind a resistor is one that follows every edge.
        let behind = on(middle).filter(|(_, e)| e.kind == Resistor).filter_map(|(_, e)| far(e));
        if behind.filter(|n| *n != self.ground).any(|n| on(n).any(|(_, e)| e.kind == Capacitor)) {
            return None;
        }
        let mut diodes = on(top).filter(|(_, e)| e.kind == Diode);
        let (diode, e) = diodes.next()?;
        if diodes.next().is_some() || e.nodes[1] != top || e.nodes[0] == middle {
            return None;
        }
        let mut others = on(top).filter(|(i, e)| *i != diode && e.kind != Capacitor);
        let driver = others.clone().map(|(_, e)| e.part).next()?;
        let within = others.all(|(_, e)| e.part == driver && matches!(e.kind, Switch | Load | Resistor));
        let capacitors = on(top).filter(|(_, e)| e.kind == Capacitor).all(|(_, e)| e.nodes.contains(&middle));
        (within && capacitors).then_some(diode)
    }

    /// A capacitor follows this node, directly or behind a resistor that leads to no coil.
    fn is_charged(&self, node: NodeId) -> bool {
        use ElementKind::*;
        let meets = |n: NodeId, kinds: &[ElementKind]| self.elements.iter().any(|e| kinds.contains(&e.kind) && e.nodes.contains(&n));
        let behind = self.elements.iter().filter(|e| e.kind == Resistor && e.nodes.contains(&node)).flat_map(|e| e.nodes.iter().copied());
        meets(node, &[Capacitor])
            || behind
                .filter(|n| *n != node && *n != self.ground)
                .any(|n| meets(n, &[Capacitor]) && !meets(n, &[Supply, Inductor, Pmsm, Dcmotor]))
    }

    /// A digital input follows this node: somebody waits for its edges.
    fn is_counted(&self, node: NodeId) -> bool {
        let on_it = |part: PartId, pin: usize| self.numbers.net(PinRef { part, pin }) == node;
        (0..self.design.parts.len()).any(|part| {
            let pins = &self.design.def(part).pins;
            (0..self.design.parts[part].pins.len()).any(|pin| pins[pin].kind == PinKind::Input && on_it(part, pin))
        })
    }

    /// The pins of one part that lead to both gates, and the resistors on the way.
    fn gate_driver(&self, fets: [usize; 2]) -> Option<([PinRef; 2], [Option<usize>; 2])> {
        let [high, low] = fets.map(|i| self.ways_to_gate(i));
        let one = |of: &[(PinRef, Option<usize>)], part| {
            let mut fits = of.iter().filter(|(pin, _)| pin.part == part);
            fits.next().filter(|_| fits.next().is_none()).copied()
        };
        let parts: BTreeSet<PartId> = high.iter().map(|(pin, _)| pin.part).collect();
        let found: Vec<_> = parts.into_iter().filter_map(|part| Some((one(&high, part)?, one(&low, part)?))).collect();
        let [((a, x), (b, y))] = found[..] else { return None };
        Some(([a, b], [x, y]))
    }

    fn ways_to_gate(&self, fet: usize) -> Vec<(PinRef, Option<usize>)> {
        use ElementKind::*;
        let gate = self.elements[fet].nodes[1];
        let mut ways = Vec::new();
        for (net, resistor) in std::iter::once((gate, None)).chain(self.elements.iter().enumerate().filter_map(|(i, e)| {
            let far = e.nodes.iter().copied().find(|n| !self.elements[fet].nodes.contains(n))?;
            (e.kind == Resistor && e.nodes.contains(&gate)).then_some((far, Some(i)))
        })) {
            for (part, p) in self.design.parts.iter().enumerate() {
                let (def, whole) = (self.design.def(part), self.design.parts[part].pins.len());
                let on = (0..whole).filter(|pin| self.numbers.net(PinRef { part, pin: *pin }) == net);
                if def.behavior.is_none() || def.is_virtual() || net == self.ground || part == self.elements[fet].part {
                    continue;
                }
                let drives = p.elements.iter().any(|e| e.kind == Load);
                let strange = |n: NodeId| {
                    let on_it = self.elements.iter().enumerate().filter(|(i, e)| *i != fet && e.part != part && e.nodes.contains(&n));
                    on_it.into_iter().any(|(_, e)| e.kind != Resistor)
                };
                if drives && !strange(net) && !strange(gate) {
                    ways.extend(on.map(|pin| (PinRef { part, pin }, resistor)));
                }
            }
        }
        ways
    }

    fn place_pins(&mut self) {
        let d = self.design;
        let lenient: BTreeSet<PinRef> = lenient_pins(d);
        for (part, p) in d.parts.iter().enumerate() {
            let def = d.def(part);
            let measures = def.pins.iter().any(|q| q.resolution.is_some());
            for (pin, wired) in p.pins.iter().enumerate() {
                let (r, q) = (PinRef { part, pin }, &def.pins[pin]);
                let supply = q.supply.as_deref().and_then(|s| def.pin(s));
                let high = supply.map(|s| self.numbers.net(PinRef { part, pin: s }));
                let nominal = high.and_then(|n| d.nets.get(n)?.volts).filter(|v| *v > 0.0);
                let trace = if wired.is_some() { TRACE_FARADS_PER_PIN } else { 0.0 };
                self.pins.push(PlacedPin {
                    r,
                    net: self.numbers.net(r),
                    high,
                    low: ground_net(d, &self.numbers, r),
                    enters: supply.is_some_and(|s| self.takes_at(part, s)),
                    volts: nominal.unwrap_or(3.3),
                    guard: if def.is_virtual() { Guard::None } else { guard(q) },
                    lenient: lenient.contains(&r),
                    measured: measures && q.kind == PinKind::Analog,
                    farads: q.farads.unwrap_or(if has_cell(q) { PIN_FARADS } else { 0.0 }) + trace,
                });
            }
        }
    }

    fn find_loads(&mut self) {
        for (number, p) in self.pins.iter().enumerate() {
            let part = p.r.part;
            let def = self.design.def(part);
            let q = &def.pins[p.r.pin];
            let feeds = def.pins.iter().any(|x| x.supply.as_deref() == Some(&q.name));
            if q.kind == PinKind::PowerIn || feeds || self.fed_at(part) == Some(p.r.pin) {
                self.loads.push(Load { pin: number, part, from: p.net, to: p.low, amps: None, heat: None });
            }
        }
    }

    /// Supply nets with a capacitor on them, which holds their voltage between two
    /// exchanges. A supply net without one is solved together with what hangs on
    /// it, like any other net. The switch before a pin that may come off is a wire, and that pin lives on the
    /// capacitors at its other end: otherwise each edge of a bus whose chip has its supply that way would be
    /// solved with all supplies of the board.
    fn supply_nets(&self) -> BTreeSet<NodeId> {
        let mut found = BTreeSet::new();
        for e in self.elements.iter().filter(|e| e.kind == ElementKind::Capacitor) {
            for n in &e.nodes {
                if *n != self.ground && self.design.nets.get(*n).is_some_and(|n| n.kind != NetKind::Signal) {
                    found.insert(*n);
                }
            }
        }
        let ohms = |e: &PlacedElement| self.definition(e).params.get("ron").copied();
        let wire = |e: &&PlacedElement| e.kind == ElementKind::Switch && ohms(e).is_some_and(|ohms| ohms <= WIRE_OHMS);
        let behind: Vec<NodeId> = self
            .elements
            .iter()
            .filter(wire)
            .flat_map(|e| [(e.nodes[0], e.nodes[1]), (e.nodes[1], e.nodes[0])])
            .filter(|(from, _)| *from == self.ground || found.contains(from))
            .map(|(_, to)| to)
            .filter(|n| *n != self.ground && self.design.nets.get(*n).is_some_and(|n| n.kind != NetKind::Signal))
            .collect();
        found.extend(behind);
        found
    }

    /// Free nets with a capacitor that a small resistance ties to a supply with little of its own, as what takes the ringing out of a
    /// plug does. Solved apart, the two hear of each other too late for that: a plug with 28 V rang up to 50 V instead of 32 V.
    fn dampers(&self, supplies: &BTreeSet<NodeId>) -> Vec<NodeId> {
        let free = |n: NodeId| n != self.ground && !supplies.contains(&n);
        let ohms = |e: &PlacedElement| self.design.parts[e.part].elements[e.index].params.get("ohms").copied().unwrap_or(f64::INFINITY);
        let ways: Vec<(NodeId, NodeId, f64)> = self
            .elements
            .iter()
            .filter(|e| e.kind == ElementKind::Resistor && e.nodes.iter().all(|n| *n != self.ground))
            .flat_map(|e| [(e.nodes[0], e.nodes[1], ohms(e)), (e.nodes[1], e.nodes[0], ohms(e))])
            .filter(|(from, to, ohms)| from != to && free(*to) && *ohms < DAMPING_OHMS)
            .collect();
        let mut found = Vec::new();
        for supply in supplies {
            let most = DAMPING_OHMS.min(DAMPING_SECONDS / self.holds_alone(*supply));
            let mut reached = vec![(*supply, 0.0)];
            let mut next = 0;
            while let Some((from, so_far)) = reached.get(next).copied() {
                next += 1;
                for (_, to, ohms) in ways.iter().filter(|w| w.0 == from) {
                    if so_far + ohms < most && reached.iter().all(|(n, _)| n != to) {
                        reached.push((*to, so_far + ohms));
                    }
                }
            }
            found.extend(reached[1..].iter().map(|(n, _)| *n).filter(|n| self.holds_alone(*n) >= KEPT_FARADS));
        }
        found
    }

    fn form_clusters(&mut self) {
        let supplies = self.supply_nets();
        let fixed = |n: NodeId| n == self.ground || supplies.contains(&n);
        let mut groups = Groups((0..self.names.len()).collect());
        // Nodes that belong to the supply cluster with everything around them.
        let mut joined: Vec<NodeId> = Vec::new();

        for e in self.elements.iter().filter(|e| !self.is_cable(e)) {
            let free: Vec<NodeId> = e.carrying().filter(|n| !fixed(*n)).collect();
            for w in free.windows(2) {
                groups.join(w[0], w[1]);
            }
            if e.kind == ElementKind::Ldo {
                joined.extend(&free);
            }
        }
        for p in self.pins.iter().filter(|p| has_cell(self.pin_def(p.r))) {
            for other in p.high.into_iter().chain([p.low]) {
                match (fixed(p.net), fixed(other)) {
                    (false, false) => groups.join(p.net, other),
                    (true, false) => joined.push(other),
                    _ => {}
                }
            }
        }
        for l in &self.loads {
            if !fixed(l.from) && !fixed(l.to) {
                groups.join(l.from, l.to);
            }
        }
        joined.extend(self.between_supplies(&supplies));
        joined.extend(self.join_wires(&supplies, &joined, &mut groups));
        joined.extend(self.inside_parts(&supplies, &mut groups));
        if self.small {
            joined.extend(self.dampers(&supplies));
        }
        let led = self.led(&supplies);
        joined.extend(led.iter().map(|pair| pair[0]));

        let joined: BTreeSet<usize> = joined.into_iter().map(|n| groups.find(n)).collect();
        let mut members: BTreeMap<usize, Vec<NodeId>> = BTreeMap::new();
        let mut supply: Vec<NodeId> = supplies.iter().copied().collect();
        let mut within = supplies.clone();
        for n in (0..self.names.len()).filter(|n| !fixed(*n)) {
            let g = groups.find(n);
            if joined.contains(&g) {
                supply.push(n);
                within.insert(n);
            } else {
                members.entry(g).or_default().push(n);
            }
        }
        let coils = self.tied_by_coils(&within, &mut groups);
        let mut ties = [coils.values().filter(|nodes| nodes.len() > 1).cloned().collect(), led].concat();
        // Over the milliohms of a coil a millivolt is some ten milliamperes. A supply that tells only now and then where it is would
        // have them flow, so the small form solves the coil with it. That of a buzzer leads to no other supply: it is a load, and what
        // it takes is counted.
        for (g, ends) in coils.into_iter().filter(|(_, ends)| self.small && ends.len() > 1) {
            let nodes = members.remove(&g).unwrap_or_default();
            supply.extend(&nodes);
            within.extend(&nodes);
            ties.push([ends, nodes].concat());
        }
        let (supplies, draws) = self.apart(supply, &within, &ties);
        self.supplies = supplies.len();
        let supplies = self.add_cables(supplies, &draws, &mut members);
        self.turn_cables(&supplies);
        let all = supplies.into_iter().chain(members.into_values());
        self.clusters = all.map(|nodes| Cluster { nodes, ..Cluster::default() }).collect();
    }

    /// For the small form: whether the wires of a machine lead one supply to many boards, none of which holds it at its plug.
    fn is_long_line(&self, within: &BTreeSet<NodeId>) -> bool {
        let wires = self.elements.iter().filter(|e| self.small && self.is_cable(e)).flat_map(|e| e.carrying());
        let plugs = wires.filter(|n| *n < self.numbers.net_count() && within.contains(n) && self.holds_alone(*n) < LOOSE);
        plugs.collect::<BTreeSet<_>>().len() > FEW_BOARDS
    }

    /// What holds the voltage of a net against ground, F: its capacitors, and a source that no switch cuts off.
    fn holds_alone(&self, n: NodeId) -> f64 {
        let on = |e: &&PlacedElement| e.nodes.contains(&n) && e.nodes.contains(&self.ground) && !self.is_cable(e);
        self.elements.iter().filter(on).map(|e| self.held_by(e)).sum()
    }

    /// What each wire of a cable that has inductance leads to, by the node inside of it.
    fn wires(&self) -> BTreeMap<NodeId, BTreeSet<NodeId>> {
        let mut ends: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
        for e in self.elements.iter().filter(|e| self.is_cable(e)) {
            for inside in e.carrying().filter(|n| *n >= self.numbers.net_count()) {
                ends.entry(inside).or_default().extend(e.carrying().filter(|n| *n != inside && *n != self.ground));
            }
        }
        ends
    }

    /// What a wire of a cable leads to is one net with it, unless there are supplies at both of its ends: those it
    /// keeps apart. A net counts as one here too that takes its voltage from a supply, as behind the switch of a stop.
    /// Returns the inside of the wires that keep nothing apart because neither end holds its voltage.
    fn join_wires(&self, supplies: &BTreeSet<NodeId>, joined: &[NodeId], groups: &mut Groups) -> Vec<NodeId> {
        let mut strong: BTreeSet<usize> = joined.iter().map(|n| groups.find(*n)).collect();
        strong.extend(self.inside_parts(supplies, groups).into_iter().map(|n| groups.find(n)));
        let (ends, nets) = (self.wires(), self.numbers.net_count());
        let is_strong: Vec<bool> = (0..self.names.len()).map(|n| supplies.contains(&n) || strong.contains(&groups.find(n))).collect();
        let weak: BTreeSet<NodeId> = ends.iter().filter(|(_, e)| e.iter().any(|n| !is_strong[*n])).map(|(n, _)| *n).collect();
        // A wire without anything inside has no inductance.
        for wire in self.elements.iter().filter(|e| self.is_cable(e)) {
            let free: Vec<NodeId> = wire.carrying().filter(|n| *n != self.ground && !supplies.contains(n)).collect();
            if wire.nodes.iter().all(|n| *n < nets) || free.iter().any(|n| weak.contains(n)) {
                free.windows(2).for_each(|w| groups.join(w[0], w[1]));
            }
        }
        let loose = |e: &BTreeSet<NodeId>| e.iter().filter(|n| self.holds_alone(**n) < LOOSE).count();
        ends.iter().filter(|(n, e)| !weak.contains(n) && loose(e) > 1).map(|(n, _)| *n).collect()
    }

    /// The nodes of the supplies, those together that solve each other's voltages at once, the firmest first, and
    /// who draws from whom: nobody from one who comes after.
    ///
    /// Two things keep supplies apart. What the parts of a machine feel of each other comes through the inductance of
    /// its wires. And a net with much to ground is a rail for all but those who have most to do with it, as a supply
    /// is one for a signal, so each can go at its own pace.
    fn apart(&self, supply: Vec<NodeId>, within: &BTreeSet<NodeId>, ties: &[Vec<NodeId>]) -> (Vec<Vec<NodeId>>, Draws) {
        if !self.parted && !self.elements.iter().any(|e| self.is_cable(e)) {
            return (vec![supply], Draws::new());
        }
        let firm: BTreeSet<NodeId> = supply.iter().copied().filter(|n| self.holds_alone(*n) >= FIRM).collect();
        let mut together = Groups((0..self.names.len()).collect());
        // The boards on a long line meet in its signals, too, and through those what each of them has behind its capacitors would be
        // solved with the line and with all others whenever a controller wakes.
        let long = self.is_long_line(within);
        let mut join = |nodes: Vec<NodeId>| {
            let is_free = |n: &NodeId| *n != self.ground && !firm.contains(n) && (!long || within.contains(n));
            let nodes: Vec<NodeId> = nodes.into_iter().filter(is_free).collect();
            for w in nodes.windows(2) {
                together.join(w[0], w[1]);
            }
        };
        for (id, p) in self.design.parts.iter().enumerate().filter(|(id, _)| !self.is_cable_part(*id)) {
            let inside = self.elements.iter().filter(|e| e.part == id);
            // What a chip with a model has at one pin and at another meets in its model, which hears of both at moments of its own.
            if self.parted && self.design.def(id).behavior.is_some() {
                inside.for_each(|e| join(e.nodes.clone()));
            } else {
                join(p.pins.iter().flatten().copied().chain(inside.flat_map(|e| e.nodes.iter().copied())).collect());
            }
        }
        // A wire without inductance between two of them.
        let direct = |e: &&PlacedElement| e.nodes.iter().all(|n| *n == self.ground || within.contains(n));
        for e in self.elements.iter().filter(|e| self.is_cable(e)).filter(direct) {
            join(e.nodes.clone());
        }
        // A regulator holds its output through milliohms, and a switch or a shunt ties two firm nets as closely. Apart,
        // one side would take a long step with a millivolt that the other lost in its last microsecond, and that times
        // a hundred siemens for the whole step is a charge that nobody gave.
        for e in self.elements.iter().filter(|e| !self.is_cable(e)) {
            let ends: Vec<NodeId> = e.carrying().filter(|n| *n != self.ground && within.contains(n)).collect();
            if e.kind == ElementKind::Ldo || ends.iter().all(|n| firm.contains(n)) {
                for w in ends.windows(2) {
                    together.join(w[0], w[1]);
                }
            }
        }
        // The coil of a converter ties its output to its input in the same way.
        for tie in ties {
            tie.windows(2).for_each(|w| together.join(w[0], w[1]));
        }
        let mut found: Vec<Vec<NodeId>> = Vec::new();
        let mut draws = Draws::new();
        self.give_firm(&firm, within, &mut together, &mut draws);
        let mut names: Vec<usize> = Vec::new();
        for n in supply {
            let g = together.find(n);
            match names.iter().position(|known| *known == g) {
                Some(k) => found[k].push(n),
                None => {
                    names.push(g);
                    found.push(vec![n]);
                }
            }
        }
        if found.is_empty() {
            return (vec![Vec::new()], draws);
        }
        let mut by_hold: Vec<usize> = (0..found.len()).collect();
        by_hold.sort_by(|a, b| self.holds(&found[*b]).total_cmp(&self.holds(&found[*a])));
        let place = |g: usize| by_hold.iter().position(|k| names[*k] == g);
        let draws = draws.iter().filter_map(|(who, from)| Some((place(*who)?, place(*from)?))).collect();
        let found = by_hold.iter().map(|k| std::mem::take(&mut found[*k])).collect();
        in_order(found, &draws).expect("give_firm() leaves no circle")
    }

    /// The supplies that the coil of a converter lies between, with what else hangs there. While it conducts, its resistance and the
    /// capacitor behind it settle within microseconds, and in steps of milliseconds each side would answer to where the other was.
    /// By the group of what is not a supply. Without parted supplies the small form asks for each coil.
    fn tied_by_coils(&self, within: &BTreeSet<NodeId>, groups: &mut Groups) -> BTreeMap<usize, Vec<NodeId>> {
        let is_free = |n: &NodeId| *n != self.ground && !within.contains(n);
        let mut homes: BTreeSet<usize> = BTreeSet::new();
        for e in self.elements.iter().filter(|e| e.kind == ElementKind::Inductor && !self.is_cable(e)) {
            let ohms = self.definition(e).params.get("dcr").copied().unwrap_or(0.0);
            let every = self.small && !self.parted;
            let quick = |n: &NodeId| within.contains(n) && (every || ohms * self.holds_alone(*n) < TIED);
            if e.nodes.iter().any(quick) {
                homes.extend(e.nodes.iter().copied().filter(is_free).map(|n| groups.find(n)));
            }
        }
        homes.extend(self.pumped(within).into_iter().map(|n| groups.find(n)));
        let mut ends = |g: usize| -> Vec<NodeId> {
            let beside = self.elements.iter().filter(|e| !self.is_cable(e) && e.carrying().any(|n| is_free(&n) && groups.find(n) == g));
            let found: BTreeSet<NodeId> = beside.flat_map(|e| e.nodes.iter().copied()).filter(|n| within.contains(n)).collect();
            found.into_iter().collect()
        };
        homes.into_iter().map(|g| (g, ends(g))).collect()
    }

    /// For the small form: an end of each capacitor that switches or diodes hang now on one supply and now on another that has not much
    /// more itself. What a stroke of such a pump brings moves that supply while it flows: told of it only afterwards, the capacitor
    /// brings too much or too little each time.
    fn pumped(&self, within: &BTreeSet<NodeId>) -> Vec<NodeId> {
        use ElementKind::{Capacitor, Diode, Resistor, Switch};
        let is_free = |n: NodeId| n != self.ground && !within.contains(&n);
        let farads = |e: &PlacedElement| self.design.parts[e.part].elements[e.index].params.get("farads").copied().unwrap_or(0.0);
        let on = |n: NodeId| self.elements.iter().filter(move |e| e.carrying().any(|o| o == n));
        let moves = |n: NodeId, farads: f64| {
            let hung = on(n).filter(|e| matches!(e.kind, Switch | Diode)).flat_map(|e| e.carrying());
            hung.filter(|o| within.contains(o)).any(|o| farads > PUMPED_SHARE * self.holds_alone(o))
        };
        let capacitors = self.elements.iter().filter(|e| self.small && e.kind == Capacitor && farads(e) >= KEPT_FARADS);
        capacitors
            .filter(|e| e.nodes.iter().all(|n| is_free(*n) && on(*n).all(|e| matches!(e.kind, Capacitor | Diode | Resistor | Switch))))
            .filter(|e| e.nodes.iter().any(|n| moves(*n, farads(e))))
            .map(|e| e.nodes[0])
            .collect()
    }

    /// Joins each firm net to those who have most to do with it. The others draw from it, but nobody from one who
    /// draws from him: those are solved together.
    fn give_firm(&self, firm: &BTreeSet<NodeId>, within: &BTreeSet<NodeId>, together: &mut Groups, draws: &mut Draws) {
        let mut wanted: Vec<(NodeId, NodeId)> = Vec::new();
        for n in firm {
            let beside = |o: &&NodeId| *o != n && **o != self.ground && !firm.contains(o) && within.contains(o);
            let mut near: BTreeMap<usize, usize> = BTreeMap::new();
            for e in self.elements.iter().filter(|e| !self.is_cable(e) && e.nodes.contains(n)) {
                e.nodes.iter().filter(beside).for_each(|o| *near.entry(together.find(*o)).or_default() += 1);
            }
            let Some(owner) = near.iter().max_by_key(|(g, count)| (**count, Reverse(**g))).map(|(g, _)| *g) else { continue };
            wanted.push((*n, owner));
            wanted.extend(near.keys().filter(|g| **g != owner).map(|g| (*g, *n)));
        }
        // The first of the pairs of each net joins it to its owner.
        for (n, owner) in wanted.iter().filter(|(n, _)| firm.contains(n)) {
            together.join(*n, *owner);
        }
        loop {
            let mut now = Draws::new();
            for (who, from) in wanted.iter().filter(|(who, _)| !firm.contains(who)) {
                now.insert((together.find(*who), together.find(*from)));
            }
            now.retain(|(who, from)| who != from);
            match now.iter().find(|(who, from)| reaches(&now, *from, *who)) {
                Some((who, from)) => together.join(*who, *from),
                None => {
                    *draws = now;
                    return;
                }
            }
        }
    }

    /// How firmly supplies stay where they are when a cable starts to draw: a source for ever, others as long as
    /// their capacitors last, F.
    fn holds(&self, nodes: &[NodeId]) -> f64 {
        let on = |e: &&PlacedElement| e.nodes.contains(&self.ground) && e.nodes.iter().any(|n| nodes.contains(n));
        self.elements.iter().filter(on).map(|e| self.held_by(e)).sum()
    }

    fn held_by(&self, e: &PlacedElement) -> f64 {
        match e.kind {
            ElementKind::Battery => f64::INFINITY,
            ElementKind::Supply if self.design.def(e.part).is_virtual() => f64::INFINITY,
            ElementKind::Capacitor => self.design.parts[e.part].elements[e.index].params.get("farads").copied().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    /// A cable from one supply to another is solved with the one that holds less, and the other hears what it draws.
    /// The other way round what one step brings through the cable could lift that supply out of all bounds. For the
    /// same reason a net that hardly holds its voltage, as behind an open switch, has its cables solved with it,
    /// unless two supplies then drew from each other. Returns the supplies in an order in which nobody draws from
    /// one who comes after, for the runtime plans them from the last to the first.
    fn add_cables(&self, mut supplies: Vec<Vec<NodeId>>, draws: &Draws, members: &mut BTreeMap<usize, Vec<NodeId>>) -> Vec<Vec<NodeId>> {
        let mut wires: Vec<(Vec<NodeId>, BTreeSet<NodeId>)> = Vec::new();
        members.retain(|_, nodes| {
            let mut around = self.elements.iter().filter(|e| e.nodes.iter().any(|n| nodes.contains(n))).peekable();
            if around.peek().is_none() || around.clone().any(|e| !self.is_cable(e)) {
                return true;
            }
            let outside = |n: &NodeId| !nodes.contains(n) && *n != self.ground;
            let ends: BTreeSet<NodeId> = around.flat_map(|e| e.nodes.iter().copied()).filter(outside).collect();
            if ends.is_empty() || ends.iter().any(|n| !supplies.iter().any(|s| s.contains(n))) {
                return true;
            }
            wires.push((std::mem::take(nodes), ends));
            false
        });
        let of = |n: &NodeId| supplies.iter().position(|s| s.contains(n));
        let last = |ends: &BTreeSet<NodeId>| ends.iter().filter_map(of).max();
        let loose = |ends: &BTreeSet<NodeId>| ends.iter().find(|n| self.holds_alone(**n) < LOOSE).and_then(of);
        let with = |homes: &[usize]| {
            let mut all = draws.clone();
            for ((_, ends), home) in wires.iter().zip(homes) {
                all.extend(ends.iter().filter_map(of).filter(|k| k != home).map(|k| (*home, k)));
            }
            all
        };
        let mut homes: Vec<usize> = wires.iter().filter_map(|(_, ends)| loose(ends).or_else(|| last(ends))).collect();
        let mut all = with(&homes);
        if all.iter().any(|(who, from)| reaches(&all, *from, *who)) {
            homes = wires.iter().filter_map(|(_, ends)| last(ends)).collect();
            all = with(&homes);
        }
        for ((mut nodes, _), k) in wires.into_iter().zip(homes) {
            supplies[k].append(&mut nodes);
        }
        in_order(supplies, &all).expect("whoever comes last draws from those before").0
    }

    /// What another supply does reaches the unit with the cable through its coil, which makes a ramp of a jump.
    /// A wire is a contact in a row with a coil and what lies beside that, and which of them comes first makes no
    /// difference to its ends.
    fn turn_cables(&mut self, supplies: &[Vec<NodeId>]) {
        for own in supplies {
            for middle in own {
                let mut at: Vec<usize> = (0..self.elements.len()).filter(|i| self.elements[*i].nodes.contains(middle)).collect();
                if at.iter().any(|i| !self.is_cable(&self.elements[*i])) {
                    continue;
                }
                let Some(contact) = at.iter().position(|i| self.elements[*i].kind == ElementKind::Switch) else { continue };
                let contact = at.remove(contact);
                let [a, before] = self.elements[contact].nodes[..] else { continue };
                let Some(b) = at.first().map(|i| self.elements[*i].nodes[1]) else { continue };
                let in_a_row = before == *middle && at.iter().all(|i| self.elements[*i].nodes == [*middle, b]);
                if in_a_row && own.contains(&b) && !own.contains(&a) {
                    at.iter().for_each(|i| self.elements[*i].nodes = vec![a, *middle]);
                    self.elements[contact].nodes = vec![*middle, b];
                }
            }
        }
    }

    /// A wire between two units of a machine: its inductance keeps their supplies apart.
    fn is_cable(&self, e: &PlacedElement) -> bool {
        self.is_cable_part(e.part)
    }
    fn is_cable_part(&self, part: PartId) -> bool {
        let def = self.design.def(part);
        def.package == "machine" && def.name == "Cable"
    }

    /// Free nodes on a path of transistors, diodes, coils and switches between two
    /// supply nets, or at the gate of a transistor between two. A resistor counts where it
    /// ends at a supply net without a capacitor, as behind the diode that feeds a regulator:
    /// what goes through it is the current of a supply, and not that of a pull-up.
    fn between_supplies(&self, supplies: &BTreeSet<NodeId>) -> Vec<NodeId> {
        use ElementKind::*;
        let free = |n: NodeId| n != self.ground && !supplies.contains(&n);
        let bare = |n: NodeId| free(n) && self.design.nets.get(n).is_some_and(|n| n.kind != NetKind::Signal);
        let mut strong = Groups((0..self.names.len()).collect());
        let mut touches: Vec<(NodeId, NodeId)> = Vec::new();
        let mut found = Vec::new();
        for e in &self.elements {
            let strongly = matches!(e.kind, Nmos | Pmos | Npn | Pnp | Diode | Inductor | Switch | Bridge | Pmsm | Dcmotor | Battery);
            if !strongly && !(e.kind == Resistor && e.nodes.iter().any(|n| bare(*n))) {
                continue;
            }
            if self.is_cable(e) {
                continue;
            }
            for (a, b) in e.kind.ways().iter().map(|(a, b)| (e.nodes[*a], e.nodes[*b])) {
                match (free(a), free(b)) {
                    (true, true) => strong.join(a, b),
                    (true, false) if supplies.contains(&b) => touches.push((a, b)),
                    (false, true) if supplies.contains(&a) => touches.push((b, a)),
                    (false, false) if a != b && supplies.contains(&a) && supplies.contains(&b) => {
                        found.extend(e.nodes.iter().copied().filter(|n| free(*n)));
                    }
                    _ => {}
                }
            }
        }
        // Behind a switch that feeds other units the current of a supply flows, too.
        for ends in self.wires().values() {
            for n in ends.iter().filter(|n| free(**n)) {
                touches.extend(ends.iter().filter(|s| supplies.contains(s)).map(|s| (*n, *s)));
            }
        }
        let mut ends: BTreeMap<usize, BTreeSet<NodeId>> = BTreeMap::new();
        for (n, supply) in touches {
            ends.entry(strong.find(n)).or_default().insert(supply);
        }
        found.extend(ends.into_iter().filter(|(_, s)| s.len() > 1).map(|(n, _)| n));
        found
    }

    /// A net with nothing on it but diodes, such as the middle of two that stand against each other for a surge of either sign. It is no more
    /// than the inside of a part that has both: when a plug rings it clamps the supply within a fraction of a microsecond.
    fn is_between_diodes(&self, n: NodeId) -> bool {
        let mut on = self.elements.iter().filter(|e| e.nodes.contains(&n)).peekable();
        on.peek().is_some()
            && on.all(|e| e.kind == ElementKind::Diode)
            && !self.pins.iter().any(|p| p.net == n && has_cell(self.pin_def(p.r)))
    }

    /// Groups that touch a supply net and either lie inside parts entirely or hold
    /// a source: what feeds a supply net is solved with it.
    fn inside_parts(&self, supplies: &BTreeSet<NodeId>, groups: &mut Groups) -> Vec<NodeId> {
        let nets = self.numbers.net_count();
        let mut touching = BTreeSet::new();
        let mut feeding = BTreeSet::new();
        for e in self.elements.iter().filter(|e| !self.is_cable(e)) {
            let Some(n) = e.carrying().find(|n| *n != self.ground && !supplies.contains(n)) else { continue };
            let g = groups.find(n);
            if e.nodes.iter().any(|n| supplies.contains(n)) {
                touching.insert(g);
            }
            if matches!(e.kind, ElementKind::Supply | ElementKind::Battery) {
                feeding.insert(g);
            }
        }
        let alone = |n: &NodeId| self.small && self.is_between_diodes(*n);
        let with_net: BTreeSet<usize> = (0..nets).filter(|n| !alone(n)).map(|n| groups.find(n)).collect();
        touching.into_iter().filter(|g| feeding.contains(g) || !with_net.contains(g)).collect()
    }

    /// For the small form: each node that a resistor and beside it a capacitor lead to a supply, with that supply, as the middle of a
    /// divider that shall hear at once when its output falls. Such a node is told how fast the supply goes. From one that tells
    /// others only now and then how far it has gone it would get each of these jumps whole.
    fn led(&self, supplies: &BTreeSet<NodeId>) -> Vec<Vec<NodeId>> {
        let pairs = |kind: ElementKind| -> BTreeSet<(NodeId, NodeId)> {
            let of_kind = self.elements.iter().filter(|e| self.small && e.kind == kind && !self.is_cable(e));
            let both = of_kind.flat_map(|e| [(e.nodes[0], e.nodes[1]), (e.nodes[1], e.nodes[0])]);
            both.filter(|(n, s)| *n != self.ground && !supplies.contains(n) && supplies.contains(s)).collect()
        };
        pairs(ElementKind::Capacitor).intersection(&pairs(ElementKind::Resistor)).map(|(n, s)| vec![*n, *s]).collect()
    }

    /// Gives everything its cluster and its place in the tables.
    fn assign(&mut self) {
        self.home = vec![None; self.names.len()];
        for (k, c) in self.clusters.iter().enumerate() {
            for n in &c.nodes {
                self.home[*n] = Some((k, 0));
            }
        }
        self.sort_elements();
        self.stacks = self.find_stacks();
        self.find_ties();
        self.order_nodes();
        self.find_watches();
        self.find_rails();
        self.gates = (0..self.elements.len()).filter_map(|i| self.loose_gate(i)).collect();
        // A chip looks after those that it has inside.
        let strained = |e: &PlacedElement| {
            let transistor = self.design.def(e.part).class == PartClass::Transistor;
            transistor && !e.harness && e.cluster.is_some() && matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos)
        };
        self.strains = (0..self.elements.len()).filter(|i| strained(&self.elements[*i])).collect();
        self.find_meters();
        let mut at = 1;
        for c in &mut self.clusters {
            c.at = at;
            at += c.positions();
        }
        let taps: BTreeSet<NodeId> = self.clusters.iter().flat_map(|c| c.rails.iter().copied()).collect();
        let loaded = self.loads.iter().filter(|l| self.draws_from_supply(l)).map(|l| l.from);
        self.taps = taps.into_iter().chain(loaded).collect::<BTreeSet<_>>().into_iter().collect();
        let home = &self.home;
        self.taps.sort_by_key(|n| (home[*n].map(|(k, _)| k), *n));
    }

    fn cluster_of(&self, nodes: impl Iterator<Item = NodeId>) -> Option<usize> {
        // The supply nodes are fixed for all other clusters.
        nodes.filter_map(|n| self.home[n]).map(|(k, _)| k).max()
    }

    fn sort_elements(&mut self) {
        // A motor that is shorted to ground has a current all the same: its own turning drives it.
        let turned = |e: &PlacedElement| matches!(e.kind, ElementKind::Pmsm | ElementKind::Dcmotor).then_some(0);
        let clusters: Vec<Option<usize>> = self.elements.iter().map(|e| self.cluster_of(e.carrying()).or_else(|| turned(e))).collect();
        for (e, k) in self.elements.iter_mut().zip(clusters) {
            e.cluster = k;
        }
        let place = |e: &PlacedElement| (e.cluster.unwrap_or(usize::MAX), e.part, e.index, e.pair);
        let mut order: Vec<usize> = (0..self.elements.len()).collect();
        order.sort_by_key(|i| place(&self.elements[*i]));
        self.elements.sort_by_key(place);
        let now = |before: usize| order.iter().position(|i| *i == before).expect("it is still there");
        for p in &mut self.pairs {
            p.bridge = now(p.bridge);
            p.fets = p.fets.map(now);
            p.resistors = p.resistors.map(|r| r.map(now));
            p.shunt = p.shunt.map(now);
            p.contacts = p.contacts.map(|c| c.map(now));
            p.series = p.series.map(|c| c.map(now));
        }
        for e in &mut self.elements {
            e.boots = e.boots.map(now);
            e.stands = e.stands.map(|s| Stand { bridge: now(s.bridge), diode: now(s.diode) });
        }
        for (k, c) in self.clusters.iter_mut().enumerate() {
            c.elements = range_of(&self.elements, |e| e.cluster == Some(k));
            c.coils = c.elements.clone().flat_map(|i| std::iter::repeat_n(i, currents(self.elements[i].kind))).collect();
        }
        for i in 0..self.elements.len() {
            let e = &self.elements[i];
            if e.kind != ElementKind::Bridge {
                continue;
            }
            let nodes = [e.nodes[0], e.nodes[1], e.nodes[2]];
            // A bridge inside a chip is not told to switch when a contact opens.
            let behind = self.behind_contacts(nodes).filter(|_| e.pair.is_some()).map(|(_, coil, _)| coil);
            if let Some((choke, end)) = behind.or_else(|| self.find_choke(nodes)) {
                self.elements[i].choke = Some(choke);
                self.elements[i].choke_end = end;
                // Coils that meet in a star share their ripple like the phases of a motor.
                let star = self.star_of(choke, end);
                self.elements[i].arms = if star.len() > 1 { star.len() } else { 0 };
                let own = *self.elements[choke].choke.get_or_insert(i);
                let first = star.iter().filter_map(|coil| self.elements[*coil].choke).min().unwrap_or(own);
                self.elements[i].mate = if first == i { Some(i) } else { self.elements[first].mate.replace(i) };
            }
        }
        for i in 0..self.elements.len() {
            self.elements[i].behind = self.coil_before(i);
        }
        for (number, p) in self.pins.iter().enumerate() {
            if let (true, Some((k, _))) = (has_cell(self.pin_def(p.r)), self.home[p.net]) {
                self.clusters[k].pins.push(number);
            }
        }
        for c in &mut self.clusters {
            c.pins.sort_by_key(|i| self.pins[*i].guard == Guard::None);
        }
    }

    /// The coil that lies between a supply and everything else. A resistor beside it may stand for its iron.
    fn coil_before(&self, supply: usize) -> Option<usize> {
        use ElementKind::*;
        let own = &self.elements[supply];
        let of = |n: NodeId| {
            let there = (0..self.elements.len()).filter(|i| *i != supply && self.elements[*i].nodes.contains(&n));
            let (coils, others): (Vec<_>, Vec<_>) = there.partition(|i| self.elements[*i].kind == Inductor);
            let [coil] = coils[..] else { return None };
            let far = self.elements[coil].nodes.iter().copied().find(|x| *x != n)?;
            let beside = |i: &usize| self.elements[*i].kind == Resistor && self.elements[*i].nodes.contains(&far);
            // Nothing outside of the part is there.
            (n >= self.numbers.net_count() && others.iter().all(beside)).then_some(coil)
        };
        (own.kind == Supply).then(|| own.nodes.iter().find_map(|n| of(*n))).flatten()
    }

    /// All coils that meet behind this one at a point that nothing holds, itself included. There may be a
    /// resistor or a source on the way.
    fn star_of(&self, coil: usize, end: usize) -> Vec<usize> {
        use ElementKind::*;
        if self.elements[coil].kind != Inductor {
            return Vec::new();
        }
        // A bridge ends at its middle, or behind the contacts between that and its coil.
        let mut middles = Vec::new();
        for e in self.elements.iter().filter(|e| e.kind == Bridge) {
            middles.push(e.nodes[1]);
            middles.extend(self.behind_contacts([e.nodes[0], e.nodes[1], e.nodes[2]]).map(|(node, ..)| node));
        }
        let mut nodes = vec![self.elements[coil].nodes[1 - end]];
        let (mut next, mut found) = (0, BTreeSet::new());
        while let Some(n) = nodes.get(next).copied() {
            next += 1;
            if n == self.ground || middles.contains(&n) {
                return Vec::new();
            }
            for (i, x) in self.elements.iter().enumerate().filter(|(_, x)| x.nodes.contains(&n)) {
                match x.kind {
                    Inductor => drop(found.insert(i)),
                    Resistor | Supply => {
                        let more = x.nodes.iter().filter(|far| !nodes.contains(far) && !middles.contains(far));
                        nodes.extend(more.copied().collect::<Vec<_>>());
                    }
                    _ => return Vec::new(),
                }
            }
        }
        found.into_iter().collect()
    }

    /// The first coil or motor that the middle of a bridge leads to, directly or through
    /// resistors.
    fn find_choke(&self, bridge: [NodeId; 3]) -> Option<(usize, usize)> {
        let all = self.find_chokes(bridge);
        let contact = |e: &PlacedElement, n: NodeId| e.kind == ElementKind::Switch && e.nodes.contains(&n);
        let opens = |(i, end): (usize, usize)| {
            let e = &self.elements[i];
            e.kind == ElementKind::Inductor && self.elements.iter().any(|x| contact(x, e.nodes[1 - end]))
        };
        all.iter().find(|c| !opens(**c)).or(all.first()).copied()
    }

    /// Whatever keeps a current through the middle flowing, and which of its terminals is on that side.
    fn find_chokes(&self, [high, middle, low]: [NodeId; 3]) -> Vec<(usize, usize)> {
        use ElementKind::*;
        let ends = |n: NodeId| n == self.ground || high == n || low == n;
        let mut nodes = vec![middle];
        let (mut next, mut found) = (0, Vec::new());
        while let Some(n) = nodes.get(next).copied() {
            next += 1;
            for (i, x) in self.elements.iter().enumerate() {
                let Some(end) = x.nodes.iter().position(|x| *x == n) else { continue };
                match x.kind {
                    // Its other end may be reached as well, through a resistor beside it.
                    Inductor | Pmsm | Dcmotor if found.iter().any(|(known, _)| *known == i) => {}
                    Inductor | Pmsm | Dcmotor => found.push((i, end)),
                    Resistor => nodes.extend(x.nodes.iter().filter(|n| !ends(**n) && !nodes.contains(n)).copied().collect::<Vec<_>>()),
                    _ => {}
                }
            }
        }
        found
    }

    /// Paths whose far end is no fixed voltage.
    fn find_ties(&mut self) {
        let free = |k: usize, n: NodeId| matches!(self.home[n], Some((home, _)) if home == k);
        for (k, c) in self.clusters.iter().enumerate() {
            for &pin in &c.pins {
                let p = &self.pins[pin];
                if let Some(high) = p.high.filter(|n| free(k, *n) && *n != p.net) {
                    self.ties.push(Tie { cluster: k, kind: TieKind::High, pin: Some(pin), from: p.net, to: high });
                }
                if free(k, p.low) && p.low != p.net {
                    self.ties.push(Tie { cluster: k, kind: TieKind::Low, pin: Some(pin), from: p.net, to: p.low });
                }
            }
        }
        for l in &self.loads {
            // From a supply net to ground the supply cluster counts it as current
            // that is drawn from outside.
            if let Some(k) = self.cluster_of([l.from, l.to].into_iter())
                && !(k < self.supplies && l.to == self.ground)
                && l.from != l.to
            {
                self.ties.push(Tie { cluster: k, kind: TieKind::Load, pin: Some(l.pin), from: l.from, to: l.to });
            }
        }
        // The small form knows nothing of them, and all the grounds of many boards on one line would meet each other there.
        let paths = if self.small { 0..0 } else { self.supplies..self.clusters.len() };
        let joint: BTreeSet<(NodeId, NodeId)> = paths.flat_map(|k| self.connected_supplies(k)).collect();
        let home = |n: NodeId| self.home[n].map(|(k, _)| k);
        let within = joint.into_iter().filter_map(|(from, to)| Some((home(from).filter(|k| home(to) == Some(*k))?, from, to)));
        let joint: Vec<Tie> = within.map(|(cluster, from, to)| Tie { cluster, kind: TieKind::Joint, pin: None, from, to }).collect();
        self.ties.extend(joint);
        self.ties.sort_by_key(|t| (t.cluster, t.kind, t.pin));
        for (k, c) in self.clusters.iter_mut().enumerate() {
            c.ties = range_of(&self.ties, |t| t.cluster == k);
        }
    }

    /// The supply nodes that something of a cluster touches.
    fn met_supplies(&self, k: usize) -> BTreeSet<NodeId> {
        let c = &self.clusters[k];
        let elements = self.elements[c.elements.clone()].iter().flat_map(|e| e.carrying());
        let pins = c.pins.iter().flat_map(|p| self.pins[*p].high.into_iter().chain([self.pins[*p].low]));
        let ties = self.ties.iter().filter(|t| t.cluster == k).flat_map(|t| [t.from, t.to]);
        elements.chain(pins).chain(ties).filter(|n| self.is_supply(*n)).collect()
    }

    /// Every pair of supply nodes between which current can flow through a cluster.
    fn connected_supplies(&self, k: usize) -> Vec<(NodeId, NodeId)> {
        let met = self.met_supplies(k);
        met.iter().flat_map(|a| met.range(a + 1..).map(|b| (*a, *b))).collect()
    }

    /// Which pairs of free nodes of a cluster meet in an element or a tie, and
    /// which nodes meet something with a bent characteristic.
    fn neighbours(&self, k: usize) -> (BTreeMap<NodeId, BTreeSet<NodeId>>, BTreeSet<NodeId>) {
        let c = &self.clusters[k];
        let mine = |n: &NodeId| matches!(self.home[*n], Some((home, _)) if home == k);
        let mut near: BTreeMap<NodeId, BTreeSet<NodeId>> = c.nodes.iter().map(|n| (*n, BTreeSet::new())).collect();
        let mut bent = BTreeSet::new();
        let mut meet = |nodes: Vec<NodeId>, bends: bool| {
            for a in &nodes {
                near.get_mut(a).unwrap().extend(nodes.iter().filter(|b| *b != a));
                if bends {
                    bent.insert(*a);
                }
            }
        };
        for e in &self.elements[c.elements.clone()] {
            let bridge = e.boots.iter().flat_map(|b| &self.elements[*b].nodes[1..]).copied();
            meet(e.carrying().chain(bridge).filter(mine).collect(), e.bends());
        }
        for t in &self.ties[c.ties.clone()] {
            meet([t.from, t.to].into_iter().filter(mine).collect(), false);
        }
        (near, bent)
    }

    /// Smallest degree first, the nodes with straight characteristics before the
    /// others: they are eliminated once per step and not in every round. One that many
    /// others meet in waits for those, for behind it they would all meet each other.
    fn order_nodes(&mut self) {
        for k in 0..self.clusters.len() {
            let (mut near, bent) = self.neighbours(k);
            let mut order = Vec::new();
            let mut linear = None;
            // Many boards on one line are a chain. From its ends to its middle every node would wait for the one before it, and what a
            // supply does would go half through the chain. Every other one first, and again of what is left, that is a few steps long.
            let foreign = |n: &NodeId| self.home[*n].is_some_and(|(home, _)| home != k);
            let long = self.met_supplies(k).iter().filter(|n| foreign(n)).count() > WRITTEN_OUT;
            let mut level: BTreeMap<NodeId, usize> = BTreeMap::new();
            loop {
                let rank = |n: &NodeId, met: usize| if long { (met.max(CROWD), level.get(n).copied().unwrap_or(0)) } else { (0, 0) };
                let least = |all: &mut dyn Iterator<Item = (&NodeId, &BTreeSet<NodeId>)>| {
                    all.map(|(n, s)| (rank(n, s.len()), s.len(), *n)).min().map(|(_, met, n)| (met, n))
                };
                let straight = least(&mut near.iter().filter(|(n, _)| !bent.contains(n)));
                let n = match straight.filter(|(met, _)| linear.is_none() && (*met <= CROWD || bent.is_empty())) {
                    Some((_, n)) => n,
                    None => {
                        linear.get_or_insert(order.len());
                        let Some((_, n)) = least(&mut near.iter()) else { break };
                        n
                    }
                };
                order.push(n);
                let around = near.remove(&n).unwrap();
                let next = level.get(&n).copied().unwrap_or(0) + 1;
                for a in &around {
                    let after = level.entry(*a).or_default();
                    *after = next.max(*after);
                    let s = near.get_mut(a).unwrap();
                    s.remove(&n);
                    s.extend(around.iter().filter(|b| *b != a));
                }
            }
            for (i, n) in order.iter().enumerate() {
                self.home[*n] = Some((k, i));
            }
            self.clusters[k].linear = linear.unwrap_or(order.len());
            self.clusters[k].nodes = order;
        }
    }

    fn find_watches(&mut self) {
        let d = self.design;
        for (number, p) in self.pins.iter().enumerate() {
            if self.pin_def(p.r).kind.has_input() && self.home[p.net].is_some() {
                let supply = p.high.unwrap_or(p.low);
                self.watches.push(Watch { kind: WatchKind::Cell(number), cluster: None, at: p.net, ground: p.low, supply });
            }
        }
        for part in 0..d.parts.len() {
            if let Some(pin) = self.behaviour_supply(part) {
                let p = &self.pins[self.numbers.pin(PinRef { part, pin })];
                self.watches.push(Watch { kind: WatchKind::Powered(part), cluster: None, at: p.net, ground: p.low, supply: p.low });
            }
        }
        for (i, e) in self.elements.iter().enumerate().filter(|(_, e)| e.kind == ElementKind::Ldo) {
            // Without a level of its own it is enabled by its input.
            let own = self.design.parts[e.part].elements[e.index].params.get("en_volts").is_some_and(|v| *v > 0.0);
            let (gnd, en) = (e.nodes[2], e.nodes[if own { 3 } else { 0 }]);
            self.watches.push(Watch { kind: WatchKind::Enable(i), cluster: None, at: en, ground: gnd, supply: gnd });
        }
        let clusters: Vec<Option<usize>> = self.watches.iter().map(|w| self.cluster_of([w.at, w.ground, w.supply].into_iter())).collect();
        for (w, k) in self.watches.iter_mut().zip(clusters) {
            w.cluster = k;
        }
        self.watches.sort_by_key(|w| (w.cluster.unwrap_or(usize::MAX), w.at, w.kind));
        for (k, c) in self.clusters.iter_mut().enumerate() {
            c.watches = range_of(&self.watches, |w| w.cluster == Some(k));
        }
    }

    fn find_rails(&mut self) {
        for k in 0..self.clusters.len() {
            let c = &self.clusters[k];
            let elements = self.elements[c.elements.clone()].iter().flat_map(|e| e.carrying());
            let ties = self.ties[c.ties.clone()].iter().flat_map(|t| [t.from, t.to]);
            let watches = self.watches[c.watches.clone()].iter().flat_map(|w| [w.at, w.ground, w.supply]);
            let pins = c.pins.iter().flat_map(|p| self.pins[*p].high.into_iter().chain([self.pins[*p].low]));
            let all = elements.chain(ties).chain(watches).chain(pins);
            let foreign = |n: &NodeId| self.is_supply(*n) && self.home[*n].is_some_and(|(home, _)| home != k);
            let rails: BTreeSet<NodeId> = all.filter(foreign).collect();
            self.clusters[k].rails = rails.into_iter().collect();
        }
        for k in 0..self.clusters.len() {
            self.clusters[k].simple = self.is_simple(k);
            self.clusters[k].states = if self.is_straight(k) { self.states(k) } else { 0 };
            self.clusters[k].still = if self.turns_late(k) { LATE_STILL } else { STILL };
        }
        // Whoever reads microvolts must not be told that a net has stopped ten of them too early. Not so the
        // supplies, which hang together: nobody reads millionths of one against ground, and between two of
        // them, on both sides of a shunt, lies what flows there, which a finer solution does not change.
        // All of them as fine as that would never rest.
        for (part, p) in self.design.parts.iter().enumerate() {
            for (pin, net) in p.pins.iter().enumerate() {
                let Some((net, fine)) = net.zip(self.design.def(part).pins[pin].resolution) else { continue };
                if let Some((k, _)) = self.home[net].filter(|(k, _)| *k >= self.supplies) {
                    let c = &mut self.clusters[k];
                    c.still = c.still.min((UNTOLD * fine).max(FINEST));
                }
            }
        }
    }

    /// A resistor charges a capacitor to ground there until an input turns. With a capacitor to a supply such a net pushes back what that
    /// supply tells it: told of tenths of a millivolt, the two would answer each other without end while the supply comes up.
    fn turns_late(&self, k: usize) -> bool {
        let c = &self.clusters[k];
        let turns = |n: &NodeId| self.watches[c.watches.clone()].iter().any(|w| matches!(w.kind, WatchKind::Cell(_)) && w.at == *n);
        let stores = |e: &PlacedElement| {
            e.kind == ElementKind::Capacitor && self.definition(e).params.get("farads").is_some_and(|f| *f >= LATE_FARADS)
        };
        let held = |e: &PlacedElement| e.nodes.iter().any(|n| c.nodes.contains(n) && turns(n));
        let pushes =
            |e: &PlacedElement| e.kind == ElementKind::Capacitor && e.nodes.iter().any(|n| *n != self.ground && !c.nodes.contains(n));
        let elements = &self.elements[c.elements.clone()];
        k >= self.supplies && c.coils.is_empty() && elements.iter().any(|e| stores(e) && held(e)) && !elements.iter().any(pushes)
    }

    /// The closed form knows how high a supply is, not how fast it moves, which a
    /// capacitor to it would feel.
    fn is_simple(&self, k: usize) -> bool {
        use ElementKind::*;
        let c = &self.clusters[k];
        let fits = |e: &PlacedElement| match e.kind {
            Resistor | Switch => e.nodes[0] != e.nodes[1] && !e.limited,
            Capacitor => e.nodes[0] != e.nodes[1] && e.nodes.contains(&self.ground),
            _ => false,
        };
        k >= self.supplies
            && c.nodes.len() == 1
            && c.nodes[0] < self.numbers.net_count()
            && c.ties.is_empty()
            && self.elements[c.elements.clone()].iter().all(fits)
    }

    /// Voltages that a cluster keeps while nothing flows.
    fn states(&self, k: usize) -> usize {
        let c = &self.clusters[k];
        c.nodes.len() + self.elements[c.elements.clone()].iter().filter(|e| e.kind == ElementKind::Capacitor).count()
    }

    /// A few nets with nothing between and behind them but resistors and capacitors: each
    /// of their voltages is a sum of a few that die away exponentially. While a diode to
    /// ground blocks it is a capacitor, too.
    fn is_straight(&self, k: usize) -> bool {
        use ElementKind::*;
        let c = &self.clusters[k];
        let is_no_supply = |n: &NodeId| *n == self.ground || c.nodes.contains(n);
        let fits = |e: &PlacedElement| match e.kind {
            Resistor | Switch => e.nodes[0] != e.nodes[1] && !e.limited && !self.is_fed_by_signal(e),
            Capacitor => e.nodes[0] != e.nodes[1] && e.nodes.iter().all(is_no_supply) && !self.is_fed_by_signal(e),
            Diode => e.nodes[0] != e.nodes[1] && e.nodes.contains(&self.ground) && !self.is_fed_by_signal(e),
            _ => false,
        };
        let elements = &self.elements[c.elements.clone()];
        // One voltage alone has a simpler form, except behind a diode.
        let fewest = if elements.iter().any(|e| e.kind == Diode) { 1 } else { 2 };
        k >= self.supplies
            && (fewest..=STATES).contains(&self.states(k))
            && c.nodes.iter().all(|n| *n < self.numbers.net_count())
            && c.ties.is_empty()
            && elements.iter().all(fits)
    }

    /// Its part takes its supply current from a net that is no supply.
    fn is_fed_by_signal(&self, e: &PlacedElement) -> bool {
        (0..e.nodes.len()).any(|t| self.is_supply_terminal(e, t) && !self.is_supply(e.nodes[t]))
    }

    fn find_meters(&mut self) {
        for (k, c) in self.clusters.iter().enumerate() {
            let mut kinds: BTreeSet<MeterKind> = c.rails.iter().map(|r| MeterKind::Draw(*r)).collect();
            for (number, e) in c.elements.clone().map(|i| (i, &self.elements[i])) {
                kinds.insert(MeterKind::Heat(e.part));
                if let Some(pair) = e.pair {
                    kinds.extend(self.pairs[pair].fets.map(MeterKind::Idle));
                }
                if e.is_steep() {
                    kinds.insert(MeterKind::Steep(number));
                } else if e.counted.is_some() {
                    kinds.insert(MeterKind::Through(e.part));
                } else if e.beside.is_some() {
                    kinds.insert(MeterKind::Beside(number));
                }
                if e.bears_volts_beside() {
                    kinds.insert(MeterKind::VoltsBeside(number));
                }
                if e.measured {
                    kinds.insert(MeterKind::Volts(e.part));
                }
                let steered = matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos | ElementKind::Npn | ElementKind::Pnp);
                if steered && self.design.def(e.part).ratings.gate_volts.is_some() {
                    kinds.insert(MeterKind::Gate(number));
                }
                if (0..e.nodes.len()).any(|t| self.is_supply_terminal(e, t)) {
                    kinds.insert(MeterKind::Amps(e.part));
                }
                if e.feeds {
                    kinds.extend([MeterKind::Source, MeterKind::Power]);
                }
            }
            for (number, p) in c.pins.iter().map(|p| (*p, &self.pins[*p])) {
                kinds.insert(MeterKind::Heat(p.r.part));
                if self.drives(number) {
                    kinds.insert(MeterKind::Stage(number));
                }
                if p.enters {
                    kinds.insert(MeterKind::Amps(p.r.part));
                }
            }
            for pin in self.ties[c.ties.clone()].iter().filter(|t| t.kind == TieKind::Load).filter_map(|t| t.pin) {
                let p = &self.pins[pin];
                kinds.insert(MeterKind::Heat(p.r.part));
                if self.takes_at(p.r.part, p.r.pin) {
                    kinds.insert(MeterKind::Amps(p.r.part));
                }
            }
            for w in &self.watches[c.watches.clone()] {
                if let WatchKind::Powered(part) = w.kind {
                    kinds.insert(MeterKind::Volts(part));
                }
            }
            self.meters.extend(kinds.into_iter().map(|kind| Meter { cluster: Some(k), kind }));
        }
        for (k, c) in self.clusters.iter_mut().enumerate() {
            c.meters = range_of(&self.meters, |m| m.cluster == Some(k));
        }
        for i in 0..self.loads.len() {
            let (part, pin) = (self.loads[i].part, self.pins[self.loads[i].pin].r.pin);
            let kinds = [self.takes_at(part, pin).then_some(MeterKind::Amps(part)), Some(MeterKind::Heat(part))];
            let tie = self.ties.iter().find(|t| t.kind == TieKind::Load && t.pin == Some(self.loads[i].pin));
            let found = match tie.map(|t| t.cluster) {
                Some(k) => kinds.map(|kind| self.meter(k, kind?)),
                None if self.draws_from_supply(&self.loads[i]) => kinds.map(|kind| {
                    self.meters.push(Meter { cluster: None, kind: kind? });
                    Some(self.meters.len() - 1)
                }),
                None => [None, None],
            };
            [self.loads[i].amps, self.loads[i].heat] = found;
        }
    }

    /// How many elements stand beside the first of their parts.
    pub fn others(&self) -> usize {
        self.elements.iter().filter(|e| e.beside.is_some()).count()
    }

    /// A pin with an output stage.
    pub fn drives(&self, pin: usize) -> bool {
        let q = self.pin_def(self.pins[pin].r);
        q.kind.is_digital() && q.kind != PinKind::Input
    }

    /// A load that the supply cluster counts as current drawn from outside.
    pub fn draws_from_supply(&self, l: &Load) -> bool {
        self.is_supply(l.from) && l.to == self.ground
    }

    pub fn meter(&self, cluster: usize, kind: MeterKind) -> Option<usize> {
        let range = self.clusters[cluster].meters.clone();
        range.clone().find(|m| self.meters[*m].kind == kind)
    }
}

impl PlacedElement {
    /// Nodes a current flows through. The enable of a regulator only looks.
    pub fn carrying(&self) -> impl Iterator<Item = NodeId> + '_ {
        let n = if self.kind == ElementKind::Ldo { 3 } else { self.nodes.len() };
        self.nodes[..n].iter().copied()
    }
    /// What the way of a converter to its coil drops is no voltage that its part has to bear.
    pub fn bears_volts_beside(&self) -> bool {
        self.beside.is_some() && self.kind != ElementKind::Resistor
    }
    /// The current is no straight function of the voltages. Whether a capacitor
    /// loses capacitance under bias is a matter of values, so any may bend.
    pub fn bends(&self) -> bool {
        use ElementKind::*;
        self.limited || matches!(self.kind, Capacitor | Diode | Nmos | Pmos | Npn | Pnp | Ldo | Load | Bridge | Opamp | Sense | Battery)
    }
    /// The current grows exponentially with a voltage, somewhere.
    pub fn is_steep(&self) -> bool {
        use ElementKind::*;
        matches!(self.kind, Diode | Nmos | Pmos | Npn | Pnp)
    }
}

/// Currents and other quantities that go on by themselves in an element of this kind.
pub fn currents(kind: ElementKind) -> usize {
    match kind {
        ElementKind::Inductor | ElementKind::Dcmotor => 1,
        ElementKind::Pmsm => 3,
        // The voltage of its slow part, and the charge that it has given.
        ElementKind::Battery => 2,
        // What it wants to put out.
        ElementKind::Opamp | ElementKind::Sense => 1,
        _ => 0,
    }
}

/// Digital and analog pins have protection and capacitance of their own.
pub fn has_cell(q: &PinDef) -> bool {
    q.kind.is_digital() || q.kind == PinKind::Analog
}

/// The most that a pin may lie above its supply, V, if a diode to that supply is what limits it. Datasheets say 0.3 V to
/// 0.7 V there, a few 1 V. What stands more, as the pin of a bootstrap or of a charge pump does, has no such diode.
pub const DIODE_VOLTS: f64 = 1.0;

/// Whether a pin that goes below ground meets a diode there. One that bears more than a volt has none.
pub fn is_clamped(q: &PinDef) -> bool {
    has_cell(q) && q.absolute.is_none_or(|a| a.min >= -1.0)
}

fn guard(q: &PinDef) -> Guard {
    if !is_clamped(q) {
        return Guard::None;
    }
    match (q.supply.is_some(), q.absolute, q.absolute_over_supply) {
        (true, _, Some(over)) if over <= DIODE_VOLTS => Guard::Supply,
        (true, None, None) => Guard::Supply,
        // `absolute -0.3V..` beside `over-supply 6V`: the document has no highest voltage against ground.
        (_, Some(a), _) if a.max.is_finite() => Guard::Fixed(a.max + 3.0),
        _ => Guard::Below,
    }
}

/// Net of the ground that a pin counts from. A part without one stands on ground.
fn ground_net(d: &Design, numbers: &Numbers, r: PinRef) -> NodeId {
    d.ground_pin(r).map_or(d.ground, |pin| numbers.net(PinRef { part: r.part, pin }))
}

/// Whether a pin is the input of a comparator: its low level lies no lower than what it is supplied with.
pub fn compares(pin: &PinDef) -> bool {
    pin.vil.is_some_and(|low| low.ratio >= 1.0)
}

/// Pins that see levels in between without anybody's fault: the acknowledge on a bus
/// makes some, and whoever measures a voltage expects any. So does a comparator: no output on its
/// supply gives the level of an input that is still low at that supply.
fn lenient_pins(d: &Design) -> BTreeSet<PinRef> {
    let of_ports = (0..d.parts.len()).flat_map(|part| {
        let ports = d.def(part).ports.iter().filter(|p| p.interface == Interface::I2c);
        ports.flat_map(move |p| p.roles.iter().map(move |(_, pin)| PinRef { part, pin: *pin }))
    });
    let functions = d.functions.iter().filter(|f| matches!(f.interface, Interface::I2c | Interface::Adc));
    let of_functions = functions.flat_map(|f| f.pins.iter().map(|(_, pin)| PinRef { part: f.part, pin: *pin }));
    let of_comparators = (0..d.parts.len()).flat_map(|part| {
        let pins = d.def(part).pins.iter().enumerate().filter(|(_, pin)| compares(pin));
        pins.map(move |(pin, _)| PinRef { part, pin })
    });
    of_ports.chain(of_functions).chain(of_comparators).collect()
}

fn net_names(d: &Design, numbers: &Numbers) -> Vec<String> {
    let mut names: Vec<String> = d.nets.iter().map(|n| n.name.clone()).collect();
    names.resize(numbers.net_count(), String::new());
    for (part, p) in d.parts.iter().enumerate() {
        for pin in (0..p.pins.len()).filter(|pin| p.pins[*pin].is_none()) {
            let r = PinRef { part, pin };
            names[numbers.net(r)] = d.pin_path(r);
        }
    }
    names
}

pub fn range_of<T>(sorted: &[T], mine: impl Fn(&T) -> bool) -> std::ops::Range<usize> {
    let start = sorted.iter().position(&mine).unwrap_or(0);
    start..start + sorted[start..].iter().take_while(|x| mine(x)).count()
}
