//! Hardware IR.
//!
//! Every stage of the compiler talks to the others through the types in this
//! crate: the language front end produces a [`Design`], the physical back end
//! adds a [`Layout`], and everything a stage wants to complain about is a
//! [`Diag`]. Electrical values are SI base units (`f64`); geometry is in
//! millimetres and every such field says so with an `_mm` suffix.
#![deny(clippy::disallowed_methods)]

pub mod assembly;
pub mod base64;
mod board_h;
mod bom;
pub mod bus;
mod color;
mod cuts;
mod design;
mod diag;
pub mod gear;
mod layout;
mod loose;
pub mod machine;
mod magnet;
pub mod math;
mod part;
mod plastic;
mod report;
mod safety;
mod scenario;
pub mod series;
pub mod sheet;
pub mod solid;
mod stackup;
mod units;

pub use board_h::*;
pub use bom::natural;
pub use color::*;
pub use cuts::*;
pub use design::*;
pub use diag::*;
pub use layout::*;
pub use loose::*;
pub use magnet::*;
pub use part::*;
pub use plastic::*;
pub use report::*;
pub use safety::*;
pub use scenario::*;
pub use stackup::*;
pub use units::*;
