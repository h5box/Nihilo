//! How much of the time of a bus its frames take.

use crate::machine::{Wiring, contact};
use nihilo_ir::machine::{Machine, Traffic, can_seconds};
use nihilo_ir::*;

/// What a bus carries, as a share of the time there is.
pub struct Busy {
    pub name: String,
    pub share: f64,
    pub most: f64,
    /// Seconds that its longest frame takes.
    pub frame: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Can,
    /// Bytes with a start and a stop bit.
    Serial,
}

pub fn busy(m: &Machine, w: &Wiring, out: &mut Diags) -> Vec<Busy> {
    m.buses.iter().filter_map(|b| one(m, w, b, out)).collect()
}

fn one(m: &Machine, w: &Wiring, b: &Traffic, out: &mut Diags) -> Option<Busy> {
    let mut wrong = |text: String, help: &str| {
        out.push(Diag::error("J035", text).at_opt(b.origin.as_ref()).about(&b.name).help(help));
    };
    let here = (b.unit, b.net);
    let all = w.groups.iter().find(|g| g.contains(&here)).cloned().unwrap_or_else(|| [here].into());
    let mut kinds = Vec::new();
    for &(unit, net) in &all {
        let d = m.design(unit);
        for pin in d.nets[net].pins.iter().filter(|p| !m.units[unit].replaced.contains(&p.part)) {
            for port in d.def(pin.part).ports.iter().filter(|p| p.roles.iter().any(|(_, i)| *i == pin.pin)) {
                let kind = match port.interface {
                    Interface::Canbus => Kind::Can,
                    Interface::Rs485 | Interface::Half => Kind::Serial,
                    _ => continue,
                };
                kinds.push(kind);
                let top = b.fast.unwrap_or(b.rate).max(b.rate);
                if let Some(most) = port.max_hertz.filter(|most| top > *most) {
                    let who = contact(m, (unit, pin.part), pin.pin);
                    let text = format!("bus {} runs at {}, and {who} does {} at most", b.name, hertz(top), hertz(most));
                    wrong(text, "a lower rate, or a part that is made for this one");
                    return None;
                }
            }
        }
    }
    let Some(&kind) = kinds.first() else {
        let text = format!("nothing on {} speaks CAN, RS-485 or a serial line on one wire", m.net_name(b.unit, b.net));
        wrong(text, "`on` takes a wire of the bus itself, behind the transceiver: hub/CANH");
        return None;
    };
    if kind == Kind::Serial && b.fast.is_some() {
        wrong(format!("bus {} is no CAN FD, so it has no `fast` rate", b.name), "take `fast` out");
        return None;
    }
    if let Some(f) = b.frames.iter().find(|f| kind == Kind::Can && f.bytes > 64) {
        wrong(format!("bus {} has frames of {} bytes, and CAN FD ends at 64", b.name, f.bytes), "say into how many frames it is cut");
        return None;
    }
    let seconds = |bytes: u32| match kind {
        Kind::Can => can_seconds(bytes, b.rate, b.fast),
        Kind::Serial => f64::from(bytes) * 10.0 / b.rate,
    };
    let share: f64 = b.frames.iter().map(|f| f64::from(f.count) * seconds(f.bytes) / f.every).sum();
    if share > b.most {
        let text = format!(
            "the frames of bus {} take {} of its time, more than {}",
            b.name,
            format_si(share, Unit::Percent),
            format_si(b.most, Unit::Percent)
        );
        let help = "fewer or longer frames, less often, a higher rate, or a second bus; `load 90%` allows more";
        let d = if share > 1.0 { Diag::error("J034", text) } else { Diag::warning("J034", text) };
        out.push(d.at_opt(b.origin.as_ref()).about(&b.name).help(help));
    }
    let frame = b.frames.iter().map(|f| seconds(f.bytes)).fold(0.0, f64::max);
    Some(Busy { name: b.name.clone(), share, most: b.most, frame })
}

fn hertz(v: f64) -> String {
    format_si(v, Unit::Hertz)
}
