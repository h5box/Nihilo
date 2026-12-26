//! What flows through each contact of a connector, against what the contact is made for.

use crate::load::{Over, currents};
use nihilo_ir::*;
use std::collections::BTreeMap;

/// Contacts that carry less than this share of their limit are not reported.
const WORTH_SAYING: f64 = 0.5;

/// Every pin that only passes current on and states a `max`: contacts, not outputs, whose
/// current the simulator watches itself.
pub fn contacts(d: &Design, runs: &[SimReport]) -> Vec<ContactLoad> {
    let mut all: BTreeMap<PinRef, ContactLoad> = BTreeMap::new();
    for flow in currents(d, runs).into_values().flatten() {
        for (pin, amps) in &flow.pins {
            let def = &d.def(pin.part).pins[pin.pin];
            let Some(max_amps) = def.max_amps.filter(|_| def.kind == PinKind::Passive) else { continue };
            let amps = amps.abs();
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
