//! A machine as one device: the parts and nets of all its units, with cables between them.
//!
//! Every unit keeps its firmware, its models and its names, with the name of the unit in front:
//! `elbow/q3`. All of them share one clock and one circuit. The grounds of all units are one node;
//! what gets lost in the ground wires of a cable is taken from its supply wires instead, so the voltage
//! that a unit sees is right. How far that puts one ground above another is reckoned from the current in the cable
//! after a run, see [`Whole::shifts`].

use crate::body::{Driven, Motion, Moves, Recorded, Track, Turned};
use crate::build::{Image, build_driven};
use crate::firmware::{Firmware, build_firmware};
use crate::gather::Gathered;
use crate::joints;
use crate::number::Numbers;
use crate::run::{At, run_heard};
use crate::session::{RunOptions, Session, SessionOptions};
use nihilo_ir::machine::{Cable, CableEnd, CableId, Machine, MachineAction, MachineExpectation, MachineScenario, StopId, UnitId, Wire};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{
    Action, Body, Bus, CheckResult, Design, Diag, Diags, Element, ElementKind, End, Expect, Expectation, Fidelity, Fight, FirmwareSpec,
    Limits, Misused, Net, NetId, NetKind, NetStress, Node, NodeReport, Part, PartClass, PartDef, PartId, PartStress, PinDef, PinFunction,
    PinKind, PinRef, PinStress, Quantity, Range, Ratings, Read, Readings, Scenario, SimReport, Sourcing, Step, StimulusDef, Strain, Unit,
    Warmth, Wear, format_si,
};
use nihilo_lang::Project;
use nihilo_motion::film::Film;
use nihilo_motion::machine::{Moving, rotor};
use nihilo_motion::space::Pose;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A machine and the one device that behaves like it.
pub struct Whole {
    pub machine: Machine,
    pub design: Design,
    /// With the packages of all devices.
    pub(crate) project: Project,
    /// By unit and part of its device; `None` for what the machine replaces.
    parts: Vec<Vec<Option<PartId>>>,
    /// By unit and net of its device.
    nets: Vec<Vec<NetId>>,
    /// The part that stands for each cable, and the resistance of its ground wires for the current of its
    /// first supply wire: 0 without such wires.
    cables: Vec<(PartId, f64)>,
}

/// The most that a low may have at the output of logic, by JESD8.
const LOW_VOLTS: f64 = 0.4;

/// What became of a scenario.
#[derive(Clone, Debug)]
pub struct Played {
    /// Of the whole machine as one node, about [`Whole::design`]. Its checks are those of the units,
    /// but it passes only if what is expected of joints came true too.
    pub report: SimReport,
    /// For each expectation of the scenario; `None` for what is about temperatures.
    pub checks: Vec<Option<CheckResult>>,
    /// What the link of each joint did; [`Moving::joints`] says which it is.
    pub motion: Motion,
    /// What the nets had that a stop cuts, each time its button was pressed, whatever the scenario expects.
    pub cut: Vec<Cutting>,
}

/// One net after one press of a button.
#[derive(Clone, Debug)]
pub struct Cutting {
    pub stop: StopId,
    pub unit: UnitId,
    pub net: NetId,
    /// When the button was pressed.
    pub at: f64,
    pub check: CheckResult,
}

/// Makes the image, in full or in the small form.
type Builds = fn(&Project, &Design, &[Firmware], Option<&Driven>) -> Result<Image, Diags>;

/// A [`Whole`] that is ready to run.
pub struct Stand {
    pub whole: Whole,
    pub moving: Moving,
    pub image: Image,
    /// What could be better about the machine.
    pub notes: Diags,
}

/// The insulation of a wire, mm: UL 1007, and with it how far two that lie side by side are apart.
const INSULATION_MM: f64 = 0.4;
/// Half the speed of light, m/s: waves on wires in plastic are about as slow. An estimate.
const WAVE: f64 = 1.5e8;
/// Vacuum permeability over pi, H/m.
const MU_PI: f64 = 4e-7;
/// Seconds from one picture of a film to the next.
const PICTURE: f64 = 0.01;
/// Nobody makes a shorter cable, mm.
const SHORTEST_MM: f64 = 1.0;

fn wrong(text: impl Into<String>) -> Diag {
    Diag::error("S022", text)
}

/// Inductance of a wire and its return beside it, H/m.
fn henries_per_metre(w: &Wire) -> f64 {
    let diameter = 2.0 * (w.section_mm2 / std::f64::consts::PI).sqrt();
    MU_PI * ((diameter + 2.0 * INSULATION_MM) / diameter).acosh_()
}

fn is_ground(m: &Machine, end: &CableEnd, at: PinRef) -> bool {
    let d = m.design(end.unit);
    d.parts[at.part].pins[at.pin].is_some_and(|net| d.is_zero(net))
}

