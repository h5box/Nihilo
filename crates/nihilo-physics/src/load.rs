//! What the runs of the simulator mean for heat and copper: the worst average
//! over any scenario, which is what warms up and what lasts.

use nihilo_ir::*;
use std::collections::BTreeMap;

/// Heat of every part, by id, in the scenario that heats it most.
pub fn watts(d: &Design, runs: &[SimReport]) -> Vec<f64> {
    worst(d, runs, |s| s.avg_watts)
}

fn worst(d: &Design, runs: &[SimReport], of: impl Fn(&PartStress) -> f64) -> Vec<f64> {
    let mut out = vec![0.0f64; d.parts.len()];
    for n in runs.iter().flat_map(|r| &r.nodes) {
        for (o, s) in out.iter_mut().zip(&n.parts) {
            *o = o.max(of(s));
        }
    }
    out
}

/// Current that each pin takes out of its supply or ground net, negative where it
/// feeds the net. The currents of a net add up to zero: what the parts take comes
/// from the regulator that makes it or from the socket it enters the board by, and
/// goes back there. Nets that nothing on the board feeds are left out.
pub fn supply_amps(d: &Design, runs: &[SimReport]) -> Vec<(PinRef, f64)> {
    let amps = worst(d, runs, |s| s.avg_amps);
    let rail = |pin: PinRef| d.parts[pin.part].pins[pin.pin].filter(|&n| d.nets[n].kind != NetKind::Signal);
    let mut nets: BTreeMap<NetId, BTreeMap<PinRef, f64>> = BTreeMap::new();
    let mut add = |pin: PinRef, amps: f64| {
        if let Some(net) = rail(pin).filter(|_| amps != 0.0) {
            *nets.entry(net).or_default().entry(pin).or_default() += amps;
        }
    };

    // Which way current runs between two supplies: from the higher one, and out
    // of a regulator. Regulators come last, when all that they feed is known.
    let mut makers: Vec<(PinRef, PinRef, f64)> = Vec::new();
    for (part, p) in d.real_parts() {
        let def = d.def(part);
        let pin = |pin: usize| PinRef { part, pin };
        if let Some(supply) = def.behavior.as_ref().and_then(|b| b.supply) {
            add(pin(supply), amps[part]);
            let grounds: Vec<usize> = (0..def.pins.len()).filter(|&i| def.pins[i].kind == PinKind::Ground && p.pins[i].is_some()).collect();
            for &g in &grounds {
                add(pin(g), -amps[part] / grounds.len() as f64);
            }
            continue;
        }
        let Some(e) = p.elements.first().filter(|e| e.kind != ElementKind::Capacitor) else { continue };
        let ends: Vec<usize> = e.nodes.iter().filter_map(|n| if let Node::Pin(i) = n { Some(*i) } else { None }).collect();
        // A transistor carries its current from drain to source.
        let ends = match (e.kind, &ends[..]) {
            (ElementKind::Nmos | ElementKind::Pmos, [d, _, s]) => [*d, *s],
            (_, [a, b, ..]) => [*a, *b],
            _ => continue,
        };
        let [a, b] = ends.map(|i| (pin(i), rail(pin(i))));
        let volts = |n: Option<NetId>| n.map(|n| if d.nets[n].kind == NetKind::Ground { 0.0 } else { d.nets[n].volts.unwrap_or(0.0) });
        match (a.1, b.1) {
            (Some(_), Some(_)) if e.kind == ElementKind::Ldo || volts(a.1) >= volts(b.1) => makers.push((a.0, b.0, amps[part])),
            (Some(_), Some(_)) => makers.push((b.0, a.0, amps[part])),
            (Some(n), None) => add(a.0, if d.nets[n].kind == NetKind::Ground { -amps[part] } else { amps[part] }),
            (None, Some(n)) => add(b.0, if d.nets[n].kind == NetKind::Ground { -amps[part] } else { amps[part] }),
            (None, None) => {}
        }
    }
    for (from, to, amps) in makers {
        add(from, amps);
        add(to, -amps);
    }

    // A socket through which the outside world feeds a supply also takes back
    // what comes through ground.
    let fed_from_outside = |net: NetId| d.pins_on(net).any(|(r, p)| d.def(r.part).is_virtual() && p.kind == PinKind::PowerOut);
    let socket = |part: PartId| {
        let on_feed = d.parts[part].pins.iter().flatten().any(|&n| d.nets[n].kind == NetKind::Power && fed_from_outside(n));
        d.def(part).class == PartClass::Connector && on_feed
    };
    let mut out = Vec::new();
    for (net, mut pins) in nets {
        let mut doors: Vec<PinRef> = d.pins_on(net).map(|(r, _)| r).filter(|r| socket(r.part)).collect();
        // The contacts of the cable, not the shell around them.
        let contact = |r: &PinRef| d.def(r.part).ports.iter().any(|p| p.roles.iter().any(|(_, pin)| *pin == r.pin));
        if doors.iter().any(contact) {
            doors.retain(contact);
        }
        // What a regulator delivers is measured, what the parts take is added up;
        // the regulator closes the gap.
        let doors = if doors.is_empty() { pins.iter().filter(|(_, a)| **a < 0.0).map(|(p, _)| *p).collect() } else { doors };
        if doors.is_empty() || d.nets[net].kind == NetKind::Ground && !doors.iter().any(|p| socket(p.part)) {
            continue;
        }
        let rest: f64 = pins.iter().filter(|(p, _)| !doors.contains(p)).map(|(_, a)| a).sum();
        for p in &doors {
            pins.insert(*p, -rest / doors.len() as f64);
        }
        out.extend(pins);
    }
    out.sort_by_key(|(p, _)| *p);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    fn sample() -> Design {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
    }

    fn run(d: &Design, amps: &[(&str, f64)]) -> SimReport {
        let mut parts = vec![PartStress::default(); d.parts.len()];
        for (path, a) in amps {
            parts[d.part_by_path(path).unwrap()] = PartStress { avg_amps: *a, avg_watts: a * 2.0, ..PartStress::default() };
        }
        SimReport {
            scenario: "boot".into(),
            fidelity: Fidelity::Exact,
            passed: true,
            seconds: 1.0,
            host_seconds: 0.0,
            checks: Vec::new(),
            nodes: vec![NodeReport { parts, ..NodeReport::default() }],
        }
    }

    #[test]
    fn everything_comes_from_the_socket_and_returns() {
        let d = sample();
        let runs = [
            run(&d, &[("mcu", 5e-3), ("oled", 8e-3), ("usb.ldo", 13e-3), ("rtop", 34e-6), ("rbot", 34e-6)]),
            run(&d, &[("mcu", 3e-3), ("oled", 12e-3), ("usb.ldo", 16e-3)]),
        ];
        let all: BTreeMap<String, f64> = supply_amps(&d, &runs).into_iter().map(|(p, a)| (d.pin_path(p), a)).collect();
        let near = |pin: &str, a: f64| assert!((all[pin] - a).abs() < 1e-9, "{pin} {all:?}");
        near("mcu.VDD", 5e-3);
        near("oled.VCC", 12e-3);
        near("oled.GND", -12e-3);
        near("usb.ldo.VIN", 16e-3);
        // Balanced against what is taken, not against what was measured in it.
        near("usb.ldo.VOUT", -17e-3);
        near("rbot.B", -34e-6);
        near("usb.j.VBUS", -16.034e-3);
        for net in 0..d.nets.len() {
            let sum: f64 = supply_amps(&d, &runs).iter().filter(|(p, _)| d.parts[p.part].pins[p.pin] == Some(net)).map(|x| x.1).sum();
            assert!(sum.abs() < 1e-12, "{} {sum}", d.nets[net].name);
        }
        near("usb.j.GND", 17.034e-3);
        assert!(!all.contains_key("usb.j.SHELL") && !all.contains_key("link.P4"), "{all:?}");
        assert_eq!(watts(&d, &runs)[d.part_by_path("oled").unwrap()], 24e-3);
    }

    #[test]
    fn nothing_runs_nothing_flows() {
        let d = sample();
        assert_eq!(supply_amps(&d, &[]), []);
        assert_eq!(watts(&d, &[]), vec![0.0; d.parts.len()]);
    }
}
