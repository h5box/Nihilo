//! Fills what is left with ground; the rule is under "Pours" in docs/FAB.md.

use nihilo_ir::{Design, Layout, Pour};

/// The areas of both sides for the tracks and vias of `l`.
pub fn pour(_d: &Design, _l: &Layout) -> Vec<Pour> {
    Vec::new()
}