/// Whether a wire joins the grounds of two units.
fn joins_grounds(m: &Machine, c: &Cable, w: &Wire) -> bool {
    is_ground(m, &c.from, w.from) && is_ground(m, &c.to, w.to)
}

fn is_supply(m: &Machine, c: &Cable, w: &Wire) -> bool {
    [(&c.from, w.from), (&c.to, w.to)].into_iter().any(|(end, at)| {
        let d = m.design(end.unit);
        d.parts[at.part].pins[at.pin].is_some_and(|n| d.nets[n].kind == NetKind::Power)
    })
}

/// The name of the stimulus that says whether a wire is whole.
fn whole_name(wire: usize) -> String {
    format!("wire{wire}")
}

/// Which units have a common ground, as the first unit of each group, when these wires are cut.
fn islands(m: &Machine, cut: &BTreeSet<(CableId, usize)>) -> Vec<UnitId> {
    let mut first: Vec<UnitId> = (0..m.units.len()).collect();
    for (id, c) in m.cables.iter().enumerate() {
        let joined = c.wires.iter().enumerate().any(|(i, w)| joins_grounds(m, c, w) && !cut.contains(&(id, i)));
        let (a, b) = (first[c.from.unit], first[c.to.unit]);
        if joined && a != b {
            first.iter_mut().filter(|u| **u == a.max(b)).for_each(|u| *u = a.min(b));
        }
    }
    first
}

struct Builder<'a> {
    m: &'a Machine,
    d: Design,
    packages: Gathered<'a>,
    parts: Vec<Vec<Option<PartId>>>,
    nets: Vec<Vec<NetId>>,
}

