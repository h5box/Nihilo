//! Cables between harness and device. Switches go into them, so that one image can be
//! unplugged, wired wrong and wired right again while it runs.

use super::attack::Move;
use super::device::Feed;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// Metal on metal.
const CLOSED_OHMS: f64 = 0.01;
const OPEN_OHMS: f64 = 1e9;
/// Of the two wires of a cable of one to two metres.
const CABLE_HENRIES: f64 = 1e-6;

/// The switch in one wire: from the end of the harness to the contact of the device.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    part: PartId,
    element: String,
}

impl Wire {
    pub fn close(&self, closed: bool) -> Move {
        self.param("closed", f64::from(closed))
    }

    /// Whether this is the part that all the switches are in.
    pub fn is_in(&self, part: PartId) -> bool {
        self.part == part
    }

    /// So much more than the resistance of a good contact.
    pub fn ohms(&self, ohms: f64) -> Move {
        self.param("ron", CLOSED_OHMS + ohms)
    }

    fn param(&self, param: &str, value: f64) -> Move {
        Move::Param { part: self.part, element: self.element.clone(), param: param.into(), value }
    }
}

/// What is taken off a net together, be it nothing.
struct Lead {
    name: String,
    net: NetId,
    /// Pins of the harness.
    pins: Vec<PinRef>,
}

/// Puts a switch between each lead and the net that it is on. Parts, nets and definitions
/// that were there keep their numbers. Besides, `more` are pairs of leads whose ends can be
/// connected crosswise. With `henries` each closed switch bridges a coil.
fn cut(d: &Design, path: &str, leads: &[Lead], more: &[(usize, usize)], henries: Option<f64>) -> Design {
    let mut design = d.clone();
    if leads.is_empty() {
        return design;
    }
    let (part, def) = (d.parts.len(), d.defs.len());
    let end = |i: usize| PinRef { part, pin: i };
    let mut pins = Vec::new();
    for (i, lead) in leads.iter().enumerate() {
        let cable = design.nets.len();
        for r in &lead.pins {
            design.parts[r.part].pins[r.pin] = Some(cable);
        }
        let old = &mut design.nets[lead.net];
        old.pins.retain(|r| !lead.pins.contains(r));
        old.pins.push(end(2 * i + 1));
        let (name, kind, volts) = (format!("{path}.{}", old.name), old.kind, old.volts);
        design.nets.push(Net {
            name,
            kind,
            volts,
            class: NetClass::default(),
            pins: lead.pins.iter().copied().chain([end(2 * i)]).collect(),
            origin: None,
        });
        pins.extend([Some(cable), Some(lead.net)]);
        // Where it was plugged in, the cable is now.
        for (harness, _) in design.plugs.iter_mut().filter(|(h, _)| lead.pins.contains(h)) {
            *harness = end(2 * i + 1);
        }
    }
    design.plugs.sort();
    design.plugs.dedup();
    let straight = (0..leads.len()).map(|i| (i, i));
    let crossed = more.iter().flat_map(|(a, b)| [(*a, *b), (*b, *a)]);
    let switches = straight.chain(crossed).map(|(a, b)| switch(between(&leads[a].name, &leads[b].name), 2 * a, 2 * b + 1, a == b));
    let coils = henries.into_iter().flat_map(|h| (0..leads.len()).map(move |i| coil(format!("l{i}"), 2 * i, 2 * i + 1, h)));
    let elements = switches.chain(coils).collect();
    design.defs.push(extra_def("Cable", ends(leads.len())));
    design.parts.push(Part {
        path: path.into(),
        refdes: path.into(),
        def,
        pins,
        elements,
        params: BTreeMap::new(),
        options: BTreeMap::new(),
        hints: Vec::new(),
        origin: None,
        inferred: None,
        value: None,
        source: Sourcing::default(),
        footprint: 0,
    });
    design
}

/// Name of the switch from the harness end of one lead to the device end of another.
fn between(from: &str, to: &str) -> String {
    if from == to { from.into() } else { format!("{from}_{to}") }
}

fn switch(name: String, a: usize, b: usize, closed: bool) -> Element {
    let params = [("ron", CLOSED_OHMS), ("roff", OPEN_OHMS), ("closed", f64::from(closed)), ("limit", 0.0), ("arc", 0.0)];
    Element {
        name,
        kind: ElementKind::Switch,
        nodes: vec![Node::Pin(a), Node::Pin(b)],
        params: params.map(|(k, v)| (k.to_string(), v)).into(),
        bind: BTreeMap::new(),
    }
}

