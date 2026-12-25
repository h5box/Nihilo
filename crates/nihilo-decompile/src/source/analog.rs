//! Pins of the microcontroller that measure a voltage.

use super::Sheet;
use crate::wiring::Kind;
use nihilo_ir::{Interface, PartClass, PinKind};

impl Sheet<'_> {
    /// What a wire ends at: a pin, or what the microcontroller does with it where the
    /// board tells.
    pub(super) fn end(&self, p: usize, pin: usize) -> String {
        if self.measured(p, pin).is_none() {
            return self.pin(p, pin);
        }
        let name = &self.def(p).pins[pin].name;
        let net = self.wiring.of[p][pin].and_then(|n| self.wiring.nets[n].name.as_ref());
        let label = net.map(String::from).unwrap_or_else(|| crate::parts::own::pin_name(name)).to_ascii_lowercase();
        format!("{}.adc({label}, in: {})", self.names.parts[p], super::path_pin(name))
    }

    /// The voltage that nothing but resistors gives a pin, if the pin can measure it and a
    /// digital input might not take it for a high level. What else would it be for?
    pub(super) fn measured(&self, p: usize, pin: usize) -> Option<f64> {
        let def = self.def(p);
        if !def.functions.iter().any(|f| f.interface == Interface::Adc && f.maps.iter().any(|m| m.pins.iter().any(|p| p.contains(&pin)))) {
            return None;
        }
        let net = self.wiring.of[p][pin]?;
        let (mut amps, mut siemens) = (0.0, 0.0);
        for (q, _) in self.wiring.nets[net].pins.iter().filter(|x| **x != (p, pin)) {
            match self.def(*q).class {
                PartClass::Capacitor | PartClass::Connector | PartClass::Diode | PartClass::TestPoint => {}
                PartClass::Resistor => {
                    let Some(other) = self.wiring.of[*q].iter().flatten().find(|n| **n != net) else { continue };
                    if self.wiring.nets[*other].kind != Kind::Signal {
                        let (volts, ohms) = (self.volts(*other)?, self.value(*q).filter(|r| *r > 0.0)?);
                        (amps, siemens) = (amps + volts / ohms, siemens + 1.0 / ohms);
                    } else if self.wiring.nets[*other].pins.iter().any(|(p, pin)| self.def(*p).pins[*pin].kind == PinKind::Output) {
                        // What somebody sends is a signal, however low its level.
                        return None;
                    }
                }
                _ => return None,
            }
        }
        let cell = def.pins.iter().position(|x| Some(&x.name) == def.pins[pin].supply.as_ref())?;
        let cell = self.volts(self.wiring.of[p][cell]?)?;
        let high = def.pins[pin].vih.map_or(0.7 * cell, |t| t.at(cell));
        let level = amps / siemens;
        (amps > 0.0 && level < high).then_some(level)
    }

    /// Of ground, or of a supply whose voltage is known.
    fn volts(&self, net: usize) -> Option<f64> {
        match self.wiring.nets[net].kind {
            Kind::Ground => Some(0.0),
            Kind::Supply(volts) => volts,
            Kind::Signal => None,
        }
    }
}
