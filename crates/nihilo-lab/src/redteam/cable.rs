//! Cables between harness and device. Switches go into them, so that one image can be
//! unplugged, wired wrong and wired right again while it runs.

use super::attack::Move;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// Metal on metal.
const CLOSED_OHMS: f64 = 0.01;
const OPEN_OHMS: f64 = 1e9;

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

    /// So much more than the resistance of a good contact.
    pub fn ohms(&self, ohms: f64) -> Move {
        self.param("ron", CLOSED_OHMS + ohms)
    }

    fn param(&self, param: &str, value: f64) -> Move {
        Move::Param { part: self.part, element: self.element.clone(), param: param.into(), value }
    }
}

/// Cuts each net between the parts of the harness and the device, and puts a wire
/// between the ends. Parts, nets and definitions that were there keep their numbers.
/// Besides, `more` are pairs of nets whose ends can be connected crosswise.
fn cut(d: &Design, path: &str, nets: &[NetId], more: &[(NetId, NetId)]) -> Design {
    let mut design = d.clone();
    let Some(model) = d.parts.iter().find(|p| d.defs[p.def].is_virtual()).filter(|_| !nets.is_empty()) else { return design };
    let (part, def) = (d.parts.len(), d.defs.len());
    let end = |i: usize| PinRef { part, pin: i };
    let mut pins = Vec::new();
    for (i, net) in nets.iter().enumerate() {
        let (outside, inside): (Vec<PinRef>, Vec<PinRef>) = design.nets[*net].pins.iter().partition(|r| design.def(r.part).is_virtual());
        let cable = design.nets.len();
        for r in &outside {
            design.parts[r.part].pins[r.pin] = Some(cable);
        }
        let old = &mut design.nets[*net];
        old.pins = inside.into_iter().chain([end(2 * i + 1)]).collect();
        let (name, kind, volts) = (format!("{path}.{}", old.name), old.kind, old.volts);
        design.nets.push(Net { name, kind, volts, pins: outside.into_iter().chain([end(2 * i)]).collect(), origin: None });
        pins.extend([Some(cable), Some(*net)]);
    }
    let place = |net: NetId| nets.iter().position(|n| *n == net);
    let straight = nets.iter().map(|n| (*n, *n));
    let crossed = more.iter().flat_map(|(a, b)| [(*a, *b), (*b, *a)]);
    let elements =
        straight.chain(crossed).filter_map(|(a, b)| Some(switch(name(a, b), 2 * place(a)?, 2 * place(b)? + 1, a == b))).collect();
    let mut cable = PartDef { name: "Cable".into(), pins: ends(nets), behavior: None, through: None, ..d.defs[model.def].clone() };
    cable.ports.clear();
    cable.stimuli.clear();
    cable.needs.clear();
    design.defs.push(cable);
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
        ..model.clone()
    });
    design
}

fn name(from: NetId, to: NetId) -> String {
    format!("s{from}_{to}")
}

fn switch(name: String, a: usize, b: usize, closed: bool) -> Element {
    let params = [("ron", CLOSED_OHMS), ("roff", OPEN_OHMS), ("closed", f64::from(closed))];
    Element {
        name,
        kind: ElementKind::Switch,
        nodes: vec![Node::Pin(a), Node::Pin(b)],
        params: params.map(|(k, v)| (k.to_string(), v)).into(),
        bind: BTreeMap::new(),
    }
}

/// Two for each wire: the harness end and the device end.
fn ends(nets: &[NetId]) -> Vec<PinDef> {
    let pin = |name: String| PinDef {
        name,
        pads: Vec::new(),
        kind: PinKind::Passive,
        supply: None,
        operating: None,
        absolute: None,
        absolute_over_supply: None,
        vih: None,
        vil: None,
        drive_ohms: None,
        pull_ohms: None,
        max_amps: None,
        leakage_amps: None,
        clamp_max_amps: None,
        farads: None,
        required: false,
    };
    nets.iter().flat_map(|n| [pin(format!("H{n}")), pin(format!("D{n}"))]).collect()
}

/// Paths no part of a source file can have.
const PLUGS: &str = "(plug)";
const CROSSING: &str = "(crossing)";

/// The switch that `with_plugs` puts between a supply net and the harness.
pub fn plug(d: &Design, net: NetId) -> Wire {
    Wire { part: d.parts.len(), element: name(net, net) }
}

