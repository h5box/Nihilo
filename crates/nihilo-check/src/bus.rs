//! Wires on which several units of a machine talk: who drives them, where a pair is
//! terminated, and whether two answer to the same name.

use crate::facts::{Facts, Role};
use crate::machine::{Place, Wiring, contact, ends_of};
use nihilo_ir::machine::{Machine, UnitId};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Ohms that a termination may have: ISO 11898-2 asks for 100 to 130 around the nominal 120
/// of the cable, and RS-485 uses the same cable.
const TERMINATION: std::ops::RangeInclusive<f64> = 100.0..=130.0;

pub const OWN_NUMBER: &str =
    "give each its own, for example `Sts3215(id: 2)`: with the same they answer at once and nobody understands either";

/// What a part on a bus of one wire is called there: its `id`.
pub fn number(d: &Design, part: PartId) -> Option<u64> {
    d.parts[part].params.get("id").map(|q| q.value).filter(|v| *v >= 0.0 && v.fract() == 0.0).map(|v| v as u64)
}

/// The two wires of a pair, by their place among [`Wiring::groups`].
type Pair = (usize, usize);

/// All that meets on the wires that cables make.
struct Lines<'a> {
    m: &'a Machine,
    groups: &'a [BTreeSet<Place>],
    of: BTreeMap<Place, usize>,
}

pub fn buses(m: &Machine, w: &Wiring, out: &mut Diags) {
    let of = w.groups.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |p| (*p, i))).collect();
    let l = Lines { m, groups: &w.groups, of };
    l.drivers(out);
    l.targets(out);
    for (interface, [high, low]) in [(Interface::Canbus, ["h", "l"]), (Interface::Rs485, ["a", "b"])] {
        let mut pairs: BTreeMap<Pair, BTreeSet<UnitId>> = BTreeMap::new();
        for (unit, part, port) in l.ports(interface) {
            if let (Some(h), Some(l)) = (l.role(unit, part, port, high), l.role(unit, part, port, low)) {
                pairs.entry((h, l)).or_default().insert(unit);
            }
        }
        for (&(h, low), units) in &pairs {
            match pairs.get(&(low, h)) {
                Some(others) if h < low => {
                    let text =
                        format!("the {} of {} and {} are joined the wrong way round", interface.name(), l.names(units), l.names(others));
                    let help = "one of the cables leads each wire of the pair to the other contact";
                    out.push(l.about(Diag::error("J030", text), units.iter().chain(others)).help(help));
                }
                Some(_) => {}
                None => {
                    l.terminated(interface, (h, low), units, out);
                    l.rested(interface, (h, low), units, out);
                }
            }
        }
    }
    l.numbered(out);
    l.twins(out);
}

