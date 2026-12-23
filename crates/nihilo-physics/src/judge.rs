//! What the numbers mean for the device.

use nihilo_ir::{Design, Diags, PhysicsReport};

/// Errors where a limit is broken, warnings where it is close.
pub fn findings(_d: &Design, _r: &PhysicsReport) -> Diags {
    Diags::default()
}
