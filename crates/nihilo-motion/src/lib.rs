//! Bodies, joints and what moves them. The engine itself is `rt/nh_bodies.c` of the simulator;
//! here are the machine as data, descriptions of robots in and out, and the geometry of motion.
//! See docs/ARCHITECTURE.md.
#![deny(clippy::disallowed_methods)]

pub mod chain;
pub mod film;
pub mod identify;
pub mod machine;
pub mod mjcf;
pub mod model;
pub mod reach;
mod read;
pub mod reduced;
pub mod servo;
pub mod space;
pub mod thin;
pub mod touch;
pub mod urdf;
pub mod watch;
pub mod watched;
mod write;
pub mod xml;

pub use chain::Apart;
pub use film::{Film, Quantity};
pub use model::*;
pub use reach::{Found, Goal, Hold, Reach, Way};
pub use reduced::Reduced;
pub use space::{Mass, Pose, Turn};
pub use touch::{Clash, Touch};

/// The arm SO-101 of The Robot Studio, see `models/README.md`.
pub const SO101: &str = include_str!("../models/so101.xml");
