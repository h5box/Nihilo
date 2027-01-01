//! What firmware may know about the device: the macros of the generated
//! `board.h`. The front end uses the list to find names that collide, the native
//! back end to write the file.

use crate::{BehaviorKind, Design, Interface, NetKind, PartClass, PartId, PinRef, Quantity, Span, Unit};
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
    /// What the firmware of this controller is told: its own functions and buses, and what is
    /// the same for everybody on the board.
    pub fn defines(&self, chip: PartId) -> Vec<Define> {
        let mut out = Vec::new();
        let mut add = |name: &str, value: String, about: &str, origin: Option<&Span>| {
            out.push(Define { name: macro_name(name), value, about: about.into(), origin: origin.cloned() });
        };
        add("name", quoted(&self.name), "device", None);
        add("version", quoted(&self.version), "device", None);

        let mut remaps = std::collections::BTreeMap::new();
        for f in self.functions.iter().filter(|f| f.part == chip) {
            let part = &self.parts[f.part];
            let pin = |p: usize| self.def(f.part).pins[p].name.as_str();
            // The select line of a bus is a pin of its own: others have further ones.
            let select = f.pins.iter().find(|(role, _)| f.interface == Interface::Spi && role == "cs").map(|(_, p)| *p);
            let mut pins: Vec<&str> = f.pins.iter().filter(|(_, p)| Some(*p) != select).map(|(_, p)| pin(*p)).collect();
            if f.interface == Interface::Spi {
                // Nothing hangs on `miso` or `mosi` of some: then it has no pin, and HAL_NO_PIN stands in its place.
                let roles = self.def(f.part).functions.iter().filter(|x| x.interface == f.interface).flat_map(|x| &x.roles);
                let of = |role: &String| f.pins.iter().find(|(r, _)| r == role).map_or("NO_PIN", |(_, p)| pin(*p));
                pins = roles.filter(|role| *role != "cs").map(of).collect();
            }
            let (pins, peripheral) = (pins.join(", "), &f.peripheral);
            let attr = |k: &str| f.attrs.get(k).copied().unwrap_or(0);
            let value = match f.interface {
                Interface::Input | Interface::Output => format!("HAL_PIN({pins})"),
                Interface::Pwm => format!("HAL_PWM({pins}, {peripheral}, {}, {})", f.channel.unwrap_or(0), attr("complementary")),
                Interface::I2c => format!("HAL_I2C({pins}, {peripheral})"),
                Interface::Uart => format!("HAL_UART({pins}, {peripheral})"),
                Interface::Adc => format!("HAL_ADC({pins}, {})", f.channel.unwrap_or(0)),
                Interface::Dac => format!("HAL_DAC({pins}, {peripheral}, {})", f.channel.unwrap_or(0)),
                Interface::Swio | Interface::Swd => continue,
                i if i.is_between_parts() => continue,
                // The header that a chip has for it says what these mean, such as hal_spi.h.
                i => format!("HAL_{}({pins}, {peripheral})", macro_name(i.name())),
            };
            let about = format!("{}.{}({})", part.path, f.interface.name(), f.label);
            add(&f.label, value, &about, f.origin.as_ref());
            if let Some(select) = select.filter(|p| self.is_wired(f.part, *p)) {
                add(&format!("{}_cs", f.label), format!("HAL_PIN({})", pin(select)), &format!("{about}.cs"), f.origin.as_ref());
            }
            remaps.extend(f.remap.iter().map(|(k, v)| (k.clone(), *v)));
        }
        for (field, value) in remaps {
            add(&format!("remap_{field}"), value.to_string(), "pin-mux field", None);
        }
        for b in self.buses.iter().filter(|b| b.chip == chip) {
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
        for (id, p) in self.delivered_parts() {
            for (param, q) in self.told(id) {
                let Some((unit, value)) = whole(q) else { continue };
                let about = joined([&p.path, param, &q.to_string()], " ");
                for path in self.names_for_firmware(id, id == chip) {
                    add(&joined([path, param, unit], "_"), format!("{value}"), &about, p.origin.as_ref());
                }
            }
        }
        for n in self.nets.iter().filter(|n| n.kind == NetKind::Power) {
            // Of one that varies firmware knows nothing before it has measured.
            if let (Some(v), None) = (n.volts, n.class.varies_to_volts) {
                add(&format!("{}_millivolts", n.name), format!("{:.0}", v * 1e3), &format!("net {}", n.name), n.origin.as_ref());
            }
        }
        out
    }

    /// The start-up code of a chip does not know what the source calls the chip, and asks for `chip`.
    /// Of several, each asks for itself.
    fn names_for_firmware(&self, id: PartId, runs_it: bool) -> impl Iterator<Item = &str> {
        let path = self.parts[id].path.as_str();
        [Some(path), (runs_it && path != "chip").then_some("chip")].into_iter().flatten()
    }

    /// Whether anything else hangs on this pin.
    fn is_wired(&self, part: PartId, pin: usize) -> bool {
        self.parts[part].pins[pin].is_some_and(|net| self.nets[net].pins.iter().any(|at| *at != PinRef { part, pin }))
    }

    /// The numbers of a part that firmware is told, with the names of their parameters.
    /// A resistor or a capacitor has one that needs no name.
    fn told(&self, id: PartId) -> Vec<(&str, Quantity)> {
        let (part, def) = (&self.parts[id], self.def(id));
        match (def.class, part.value) {
            (PartClass::Resistor, Some(q)) if q.unit == Unit::Ohm => vec![("", q)],
            (PartClass::Capacitor, Some(q)) if q.unit == Unit::Farad => vec![("", q)],
            _ => def.params.iter().filter_map(|k| Some((k.as_str(), *part.params.get(k)?))).collect(),
        }
    }

    /// All macros that follow from the values of this part, whatever these are.
    pub fn value_macros(&self, id: PartId) -> Vec<String> {
        let units = |q: Quantity| match q.unit {
            Unit::Ohm => vec!["ohms", "milliohms"],
            Unit::One => vec!["", "milli"],
            _ => whole(q).map(|(unit, _)| unit).into_iter().collect(),
        };
        let runs_it = matches!(self.def(id).behavior.as_ref().map(|b| &b.kind), Some(BehaviorKind::Mcu(_)));
        let mut found = Vec::new();
        for (param, q) in self.told(id) {
            for path in self.names_for_firmware(id, runs_it) {
                found.extend(units(q).into_iter().map(|u| macro_name(&joined([path, param, u], "_"))));
            }
        }
        found
    }
}

