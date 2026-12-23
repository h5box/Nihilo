//! What a finished board does beyond its circuit: warms up, loses voltage in its
//! copper, radiates. Steady-state and approximate; every number says on what it
//! rests.

mod air;
mod copper;
mod emissions;
mod heat;
mod judge;
mod network;
mod sheet;
#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod support;

pub use copper::{rail_drop, rail_drop_at};
pub use emissions::{edges, emissions};
pub use heat::{heat, heat_at};
pub use judge::findings;
