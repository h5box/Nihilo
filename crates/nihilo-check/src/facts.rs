//! What each pin does and what each net is connected to, derived once.

use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// More than a fuse that heals by itself has, and less than what only limits a current.
const FUSE_OHMS: f64 = 2.0;

/// What a pin does to the level of its net.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Pushes high and low.
    Drives,
    /// Pulls low or lets go.
    Sinks,
    Reads,
    /// A processor pin wired by name: firmware decides.
    Free,
    /// Supply, ground, analog, passive.
    Other,
}

pub struct Facts<'a> {
    pub d: &'a Design,
    roles: BTreeMap<PinRef, Role>,
}

/// A two-terminal way through a part.
pub struct Way<'a> {
    pub part: PartId,
    pub element: &'a Element,
    pub to: NetId,
    /// The net we came from is the element's first terminal.
    pub forward: bool,
}

impl<'a> Facts<'a> {
    pub fn new(d: &'a Design) -> Self {
        let mut roles = BTreeMap::new();
        for f in &d.functions {
            for (role, pin) in &f.pins {
                let r = match f.interface.flow(role) {
                    Some(Flow::Drives) => Role::Drives,
                    Some(Flow::Sinks) => Role::Sinks,
                    Some(Flow::Both) => Role::Free,
                    Some(Flow::Analog) => Role::Other,
                    Some(Flow::Reads) | None => Role::Reads,
                };
                roles.insert(PinRef { part: f.part, pin: *pin }, r);
            }
        }
        Facts { d, roles }
    }

    pub fn role(&self, r: PinRef) -> Role {
        if let Some(role) = self.roles.get(&r) {
            return *role;
        }
        match self.d.def(r.part).pins[r.pin].kind {
            PinKind::Output => Role::Drives,
            PinKind::OpenDrain => Role::Sinks,
            PinKind::Input => Role::Reads,
            PinKind::Bidir => Role::Free,
            _ => Role::Other,
        }
    }

    /// Whether firmware could take this pin for a voltage rather than for a level: it is
    /// free to, and the pin leads to a converter, or inside the part through a contact or straight into an amplifier.
    pub fn may_measure(&self, r: PinRef) -> bool {
        let mut maps = self.d.def(r.part).functions.iter().filter(|f| f.interface == Interface::Adc).flat_map(|f| &f.maps);
        let analog = |e: &&Element| matches!(e.kind, ElementKind::Switch | ElementKind::Opamp | ElementKind::Sense);
        let inside = || self.d.parts[r.part].elements.iter().filter(analog).any(|e| e.nodes.contains(&Node::Pin(r.pin)));
        self.role(r) == Role::Free && (maps.any(|m| m.pins.iter().any(|p| p.contains(&r.pin))) || inside())
    }

    /// `(pin, definition, role)` of every digital pin on a net.
    pub fn digital(&self, net: NetId) -> impl Iterator<Item = (PinRef, &'a PinDef, Role)> + '_ {
        self.d.pins_on(net).filter(|(_, p)| p.kind.is_digital()).map(|(r, p)| (r, p, self.role(r)))
    }

    /// Nominal voltage of the net that powers this pin's cell.
    pub fn cell_volts(&self, r: PinRef) -> Option<f64> {
        if let Some(net) = self.d.supply_net(r) {
            return self.d.nets[net].volts;
        }
        // Virtual parts state their output level as a parameter.
        self.d.parts[r.part].params.get("volts").map(|q| q.value)
    }

    /// Circuit elements that lead from a net to another one, whatever their
    /// kind. Capacitors carry no steady current and are left out.
    pub fn ways(&self, net: NetId) -> Vec<Way<'a>> {
        let d: &'a Design = self.d;
        let mut out = Vec::new();
        let parts: BTreeSet<PartId> = d.nets[net].pins.iter().map(|r| r.part).collect();
        for part in parts {
            let p = &d.parts[part];
            for e in &p.elements {
                if matches!(e.kind, ElementKind::Ldo | ElementKind::Load) {
                    continue;
                }
                let at = |n: &Node| match n {
                    Node::Pin(i) => p.pins[*i],
                    Node::Internal(_) => None,
                };
                for (a, b) in e.kind.ways() {
                    match (at(&e.nodes[*a]), at(&e.nodes[*b])) {
                        (Some(x), Some(y)) if x == net && y != net => out.push(Way { part, element: e, to: y, forward: true }),
                        (Some(x), Some(y)) if y == net && x != net => out.push(Way { part, element: e, to: x, forward: false }),
                        _ => {}
                    }
                }
            }
        }
        out
    }