fn coil(name: String, a: usize, b: usize, henries: f64) -> Element {
    Element {
        name,
        kind: ElementKind::Inductor,
        nodes: vec![Node::Pin(a), Node::Pin(b)],
        params: [("henries", henries), ("dcr", 0.0)].map(|(k, v)| (k.to_string(), v)).into(),
        bind: BTreeMap::new(),
    }
}

/// Two for each lead: the harness end and the device end.
fn ends(leads: usize) -> Vec<PinDef> {
    let pin = |name: String| PinDef {
        name,
        pads: Vec::new(),
        kind: PinKind::Passive,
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
        leakage_amps: None,
        clamp_max_amps: None,
        draws_amps: None,
        farads: None,
        resolution: None,
        rests_high: None,
        off_while: None,
        required: false,
        optional: false,
        inside: false,
        thermistor: None,
    };
    (0..leads).flat_map(|n| [pin(format!("H{n}")), pin(format!("D{n}"))]).collect()
}

/// Paths no part of a source file can have.
const PLUGS: &str = "(plug)";
const CROSSING: &str = "(crossing)";
const COILS: &str = "(coil)";
const POLES: &str = "(poles)";

/// The switch that `with_plugs` puts behind a pin of the harness.
pub fn plug(d: &Design, pin: PinRef) -> Wire {
    Wire { part: d.parts.len(), element: wire(pin) }
}

fn wire(pin: PinRef) -> String {
    format!("w{}_{}", pin.part, pin.pin)
}

/// The design with a switch behind every one of these pins of the harness, and only there:
/// a load that takes its current from the same net is plugged in elsewhere. If it went with
/// the supply, it would be a way around the switch.
pub fn with_plugs(d: &Design, pins: impl IntoIterator<Item = PinRef>) -> Design {
    let mut pins: Vec<PinRef> = pins.into_iter().collect();
    pins.sort_unstable();
    pins.dedup();
    cut(d, PLUGS, &one_by_one(d, pins), &[], None)
}

fn one_by_one(d: &Design, pins: impl IntoIterator<Item = PinRef>) -> Vec<Lead> {
    let lead = |r: PinRef| Some(Lead { name: wire(r), net: d.parts[r.part].pins[r.pin]?, pins: vec![r] });
    pins.into_iter().filter_map(lead).collect()
}

/// The design with what the attacks need that rewire the harness: switches that exchange
/// wires, the inductance of the supply cables, and switches that turn round a supply whose other pole is not on the ground.
/// No other attack pays for them.
pub fn rewired(d: &Design, feeds: &[Feed]) -> Design {
    let crossed = with_crossing(d);
    let coils = cut(&crossed, COILS, &one_by_one(&crossed, feeds.iter().map(|f| f.pin)), &[], Some(CABLE_HENRIES));
    let poles: Vec<PinRef> = feeds.iter().filter_map(|f| Some([f.pin, f.back?])).flatten().collect();
    let pairs: Vec<(usize, usize)> = (0..poles.len() / 2).map(|i| (2 * i, 2 * i + 1)).collect();
    cut(&coils, POLES, &one_by_one(&coils, poles), &pairs, None)
}

/// Turns a supply round in the design `rewired(d, ..)`, or back again: both its wires change places, whatever is in it.
pub fn turn(d: &Design, pin: PinRef, back: PinRef, round: bool) -> Vec<Move> {
    let part = d.parts.len() + usize::from(!pairs(d).is_empty()) + 1;
    let (a, b) = (wire(pin), wire(back));
    let set = |from: &str, to: &str, closed| Wire { part, element: between(from, to) }.close(closed);
    let straight = |closed| [set(&a, &a, closed), set(&b, &b, closed)];
    let crossed = |closed| [set(&a, &b, closed), set(&b, &a, closed)];
    // Open first, or the two would be a short.
    if round { [straight(false), crossed(true)].concat() } else { [crossed(false), straight(true)].concat() }
}

/// Gives the cable behind this pin its inductance in the design `rewired(d, ..)`, or takes it
/// away. That takes a cable without current.
pub fn inductance(d: &Design, pin: PinRef, there: bool) -> Move {
    let crossing = usize::from(!pairs(d).is_empty());
    Wire { part: d.parts.len() + crossing, element: wire(pin) }.close(!there)
}

/// The pins of the harness that are plugged into a connector and are on this net. Of one that
/// is only said to be on the net, it is assumed that it is at the first contact of that.
fn plugged_into(d: &Design, connector: PartId, net: NetId) -> Vec<PinRef> {
    let first = d.pins_on(net).map(|(r, _)| r.part).find(|p| d.def(*p).class == PartClass::Connector);
    let here = |r: &PinRef| {
        let mut said = d.plugged(*r).peekable();
        if said.peek().is_none() { first == Some(connector) } else { said.any(|real| real.part == connector) }
    };
    d.pins_on(net).map(|(r, _)| r).filter(|r| !d.def(r.part).on_board()).filter(here).collect()
}

