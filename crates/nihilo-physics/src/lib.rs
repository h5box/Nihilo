//! What a finished board does beyond its circuit: warms up, loses voltage in its
//! copper, radiates. Steady-state and approximate; every number says on what it
//! rests.

mod copper;
mod emissions;
mod heat;
mod judge;
mod load;

pub use copper::rail_drop;
pub use emissions::{edges, emissions};
pub use heat::heat;
pub use judge::findings;
pub use load::{supply_amps, watts};