impl Builder<'_> {
    fn def(&mut self, def: PartDef) -> usize {
        self.d.defs.iter().position(|other| *other == def).unwrap_or_else(|| {
            self.d.defs.push(def);
            self.d.defs.len() - 1
        })
    }

    fn unit(&mut self, id: UnitId) {
        let unit = &self.m.units[id];
        let d = self.m.device(id);
        let name = |s: &str| format!("{}/{s}", unit.name);
        let defs: Vec<usize> = (d.defs.iter())
            .map(|def| {
                let def = self.packages.def(unit.design, def);
                self.def(def)
            })
            .collect();
        let nets: Vec<NetId> = (d.nets.iter().enumerate())
            .map(|(n, net)| {
                if n == d.ground {
                    return self.d.ground;
                }
                self.d.nets.push(Net { name: name(&net.name), over: None, pins: Vec::new(), ..net.clone() });
                self.d.nets.len() - 1
            })
            .collect();
        for (n, net) in d.nets.iter().enumerate().filter(|(n, _)| *n != d.ground) {
            self.d.nets[nets[n]].over = net.over.map(|ground| nets[ground]);
        }
        let parts: Vec<Option<PartId>> = (d.parts.iter().enumerate())
            .map(|(p, part)| {
                let pins = part.pins.iter().map(|n| n.map(|n| nets[n])).collect();
                let mut def = defs[part.def];
                if unit.set.iter().any(|s| s.part == p) {
                    let mut own = self.d.defs[def].clone();
                    for s in unit.set.iter().filter(|s| s.part == p) {
                        own.stimuli.iter_mut().filter(|x| x.name == s.stimulus).for_each(|x| x.default.value = s.value);
                    }
                    def = self.def(own);
                }
                let part = Part { path: name(&part.path), refdes: name(&part.refdes), def, pins, ..part.clone() };
                (!unit.replaced.contains(&p)).then(|| self.part(part))
            })
            .collect();
        for f in d.functions {
            if let Some(part) = parts[f.part] {
                self.d.functions.push(PinFunction { part, label: name(&f.label), ..f });
            }
        }
        for b in d.buses {
            let Some(chip) = parts[b.chip] else { continue };
            let members = b.members.iter().filter_map(|(p, port)| Some((parts[*p]?, *port))).collect();
            let wires = b.nets.iter().map(|(role, n)| (role.clone(), nets[*n])).collect();
            self.d.buses.push(Bus { chip, name: name(&b.name), nets: wires, members, ..b });
        }
        for f in d.firmware {
            if let Some(chip) = parts[f.chip] {
                self.d.firmware.push(FirmwareSpec { chip, ..f });
            }
        }
        self.parts.push(parts);
        self.nets.push(nets);
    }

    fn part(&mut self, part: Part) -> PartId {
        let id = self.d.parts.len();
        for (pin, net) in part.pins.iter().enumerate() {
            if let Some(net) = net {
                self.d.nets[*net].pins.push(PinRef { part: id, pin });
            }
        }
        self.d.parts.push(part);
        id
    }

    /// A part with two pins for each wire that is no ground, and with a contact in it that `cut` opens.
    fn cable(&mut self, c: &Cable) -> Result<(PartId, f64), Diag> {
        let m = self.m;
        let c = &Cable { length_mm: c.length_mm.max(SHORTEST_MM), ..c.clone() };
        let ground: f64 = c.wires.iter().filter(|w| joins_grounds(m, c, w)).map(|w| 1.0 / c.ohms(w)).sum();
        let supplies = c.wires.iter().filter(|w| !joins_grounds(m, c, w) && is_supply(m, c, w)).count();
        let back = if ground > 0.0 { supplies as f64 / ground } else { 0.0 };
        let (mut pins, mut nets, mut stimuli, mut elements) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let first_supply = c.wires.iter().position(|w| !joins_grounds(m, c, w) && is_supply(m, c, w));
        let first_supply = first_supply.map_or(String::new(), |i| format!("w{i}"));
        for (i, w) in c.wires.iter().enumerate().filter(|(_, w)| !joins_grounds(m, c, w)) {
            let first = pins.len();
            for (unit, PinRef { part, pin }, side) in [(c.from.unit, w.from, "from"), (c.to.unit, w.to, "to")] {
                let Some(part) = self.parts[unit][part] else {
                    let text = format!("cable `{}` ends at a part that is not there", c.name);
                    return Err(wrong(text).at_opt(c.origin.as_ref()));
                };
                let name = format!("{side}{i}");
                pins.push(PinDef::new(&name, &name, PinKind::Passive));
                nets.push(self.d.parts[part].pins[pin]);
            }
            let stimulus = whole_name(i);
            stimuli.push(StimulusDef {
                name: stimulus.clone(),
                default: Quantity::new(1.0, Unit::One),
                range: Some(Range::new(0.0, 1.0)),
                bench: None,
                passing: false,
                differs: false,
                instrument: false,
                aside: false,
                brief: format!("whether wire {} of the cable is whole", i + 1),
                ask: None,
                hand: None,
            });
            let ends = [Node::Pin(first), Node::Pin(first + 1)];
            let inside = Node::Internal(format!("n{i}"));
            let mut element = |name: &str, kind: ElementKind, nodes: [&Node; 2], set: &[(&str, f64)], bind: BTreeMap<String, String>| {
                let known = kind.params().iter().filter_map(|(p, v)| Some((p.to_string(), (*v)?)));
                let params = known.chain(set.iter().map(|(p, v)| (p.to_string(), *v))).collect();
                elements.push(Element { name: format!("{name}{i}"), kind, nodes: nodes.map(Node::clone).to_vec(), params, bind });
            };
            let whole = BTreeMap::from([("closed".to_string(), stimulus)]);
            if is_supply(m, c, w) {
                // What the current goes on through when the wire is cut lies beside the inductance, and
                // damps what is faster than the cable is long.
                let per_metre = henries_per_metre(w);
                let henries = per_metre * c.length_mm * 1e-3;
                element("w", ElementKind::Switch, [&ends[0], &inside], &[("ron", c.ohms(w) + back), ("closed", 1.0)], whole);
                element("l", ElementKind::Inductor, [&inside, &ends[1]], &[("henries", henries)], BTreeMap::new());
                element("z", ElementKind::Resistor, [&inside, &ends[1]], &[("ohms", per_metre * WAVE)], BTreeMap::new());
            } else {
                element("w", ElementKind::Switch, [&ends[0], &ends[1]], &[("ron", c.ohms(w)), ("closed", 1.0)], whole);
            }
        }
        // What is reported of a part is the current of its first element.
        elements.sort_by_key(|e| !(e.kind == ElementKind::Switch && e.name == first_supply));
        let def = self.def(PartDef {
            name: "Cable".into(),
            package: "machine".into(),
            version: "0".into(),
            brief: "A cable between two units".into(),
            // Nothing that lies on a board.
            class: PartClass::Harness,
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
            pins,
            ports: Vec::new(),
            functions: Vec::new(),
            footprints: Vec::new(),
            body: Body {
                size_mm: (0.0, 0.0, 0.0),
                offset_mm: (0.0, 0.0, 0.0),
                leads_mm: 0.0,
                color: "#202020".into(),
                openings: Vec::new(),
            },
            ratings: Ratings::default(),
            needs: Vec::new(),
            stimuli,
            params: Vec::new(),
            behavior: None,
            through: None,
            drivers: Vec::new(),
            accessories: Vec::new(),
            mates: Vec::new(),
            span: None,
        });
        let part = self.part(Part {
            path: c.name.clone(),
            refdes: c.name.clone(),
            def,
            value: None,
            pins: nets,
            source: Sourcing::default(),
            footprint: 0,
            elements,
            params: BTreeMap::new(),
            options: BTreeMap::new(),
            hints: Vec::new(),
            origin: c.origin.clone(),
            inferred: None,
        });
        Ok((part, back))
    }
}

