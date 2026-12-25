//! What interface standards demand of the wires.

/// Resistance window for the pull-ups of an I2C line, per UM10204: a driver may
/// have to sink no more than 3 mA at 0.4 V, and the line must rise within the
/// time allowed at this speed. The lower end exceeds the upper one when the bus
/// cannot work at all.
pub fn i2c_pullup_window(volts: f64, farads: f64, hertz: f64) -> (f64, f64) {
    // 0.8473 RC is the time from 30 % to 70 %.
    ((volts - 0.4) / 3e-3, i2c_rise_limit(hertz) / (0.8473 * farads))
}

/// Longest permitted rise time from 30 % to 70 % of the supply.
pub fn i2c_rise_limit(hertz: f64) -> f64 {
    if hertz > 400e3 {
        120e-9
    } else if hertz > 100e3 {
        300e-9
    } else {
        1000e-9
    }
}

/// Capacitance a digital or analog pin adds when its datasheet does not say.
pub const PIN_FARADS: f64 = 5e-12;
/// Share of the trace that every connected pin stands for.
pub const TRACE_FARADS_PER_PIN: f64 = 2e-12;

impl crate::Design {
    /// Capacitance of a net's pins and traces, without capacitors placed on it.
    pub fn net_farads(&self, net: crate::NetId) -> f64 {
        self.pins_on(net)
            .map(|(_, p)| {
                let own = if p.kind.is_digital() || p.kind == crate::PinKind::Analog { PIN_FARADS } else { 0.0 };
                p.farads.unwrap_or(own) + TRACE_FARADS_PER_PIN
            })
            .sum()
    }

    /// The same with the capacitors that somebody has drawn at it, whatever their other end lies on.
    pub fn loaded_farads(&self, net: crate::NetId) -> f64 {
        let drawn = |id: &crate::PartId| self.def(*id).class == crate::PartClass::Capacitor;
        let parts: std::collections::BTreeSet<crate::PartId> = self.pins_on(net).map(|(r, _)| r.part).filter(drawn).collect();
        self.net_farads(net) + parts.into_iter().filter_map(|id| Some(self.parts[id].value?.value)).sum::<f64>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pullup_window_matches_the_i2c_specification() {
        // UM10204 example: 3.3 V, 100 pF, fast mode.
        let (low, high) = i2c_pullup_window(3.3, 100e-12, 400e3);
        assert!((low - 966.7).abs() < 0.1);
        assert!((high - 3540.0).abs() < 1.0);
    }
}
