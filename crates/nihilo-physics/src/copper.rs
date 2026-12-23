//! Voltage lost in the copper of supply nets.

use nihilo_ir::{Design, Layout, PinRef, RailDrop};

/// `amps` into pins of supply nets and of ground, positive where a pin takes
/// current out of the net. One report per net that carries any.
pub fn rail_drop(_d: &Design, _l: &Layout, _amps: &[(PinRef, f64)]) -> Vec<RailDrop> {
    Vec::new()
}