/// The design with a switch in the wire of every one of these nets.
pub fn with_plugs(d: &Design, nets: impl IntoIterator<Item = NetId>) -> Design {
    let mut nets: Vec<NetId> = nets.into_iter().collect();
    nets.sort_unstable();
    nets.dedup();
    cut(d, PLUGS, &nets, &[])
}

/// Whether a net is not one of the device but the other end of a cable.
pub fn is_outside(n: &Net) -> bool {
    n.name.starts_with(PLUGS) || n.name.starts_with(CROSSING)
}

/// Two contacts of one connector that may be mixed up.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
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
        let wired = |(pin, net): (usize, &Option<NetId>)| Some((d.pin_path(PinRef { part, pin }), net.filter(|n| *n != d.ground)?));
        let contacts: Vec<(String, NetId)> = p.pins.iter().enumerate().filter_map(wired).collect();
        for w in contacts.windows(2) {
            let ((a, na), (b, nb)) = (&w[0], &w[1]);
            let used = |net: NetId| d.pins_on(net).any(|(r, _)| d.def(r.part).is_virtual());
            if na != nb && (used(*na) || used(*nb)) && !out.iter().any(|x| x.nets == (*na, *nb)) {
                out.push(Pair { names: (a.clone(), b.clone()), nets: (*na, *nb) });
            }
        }
    }
    out
}

/// The design with switches that can exchange the wires of every pair.
pub fn with_crossing(d: &Design) -> Design {
    let crossed: Vec<(NetId, NetId)> = pairs(d).into_iter().map(|p| p.nets).collect();
    let mut nets: Vec<NetId> = crossed.iter().flat_map(|(a, b)| [*a, *b]).collect();
    nets.sort_unstable();
    nets.dedup();
    cut(d, CROSSING, &nets, &crossed)
}

/// What makes the wires of a pair change places in the design `with_crossing(d)`, or
/// go back.
pub fn exchange(d: &Design, p: &Pair, crossed: bool) -> Vec<Move> {
    let (a, b) = p.nets;
    let set = |from, to, closed| Wire { part: d.parts.len(), element: name(from, to) }.close(closed);
    // Open first: for a moment nothing is connected, as with real wires.
    let (open, close) = if crossed { ([(a, a), (b, b)], [(a, b), (b, a)]) } else { ([(a, b), (b, a)], [(a, a), (b, b)]) };
    open.into_iter().map(|(f, t)| set(f, t, false)).chain(close.into_iter().map(|(f, t)| set(f, t, true))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    fn sample() -> Design {
        changed("", "")
    }

    /// The sample with something else in its source.
    fn changed(from: &str, to: &str) -> Design {
        let mut p = Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap();
        let hardware = p.manifest.device.hardware.clone();
        let source = std::fs::read_to_string(p.root.join(&hardware)).unwrap();
        assert!(source.contains(from));
        p.overlay.insert(hardware, source.replacen(from, to, 1));
        compile(&p).design.unwrap()
    }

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
        let d = sample();
        let vbus = d.net_by_name("VBUS").unwrap();
        let cut = with_plugs(&d, [vbus, vbus]);
        assert_consistent(&cut);
        assert_eq!((cut.parts.len(), cut.nets.len()), (d.parts.len() + 1, d.nets.len() + 1));
        assert_eq!(cut.parts[d.parts.len()].elements[0].name, plug(&d, vbus).element);
        assert!(is_outside(&cut.nets[d.nets.len()]) && !is_outside(&cut.nets[vbus]));
        let host = d.part_by_path("host").unwrap();
        assert!(!cut.pins_on(vbus).any(|(r, _)| r.part == host));
        assert!(cut.pins_on(d.nets.len()).any(|(r, _)| r.part == host));
        assert_eq!(cut.nets[d.nets.len()].kind, NetKind::Power);
    }

    #[test]
    fn neighbouring_wires_change_places() {
        let names = |d: &Design| pairs(d).into_iter().map(|p| p.names).collect::<Vec<_>>();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(names(&sample()), [pair("link.P2", "link.P3")], "there is ground at P1 and P4");
        let d = changed("link.P4 -- GND", "link.P4 -- V3V3");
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
