//! What a text on the board says about the contact beside it. Whoever wires the device goes
//! by it. Only words that mean ground or a supply everywhere count: a name that is missed
//! costs less than a wrong alarm.

use crate::facts::Facts;
use nihilo_ir::*;

/// So far may a supply be from what the text says: a rail of 3.3 V is called 3V.
const NAMED_WITHIN: f64 = 0.2;

enum Says {
    Ground,
    /// The lower end of something, which need not be ground.
    Minus,
    Plus,
    Volts(f64),
}

pub fn check(f: &Facts, out: &mut Diags) {
    for t in &f.d.board.texts {
        let TextPlace::Near { part, pin: Some(pin) } = t.place else { continue };
        let (Some(says), Some(net)) = (says(&t.text), f.d.parts[part].pins[pin]) else { continue };
        let net = &f.d.nets[net];
        let wrong = match (net.kind, says) {
            (NetKind::Signal, _) => false,
            (NetKind::Ground, Says::Ground | Says::Minus) => false,
            (NetKind::Ground, _) => true,
            (NetKind::Power, Says::Ground) => true,
            (NetKind::Power, Says::Minus) => net.volts.is_some_and(|v| v > 0.0),
            (NetKind::Power, Says::Plus) => net.volts.is_some_and(|v| v < 0.0),
            (NetKind::Power, Says::Volts(said)) => net.volts.zip(net.least_volts()).is_some_and(|(a, b)| {
                let v = said.clamp(a.min(b), a.max(b));
                (v - said).abs() > NAMED_WITHIN * said.abs()
            }),
        };
        if !wrong {
            continue;
        }
        let volts = net.volts.map_or(String::new(), |v| format!(" of {}", format_si(v, Unit::Volt)));
        let is = if net.kind == NetKind::Ground { "ground".into() } else { format!("{}{volts}", net.name) };
        let at = f.d.pin_path(PinRef { part, pin });
        let text = format!("the text `{}` stands beside {at}, which is on {is}", t.text.escape_debug());
        out.push(f.about(Diag::error("C017", text), part).help("whoever wires the device goes by the text: correct it, or the wiring"));
    }
}

fn says(text: &str) -> Option<Says> {
    let name = text.trim().to_uppercase();
    match &name[..] {
        "GND" | "GROUND" | "VSS" | "0V" | "0 V" => return Some(Says::Ground),
        "-" | "V-" | "BAT-" | "VBAT-" => return Some(Says::Minus),
        "+" | "V+" | "BAT+" | "VBAT+" | "VIN" | "VCC" | "VDD" | "VBUS" | "VBAT" => return Some(Says::Plus),
        _ => {}
    }
    let (sign, digits) = match name.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, name.strip_prefix('+').unwrap_or(&name)),
    };
    // `5V`, `3.3 V`, and `3V3`.
    let (whole, part) = digits.split_once('V')?;
    let (whole, plain) = (whole.trim_end(), |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.'));
    let number = match part {
        "" if plain(whole) => whole.parse::<f64>(),
        _ if plain(whole) && plain(part) => format!("{whole}.{part}").parse(),
        _ => return None,
    };
    number.ok().map(|v| Says::Volts(sign * v))
}