/// Whether a net is not one of the device but the other end of a cable.
pub fn is_outside(n: &Net) -> bool {
    [PLUGS, CROSSING, COILS, POLES].iter().any(|path| n.name.starts_with(path))
}

/// Two contacts of one connector that may be mixed up.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    connector: PartId,
    pub names: (String, String),
    pub nets: (NetId, NetId),
}

/// Neighbours on connectors that do not say by their shape what goes where. A wire
/// exchanged with ground is a short to ground, and has an attack of its own.
pub fn pairs(d: &Design) -> Vec<Pair> {
    let mut out: Vec<Pair> = Vec::new();
    for (part, p) in d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Connector) {
        if d.def(part).ports.iter().any(|x| x.interface == Interface::Usb) {
            continue;
        }
        let mixes = |pin: usize, net: NetId| net != d.ground && !d.def(part).pins[pin].inside;
        let wired = |(pin, net): (usize, &Option<NetId>)| Some((d.pin_path(PinRef { part, pin }), net.filter(|n| mixes(pin, *n))?));
        let contacts: Vec<(String, NetId)> = p.pins.iter().enumerate().filter_map(wired).collect();
        for w in contacts.windows(2) {
            let ((a, na), (b, nb)) = (&w[0], &w[1]);
            let used = |net: NetId| !plugged_into(d, part, net).is_empty();
            if na != nb && (used(*na) || used(*nb)) && !out.iter().any(|x| (x.connector, x.nets) == (part, (*na, *nb))) {
                out.push(Pair { connector: part, names: (a.clone(), b.clone()), nets: (*na, *nb) });
            }
        }
    }
    out
}

/// All wires that are plugged into a connector and lead to one net change places together.
fn bundle(connector: PartId, net: NetId) -> String {
    format!("b{connector}_{net}")
}

/// The design with switches that can exchange the wires of every pair.
fn with_crossing(d: &Design) -> Design {
    let pairs = pairs(d);
    let mut bundles: Vec<(PartId, NetId)> = pairs.iter().flat_map(|p| [(p.connector, p.nets.0), (p.connector, p.nets.1)]).collect();
    bundles.sort_unstable();
    bundles.dedup();
    let lead = |&(connector, net): &(PartId, NetId)| Lead { name: bundle(connector, net), net, pins: plugged_into(d, connector, net) };
    let leads: Vec<Lead> = bundles.iter().map(lead).collect();
    let place = |p: &Pair, net| bundles.iter().position(|b| *b == (p.connector, net));
    let crossed: Vec<(usize, usize)> = pairs.iter().filter_map(|p| Some((place(p, p.nets.0)?, place(p, p.nets.1)?))).collect();
    cut(d, CROSSING, &leads, &crossed, None)
}

/// What makes the wires of a pair change places in the design `rewired(d, ..)`, or
/// go back.
pub fn exchange(d: &Design, p: &Pair, crossed: bool) -> Vec<Move> {
    let (a, b) = p.nets;
    let name = |net| bundle(p.connector, net);
    let set = |from, to, closed| Wire { part: d.parts.len(), element: between(&name(from), &name(to)) }.close(closed);
    // Open first: for a moment nothing is connected, as with real wires.
    let (open, close) = if crossed { ([(a, a), (b, b)], [(a, b), (b, a)]) } else { ([(a, b), (b, a)], [(a, a), (b, b)]) };
    open.into_iter().map(|(f, t)| set(f, t, false)).chain(close.into_iter().map(|(f, t)| set(f, t, true))).collect()
}

#[cfg(test)]
mod tests {
    use super::super::device::feeds;
    use super::super::sample::healthy;
    use super::*;

    /// Every pin is on the net that lists it, and the other way round.
    fn assert_consistent(d: &Design) {
        for (id, n) in d.nets.iter().enumerate() {
            assert!(n.pins.iter().all(|r| d.parts[r.part].pins[r.pin] == Some(id)), "{}", n.name);
        }
        let wired: usize = d.parts.iter().map(|p| p.pins.iter().flatten().count()).sum();
        assert_eq!(wired, d.nets.iter().map(|n| n.pins.len()).sum::<usize>());
    }

