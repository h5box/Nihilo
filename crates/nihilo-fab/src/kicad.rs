//! The board as a KiCad 7 project, to look at, to check again, to go on with.

use nihilo_ir::{Design, Layout};

/// `<name>.kicad_pcb` and, with our rules, `<name>.kicad_pro`.
pub fn kicad_project(_d: &Design, _l: &Layout) -> Vec<(String, Vec<u8>)> {
    Vec::new()
}
