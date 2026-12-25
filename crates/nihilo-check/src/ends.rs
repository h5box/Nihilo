//! The ends of a CAN bus that lies in one device, its harness included. Between the units of a machine `bus.rs` counts.

use crate::facts::Facts;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// Two times 120 ohm in parallel are 60, and a third makes 40. ISO 11898-2 wants a driver to bear 45.
const LEAST_OHMS: f64 = 45.0;
/// More between the wires is a measurement or a bias.
const MOST_OHMS: f64 = 1e3;
/// Fuses and what filters a line in series with it.
const SERIES_OHMS: f64 = 10.0;

pub fn check(f: &Facts, out: &mut Diags) {
    let mut seen: BTreeSet<NetId> = BTreeSet::new();
    for id in 0..f.d.parts.len() {
        for (h, l) in pairs(f, id) {
            if seen.contains(&h) {
                continue;
            }
            let (high, low) = (line(f, h), line(f, l));
            seen.extend(&high);
            bus(f, &high, &low, out);
        }
    }
}

/// The two wires of each port for a CAN bus that a part has.
fn pairs(f: &Facts, id: PartId) -> Vec<(NetId, NetId)> {
    let on = |port: &PortDef, role: &str| {
        let (_, pin) = port.roles.iter().find(|(name, _)| name == role)?;
        f.d.parts[id].pins[*pin]
    };
    let ports = f.d.def(id).ports.iter().filter(|p| p.interface == Interface::Canbus);
    ports.filter_map(|p| Some((on(p, "h")?, on(p, "l")?))).collect()
}

/// All nets that one wire of the bus is, behind chokes and small resistors too.
fn line(f: &Facts, start: NetId) -> BTreeSet<NetId> {
    let (mut all, mut open) = (BTreeSet::from([start]), vec![start]);
    while let Some(net) = open.pop() {
        for w in f.ways(net) {
            let goes_on = match w.element.kind {
                ElementKind::Inductor => true,
                ElementKind::Resistor => w.element.params["ohms"] <= SERIES_OHMS,
                _ => false,
            };
            if goes_on && f.d.nets[w.to].kind == NetKind::Signal && all.insert(w.to) {
                open.push(w.to);
            }
        }
    }
    all
}

fn bus(f: &Facts, high: &BTreeSet<NetId>, low: &BTreeSet<NetId>, out: &mut Diags) {
    // Two resistors in a row are one end, and a switch in it may be open.
    let mut ends: Vec<(Vec<PartId>, f64, bool)> = Vec::new();
    let mut open: Vec<(NetId, Vec<PartId>, f64, bool)> = high.iter().map(|n| (*n, Vec::new(), 0.0, false)).collect();
    while let Some((net, by, ohms, switched)) = open.pop() {
        for w in f.ways(net) {
            let (more, switch) = match w.element.kind {
                ElementKind::Resistor => (w.element.params["ohms"], false),
                ElementKind::Switch => (0.0, true),
                _ => continue,
            };
            let (sum, maybe) = (ohms + more, switched || switch);
            if by.contains(&w.part) || high.contains(&w.to) || sum > MOST_OHMS {
                continue;
            }
            let way = [&by[..], &[w.part]].concat();
            if low.contains(&w.to) {
                ends.push((way, sum, maybe));
            } else if f.d.nets[w.to].kind == NetKind::Signal && by.len() < 3 {
                open.push((w.to, way, sum, maybe));
            }
        }
    }
    ends.sort_by(|a, b| a.0.cmp(&b.0));
    let name = |id: PartId| f.path(id);
    let nodes: Vec<PartId> = (0..f.d.parts.len()).filter(|id| pairs(f, *id).iter().any(|(h, _)| high.contains(h))).collect();
    let (Some(first), true) = (nodes.iter().find(|n| f.d.def(**n).on_board()).copied(), nodes.len() > 1) else { return };
    let sure: Vec<&(Vec<PartId>, f64, bool)> = ends.iter().filter(|e| !e.2).collect();
    let siemens: f64 = sure.iter().map(|e| 1.0 / e.1.max(1e-3)).sum();
    if siemens * LEAST_OHMS > 1.0 {
        let who: Vec<String> = sure.iter().map(|e| e.0.iter().map(|p| name(*p)).collect::<Vec<_>>().join(" with ")).collect();
        let text = format!(
            "{} make {} between the wires of the CAN bus of {}, and its drivers are made for {} and more",
            who.join(", "),
            format_si(1.0 / siemens, Unit::Ohm),
            name(first),
            format_si(LEAST_OHMS, Unit::Ohm)
        );
        out.push(f.about(Diag::warning("C071", text).help("120 ohm at each of its two ends and nowhere else"), first));
    }
    if !ends.is_empty() {
        return;
    }
    let names: Vec<&str> = nodes.iter().map(|n| name(*n)).collect();
    let leaves =
        f.d.real_parts().any(|(id, p)| f.d.def(id).class == PartClass::Connector && p.pins.iter().flatten().any(|n| high.contains(n)));
    let text = format!("nothing ends the CAN bus between {}: no 120 ohm from one wire to the other", names.join(", "));
    let d = if leaves {
        Diag::note("C071", text)
            .help("right for a device in the middle of the line; the two at its ends need 120 ohm, or nobody hears anything for sure")
    } else {
        Diag::warning("C071", text).help("120 ohm at each of its two ends: without them the wires hardly get back to rest after a bit")
    };
    out.push(f.about(d, first));
}
