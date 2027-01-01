//! What a finished board does beyond its circuit: warms up, loses voltage in its
//! copper, radiates. Steady-state and approximate; every number says on what it
//! rests.
#![deny(clippy::disallowed_methods)]

mod air;
mod antenna;
mod contact;
mod copper;
mod emissions;
mod heat;
mod hotloop;
mod inductance;
mod judge;
mod load;
pub mod losses;
pub mod motor;
mod network;
mod own;
pub mod pulse;
pub mod rest;
mod returns;
mod sheet;
mod shunt;
mod signal;
pub mod spacing;
mod stack;
mod wind;

#[cfg(test)]
extern crate self as nihilo_physics;
#[cfg(test)]
#[path = "../tests/support/mod.rs"]
mod support;

pub use contact::contacts;
pub use copper::{
    CELL_MM as RAIL_CELL_MM, CopperHeat, NetCopper, copper_heat, copper_heat_at, copper_heat_in, copper_heat_once, drop_in, rail_drop,
    rail_drop_at, rails, warmed, warmed_by, warmest_everywhere,
};
pub use emissions::emissions;
pub use heat::{Heats, Warmer, endurance, heat, heat_after, heat_at, heat_with};
pub use hotloop::hot_loops;
pub use judge::{demands, findings, lasting_amps, lasting_loads, overloaded_contacts, time};
pub use load::{Growing, Once, from_nowhere, growing, lasting_watts, seldom, stated, watts};
pub use own::{OwnWarmth, has_thermometer, own_warmth};
pub use shunt::shunts;
pub use signal::edges;
pub use spacing::{spacings, volts_between};
pub use wind::{Warmth, warmth};