impl Whole {
    /// `projects`: those of the devices, in the order of [`Machine::designs`]. `root` is the directory of
    /// the machine; what is compiled is kept below it.
    pub fn of(m: &Machine, root: &Path, projects: &[&Project]) -> Result<Whole, Diag> {
        if projects.len() != m.designs.len() {
            return Err(wrong(format!("{} projects for {} devices", projects.len(), m.designs.len())));
        }
        let ground = Net { name: "GND".into(), kind: NetKind::Ground, ..Net::default() };
        let d = Design {
            name: m.name.clone(),
            version: m.version.clone(),
            brief: m.brief.clone(),
            nets: vec![ground],
            limits: Limits { quantity: m.limits.quantity, ambient_c: m.limits.ambient, ..Limits::default() },
            // What else a design says is about one board: its copper, its case, its layout.
            ..Design::default()
        };
        let mut b = Builder { m, d, packages: Gathered::new(projects, &m.places), parts: Vec::new(), nets: Vec::new() };
        (0..m.units.len()).for_each(|id| b.unit(id));
        let cables = m.cables.iter().map(|c| b.cable(c)).collect::<Result<_, _>>()?;
        let Builder { d: design, packages, parts, nets, .. } = b;
        let project = Project { root: root.to_path_buf(), registry: packages.registry, ..Project::detached() };
        Ok(Whole { machine: m.clone(), design, project, parts, nets, cables })
    }

    pub fn part(&self, unit: UnitId, part: PartId) -> Option<PartId> {
        self.parts[unit][part]
    }
    pub fn net(&self, unit: UnitId, net: NetId) -> NetId {
        self.nets[unit][net]
    }

    /// What a run of the machine did to one of its devices, told as if that had run alone. Nothing is known of
    /// the parts of its `harness`, whose place the machine takes. Checks, waves and terminals are not in it.
    pub fn of_unit(&self, unit: UnitId, r: &SimReport) -> SimReport {
        let (parts, nets) = (&self.parts[unit], &self.nets[unit]);
        let mut own = vec![None; self.design.parts.len()];
        parts.iter().enumerate().filter_map(|(i, there)| Some((i, (*there)?))).for_each(|(i, there)| own[there] = Some(i));
        let pin = |p: PinRef| Some(PinRef { part: own[p.part]?, ..p });
        let misused = |list: &[Misused]| list.iter().filter_map(|u| Some(Misused { pin: pin(u.pin)?, ..*u })).collect::<Vec<_>>();
        let fight = |f: Fight| Some(Fight { high: pin(f.high)?, low: pin(f.low)?, ..f });
        let read = |r: Read| Some(Read { from: r.from.map(|p| pin(p).ok_or(())).transpose().ok()?, ..r });
        let one = |n: &NodeReport| NodeReport {
            log: Vec::new(),
            supply: n.supply,
            parts: parts.iter().map(|p| p.map_or(PartStress::default(), |p| n.parts[p])).collect(),
            busy: n.busy.iter().map(|amps| parts.iter().map(|p| p.map_or(0.0, |p| amps[p])).collect()).collect(),
            end: n.end.as_ref().map(|e| End {
                amps: parts.iter().map(|p| p.map_or(0.0, |p| e.amps[p])).collect(),
                watts: parts.iter().map(|p| p.map_or(0.0, |p| e.watts[p])).collect(),
                volts: nets.iter().map(|net| e.volts[*net]).collect(),
                ..e.clone()
            }),
            pins: n.pins.iter().filter_map(|s| Some(PinStress { pin: pin(s.pin)?, read: s.read.and_then(read), ..*s })).collect(),
            hanging: n.hanging.iter().filter_map(|p| pin(*p)).collect(),
            nets: nets.iter().map(|net| NetStress { fight: n.nets[*net].fight.and_then(fight), ..n.nets[*net] }).collect(),
            warmth: n.warmth.iter().filter_map(|w| Some(Warmth { part: own[w.part]?, ..*w })).collect(),
            undebugged: misused(&n.undebugged),
            unseen: misused(&n.unseen),
            readings: n.readings.iter().filter_map(|r| Some(Readings { pin: pin(r.pin)?, codes: r.codes.clone() })).collect(),
            events: n.events.clone(),
            unread: n.unread,
            strains: n.strains.iter().filter_map(|s| Some(Strain { part: own[s.part]?, ..*s })).collect(),
            worn: n.worn.iter().filter_map(|w| Some(Wear { part: own[w.part]?, ..*w })).collect(),
            ..NodeReport::default()
        };
        SimReport { checks: Vec::new(), nodes: r.nodes.iter().map(one).collect(), ..r.clone() }
    }

    /// How far the ground at the end of each cable was above that at its beginning at most, in volts, by the
    /// resistance of its ground wires. Negative: below. What their inductance adds for microseconds is not in it.
    pub fn shifts(&self, r: &SimReport) -> Vec<f64> {
        let load = |part: PartId| r.nodes.first().and_then(|n| n.parts.get(part)).copied().unwrap_or_default();
        let shift = |&(part, ohms): &(PartId, f64)| ohms * load(part).peak_amps * if load(part).avg_amps < 0.0 { -1.0 } else { 1.0 };
        self.cables.iter().map(shift).collect()
    }

