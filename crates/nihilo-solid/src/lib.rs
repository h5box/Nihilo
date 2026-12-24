//! Parts that carry load, from `nihilo_ir::solid::SolidSpec` to an exact solid: planes,
//! cylinders, cones, spheres and tori with exact edges, its mass, centre and inertia, and the
//! files for whoever makes it.

mod build;
pub mod gear;
mod kernel;
mod names;

pub use build::{Mass, Mesh, Solid, build};
