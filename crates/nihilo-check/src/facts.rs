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
    /// free to, and the pin leads to a converter.
    pub fn may_measure(&self, r: PinRef) -> bool {
        let mut maps = self.d.def(r.part).functions.iter().filter(|f| f.interface == Interface::Adc).flat_map(|f| &f.maps);
        self.role(r) == Role::Free && maps.any(|m| m.pins.iter().any(|p| p.contains(&r.pin)))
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

    /// Highest level this net can take, with the pin or part that puts it there.
    /// An output on the net decides alone; otherwise resistors to supplies, to
    /// ground and to nets driven high share the voltage between them.
    pub fn high_level(&self, net: NetId) -> Option<(f64, String)> {
        let driver = |n: NetId| {
            self.digital(n)
                .filter(|(_, _, role)| *role == Role::Drives)
                .filter_map(|(r, _, _)| Some((self.cell_volts(r)?, self.d.pin_path(r))))
                .max_by(|a, b| a.0.total_cmp(&b.0))
        };
        if let Some(x) = driver(net) {
            return Some(x);
        }
        let mut pulls: Vec<(f64, f64, String)> = Vec::new();
        for (part, ohms, to) in self.resistors(net) {
            // The lower half of a divider that ends at a ground or a reference of the chip itself: where
            // that lies nobody has said.
            if self.d.pins_on(net).any(|(r, _)| self.holds(r.part, to)) {
                return None;
            }
            match self.d.nets[to].kind {
                NetKind::Ground => pulls.push((0.0, ohms, String::new())),
                NetKind::Power => pulls.extend(self.d.nets[to].volts.map(|v| (v, ohms, self.d.parts[part].path.clone()))),
                NetKind::Signal => pulls.extend(driver(to).map(|(v, name)| (v, ohms, name))),
            }
        }
        for (r, _) in self.d.pins_on(net) {
            let supply = self.d.supply_net(r).and_then(|n| self.d.nets[n].volts);
            for port in &self.d.def(r.part).ports {
                if let (Some(ohms), Some(v), true) = (port.pullup_ohms, supply, port.roles.iter().any(|(_, p)| *p == r.pin)) {
                    pulls.push((v, ohms, self.d.pin_path(r)));
                }
            }
        }
        let strongest = pulls.iter().max_by(|a, b| a.0.total_cmp(&b.0)).filter(|p| p.0 > 0.0)?;
        let (amps, siemens) = pulls.iter().fold((0.0, 0.0), |(i, g), (v, r, _)| (i + v / r, g + 1.0 / r));
        Some((amps / siemens, strongest.2.clone()))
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