impl Lines<'_> {
    fn present(&self, unit: UnitId) -> impl Iterator<Item = PartId> + '_ {
        (0..self.m.design(unit).parts.len()).filter(move |p| !self.m.units[unit].replaced.contains(p))
    }

    /// Every port of this interface: unit, part and which port of it.
    fn ports(&self, interface: Interface) -> Vec<(UnitId, PartId, usize)> {
        let units = 0..self.m.units.len();
        let parts = units.flat_map(|u| self.present(u).map(move |p| (u, p)));
        let ports = parts.flat_map(|(u, p)| (0..self.m.design(u).def(p).ports.len()).map(move |i| (u, p, i)));
        ports.filter(|(u, p, i)| self.m.design(*u).def(*p).ports[*i].interface == interface).collect()
    }

    /// The wire on which this role of a port is, if a cable leads there.
    fn role(&self, unit: UnitId, part: PartId, port: usize, role: &str) -> Option<usize> {
        let d = self.m.design(unit);
        let (_, pin) = d.def(part).ports[port].roles.iter().find(|(name, _)| name == role)?;
        self.of.get(&(unit, d.parts[part].pins[*pin]?)).copied()
    }

    fn names<'u>(&self, units: impl IntoIterator<Item = &'u UnitId>) -> String {
        let all: Vec<&str> = units.into_iter().map(|u| self.m.units[*u].name.as_str()).collect();
        match all.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => all.concat(),
        }
    }

    /// Placed where the first of the units is written.
    fn about<'u>(&self, d: Diag, units: impl Iterator<Item = &'u UnitId>) -> Diag {
        let all: BTreeSet<UnitId> = units.copied().collect();
        let origin = all.first().and_then(|u| self.m.units[*u].origin.as_ref());
        all.iter().fold(d.at_opt(origin), |d, u| d.about(&self.m.units[*u].name))
    }

    /// Two outputs on one wire push against each other.
    fn drivers(&self, out: &mut Diags) {
        for g in self.groups {
            let mut found: BTreeMap<UnitId, String> = BTreeMap::new();
            for (unit, net) in g {
                let pins = Facts::new(self.m.design(*unit)).digital(*net).map(|(r, _, role)| (r, role)).collect::<Vec<_>>();
                let drives = pins.into_iter().filter(|(r, role)| *role == Role::Drives && !self.m.units[*unit].replaced.contains(&r.part));
                found.extend(drives.map(|(r, _)| (*unit, contact(self.m, (*unit, r.part), r.pin))));
            }
            if found.len() > 1 {
                let names: Vec<&str> = found.values().map(String::as_str).collect();
                let text = format!("{} drive the same wire", names.join(" and "));
                let help = "what one sends the other has to receive: cross the wires of the cable, or swap the pins on one board";
                out.push(self.about(Diag::error("J033", text), found.keys()).help(help));
            }
        }
    }

    /// Chips on one I2C bus that answer to the same address, on different boards.
    fn targets(&self, out: &mut Diags) {
        let mut seen: BTreeMap<(usize, u8), Vec<(UnitId, PartId)>> = BTreeMap::new();
        for (unit, part, port) in self.ports(Interface::I2c) {
            if let (Some(wire), Some(address)) = (self.role(unit, part, port, "sda"), self.m.design(unit).def(part).ports[port].address) {
                seen.entry((wire, address)).or_default().push((unit, part));
            }
        }
        for ((_, address), all) in seen {
            let units: BTreeSet<UnitId> = all.iter().map(|(u, _)| *u).collect();
            if units.len() > 1 {
                let names: Vec<String> = all.iter().map(|(u, p)| self.m.part_name(*u, *p)).collect();
                let text = format!("{} have the same address {address:#04x} on one bus", names.join(" and "));
                out.push(
                    self.about(Diag::error("J032", text), units.iter())
                        .help("both answer at once: choose a part with another address, or give one a bus of its own"),
                );
            }
        }
    }

    /// Parts on different boards that answer to the same number on one wire.
    fn numbered(&self, out: &mut Diags) {
        let mut seen: BTreeMap<(usize, u64), Vec<(UnitId, PartId)>> = BTreeMap::new();
        for (unit, part, port) in self.ports(Interface::Half) {
            if let (Some(wire), Some(id)) = (self.role(unit, part, port, "data"), number(self.m.design(unit), part)) {
                seen.entry((wire, id)).or_default().push((unit, part));
            }
        }
        for ((_, id), all) in seen {
            let units: BTreeSet<UnitId> = all.iter().map(|(u, _)| *u).collect();
            if units.len() > 1 {
                let names: Vec<String> = all.iter().map(|(u, p)| self.m.part_name(*u, *p)).collect();
                let text = format!("{} both answer to the number {id} on one wire", names.join(" and "));
                out.push(self.about(Diag::error("J032", text), units.iter()).help(OWN_NUMBER));
            }
        }
    }

    /// Which contacts of its switches conduct that lie at a pin of a controller with firmware: what a program can read
    /// from levers. Those that only terminate the bus are not among them.
    fn levers(&self, unit: UnitId) -> Vec<bool> {
        let d = self.m.design(unit);
        let chips: BTreeSet<PartId> = self.m.device(unit).firmware.iter().map(|f| f.chip).collect();
        let read = |net: NetId| d.nets[net].kind == NetKind::Signal && d.nets[net].pins.iter().any(|r| chips.contains(&r.part));
        let mut found = Vec::new();
        for part in self.present(unit).filter(|p| d.def(*p).class == PartClass::Switch) {
            let p = &d.parts[part];
            let at = |n: &Node| matches!(n, Node::Pin(i) if p.pins[*i].is_some_and(read));
            let contacts = p.elements.iter().filter(|e| e.kind == ElementKind::Switch && e.nodes.iter().any(at));
            found.extend(contacts.map(|e| self.closed(unit, part, e)));
        }
        found
    }

    /// Units with the same hardware, the same firmware and the same number on their levers answer to the same name on one
    /// bus, if the firmware has one.
    fn twins(&self, out: &mut Diags) {
        let mut told = BTreeSet::new();
        for (interface, role) in [(Interface::Canbus, "h"), (Interface::Rs485, "a"), (Interface::Half, "data")] {
            let mut same: BTreeMap<(usize, usize, String, Vec<bool>), BTreeSet<UnitId>> = BTreeMap::new();
            for (unit, part, port) in self.ports(interface) {
                let programs = self.m.device(unit).firmware;
                if let (Some(wire), false) = (self.role(unit, part, port, role), programs.is_empty()) {
                    let defines: Vec<_> = programs.iter().map(|f| &f.defines).collect();
                    same.entry((wire, self.m.units[unit].design, format!("{defines:?}"), self.levers(unit))).or_default().insert(unit);
                }
            }
            for ((_, design, _, _), units) in same.into_iter().filter(|(_, u)| u.len() > 1) {
                if told.insert(units.clone()) {
                    let text = format!("{} are on one bus with the very same firmware", self.names(&units));
                    let kind = self.m.places[design].rsplit('/').next().unwrap_or_default();
                    let help = format!(
                        "nothing tells them apart: give each its number, `{kind}(NODE: 1)`, and let the firmware use it as its address; or let it read \
                         levers, and set them in the machine"
                    );
                    out.push(self.about(Diag::warning("J032", text), units.iter()).help(help));
                }
            }
        }
    }

    /// Contacts of a switch that somebody has set, or that is as it comes: whether this one conducts. A
    /// switch that is not where it was has each contact in its other place. The `number` of a row of
    /// levers has one bit for each, in the order of its contacts.
    fn closed(&self, unit: UnitId, part: PartId, e: &Element) -> bool {
        if e.kind != ElementKind::Switch {
            return false;
        }
        let d = self.m.design(unit);
        let set = |name: &str| self.m.units[unit].set.iter().rfind(|s| s.part == part && s.stimulus == name).map(|s| s.value);
        let comes = |name: &str| d.def(part).stimuli.iter().find(|x| x.name == name).map(|x| x.default.value);
        if let Some(number) = comes("number").map(|n| set("number").unwrap_or(n)) {
            let mut contacts = d.parts[part].elements.iter().filter(|x| x.kind == ElementKind::Switch);
            return contacts
                .position(|x| x.name == e.name)
                .is_some_and(|i| (number.round() as u64).checked_shr(i as u32).unwrap_or(0) & 1 == 1);
        }
        let moved = ["position", "pressed"].iter().any(|name| set(name).is_some_and(|v| comes(name).is_some_and(|was| was != v)));
        e.params.get("closed").is_some_and(|v| *v > 0.5) != moved
    }

    /// Resistors from one wire of the pair to the other, also several in a row with a capacitor
    /// between them or a switch that is closed, with the unit they are in.
    fn terminations(&self, (h, l): Pair) -> Vec<(UnitId, f64)> {
        let mut found = Vec::new();
        for unit in 0..self.m.units.len() {
            let f = Facts::new(self.m.design(unit));
            let d = self.m.design(unit);
            // Nets that a way has come to, with the parts it went through and their ohms.
            let mut open: Vec<(NetId, Vec<PartId>, f64)> =
                self.groups[h].iter().filter(|(u, _)| *u == unit).map(|(_, net)| (*net, Vec::new(), 0.0)).collect();
            while let Some((net, by, ohms)) = open.pop() {
                for way in f.ways(net) {
                    let more = match way.element.kind {
                        ElementKind::Resistor => way.element.params["ohms"],
                        _ if d.def(way.part).class == PartClass::Switch && self.closed(unit, way.part, way.element) => 0.0,
                        _ => continue,
                    };
                    if by.contains(&way.part) || self.m.units[unit].replaced.contains(&way.part) {
                        continue;
                    }
                    if self.of.get(&(unit, way.to)) == Some(&l) {
                        found.push((unit, ohms + more));
                    } else if d.nets[way.to].kind == NetKind::Signal && by.len() < 3 {
                        let next = (way.to, [&by[..], &[way.part]].concat(), ohms + more);
                        // Contacts side by side are one way.
                        if !open.contains(&next) {
                            open.push(next);
                        }
                    }
                }
            }
        }
        // More is a bias or a measurement.
        found.retain(|(_, ohms)| *ohms < 1e3);
        found
    }

    fn terminated(&self, interface: Interface, pair: Pair, units: &BTreeSet<UnitId>, out: &mut Diags) {
        if units.len() < 2 {
            return;
        }
        let name = interface.name();
        // Units that only pass the bus on belong to the line as well.
        let mut reach: BTreeMap<UnitId, usize> = BTreeMap::new();
        for c in &self.m.cables {
            let carries = c.wires.iter().any(|w| matches!(ends_of(self.m, c, w), [Some(a), _] if self.of.get(&a) == Some(&pair.0)));
            for unit in [c.from.unit, c.to.unit].into_iter().filter(|_| carries) {
                *reach.entry(unit).or_default() += 1;
            }
        }
        let ends: BTreeSet<UnitId> = reach.iter().filter(|(_, n)| **n == 1).map(|(u, _)| *u).collect();
        let found = self.terminations(pair);
        let warn = |text: String, help: String, out: &mut Diags| {
            // Without any the wires of a CAN bus do not even get back to rest.
            let d =
                if found.is_empty() && interface == Interface::Canbus { Diag::error("J031", text) } else { Diag::warning("J031", text) };
            out.push(self.about(d, reach.keys()).help(help));
        };
        if ends.len() > 2 {
            let text = format!("the {name} of {} branches into {} ends", self.names(units), ends.len());
            warn(
                text,
                "every branch sends echoes back: lead the bus from unit to unit, in at one connector and out at the next".into(),
                out,
            );
            return;
        }
        for (unit, ohms) in found.iter().filter(|(_, ohms)| !TERMINATION.contains(ohms)) {
            let text = format!("{} terminates the {name} with {}", self.m.units[*unit].name, format_si(*ohms, Unit::Ohm));
            warn(text, "the cable has 120 ohms, and so has its termination".into(), out);
        }
        let at: Vec<UnitId> = found.iter().map(|(u, _)| *u).collect();
        let open: BTreeSet<UnitId> = ends.iter().copied().filter(|e| !at.contains(e)).collect();
        if !open.is_empty() {
            let text = format!("the {name} ends at {} without a termination", self.names(&open));
            warn(text, "120 ohms between its two wires, at both ends of the line and nowhere else".into(), out);
        }
        let mut twice: BTreeSet<UnitId> = at.iter().copied().filter(|u| !ends.contains(u)).collect();
        twice.extend(at.iter().filter(|u| at.iter().filter(|x| x == u).count() > 1));
        if !twice.is_empty() && ends.len() == 2 {
            let text = format!("{} terminate the {name} besides its ends", self.names(&twice));
            warn(text, "each further one takes level from the bus: leave it out where the line goes on".into(), out);
        }
    }

    /// Resistors to supplies and to ground hold a pair apart while nobody sends. What the receivers take
    /// is left out: 12 kilohms or more each.
    fn rested(&self, interface: Interface, pair: Pair, units: &BTreeSet<UnitId>, out: &mut Diags) {
        if units.len() < 2 {
            return;
        }
        let mut wants: Vec<(f64, UnitId, PartId)> = Vec::new();
        for (unit, part, port) in self.ports(interface) {
            let def = self.m.design(unit).def(part);
            let on = |pin: usize| self.m.design(unit).parts[part].pins[pin].and_then(|n| self.of.get(&(unit, n)).copied());
            let pins: Vec<usize> = def.ports[port].roles.iter().map(|(_, pin)| *pin).collect();
            for need in &def.needs {
                if let Need::Idle { pins: (a, b), volts } = *need
                    && pins.contains(&a)
                    && (on(a), on(b)) == (Some(pair.0), Some(pair.1))
                {
                    wants.push((volts, unit, part));
                }
            }
        }
        let Some(&(volts, unit, part)) = wants.iter().rev().max_by(|a, b| a.0.total_cmp(&b.0)) else { return };
        // Siemens to known voltages, and the amperes that they would drive into a wire at 0 V.
        let held = |wire: usize| {
            let mut sum = (0.0, 0.0);
            for (u, net) in &self.groups[wire] {
                let d = self.m.design(*u);
                for (_, ohms, to) in Facts::new(d).resistors(*net).filter(|(p, ..)| !self.m.units[*u].replaced.contains(p)) {
                    let at = if d.nets[to].kind == NetKind::Ground { Some(0.0) } else { d.nets[to].volts };
                    if let (Some(at), None) = (at, self.of.get(&(*u, to)).filter(|w| **w == pair.0 || **w == pair.1)) {
                        sum = (sum.0 + 1.0 / ohms, sum.1 + at / ohms);
                    }
                }
            }
            sum
        };
        let ((ga, ia), (gb, ib)) = (held(pair.0), held(pair.1));
        let between: f64 = self.terminations(pair).iter().map(|(_, ohms)| 1.0 / ohms).sum();
        // Two nodes: (ga + g) a - g b = ia, (gb + g) b - g a = ib.
        let det = ga * gb + between * (ga + gb);
        let apart = if det > 0.0 { (ia * gb - ib * ga) / det } else { 0.0 };
        if apart < volts * (1.0 - 1e-9) {
            let show = |v| format_si(v, Unit::Volt);
            let text = format!(
                "while nobody sends the {} rests at {}, and {} needs {} to be sure of it",
                interface.name(),
                show(apart),
                self.m.part_name(unit, part),
                show(volts)
            );
            let help = "in one unit, a resistor from the first wire to its supply and one from the second to ground, or a receiver \
                        that is sure of an idle bus";
            out.push(self.about(Diag::warning("J036", text), units.iter()).help(help));
        }
    }
}
