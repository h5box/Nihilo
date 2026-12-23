//! Texts on the silkscreen.

pub(crate) mod spots;

use nihilo_ir::{Design, Layout, SilkText};

/// The texts of a finished layout.
pub fn letters(d: &Design, l: &Layout) -> Vec<SilkText> {
    let _ = (d, l);
    Vec::new()
}
