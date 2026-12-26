//! What flows through each contact of a connector and out of each supply that a chip makes for others, against what the
//! pin is made for.

use crate::load::{Over, currents};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// Contacts that carry less than this share of their limit are not reported.
const WORTH_SAYING: f64 = 0.5;

/// Every pin that passes current on or feeds others and states a `max`. Outputs of signals the simulator watches itself.
pub fn contacts(d: &Design, runs: &[SimReport]) -> Vec<ContactLoad> {
    let mut all: BTreeMap<PinRef, ContactLoad> = BTreeMap::new();
    for flow in currents(d, runs).into_values().flatten() {
        for (pin, amps) in &flow.pins {
            let def = &d.def(pin.part).pins[pin.pin];
            let Some(max_amps) = def.max_amps.filter(|_| matches!(def.kind, PinKind::Passive | PinKind::PowerOut)) else { continue };
            // What a chip lets in is known, and part of that it needs for itself: no more leaves than the others take.
            let taken = flow.pins.iter().filter(|(p, a)| *p != pin && **a > 0.0).map(|(_, a)| a).sum::<f64>();
            let amps = if def.kind == PinKind::PowerOut { (-amps).min(taken).max(0.0) } else { amps.abs() };
            let new = ContactLoad { pin: *pin, amps: 0.0, second_amps: 0.0, max_amps, assumed: false };
            let load = all.entry(*pin).or_insert(new);
            if amps > load.second_amps {
                (load.second_amps, load.assumed) = (amps, flow.paths == Paths::Assumed);
            }
            if flow.over == Over::Scenario {
                load.amps = load.amps.max(amps);
            }
        }
    }
    all.into_values().filter(|c| c.second_amps > WORTH_SAYING * c.max_amps).collect()
}