    /// Signals between units whose grounds are so far apart that the receiver may take a low for a high.
    pub fn apart(&self, runs: &[SimReport]) -> Diags {
        let (m, d) = (&self.machine, &self.design);
        // Nets that wires of cables make one.
        let mut first: Vec<NetId> = (0..d.nets.len()).collect();
        for e in self.cables.iter().flat_map(|(part, _)| d.parts[*part].elements.iter().map(move |e| (*part, e))) {
            if let (part, Element { kind: ElementKind::Switch, nodes, .. }) = e
                && let [Some(a), Some(b)] = [0, 1].map(|i| if let Node::Pin(p) = nodes[i] { d.parts[part].pins[p] } else { None })
            {
                let (a, b) = (first[a], first[b]);
                first.iter_mut().filter(|n| **n == a.max(b)).for_each(|n| *n = a.min(b));
            }
        }
        let mut ends: Vec<(UnitId, PinRef)> = Vec::new();
        for (unit, parts) in self.parts.iter().enumerate() {
            for part in parts.iter().flatten().copied() {
                ends.extend((0..d.def(part).pins.len()).map(|pin| (unit, PinRef { part, pin })));
            }
        }
        let net = |p: PinRef| d.parts[p.part].pins[p.pin].filter(|n| d.nets[*n].kind == NetKind::Signal).map(|n| first[n]);
        let sends = |p: PinRef| {
            let kind = d.def(p.part).pins[p.pin].kind;
            kind.is_digital() && kind != PinKind::Input
        };
        // What a receiver bears above a low as good as any.
        let margin = |p: PinRef| {
            let (def, vil) = (d.def(p.part), d.def(p.part).pins[p.pin].vil?);
            let supply = def.pins[p.pin].supply.as_ref().and_then(|s| d.parts[p.part].pins[def.pin(s)?]).and_then(|n| d.nets[n].volts);
            let low = if vil.ratio == 0.0 { vil.offset } else { vil.at(supply?) };
            Some(low - LOW_VOLTS)
        };
        let mut worst: BTreeMap<PinRef, (f64, f64, PinRef, &SimReport)> = BTreeMap::new();
        let above: Vec<_> = runs.iter().map(|r| (r, self.above(&self.shifts(r)))).collect();
        for &(unit, to) in &ends {
            let (Some(at), Some(margin)) = (net(to), margin(to)) else { continue };
            for &(other, from) in ends.iter().filter(|(u, p)| *u != unit && net(*p) == Some(at) && sends(*p)) {
                for (r, above) in &above {
                    let volts = above[other].1 - above[unit].1;
                    let more = worst.get(&to).is_none_or(|w| w.0 < volts);
                    if above[other].0 == above[unit].0 && volts > margin && more {
                        worst.insert(to, (volts, margin, from, r));
                    }
                }
            }
        }
        let mut out = Diags::default();
        for (to, (volts, margin, from, r)) in worst {
            let unit = |p: PinRef| d.parts[p.part].path.rsplit_once('/').map_or("", |(unit, _)| unit).to_string();
            let text = format!(
                "in `{}` the ground of `{}` is up to {} above that of `{}`: a low from {} may be none at {}, which bears {}",
                r.scenario,
                unit(from),
                format_si(volts, Unit::Volt),
                unit(to),
                d.pin_path(from),
                d.pin_path(to),
                format_si(margin.max(0.0), Unit::Volt)
            );
            let cable = m.cables.iter().find(|c| [c.from.unit, c.to.unit].iter().any(|u| m.units[*u].name == unit(from)));
            out.push(Diag::warning("S019", text).at_opt(cable.and_then(|c| c.origin.as_ref())).about(d.pin_path(to)).help(
                "thicker or more ground wires, a shorter cable, or a pair of wires for the signal: RS-485 bears 7 V, CAN 2 V below ground",
            ));
        }
        out
    }

    /// For each unit the first one with which it has a common ground, and how far its own is above that.
    fn above(&self, shifts: &[f64]) -> Vec<(UnitId, f64)> {
        let m = &self.machine;
        let mut above: Vec<Option<(UnitId, f64)>> = vec![None; m.units.len()];
        for start in 0..m.units.len() {
            let mut todo = Vec::new();
            if above[start].is_none() {
                todo.push((start, 0.0));
            }
            while let Some((unit, volts)) = todo.pop() {
                if above[unit].is_some() {
                    continue;
                }
                above[unit] = Some((start, volts));
                for (c, shift) in m.cables.iter().zip(shifts).filter(|(c, _)| c.wires.iter().any(|w| joins_grounds(m, c, w))) {
                    let ways = [(c.from.unit, c.to.unit, volts + shift), (c.to.unit, c.from.unit, volts - shift)];
                    todo.extend(ways.into_iter().filter(|w| w.0 == unit).map(|w| (w.1, w.2)));
                }
            }
        }
        above.into_iter().flatten().collect()
    }

