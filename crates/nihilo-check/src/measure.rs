//! Voltages that a converter cannot tell, because what it compares them with moves along.

use crate::facts::Facts;
use nihilo_ir::*;

/// Above that a supply that sinks to its regulator's end has broken down long before: a note there is noise. Our own choice.
const NEAR: f64 = 1.5;

pub fn check(f: &Facts, out: &mut Diags) {
    for x in f.d.functions.iter().filter(|x| x.interface == Interface::Adc) {
        let (p, def) = (&f.d.parts[x.part], f.d.def(x.part));
        let own = def.functions.iter().find(|y| y.interface == Interface::Adc).and_then(|y| y.against);
        let (Some(reference), Some((_, pin))) = (own.and_then(|pin| p.pins[pin]), x.pins.first()) else { continue };
        let Some(net) = p.pins[*pin] else { continue };
        let Some(measured) = divided(f, net) else { continue };
        let (tells, against) = (&f.d.nets[measured], &f.d.nets[reference]);
        let at = f.d.pin_path(PinRef { part: x.part, pin: *pin });
        if measured == reference {
            let text = format!("{at} always reads the same number, whatever {} has: it is measured against itself", tells.name);
            let help = "measure a voltage that does not follow it, such as a reference of 2.5 V: its number rises when the supply falls";
            out.push(f.about(Diag::warning("C069", text).help(help), x.part));
            continue;
        }
        let Some((id, volts, dropout)) = maker(f, measured, reference) else { continue };
        if !tells.volts.is_some_and(|v| v < NEAR * volts) {
            continue;
        }
        let least = format_si(volts + dropout, Unit::Volt);
        let text = format!(
            "{at} no longer sees {} fall below some {least}: {} makes {} of it, which it is compared with and which falls along",
            tells.name,
            f.path(id),
            against.name
        );
        out.push(f.about(Diag::note("C069", text).help(format!("let the firmware act above {least}")), x.part));
    }
}

/// The supply of which resistors give this net a share, if nothing else has a say there.
fn divided(f: &Facts, net: NetId) -> Option<NetId> {
    let ways = f.ways(net);
    let fixed = |w: &crate::facts::Way| w.element.kind == ElementKind::Resistor && f.d.def(w.part).class == PartClass::Resistor;
    let to = |kind: NetKind| ways.iter().filter(move |w| f.d.nets[w.to].kind == kind).map(|w| w.to);
    let supply = to(NetKind::Power).next()?;
    let alone = ways.iter().all(|w| fixed(w) && (w.to == supply || f.d.nets[w.to].kind == NetKind::Ground));
    (alone && to(NetKind::Ground).next().is_some()).then_some(supply)
}

/// The linear regulator that makes one net of the other, what it makes, and the least that it needs on top.
fn maker(f: &Facts, input: NetId, output: NetId) -> Option<(PartId, f64, f64)> {
    f.d.real_parts().find_map(|(id, p)| {
        let e = p.elements.iter().find(|e| e.kind == ElementKind::Ldo)?;
        let at = |i: usize| match e.nodes.get(i) {
            Some(Node::Pin(pin)) => p.pins[*pin],
            _ => None,
        };
        (at(0) == Some(input) && at(1) == Some(output)).then(|| (id, e.params["volts"], e.params["dropout_volts"]))
    })
}
