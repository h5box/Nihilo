//! What the runs of the simulator mean for heat and copper: averages over a
//! scenario, which is what warms up and what lasts.

use nihilo_ir::*;
use std::collections::BTreeMap;

/// Two scenarios are alike for a net if no pin differs by more than this share of
/// its whole current.
const ALIKE: f64 = 0.02;

/// Heat of every part, by id, in the scenario that heats it most.
pub fn watts(d: &Design, runs: &[SimReport]) -> Vec<f64> {
    let mut out = vec![0.0f64; d.parts.len()];
    for n in runs.iter().flat_map(|r| &r.nodes) {
        for (o, s) in out.iter_mut().zip(&n.parts) {
            *o = o.max(s.avg_watts);
        }
    }
    out
}

/// The currents of one net, per pin: what it takes out of the net, negative where it
/// feeds it.
pub(crate) type Currents = BTreeMap<PinRef, f64>;

/// The currents of every supply net and of ground, scenario by scenario, the largest
/// first. Scenarios in which every pin takes less than in an earlier one are left out.
pub(crate) fn currents(d: &Design, runs: &[SimReport]) -> BTreeMap<NetId, Vec<Currents>> {
    let through = |c: &Currents| c.values().filter(|a| **a > 0.0).sum::<f64>();
    let mut all: BTreeMap<NetId, Vec<Currents>> = BTreeMap::new();
    for n in runs.iter().flat_map(|r| &r.nodes) {
        for (net, pins) in balanced(d, &n.parts) {
            all.entry(net).or_default().push(pins);
        }
    }
    for of_net in all.values_mut() {
        of_net.sort_by(|a, b| through(b).total_cmp(&through(a)));
        let mut kept: Vec<Currents> = Vec::new();
        for c in std::mem::take(of_net) {
            let covers = |k: &Currents| {
                let slack = ALIKE * through(k);
                c.iter().all(|(pin, a)| a.abs() <= k.get(pin).map_or(0.0, |x| x.abs()) + slack)
            };
            if !kept.iter().any(covers) {
                kept.push(c);
            }
        }
        *of_net = kept;
    }
    all
}

/// The currents of a net add up to zero: what the parts take comes from the
/// regulator that makes it or from the socket it enters the board by, and goes back
/// there. Nets that nothing on the board feeds are left out.
fn balanced(d: &Design, parts: &[PartStress]) -> BTreeMap<NetId, Currents> {
    let amps = |part: PartId| parts.get(part).map_or(0.0, |s| s.avg_amps);
    let rail = |pin: PinRef| d.parts[pin.part].pins[pin.pin].filter(|&n| d.nets[n].kind != NetKind::Signal);
    let mut nets: BTreeMap<NetId, Currents> = BTreeMap::new();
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
            add(pin(supply), amps(part));
            let grounds: Vec<usize> = (0..def.pins.len()).filter(|&i| def.pins[i].kind == PinKind::Ground && p.pins[i].is_some()).collect();
            for &g in &grounds {
                add(pin(g), -amps(part) / grounds.len() as f64);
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
            (Some(_), Some(_)) if e.kind == ElementKind::Ldo || volts(a.1) >= volts(b.1) => makers.push((a.0, b.0, amps(part))),
            (Some(_), Some(_)) => makers.push((b.0, a.0, amps(part))),
            (Some(n), None) => add(a.0, if d.nets[n].kind == NetKind::Ground { -amps(part) } else { amps(part) }),
            (None, Some(n)) => add(b.0, if d.nets[n].kind == NetKind::Ground { -amps(part) } else { amps(part) }),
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
    let mut out = BTreeMap::new();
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
        out.insert(net, pins);
    }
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

    fn one(d: &Design, amps: &[(&str, f64)]) -> SimReport {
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
        let nets =
            balanced(&d, &one(&d, &[("mcu", 5e-3), ("oled", 8e-3), ("usb.ldo", 14e-3), ("rtop", 34e-6), ("rbot", 34e-6)]).nodes[0].parts);
        for (net, pins) in &nets {
            let sum: f64 = pins.values().sum();
            assert!(sum.abs() < 1e-12, "{} {sum}", d.nets[*net].name);
        }
        let all: BTreeMap<String, f64> = nets.into_values().flatten().map(|(p, a)| (d.pin_path(p), a)).collect();
        let near = |pin: &str, a: f64| assert!((all[pin] - a).abs() < 1e-9, "{pin} {all:?}");
        near("mcu.VDD", 5e-3);
        near("oled.VCC", 8e-3);
        near("oled.GND", -8e-3);
        near("usb.ldo.VIN", 14e-3);
        // Balanced against what is taken, not against what was measured in it.
        near("usb.ldo.VOUT", -13e-3);
        near("rbot.B", -34e-6);
        near("usb.j.VBUS", -14.034e-3);
        near("usb.j.GND", 13.034e-3);
        assert!(!all.contains_key("usb.j.SHELL") && !all.contains_key("link.P4"), "{all:?}");
    }

    #[test]
    fn scenarios_stay_apart() {
        let d = sample();
        let runs = [
            one(&d, &[("mcu", 5e-3), ("oled", 8e-3), ("usb.ldo", 13e-3)]),
            one(&d, &[("mcu", 3e-3), ("oled", 12e-3), ("usb.ldo", 15e-3)]),
            // Hardly more than in the first at one pin, less at the other.
            one(&d, &[("mcu", 5.1e-3), ("oled", 1e-3), ("usb.ldo", 6.1e-3)]),
        ];
        let all = currents(&d, &runs);
        let of = |net: &str| -> Vec<Vec<f64>> {
            all[&d.net_by_name(net).unwrap()].iter().map(|c| c.values().filter(|a| **a > 0.0).copied().collect()).collect()
        };
        let mut both = of("V3V3");
        both.iter_mut().for_each(|c| c.sort_by(f64::total_cmp));
        assert_eq!(both, [[3e-3, 12e-3], [5e-3, 8e-3]]);
        // The regulator is all there is on it.
        assert_eq!(of("VBUS"), [[15e-3]]);
        assert_eq!(watts(&d, &runs)[d.part_by_path("oled").unwrap()], 24e-3);
    }

    #[test]
    fn nothing_runs_nothing_flows() {
        let d = sample();
        assert!(currents(&d, &[]).is_empty() && currents(&d, &[one(&d, &[])]).is_empty());
        assert_eq!(watts(&d, &[]), vec![0.0; d.parts.len()]);
    }
}
