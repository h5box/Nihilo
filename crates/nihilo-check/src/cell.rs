//! What a cell asks of the one who charges it.

use crate::facts::Facts;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// A lithium cell that is charged in the cold gets metal where it shall have none, and nothing shows it. Only a
/// charger that feels the cell stops by itself.
pub fn check(f: &Facts, out: &mut Diags) {
    let ambient = f.d.limits.ambient_c;
    let asks = |(id, _): (PartId, &Part)| f.d.def(id).ratings.charge_ambient_c.map(|range| (id, range));
    let Some((cell, range)) = f.d.parts.iter().enumerate().filter_map(asks).find(|(_, r)| ambient.min < r.min || ambient.max > r.max)
    else {
        return;
    };
    for (id, p) in f.d.real_parts() {
        let def = f.d.def(id);
        let input = def.pins.iter().position(|pin| pin.thermistor.is_some());
        let lacks = match input {
            Some(pin) if feels(f, id, p.pins[pin]) => continue,
            Some(pin) => {
                let without = def.pins[pin].thermistor.as_deref().unwrap_or_default();
                format!("{} has no thermistor: {without}", f.d.pin_path(PinRef { part: id, pin }))
            }
            None if charges(f, id) => "it has no input for a thermistor".into(),
            None => continue,
        };
        let (cell, may, does) = (f.path(cell), range.show(Unit::Celsius), ambient.show(Unit::Celsius));
        let text = format!("{} charges {cell}, which may be charged at {may}, and the device works at {does}: {lacks}", p.path);
        let help = "lay a thermistor beside the cell and wire it to the charger, let the firmware switch the charger off there, or narrow `ambient` in `limits`";
        out.push(f.about(Diag::warning("C070", text), id).help(help));
    }
}

/// Whether one of its outputs follows the cell on its net: that begins at nothing.
fn charges(f: &Facts, id: PartId) -> bool {
    let (p, def) = (&f.d.parts[id], f.d.def(id));
    let pins = |kind: PinKind| def.pins.iter().zip(&p.pins).filter(move |(pin, _)| pin.kind == kind);
    // A load switch behind the cell also makes what it gets.
    let fed_by_it = pins(PinKind::PowerIn).any(|(_, net)| net.is_some_and(|n| f.cell(n).is_some()));
    let follows = |(pin, net): (&PinDef, &Option<NetId>)| {
        pin.operating.is_some_and(|made| made.min <= 0.0) && net.is_some_and(|n| f.cell(n).is_some())
    };
    !fed_by_it && pins(PinKind::PowerOut).any(follows)
}

/// Whether anything but resistors and capacitors hangs on this net, directly or behind resistors: the thermistor, the
/// plug of a cell that brings its own, or a chip that says how warm it is.
fn feels(f: &Facts, charger: PartId, net: Option<NetId>) -> bool {
    let (mut seen, mut next) = (BTreeSet::from_iter(net), Vec::from_iter(net));
    while let Some(net) = next.pop() {
        if f.d.nets[net].kind != NetKind::Signal {
            continue;
        }
        let tells = |id: PartId| !matches!(f.d.def(id).class, PartClass::Resistor | PartClass::Capacitor | PartClass::TestPoint);
        if f.d.pins_on(net).any(|(r, _)| r.part != charger && tells(r.part)) {
            return true;
        }
        next.extend(f.resistors(net).map(|(_, _, to)| to).filter(|n| seen.insert(*n)));
    }
    false
}
