//! Connections that are other ones than drawn: solder joints that have come loose, dirt, solder
//! between two pads, a pin that has died.

use super::suspect::Suspect;
use crate::plan::faults::{add_part, extra_def, unwire, wire};
use crate::redteam::device::Surface;
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Of a joint as it should be, and of what is not joined, ohms.
const SOLDERED: f64 = 1e-3;
const APART: f64 = 1e12;
/// A crack that still touches, one that hardly does, and none that does.
const JOINTS: [f64; 4] = [1.0, 100.0, 1e4, 1e9];
/// Solder, a pin that has died, dirt.
const BRIDGES: [f64; 4] = [0.1, 30.0, 3e3, 1e5];

/// Circuits with one resistor more where something can be wrong, and what that is. Parts and nets that
/// were there keep their numbers. What may touch is all in the first; each joint has a circuit of its
/// own, for so many tiny resistors beside capacitors would make every step a small one.
pub fn strays(d: &Design, surface: &Surface) -> Vec<(Design, Vec<Suspect>)> {
    let mut bridged = (d.clone(), Vec::new());
    for (a, b) in pairs(d, surface) {
        let name = format!("connection between `{}` and `{}`", d.nets[a].name, d.nets[b].name);
        let part = resistor(&mut bridged.0, a, b, APART);
        bridged.1.push(Suspect::stray(name, 0, None, part, APART, &BRIDGES));
    }
    let mut all = vec![bridged];
    for (net, n) in d.nets.iter().enumerate() {
        // What has two ends is as good as out of its place, and that is one of the numbers.
        let legs = |r: &&PinRef| !d.def(r.part).is_virtual() && d.parts[r.part].pins.iter().flatten().count() > 2;
        for &r in n.pins.iter().filter(legs) {
            let mut out = d.clone();
            unwire(&mut out, r);
            let name = format!("~{}", d.pin_path(r));
            out.nets.push(Net { name, kind: NetKind::Signal, volts: None, class: NetClass::default(), pins: Vec::new(), origin: None });
            let own = out.nets.len() - 1;
            wire(&mut out, r, own);
            let part = resistor(&mut out, net, own, SOLDERED);
            let one = Suspect::stray(format!("joint of `{}`", d.pin_path(r)), all.len(), Some(r.part), part, SOLDERED, &JOINTS);
            all.push((out, vec![one]));
        }
    }
    all
}

/// Nets that may touch: each with the ground and with where the supply comes in, and those of
/// neighbours on the same part.
fn pairs(d: &Design, surface: &Surface) -> BTreeSet<(NetId, NetId)> {
    let mut all = BTreeSet::new();
    let mut add = |a: NetId, b: NetId| {
        if a != b {
            all.insert((a.min(b), a.max(b)));
        }
    };
    let there = |net: &NetId| d.nets[*net].pins.iter().any(|r| !d.def(r.part).is_virtual());
    for net in (0..d.nets.len()).filter(there) {
        add(net, d.ground);
        surface.feeds.iter().map(|f| f.net).filter(there).for_each(|f| add(net, f));
    }
    for (_, p) in d.real_parts() {
        for two in p.pins.windows(2) {
            if let [Some(a), Some(b)] = two {
                add(*a, *b);
            }
        }
    }
    all
}

fn resistor(d: &mut Design, a: NetId, b: NetId, ohms: f64) -> PartId {
    let pins = vec![PinDef::new("A", "1", PinKind::Passive), PinDef::new("B", "2", PinKind::Passive)];
    let params = BTreeMap::from([("ohms".to_string(), ohms), ("tc".to_string(), 0.0)]);
    let nodes = vec![Node::Pin(0), Node::Pin(1)];
    let r = Element { name: "r".into(), kind: ElementKind::Resistor, nodes, params, bind: BTreeMap::new() };
    let part = add_part(d, "~stray", extra_def("Stray", pins), vec![r]);
    wire(d, PinRef { part, pin: 0 }, a);
    wire(d, PinRef { part, pin: 1 }, b);
    part
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    #[test]
    fn one_resistor_more_in_each() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/firmware/black-box/test");
        let d = compile(&Project::load(&root).unwrap()).design.unwrap();
        let all = strays(&d, &Surface::of(&d));
        let named = |name: &str| {
            let found = all.iter().enumerate().find_map(|(i, (c, s))| s.iter().find(|s| s.name == name).map(|s| (i, c, s)));
            found.unwrap_or_else(|| panic!("no {name}"))
        };
        // Everything can touch the ground and the supply, and what lies beside it.
        let (circuit, bridged, _) = named("connection between `VIN` and `warm.D`");
        assert_eq!((circuit, bridged.parts.len()), (0, d.parts.len() + all[0].1.len()));
        // Between the pin and its net there is the joint, and nothing else has moved.
        let (circuit, cracked, s) = named("joint of `warm.G`");
        assert_eq!((s.stray, cracked.parts.len(), cracked.nets.len()), (Some(circuit), d.parts.len() + 1, d.nets.len() + 1));
        let gate = d.part_by_path("warm").and_then(|part| Some(PinRef { part, pin: d.def(part).pins.iter().position(|p| p.name == "G")? }));
        let gate = gate.unwrap();
        let was = d.parts[gate.part].pins[gate.pin].unwrap();
        assert_eq!(cracked.parts[gate.part].pins[gate.pin], Some(d.nets.len()));
        assert_eq!(cracked.parts[d.parts.len()].pins, [Some(was), Some(d.nets.len())]);
        assert_eq!(cracked.nets[was].pins.len(), d.nets[was].pins.len());
        // A resistor that hangs on by one end is one with another value.
        assert!(!all.iter().any(|(_, s)| s.iter().any(|s| s.name.starts_with("joint of `rtop"))));
    }
}
