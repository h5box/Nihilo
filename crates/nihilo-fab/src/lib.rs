//! From a design to a board: placement, routing, design rules, factory files,
//! cost. The rules and formats are in docs/FAB.md.

mod assembly;
mod cost;
mod drc;
mod drill;
mod gerber;
mod kicad;
mod layout;
mod zip;

pub use assembly::order_sheet;
pub use cost::cost;
pub use drc::drc;
pub use kicad::kicad_project;
pub use layout::{LayoutOptions, layout, route};

use nihilo_ir::{Design, Layout};

/// Board files, their archive, and the lists for assembly and purchase, by path
/// below `electronics/`.
pub fn factory_files(_d: &Design, _l: &Layout) -> Vec<(String, Vec<u8>)> {
    Vec::new()
}