    /// The firmware of every unit, compiled as in its own project.
    pub fn firmware(&self, projects: &[&Project]) -> Result<Vec<Firmware>, Diags> {
        let (mut all, mut wrong) = (Vec::new(), Diags::default());
        for (id, unit) in self.machine.units.iter().enumerate() {
            let part = |p: PartId| self.parts[id][p];
            match build_firmware(projects[unit.design], &self.machine.device(id)) {
                Ok(built) => all.extend(built.into_iter().filter_map(|f| {
                    let value_parts = f.value_parts.iter().filter_map(|p| part(*p)).collect();
                    Some(Firmware { chip: part(f.chip)?, value_parts, ..f })
                })),
                Err(why) => wrong.extend(Diags(why.0.into_iter().map(|x| x.about(&unit.name)).collect())),
            }
        }
        if wrong.has_errors() { Err(wrong) } else { Ok(all) }
    }

    /// What happens to the units and cables in a scenario, and what is expected of the units. What is
    /// about joints is left out.
    pub fn scenario(&self, sc: &MachineScenario) -> Result<Scenario, Diag> {
        let mut steps = self.cuts(sc)?;
        for s in &sc.steps {
            if let Some(action) = self.action(&s.action)? {
                steps.push(Step { at: s.at, node: None, action });
            }
        }
        steps.sort_by(|a, b| a.at.total_cmp(&b.at));
        let expects = sc.expects.iter().filter_map(|e| match &e.check {
            MachineExpectation::Unit { unit, check } => {
                let check = self.expectation(*unit, check).map_err(|d| d.at_opt(e.origin.as_ref()));
                Some(check.map(|check| Expect { node: None, check, text: e.text.clone(), origin: e.origin.clone() }))
            }
            _ => None,
        });
        Ok(Scenario {
            name: sc.name.clone(),
            duration: sc.duration,
            ambient_c: sc.ambient_c,
            nodes: 1,
            chain: None,
            judge: false,
            seldom: None,
            air: Vec::new(),
            steps,
            cuts: Vec::new(),
            expects: expects.collect::<Result<_, _>>()?,
            origin: sc.origin.clone(),
        })
    }

    /// The bodies, what on the boards moves them, and what they move there.
    pub(crate) fn driven(&self, moving: &Moving) -> Result<Driven, Diag> {
        let numbers = Numbers::of(&self.design);
        let (mut shafts, mut turned, mut used) = (Vec::new(), Vec::new(), BTreeSet::new());
        for (j, link) in self.machine.joints.iter().zip(&moving.joints) {
            let mut one = |unit, part, pin| {
                let pin = PinRef { part: self.there(unit, part)?, pin };
                if !used.insert(numbers.net(pin)) {
                    let text =
                        format!("the shaft of {} goes with two things: another joint, or the motor", self.machine.part_name(unit, part));
                    return Err(wrong(text).at_opt(j.origin.as_ref()).about(&j.name).help("a shaft has one `drive` or one `turns`"));
                }
                Ok(pin)
            };
            if let Some(d) = &j.drive {
                shafts.push((*link, one(d.unit, d.part, d.pin)?));
            }
            if let Some(t) = &j.turns {
                turned.push(Turned { link: *link, pin: one(t.unit, t.part, t.pin)?, ratio: t.ratio, zero: t.zero });
            }
        }
        Ok(Driven { bodies: moving.bodies.clone(), shafts, turned })
    }

    fn there(&self, unit: UnitId, part: PartId) -> Result<PartId, Diag> {
        self.parts[unit][part].ok_or_else(|| wrong(format!("`{}` is not in the machine", self.machine.part_name(unit, part))))
    }

    /// `None` for what does not happen to a circuit, and for cuts, which [`Whole::cuts`] knows.
    fn action(&self, action: &MachineAction) -> Result<Option<Action>, Diag> {
        Ok(Some(match action {
            MachineAction::Unit { unit, action } => {
                let mut action = action.clone();
                match &mut action {
                    Action::Set { part, .. } | Action::Pulse { part, .. } | Action::Send { part, .. } | Action::Hang { part } => {
                        *part = self.there(*unit, *part)?
                    }
                    Action::Ambient { .. } => return Err(wrong("all units of a machine are in the same air")),
                }
                action
            }
            MachineAction::Ambient { celsius, over } => Action::Ambient { celsius: *celsius, over: *over },
            MachineAction::Stop { stop } => {
                let s = &self.machine.stops[*stop];
                Action::Set { part: self.there(s.unit, s.part)?, stimulus: "pressed".into(), value: 1.0, over: 0.0 }
            }
            // Its `Send` stands beside it.
            MachineAction::Go { .. } if self.machine.commands.is_some() => return Ok(None),
            MachineAction::Go { .. } | MachineAction::Follow { .. } | MachineAction::LetGo => {
                let text = "no board hears what this scenario orders its joints to do";
                return Err(wrong(text).help("`commands hub/pc \"go {elbow}\\n\"` in the machine says how one does; without boards `nihilo sim` moves it with joints of a few numbers"));
            }
            MachineAction::Block { .. }
            | MachineAction::Release { .. }
            | MachineAction::Load { .. }
            | MachineAction::Push { .. }
            | MachineAction::Pinch { .. }
            | MachineAction::Cut { .. } => return Ok(None),
        }))
    }

