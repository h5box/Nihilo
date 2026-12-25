//! The diode that a converter without a second switch needs outside. While its switch is open the current of the coil
//! has no other way.

use crate::facts::Facts;
use crate::load::behind;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// What measures the current of the diode in series with it is no larger.
const SHUNT_OHMS: f64 = 1.0;

pub fn check(f: &Facts, out: &mut Diags) {
    for (id, p) in f.d.real_parts() {
        for need in &f.d.def(id).needs {
            let Need::Diode { anode, cathode, under } = *need else { continue };
            let Some(from) = p.pins[anode] else { continue };
            match cathode.map(|k| p.pins[k]) {
                Some(None) => {}
                Some(Some(to)) => steps_down(f, id, [from, to], under.and_then(|v| p.pins[v]), out),
                None => steps_up(f, id, from, out),
            }
        }
    }
}

/// A net and those behind a shunt.
fn around(f: &Facts, net: NetId) -> BTreeSet<NetId> {
    let near = f.resistors(net).filter(|(_, ohms, _)| *ohms <= SHUNT_OHMS).map(|(.., to)| to);
    near.chain([net]).collect()
}

/// Whatever of other parts conducts from one net to another without being told to: diodes, and the one in a transistor.
/// With each the nets of its anode and its cathode.
fn diodes<'a>(f: &'a Facts, own: PartId) -> impl Iterator<Item = (PartId, NetId, NetId)> + 'a {
    let of = move |id: PartId| {
        let p = &f.d.parts[id];
        p.elements.iter().filter_map(move |e| {
            let (anode, cathode) = match e.kind {
                ElementKind::Diode => (0, 1),
                ElementKind::Nmos => (2, 0),
                ElementKind::Pmos => (0, 2),
                _ => return None,
            };
            let net = |i: usize| match e.nodes[i] {
                Node::Pin(pin) => p.pins[pin],
                Node::Internal(_) => None,
            };
            Some((id, net(anode)?, net(cathode)?))
        })
    };
    (0..f.d.parts.len()).filter(move |id| *id != own).flat_map(of)
}

fn steps_down(f: &Facts, id: PartId, [ground, switched]: [NetId; 2], input: Option<NetId>, out: &mut Diags) {
    let (low, high) = (around(f, ground), around(f, switched));
    let (name, below) = (&f.d.nets[switched].name, &f.d.nets[ground].name);
    let found: BTreeSet<PartId> = diodes(f, id).filter(|(_, a, k)| low.contains(a) && high.contains(k)).map(|(part, ..)| part).collect();
    if found.is_empty() {
        let turned = diodes(f, id).find(|(_, a, k)| high.contains(a) && low.contains(k)).map(|(part, ..)| part);
        return lacks(f, id, turned, [below, name], out);
    }
    let volts = input.and_then(|n| f.d.nets[n].volts);
    bears(f, id, &found, volts, out);
    let outputs = f.ways(switched).into_iter().filter(|w| w.element.kind == ElementKind::Inductor && w.part != id).map(|w| w.to);
    for output in outputs.collect::<BTreeSet<_>>() {
        let (Some(from), Some(made)) = (volts, f.d.nets[output].volts) else { continue };
        // It conducts while the switch does not.
        let share = (1.0 - made / from).clamp(0.0, 1.0);
        carries(f, id, &found, share * behind(f, id, input.unwrap_or(switched), output).amps, out);
    }
}

fn steps_up(f: &Facts, id: PartId, switched: NetId, out: &mut Diags) {
    let from = around(f, switched);
    let not_ground = |n: &NetId| f.d.nets[*n].kind != NetKind::Ground;
    let up: Vec<(PartId, NetId)> =
        diodes(f, id).filter(|(_, a, k)| from.contains(a) && !from.contains(k) && not_ground(k)).map(|(part, _, k)| (part, k)).collect();
    let name = &f.d.nets[switched].name;
    if up.is_empty() {
        let turned = diodes(f, id).find(|(_, a, k)| from.contains(k) && !from.contains(a) && not_ground(a)).map(|(part, ..)| part);
        return lacks(f, id, turned, [name, "the output"], out);
    }
    for output in up.iter().map(|x| x.1).collect::<BTreeSet<_>>() {
        let these = up.iter().filter(|x| x.1 == output).map(|x| x.0).collect();
        bears(f, id, &these, f.d.nets[output].volts, out);
        // All that comes out goes through it.
        carries(f, id, &these, behind(f, id, switched, output).amps, out);
    }
}

fn lacks(f: &Facts, id: PartId, turned: Option<PartId>, [anode, cathode]: [&str; 2], out: &mut Diags) {
    let wire = format!("its anode belongs on {anode}, its cathode on {cathode}");
    // The rule for diodes between supplies has said it already.
    if turned.is_some_and(|part| out.0.iter().any(|d| d.code == "C020" && d.subject.iter().any(|s| s == f.path(part)))) {
        return;
    }
    let d = match turned {
        Some(part) => {
            let text = format!("{} is the wrong way round for {}", f.path(part), f.path(id));
            f.about(Diag::error("C072", text).help(wire), part).about(f.path(id))
        }
        None => {
            let text = format!("{} has no diode: while its switch is open the current of the coil has no way", f.path(id));
            f.about(Diag::error("C072", text).help(format!("a Schottky diode such as `diode/schottky`: {wire}")), id)
        }
    };
    out.push(d);
}

fn bears(f: &Facts, id: PartId, diodes: &BTreeSet<PartId>, volts: Option<f64>, out: &mut Diags) {
    for part in diodes {
        let (Some(volts), Some(max)) = (volts.map(f64::abs), f.d.def(*part).ratings.volts) else { continue };
        if volts > max {
            let show = |v| format_si(v, Unit::Volt);
            let text =
                format!("{} has {} across it in every period of {}, and bears {}", f.path(*part), show(volts), f.path(id), show(max));
            out.push(
                f.about(Diag::error("C072", text).help("take one for a higher voltage, with a third to spare for the ringing"), *part),
            );
        }
    }
}

/// Several share it.
fn carries(f: &Facts, id: PartId, diodes: &BTreeSet<PartId>, amps: f64, out: &mut Diags) {
    let all: Option<f64> = diodes.iter().map(|part| f.d.def(*part).ratings.amps).sum();
    let (Some(max), Some(first)) = (all, diodes.first()) else { return };
    if amps > max * (1.0 + 1e-9) {
        let show = |i| format_si(i, Unit::Ampere);
        let text = format!("{} carries {} on average behind {}, and is made for {}", f.path(*first), show(amps), f.path(id), show(max));
        out.push(f.about(Diag::warning("C072", text).help("take a larger one, or say with `amps` at the output that less flows"), *first));
    }
}
