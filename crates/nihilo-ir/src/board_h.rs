//! What firmware may know about the device: the macros of the generated
//! `board.h`. The front end uses the list to find names that collide, the native
//! back end to write the file.

use crate::{Design, Interface, NetKind, PartClass, Span, Unit};
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub struct Define {
    /// Without the prefix `BOARD_`.
    pub name: String,
    pub value: String,
    /// Where it comes from, in the words of the source: `mcu.out(led)`.
    pub about: String,
    pub origin: Option<Span>,
}

/// Upper case, everything that is no letter or digit turned into `_`. C takes the letters
/// of all scripts.
pub fn macro_name(s: &str) -> String {
    let one = |c: char| if c.is_alphabetic() || c.is_ascii_digit() { c.to_uppercase().collect() } else { "_".to_string() };
    s.chars().map(one).collect()
}

impl Design {
    pub fn defines(&self) -> Vec<Define> {
        let mut out = Vec::new();
        let mut add = |name: &str, value: String, about: &str, origin: Option<&Span>| {
            out.push(Define { name: macro_name(name), value, about: about.into(), origin: origin.cloned() });
        };
        add("name", quoted(&self.name), "device", None);
        add("version", quoted(&self.version), "device", None);

        let mut remaps = std::collections::BTreeMap::new();
        for f in &self.functions {
            let part = &self.parts[f.part];
            let pins: Vec<&str> = f.pins.iter().map(|(_, p)| self.def(f.part).pins[*p].name.as_str()).collect();
            let (pins, peripheral) = (pins.join(", "), &f.peripheral);
            let attr = |k: &str| f.attrs.get(k).copied().unwrap_or(0);
            let value = match f.interface {
                Interface::Input | Interface::Output => format!("HAL_PIN({pins})"),
                Interface::Pwm => format!("HAL_PWM({pins}, {peripheral}, {}, {})", f.channel.unwrap_or(0), attr("complementary")),
                Interface::I2c => format!("HAL_I2C({pins}, {peripheral})"),
                Interface::Uart => format!("HAL_UART({pins}, {peripheral})"),
                Interface::Adc => format!("HAL_ADC({pins}, {})", f.channel.unwrap_or(0)),
                Interface::Swio | Interface::Usb => continue,
            };
            let about = format!("{}.{}({})", part.path, f.interface.name(), f.label);
            add(&f.label, value, &about, f.origin.as_ref());
            remaps.extend(f.remap.iter().map(|(k, v)| (k.clone(), *v)));
        }
        for (field, value) in remaps {
            add(&format!("remap_{field}"), value.to_string(), "pin-mux field", None);
        }
        for b in &self.buses {
            if let Some(hertz) = b.hertz {
                add(&format!("{}_hertz", b.name), format!("{hertz:.0}"), "what its members and pull-ups allow", None);
            }
            for &(part, port) in &b.members {
                let p = &self.parts[part];
                if let Some(address) = self.def(part).ports[port].address {
                    add(&format!("{}_address", p.path), format!("0x{address:02x}"), &p.path, p.origin.as_ref());
                }
            }
        }
        for (id, p) in self.real_parts() {
            let Some(q) = p.value else { continue };
            let (unit, value) = match (self.def(id).class, q.unit) {
                (PartClass::Resistor, Unit::Ohm) if q.value.fract() == 0.0 => ("ohms", q.value),
                (PartClass::Resistor, Unit::Ohm) => ("milliohms", (q.value * 1e3).round()),
                (PartClass::Capacitor, Unit::Farad) => ("picofarads", (q.value * 1e12).round()),
                _ => continue,
            };
            add(&format!("{}_{unit}", p.path), format!("{value}"), &format!("{} {q}", p.path), p.origin.as_ref());
        }
        for n in self.nets.iter().filter(|n| n.kind == NetKind::Power) {
            if let Some(v) = n.volts {
                add(&format!("{}_millivolts", n.name), format!("{:.0}", v * 1e3), &format!("net {}", n.name), n.origin.as_ref());
            }
        }
        out
    }
}

/// A string literal of C for any text.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for b in text.bytes() {
        match b {
            b'"' | b'\\' => out.extend(['\\', b as char]),
            // Two of them could begin a trigraph.
            b' '..=b'~' if b != b'?' => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use super::quoted;

    #[test]
    fn literals() {
        assert_eq!(quoted("sentinel"), "\"sentinel\"");
        assert_eq!(quoted("a\"b\\c\n\u{e9}?"), "\"a\\\"b\\\\c\\012\\303\\251\\077\"");
    }
}