fn joined(words: [&str; 3], with: &str) -> String {
    words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(with)
}

/// A quantity as firmware wants it: an integer in a unit that the name tells. For each unit
/// that a parameter can have.
fn whole(q: Quantity) -> Option<(&'static str, f64)> {
    let (unit, scale) = match q.unit {
        Unit::Ohm if q.value.fract() == 0.0 => ("ohms", 1.0),
        Unit::Ohm => ("milliohms", 1e3),
        Unit::One if q.value.fract() == 0.0 => ("", 1.0),
        Unit::One => ("milli", 1e3),
        Unit::Farad => ("picofarads", 1e12),
        Unit::Henry => ("nanohenries", 1e9),
        Unit::Volt => ("millivolts", 1e3),
        Unit::Ampere => ("microamps", 1e6),
        Unit::Watt => ("milliwatts", 1e3),
        Unit::Hertz => ("hertz", 1.0),
        Unit::Baud => ("baud", 1.0),
        Unit::Second => ("microseconds", 1e6),
        Unit::Metre => ("micrometres", 1e6),
        Unit::Celsius => ("millicelsius", 1e3),
        Unit::Percent => ("ppm", 1e6),
        Unit::Usd
        | Unit::Gram
        | Unit::Joule
        | Unit::Byte
        | Unit::Degree
        | Unit::CelsiusPerWatt
        | Unit::Decibel
        | Unit::Newton
        | Unit::NewtonMetre
        | Unit::RadianPerSecond
        | Unit::MetrePerSecond
        | Unit::KilogramSquareMetre
        | Unit::SquareMetre
        | Unit::NewtonPerMetre
        | Unit::NewtonMetrePerRadian
        | Unit::NewtonSecondPerMetre
        | Unit::NewtonMetreSecond
        | Unit::Lux
        | Unit::LuxSecond => return None,
    };
    // Adding zero takes the sign off a zero.
    Some((unit, (q.value * scale).round() + 0.0))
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
