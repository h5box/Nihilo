//! What each pin does and what each net is connected to, derived once.

use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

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
                let r = match (f.interface, role.as_str()) {
                    (Interface::Output | Interface::Pwm, _) => Role::Drives,
                    (Interface::Uart, "tx") | (Interface::Spi, "sck" | "mosi") => Role::Drives,
                    (Interface::I2c, _) => Role::Sinks,
                    (Interface::Adc, _) => Role::Other,
                    _ => Role::Reads,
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
                let (a, b) = match e.kind {
                    ElementKind::Capacitor | ElementKind::Ldo | ElementKind::Load => continue,
                    // Drain and source.
                    ElementKind::Nmos | ElementKind::Pmos => (&e.nodes[0], &e.nodes[2]),
                    _ => (&e.nodes[0], &e.nodes[1]),
                };
                let at = |n: &Node| match n {
                    Node::Pin(i) => p.pins[*i],
                    Node::Internal(_) => None,
                };
                match (at(a), at(b)) {
                    (Some(x), Some(y)) if x == net && y != net => out.push(Way { part, element: e, to: y, forward: true }),
                    (Some(x), Some(y)) if y == net && x != net => out.push(Way { part, element: e, to: x, forward: false }),
                    _ => {}
                }
            }
        }
        out
    }

    /// Resistors from this net to other nets: `(part, ohms, other net)`.
    pub fn resistors(&self, net: NetId) -> impl Iterator<Item = (PartId, f64, NetId)> + '_ {
        self.ways(net)
            .into_iter()
            .filter(|w| w.element.kind == ElementKind::Resistor)
            .map(|w| (w.part, w.element.params["ohms"], w.to))
    }

    /// Highest level that push-pull outputs and pull-ups give this net, with
    /// the pin or part responsible. Looks through one series resistor.
    pub fn high_level(&self, net: NetId) -> Option<(f64, String)> {
        let direct = |n: NetId| {
            self.digital(n)
                .filter(|(_, _, role)| *role == Role::Drives)
                .filter_map(|(r, _, _)| Some((self.cell_volts(r)?, self.d.pin_path(r))))
                .max_by(|a, b| a.0.total_cmp(&b.0))
        };
        if let Some(x) = direct(net) {
            return Some(x);
        }
        let mut best: Option<(f64, String)> = None;
        let mut offer = |x: (f64, String)| {
            if best.as_ref().is_none_or(|b| x.0 > b.0) {
                best = Some(x);
            }
        };
        for (part, _, to) in self.resistors(net) {
            let n = &self.d.nets[to];
            match n.kind {
                NetKind::Power => {
                    if let Some(v) = n.volts {
                        offer((v, self.d.parts[part].path.clone()));
                    }
                }
                NetKind::Signal => {
                    if let Some(x) = direct(to) {
                        offer(x);
                    }
                }
                NetKind::Ground => {}
            }
        }
        for (r, _) in self.d.pins_on(net) {
            for port in &self.d.def(r.part).ports {
                if port.pullup_ohms.is_some() && port.roles.iter().any(|(_, p)| *p == r.pin) {
                    let supply = self.d.supply_net(r).and_then(|n| self.d.nets[n].volts);
                    if let Some(v) = supply {
                        offer((v, self.d.pin_path(r)));
                    }
                }
            }
        }
        best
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