    /// Opens and closes wires. A unit that no ground leads to any more gets no current through any
    /// other wire either.
    fn cuts(&self, sc: &MachineScenario) -> Result<Vec<Step>, Diag> {
        let m = &self.machine;
        // By wire: when it is cut last, and until when that holds.
        let mut spans: BTreeMap<(CableId, usize), Vec<(f64, f64)>> = BTreeMap::new();
        for s in &sc.steps {
            let MachineAction::Cut { cable, wire, hold } = &s.action else { continue };
            for i in 0..m.cables[*cable].wires.len() {
                if wire.is_none_or(|w| w == i) {
                    let all = spans.entry((*cable, i)).or_default();
                    // The later one counts.
                    if let Some(last) = all.last_mut() {
                        last.1 = last.1.min(s.at);
                    }
                    all.push((s.at, hold.map_or(f64::INFINITY, |h| s.at + h)));
                }
            }
        }
        let mut times: Vec<f64> = spans.values().flatten().flat_map(|(from, to)| [*from, *to]).filter(|t| *t <= sc.duration).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let at_first = islands(m, &BTreeSet::new());
        let mut open: BTreeSet<(CableId, usize)> = BTreeSet::new();
        let mut steps = Vec::new();
        for at in times {
            let cut: BTreeSet<_> =
                spans.iter().filter(|(_, s)| s.iter().any(|(from, to)| *from <= at && at < *to)).map(|(w, _)| *w).collect();
            let ground = islands(m, &cut);
            let mut now = BTreeSet::new();
            for (id, c) in m.cables.iter().enumerate() {
                let apart = at_first[c.from.unit] == at_first[c.to.unit] && ground[c.from.unit] != ground[c.to.unit];
                let others = c.wires.iter().enumerate().filter(|(_, w)| !joins_grounds(m, c, w)).map(|(i, _)| (id, i));
                now.extend(others.filter(|w| apart || cut.contains(w)));
            }
            for (id, i) in now.symmetric_difference(&open) {
                let value = if now.contains(&(*id, *i)) { 0.0 } else { 1.0 };
                let action = Action::Set { part: self.cables[*id].0, stimulus: whole_name(*i), value, over: 0.0 };
                steps.push(Step { at, node: None, action });
            }
            open = now;
        }
        Ok(steps)
    }

    /// What has to be seen of each net that a stop cuts, wherever the scenario presses the button for long enough: which stop and
    /// which of its cuts, and when it was pressed.
    fn cutting(&self, sc: &MachineScenario) -> Vec<((StopId, usize), f64, Expect)> {
        let mut all = Vec::new();
        for (stop, from, until) in self.machine.presses(sc) {
            let s = &self.machine.stops[stop];
            for (i, cut) in s.cuts.iter().enumerate().filter(|_| until > from + s.within) {
                let check = Expectation::Volts { net: self.net(cut.unit, cut.net), range: cut.range, from: from + s.within, to: until };
                all.push(((stop, i), from, Expect { node: None, check, text: s.name.clone(), origin: s.origin.clone() }));
            }
        }
        all
    }

    fn expectation(&self, unit: UnitId, check: &Expectation) -> Result<Expectation, Diag> {
        let mut check = check.clone();
        match &mut check {
            Expectation::Received { part, .. }
            | Expectation::Stays { part, .. }
            | Expectation::Blinks { part, .. }
            | Expectation::NotReceived { part, .. }
            | Expectation::Fault { part, .. }
            | Expectation::Amps { part, .. }
            | Expectation::Temperature { part, .. }
            | Expectation::Busy { part, .. }
            | Expectation::Lit { part, .. }
            | Expectation::LitThroughout { part, .. }
            | Expectation::Color { part, .. }
            | Expectation::ColorThroughout { part, .. }
            | Expectation::Shows { part, .. }
            | Expectation::ShowsThroughout { part, .. } => *part = self.there(unit, *part)?,
            Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => {
                *net = self.net(unit, *net)
            }
        }
        Ok(check)
    }
}

impl Stand {
    /// Compiles the firmware of all units and the simulator.
    pub fn build(m: &Machine, root: &Path, projects: &[&Project]) -> Result<Stand, Diags> {
        Stand::with(m, root, projects, build_driven)
    }

    /// The same with the circuits of all boards in the small form, see [`crate::small`]: what it says is worth as much as the comparison of each
    /// board with its own, and it says nothing of the parts, neither what flows in them nor how warm they get.
    pub fn small(m: &Machine, root: &Path, projects: &[&Project]) -> Result<Stand, Diags> {
        Stand::with(m, root, projects, crate::small::build_driven)
    }