    #[test]
    fn a_plug_separates_the_harness_from_the_device() {
        let d = healthy(&[]);
        let vbus = d.net_by_name("VBUS").unwrap();
        let host = d.part_by_path("host").unwrap();
        let pin = PinRef { part: host, pin: d.def(host).pin("VBUS").unwrap() };
        let cut = with_plugs(&d, [pin, pin]);
        assert_consistent(&cut);
        assert_eq!((cut.parts.len(), cut.nets.len()), (d.parts.len() + 1, d.nets.len() + 1));
        assert_eq!(cut.parts[d.parts.len()].elements[0].name, plug(&d, pin).element);
        assert!(is_outside(&cut.nets[d.nets.len()]) && !is_outside(&cut.nets[vbus]));
        assert!(!cut.pins_on(vbus).any(|(r, _)| r.part == host));
        assert!(cut.pins_on(d.nets.len()).any(|(r, _)| r.part == host));
        assert_eq!(cut.nets[d.nets.len()].kind, NetKind::Power);
    }

    /// Two connectors on one net: what is done to the one leaves alone what is in the other.
    #[test]
    fn a_wire_belongs_to_a_contact() {
        let d = healthy(&[
            ("use world/terminal\n", "use world/terminal\nuse world/bench-load\n"),
            ("    link: Header4\n", "    out: Header4\n    out.P1 -- VBUS\n    out.P2 -- SWITCHED\n    link: Header4\n"),
            ("    net GND ground\n", "    net GND ground\n    net SWITCHED\n    SWITCHED -- dfly: Diode4148 -- VBUS\n"),
            ("        term.GND -- GND\n", "        term.GND -- GND\n        out.P1 -- load: BenchLoad -- out.P2\n"),
        ]);
        let vbus = d.net_by_name("VBUS").unwrap();
        let pin = |path: &str, name: &str| {
            let part = d.part_by_path(path).unwrap();
            PinRef { part, pin: d.def(part).pin(name).unwrap() }
        };
        let on = |d: &Design, r: PinRef| d.parts[r.part].pins[r.pin];
        let (host, load) = (pin("host", "VBUS"), pin("load", "P"));
        let pulled = with_plugs(&d, [host]);
        assert_consistent(&pulled);
        assert_eq!((on(&pulled, host), on(&pulled, load)), (Some(d.nets.len()), Some(vbus)));
        let crossed = with_crossing(&pulled);
        assert_consistent(&crossed);
        assert!(pairs(&pulled).iter().any(|p| p.names == ("out.P1".into(), "out.P2".into())));
        assert_eq!(on(&crossed, host), Some(d.nets.len()));
        assert!(on(&crossed, load) > Some(d.nets.len()));
        // The coil is where the attack looks for it.
        let feed = feeds(&d).0.into_iter().find(|f| f.pin == host).unwrap();
        assert_eq!(feed.back, None, "its other pole is the ground");
        let all = rewired(&pulled, &[Feed { back: Some(pin("term", "TX")), ..feed }]);
        assert_consistent(&all);
        for m in turn(&pulled, host, pin("term", "TX"), true) {
            let Move::Param { part, element, .. } = m else { panic!() };
            assert!(all.parts[part].path == POLES && all.parts[part].elements.iter().any(|e| e.name == element), "{element}");
        }
        let Move::Param { part, element, .. } = inductance(&pulled, host, true) else { panic!() };
        assert!(all.parts[part].path == COILS && all.parts[part].elements.iter().any(|e| e.name == element));
        // The switch of the supply stays on the device, since nothing at the socket is exchanged.
        assert_eq!(on(&crossed, PinRef { part: d.parts.len(), pin: 1 }), Some(vbus));
    }

    #[test]
    fn neighbouring_wires_change_places() {
        let last = |net: &str| healthy(&[("    link.P1 -- GND\n", &format!("    link.P1 -- GND\n    link.P4 -- {net}\n"))]);
        let names = |d: &Design| pairs(d).into_iter().map(|p| p.names).collect::<Vec<_>>();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(names(&last("GND")), [pair("link.P2", "link.P3")], "there is ground at P1 and P4");
        let d = last("V3V3");
        assert_eq!(names(&d), [pair("link.P2", "link.P3"), pair("link.P3", "link.P4")]);
        let crossed = with_crossing(&d);
        assert_consistent(&crossed);
        let part = &crossed.parts[d.parts.len()];
        assert_eq!(part.elements.len(), 3 + 4);
        let closed = part.elements.iter().filter(|e| e.params["closed"] == 1.0).count();
        assert_eq!(closed, 3);
        // Every switch an attack throws exists.
        for m in exchange(&d, &pairs(&d)[0], true) {
            let Move::Param { element, .. } = m else { panic!("{m:?}") };
            assert!(part.elements.iter().any(|e| e.name == element), "{element}");
        }
    }
}
