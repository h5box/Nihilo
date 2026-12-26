//! The plan as the operator's script reads it: with names for the numbers, the
//! places of the contacts, and what is probably wrong with a board that fails.

use nihilo_ir::*;
use serde::Serialize;
use serde_json::{Value, json};

/// Version of the format. The script refuses any other.
const FORMAT: u32 = 1;

/// How people write a unit, and how many of theirs one of ours is.
pub fn to_people(unit: Unit) -> (&'static str, f64) {
    match unit {
        Unit::Celsius => ("°C", 1.0),
        Unit::Percent => ("%", 100.0),
        unit => (unit.symbol(), 1.0),
    }
}

/// What goes into `test/plan.json`: the plan and everything about the board that
/// a person at the jig asks for.
pub fn sheet(d: &Design, l: &Layout, plan: &TestPlan, c: &Coverage) -> Value {
    let mut sheet = json!({
        "format": FORMAT,
        "device": d.name,
        "version": d.version,
        "board": { "width_mm": d.board.width_mm, "height_mm": d.board.height_mm },
        "ground": d.ground,
        "nets": d.nets.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
        "marks": marks(d, l),
        "tool": tool(d).map(|(command, _)| command),
        "serial_volts": serial_volts(d),
        "faults": faults(d, c),
        "unfelt": unfelt(d, c),
    });
    if let (Value::Object(sheet), Value::Object(plan)) = (&mut sheet, json!(plan)) {
        sheet.extend(plan);
    }
    // A chip that needs another command than the first one says so itself.
    for step in sheet["steps"].as_array_mut().into_iter().flatten() {
        let action = &mut step["action"];
        let net = action["net"].as_u64().filter(|_| action["do"] == "flash");
        let chip = net.and_then(|net| d.mcus().find(|chip| super::wires::tool_pins(d, *chip).0 == Some(net as NetId)));
        let own = chip.and_then(|chip| tool_for(d, chip)).filter(|own| Some(*own) != tool(d));
        if let Some((command, _)) = own {
            action["tool"] = json!(command);
        }
    }
    // Contacts in the plugs have the names of the pins they touch.
    let contact = |r: PinRef| format!("{} {}", d.parts[r.part].refdes, d.def(r.part).pins[r.pin].name);
    if !plan.plugs.is_empty() {
        sheet["sockets"] = plan.plugs.iter().map(|plug| d.parts[plug.part].refdes.as_str()).collect();
        let wires = plan.plugs.iter().flat_map(|plug| plug.wires.iter().map(|(pin, net)| (PinRef { part: plug.part, pin: *pin }, net)));
        sheet["in_plugs"] = wires.map(|(r, net)| json!({ "net": net, "name": contact(r) })).collect();
    }
    for (step, own) in sheet["steps"].as_array_mut().into_iter().flatten().zip(&plan.steps) {
        match &own.action {
            TestAction::MeasurePlugs { contacts, to, .. } => {
                step["action"]["at"] = json!(contacts.iter().map(|r| contact(*r)).collect::<Vec<_>>().join(" + "));
                step["action"]["against"] = json!(to.map(contact));
            }
            TestAction::MeasureOhms { held: Some(button), .. } => step["action"]["button"] = json!(d.parts[*button].refdes),
            _ => {}
        }
    }
    // As people write and read it.
    for (shown, a) in sheet["around"].as_array_mut().into_iter().flatten().zip(&plan.around) {
        let (symbol, scale) = to_people(a.unit);
        shown["symbol"] = json!(symbol);
        shown["scale"] = json!(scale);
    }
    sheet
}

/// A connector with contacts that may be loose on a board that passes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Unfelt {
    pub plug: String,
    pub contacts: Vec<String>,
    /// The plug goes in both ways round, and each way has contacts of its own.
    pub turns: bool,
}