    fn with(m: &Machine, root: &Path, projects: &[&Project], build: Builds) -> Result<Stand, Diags> {
        let whole = Whole::of(m, root, projects)?;
        let firmware = whole.firmware(projects)?;
        let (moving, notes) = Moving::new(m, |d| rotor(m, d));
        let driven = whole.driven(&moving)?;
        let image = build(&whole.project, &whole.design, &firmware, Some(&driven))?;
        Ok(Stand { whole, moving, image, notes })
    }

    /// Everything is off and stands still. The session is that of [`Whole::design`].
    pub fn start(&self, fidelity: Fidelity) -> Result<Session, Diag> {
        Session::start(&self.image, &self.whole.design, &SessionOptions { fidelity, nodes: 1, chain: None })
    }

    /// Plays a scenario to its end.
    pub fn play(&self, s: &mut Session, sc: &MachineScenario, o: &RunOptions) -> Result<Played, Diag> {
        self.play_heard(s, sc, o, &|_| Ok(()), false)
    }

    /// The same, with somebody who hears within a tenth of the seconds that are over how far it is, and may end it.
    pub fn play_while(&self, s: &mut Session, sc: &MachineScenario, o: &RunOptions, at: At) -> Result<Played, Diag> {
        self.play_heard(s, sc, o, at, true)
    }

    fn play_heard(&self, s: &mut Session, sc: &MachineScenario, o: &RunOptions, at: At, closely: bool) -> Result<Played, Diag> {
        let mut whole = self.whole.scenario(sc)?;
        let own = whole.expects.len();
        let cutting = self.whole.cutting(sc);
        whole.expects.extend(cutting.iter().map(|(_, _, e)| e.clone()));
        let mut report = run_heard(s, &self.whole.design, &whole, o, &self.moves(sc)?, at, closely)?;
        let seen = report.checks.split_off(own.min(report.checks.len()));
        let motion = self.motion(s)?;
        let mut told = report.checks.iter().cloned();
        let of_unit = |e: &nihilo_ir::machine::MachineExpect| matches!(e.check, MachineExpectation::Unit { .. });
        let of_joint = |e| joints::judge(&self.whole.machine, &self.moving, &motion, e);
        let checks: Vec<_> = sc.expects.iter().map(|e| if of_unit(e) { told.next() } else { of_joint(e) }).collect();
        let stops = &self.whole.machine.stops;
        let cut = cutting.iter().zip(seen).map(|((of, at, _), check)| {
            let cut = stops[of.0].cuts[of.1];
            Cutting { stop: of.0, unit: cut.unit, net: cut.net, at: *at, check }
        });
        let cut: Vec<Cutting> = cut.collect();
        let passed = report.passed && checks.iter().flatten().all(|c| c.passed);
        Ok(Played { report: SimReport { passed, ..report }, checks, motion, cut })
    }

    /// How everything moved since the scenario began.
    pub fn motion(&self, s: &mut Session) -> Result<Motion, Diag> {
        s.motion(Recorded::of(&self.moving), false)
    }

    /// How everything moved since it was asked the last time, for runs without an end. It begins with where the last one ended.
    pub fn moved(&self, s: &mut Session) -> Result<Motion, Diag> {
        s.motion(Recorded::of(&self.moving), true)
    }

    /// The machine as it moved, to look at: 100 pictures a second, with the torque of every gear.
    pub fn film(&self, motion: &Motion) -> Film {
        let count = (motion.at.last().copied().unwrap_or(0.0) / PICTURE).round() as usize + 1;
        let of = |values: fn(&Track) -> &Vec<f64>| -> Vec<Vec<f64>> {
            let joint = |link: &usize| (0..count).map(|i| motion.read_at(values(&motion.links[*link]), i as f64 * PICTURE)).collect();
            self.moving.joints.iter().map(joint).collect()
        };
        let base: Vec<Pose> = (0..count).map_while(|i| motion.base_at(i as f64 * PICTURE)).collect();
        let thing = |k: usize| (0..count).filter_map(|i| motion.things_at(i as f64 * PICTURE).get(k).copied()).collect();
        let things: Vec<Vec<Pose>> = (0..motion.things.len()).map(thing).collect();
        self.moving.film(&self.whole.machine, PICTURE, &of(|t| &t.angle), &of(|t| &t.torque), &base, &things)
    }

    /// Where joints stand at the beginning of a scenario, and what it does to them, for [`Session::begin_moving`].
    pub fn moves(&self, sc: &MachineScenario) -> Result<Moves, Diag> {
        let moves = |l: &usize| self.moving.bodies.links[*l].joint.axis().is_some();
        let pose = self.moving.start(sc)?.into_iter().enumerate().filter(|(l, _)| moves(l)).collect();
        let places = self.moving.things.iter().copied().zip(self.moving.places(sc)).collect();
        Ok(Moves { pose, places, acts: self.moving.acts(&self.whole.machine, sc) })
    }
}