    /// The cell that hangs on this net, also behind a fuse, a shunt or a transistor.
    pub fn cell(&self, net: NetId) -> Option<&'a Element> {
        let (mut seen, mut next) = (BTreeSet::from([net]), vec![net]);
        while let Some(net) = next.pop() {
            let elements = self.d.pins_on(net).flat_map(|(r, _)| &self.d.parts[r.part].elements);
            if let Some(cell) = elements.into_iter().find(|e| e.kind == ElementKind::Battery) {
                return Some(cell);
            }
            let leads = |w: &Way| match w.element.kind {
                ElementKind::Resistor => w.element.params["ohms"] <= FUSE_OHMS,
                kind => matches!(kind, ElementKind::Nmos | ElementKind::Pmos),
            };
            let further = self.ways(net).into_iter().filter(leads).map(|w| w.to);
            next.extend(further.filter(|n| self.d.nets[*n].kind != NetKind::Ground && seen.insert(*n)));
        }
        None
    }

    /// Resistors from this net to other nets: `(part, ohms, other net)`.
    pub fn resistors(&self, net: NetId) -> impl Iterator<Item = (PartId, f64, NetId)> + '_ {
        self.ways(net).into_iter().filter(|w| w.element.kind == ElementKind::Resistor).map(|w| (w.part, w.element.params["ohms"], w.to))
    }

    /// Whether a chip has an analog pin on this net: a ground of its own, or a reference.
    pub fn holds(&self, part: PartId, net: NetId) -> bool {
        self.d.nets[net].kind == NetKind::Signal && self.d.pins_on(net).any(|(r, p)| r.part == part && p.kind == PinKind::Analog)
    }

    /// What a pin works at, for so many cells as this part has.
    pub fn works_at(&self, r: PinRef) -> Option<Range> {
        let (p, pin) = (&self.d.parts[r.part], &self.d.def(r.part).pins[r.pin]);
        let times = pin.per.as_ref().and_then(|name| p.params.get(name)).map_or(1.0, |q| q.value);
        pin.operating.map(|range| Range::new(range.min * times, range.max * times))
    }

    /// What a regulator makes at its output. One that two resistors set can make all that its `operating` says and makes
    /// what they say, as much more or less as its reference may differ: the least it can make is that reference at its
    /// lowest. `None` where something else than two resistors sets it.
    pub fn makes(&self, r: PinRef) -> Option<Range> {
        let (p, def) = (&self.d.parts[r.part], self.d.def(r.part));
        let set = p.elements.iter().filter(|e| e.kind == ElementKind::Ldo).find_map(|e| match e.nodes[2] {
            Node::Pin(foot) if def.pins[foot].kind == PinKind::Analog => Some((e, foot)),
            _ => None,
        });
        let able = self.works_at(r)?;
        let Some((ldo, foot)) = set else { return Some(able) };
        let (out, foot, reference) = (p.pins[r.pin]?, p.pins[foot]?, ldo.params["volts"]);
        let is_ground = |net: NetId| self.d.nets[net].kind == NetKind::Ground;
        let volts = if is_ground(foot) {
            reference
        } else {
            let (mut up, mut down) = (0.0, 0.0);
            for (_, ohms, to) in self.resistors(foot) {
                match to {
                    to if to == out => up += 1.0 / ohms,
                    to if is_ground(to) => down += 1.0 / ohms,
                    _ => return None,
                }
            }
            if up == 0.0 || down == 0.0 {
                return None;
            }
            reference + (reference * up + ldo.params["iq"]) / down
        };
        let least = able.min / reference;
        Some(Range::new(volts * least, volts * (2.0 - least)))
    }

    /// The net whose voltage this output only passes on, as an electronic fuse does.
    pub fn passes_from(&self, r: PinRef) -> Option<NetId> {
        let (p, def) = (&self.d.parts[r.part], self.d.def(r.part));
        let passes = |e: &&Element| {
            e.kind == ElementKind::Ldo && matches!(e.nodes[1], Node::Pin(o) if o == r.pin && def.passes_on(o, e.params["volts"]))
        };
        match p.elements.iter().find(passes)?.nodes[0] {
            Node::Pin(input) => p.pins[input].filter(|input| Some(*input) != p.pins[r.pin]),
            Node::Internal(_) => None,
        }
    }

    /// Whether a cell gives its current at this pin, whatever its package calls the pin.
    pub fn is_plus(&self, r: PinRef) -> bool {
        let (p, def) = (&self.d.parts[r.part], self.d.def(r.part));
        let volts = |net: Option<NetId>| net.map(|n| &self.d.nets[n]).filter(|n| n.kind == NetKind::Power).and_then(|n| n.volts);
        def.class == PartClass::Battery
            && match def.pins.iter().position(|pin| pin.kind == PinKind::PowerOut) {
                Some(_) => def.pins[r.pin].kind == PinKind::PowerOut,
                None => volts(p.pins[r.pin]).is_some_and(|v| v > 0.0 && p.pins.iter().all(|n| volts(*n).unwrap_or(0.0) <= v)),
            }
    }

    /// The highest level that an output puts on a net.
    fn driver(&self, net: NetId, plugged: bool) -> Option<(f64, String)> {
        self.digital(net)
            .filter(|(r, _, role)| *role == Role::Drives && self.stays(r.part, plugged))
            .filter_map(|(r, _, _)| Some((self.cell_volts(r)?, self.d.pin_path(r))))
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// What resistors pull a net to: volts, ohms and by whom. Several in a row count as one. `None` where one ends
    /// at a ground or a reference that a chip on the net `of` has for itself: where that lies nobody has said.
    fn pulls(&self, net: NetId, of: NetId, plugged: bool, seen: &mut BTreeSet<NetId>) -> Option<Vec<(f64, f64, String)>> {
        let mut out = Vec::new();
        for (part, ohms, to) in self.resistors(net).filter(|(part, ..)| self.stays(*part, plugged)) {
            if self.d.pins_on(of).any(|(r, _)| self.holds(r.part, to)) {
                return None;
            }
            let n = &self.d.nets[to];
            match (n.kind, self.driver(to, plugged)) {
                (NetKind::Ground, _) => out.push((0.0, self.most_ohms(part, ohms), String::new())),
                (NetKind::Power, _) => out.extend(n.volts.map(|v| (v, ohms, self.d.parts[part].path.clone()))),
                (NetKind::Signal, Some((v, name))) => out.push((v, ohms, name)),
                (NetKind::Signal, None) if seen.insert(to) => {
                    let behind = self.pulls(to, of, plugged, seen)?;
                    out.extend(shared(&behind).map(|(v, r, name)| (v, r + ohms, name)));
                }
                (NetKind::Signal, None) => {}
            }
        }
        Some(out)
    }

    /// The highest value of a resistor that somebody turns, such as a contact at the end of a cable: it lets a level rise
    /// as far as it gets.
    fn most_ohms(&self, part: PartId, ohms: f64) -> f64 {
        let follows = self.d.parts[part].elements.iter().filter(|e| e.kind == ElementKind::Resistor && e.params["ohms"] == ohms);
        let ends = follows.filter_map(|e| {
            let name = e.bind.get("ohms")?;
            self.d.def(part).stimuli.iter().find(|s| s.name == *name)?.range.map(|r| r.max)
        });
        ends.fold(ohms, f64::max)
    }

    /// Highest level this net can take, with the pin or part that puts it there.
    /// An output on the net decides alone; otherwise resistors to supplies, to
    /// ground and to nets driven high share the voltage between them.
    pub fn high_level(&self, net: NetId) -> Option<(f64, String)> {
        self.level(net, true)
    }

    /// The same when nothing is plugged in: a computer, a sensor at a cable or a load holds nothing then.
    pub fn level_unplugged(&self, net: NetId) -> Option<(f64, String)> {
        self.level(net, false)
    }

    fn stays(&self, part: PartId, plugged: bool) -> bool {
        plugged || self.d.def(part).on_board()
    }

    fn level(&self, net: NetId, plugged: bool) -> Option<(f64, String)> {
        if let Some(x) = self.driver(net, plugged) {
            return Some(x);
        }
        let mut pulls = self.pulls(net, net, plugged, &mut BTreeSet::from([net]))?;
        for (r, _) in self.d.pins_on(net).filter(|(r, _)| self.stays(r.part, plugged)) {
            let supply = self.d.supply_net(r).and_then(|n| self.d.nets[n].volts);
            for port in &self.d.def(r.part).ports {
                if let (Some(ohms), Some(v), true) = (port.pullup_ohms, supply, port.roles.iter().any(|(_, p)| *p == r.pin)) {
                    pulls.push((v, ohms, self.d.pin_path(r)));
                }
            }
        }
        shared(&pulls).filter(|(v, ..)| *v > 0.0).map(|(v, _, name)| (v, name))
    }

    /// The output that a supply lives on, and why it cannot if it does not: firmware switches a small part off by the pin that
    /// feeds it, straight or through a resistor that slows the charge of its capacitor. `None` where no single output is on the net, nobody takes power from it, or something else gives some.
    pub fn lives_on(&self, net: NetId) -> Option<(PinRef, Result<(), String>)> {
        let takes = |r: &PinRef, p: &PinDef| p.kind == PinKind::PowerIn && self.d.def(r.part).on_board();
        let gives =
            |r: PinRef, p: &PinDef| p.kind == PinKind::PowerOut || self.is_plus(r) || self.d.def(r.part).class == PartClass::Connector;
        let behind = self.resistors(net).filter(|(_, _, to)| self.d.nets[*to].kind == NetKind::Signal);
        let from: Vec<(f64, NetId)> = [(0.0, net)].into_iter().chain(behind.map(|(_, ohms, to)| (ohms, to))).collect();
        let drives = |&(ohms, at): &(f64, NetId)| {
            let all = self.digital(at).filter(|(r, _, role)| *role == Role::Drives && self.d.def(r.part).on_board());
            all.map(|(r, pin, _)| (r, pin, ohms, at)).collect::<Vec<_>>()
        };
        let [(r, pin, series, start)] = from.iter().flat_map(drives).collect::<Vec<_>>()[..] else { return None };
        if self.d.pins_on(net).any(|(r, p)| gives(r, p)) || !self.d.pins_on(net).any(|(r, p)| takes(&r, p)) {
            return None;
        }
        let name = self.d.pin_path(r);
        let judged = || {
            let high = self.cell_volts(r).ok_or_else(|| format!("nobody knows the voltage that {name} gives"))?;
            let volts = self.d.nets[net].volts.unwrap_or(high);
            if (volts - high).abs() > 0.05 * high {
                return Err(format!("{name} gives {}", format_si(high, Unit::Volt)));
            }
            let mut amps = self
                .resistors(net)
                .filter(|(_, ohms, to)| *ohms > 0.0 && (*to != start || start == net))
                .map(|(_, ohms, _)| high / ohms)
                .sum::<f64>();
            for (at, p) in self.d.pins_on(net).filter(|(at, p)| takes(at, p)) {
                amps += p.draws_amps.ok_or_else(|| format!("{name} could, if {} said with `draws` what it takes", self.d.pin_path(at)))?;
            }
            let (Some(most), Some(ohms)) = (pin.max_amps, pin.drive_ohms) else {
                return Err(format!("nobody knows what {name} can carry: its package lacks `drive` or `max`"));
            };
            let least = most.min(0.1 * high / (ohms + series));
            if amps > least {
                let (amps, least) = (format_si(amps, Unit::Ampere), format_si(least, Unit::Ampere));
                return Err(format!(
                    "what hangs there takes {amps}, and {name} gives {least} before it breaks or loses a tenth of its voltage"
                ));
            }
            Ok(())
        };
        Some((r, judged()))
    }

    pub fn path(&self, part: PartId) -> &'a str {
        &self.d.parts[part].path
    }
    pub fn origin(&self, part: PartId) -> Option<&'a Span> {
        self.d.parts[part].origin.as_ref()
    }
    /// A diagnostic about a part, placed where the part is written.
    pub fn about(&self, d: Diag, part: PartId) -> Diag {
        d.at_opt(self.origin(part)).about(self.path(part))
    }
}

/// Resistors that meet in one place: the voltage there, their resistance together, and who pulls to the highest voltage.
fn shared(pulls: &[(f64, f64, String)]) -> Option<(f64, f64, String)> {
    let strongest = pulls.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    let (amps, siemens) = pulls.iter().fold((0.0, 0.0), |(i, g), (v, r, _)| (i + v / r, g + 1.0 / r));
    Some((amps / siemens, 1.0 / siemens, strongest.2.clone()))
}