/// The jig touches the board and not what is plugged into it, so only a cable tells
/// whether these are soldered.
pub fn unfelt(d: &Design, c: &Coverage) -> Vec<Unfelt> {
    let loose = |part: PartId| {
        let open = c.faults.iter().enumerate().filter(|(i, f)| f.1.is_none() && !c.harmless.contains(i));
        let pins = open.filter_map(move |(_, (f, _))| if let Fault::Open { pin } = f { Some(*pin) } else { None });
        pins.filter(move |pin| pin.part == part).map(|pin| d.def(part).pins[pin.pin].name.clone()).collect::<Vec<_>>()
    };
    let one = |(id, p): (PartId, &Part)| {
        let def = d.def(id);
        let contacts = loose(id);
        let turns = ["CC1", "CC2"].iter().all(|cc| def.pins.iter().any(|p| p.name == *cc));
        (!contacts.is_empty()).then(|| Unfelt { plug: format!("{} ({})", p.refdes, p.path), contacts, turns })
    };
    d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Connector).filter_map(one).collect()
}

/// Parts by which a person sees which way round the board lies.
fn marks(d: &Design, l: &Layout) -> Vec<Value> {
    let seen = |p: &&Placement| {
        let class = d.def(p.part).class;
        matches!(class, PartClass::Connector | PartClass::Display | PartClass::Switch | PartClass::Sounder) && p.face == Face::Top
    };
    let mark = |p: &Placement| {
        let c = d.footprint(p.part).courtyard;
        let at_mm = p.apply(((c.x0 + c.x1) / 2.0, (c.y0 + c.y1) / 2.0));
        json!({ "name": d.parts[p.part].refdes, "at_mm": at_mm })
    };
    l.placements.iter().filter(seen).map(mark).collect()
}

/// Command that writes a file into the first chip, and what it needs beside a computer. The
/// operator may set another one.
pub fn tool(d: &Design) -> Option<(&str, Option<&str>)> {
    tool_for(d, d.mcus().next()?)
}

pub fn tool_for(d: &Design, chip: PartId) -> Option<(&str, Option<&str>)> {
    match &d.def(chip).behavior.as_ref()?.kind {
        BehaviorKind::Mcu(m) => Some((m.program.as_deref()?, m.programmer.as_deref())),
        BehaviorKind::Device => None,
    }
}

/// Level of the serial lines: the supply of the chip that they lead to.
pub fn serial_volts(d: &Design) -> Option<f64> {
    let terminal = super::wires::terminal(d);
    // The wires of a bus have levels of their own.
    if terminal.is_some_and(|t| super::wires::is_pair(d, t) || super::wires::is_can(d, t)) {
        return None;
    }
    let line = terminal.and_then(|t| super::wires::line_behind(d, t));
    let mcu = line.map(|f| f.part).or_else(|| d.mcus().next())?;
    let supply = d.def(mcu).pins.iter().position(|p| p.kind == PinKind::PowerIn)?;
    d.nets[d.parts[mcu].pins[supply]?].volts
}

/// Mistakes that the test finds, with the step and what is seen there.
fn faults(d: &Design, c: &Coverage) -> Vec<Value> {
    let part = |id: PartId| format!("{} ({})", d.parts[id].refdes, d.parts[id].path);
    let pin = |r: PinRef| format!("{} {}", part(r.part), d.def(r.part).pins[r.pin].name);
    let known = c.faults.iter().zip(&c.reasons).filter_map(|((fault, step), reads)| Some((fault, (*step)?, reads)));
    let one = |(fault, step, reads): (&Fault, usize, &String)| {
        let mut one = match *fault {
            Fault::Missing { part: p } => json!({ "kind": "missing", "part": part(p) }),
            Fault::Reversed { part: p } => json!({ "kind": "reversed", "part": part(p) }),
            Fault::Open { pin: p } => json!({ "kind": "open", "pin": pin(p) }),
            Fault::Bridge { a, b } => json!({ "kind": "bridge", "a": pin(a), "b": pin(b) }),
        };
        one["step"] = json!(step);
        one["reads"] = json!(reads);
        one
    };
    known.map(one).collect()
}
