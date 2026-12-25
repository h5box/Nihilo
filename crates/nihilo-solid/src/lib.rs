//! Parts that carry load, from `nihilo_ir::solid::SolidSpec` to an exact solid: planes,
//! cylinders, cones, spheres and tori with exact edges, its mass, centre and inertia, and the
//! files for whoever makes it.
#![deny(clippy::disallowed_methods)]

mod assembly;
mod build;
mod cover;
mod drawn;
mod fem;
pub mod gear;
mod hard;
mod kernel;
mod making;
mod names;
mod rays;
mod screws;
mod sheet;
mod strength;

pub use assembly::{Assembled, Done, First, List, Piece, assemble, device};
pub use build::{Group, Mass, Mesh, Solid, build};
pub use cover::Out;
pub use hard::{Bar, Common, Hard, Shared};
pub use making::judge;
pub use screws::{ScrewsHold, Weakest};
pub use sheet::{Blank, blank};
pub use strength::{Holds, strength};
