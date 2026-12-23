//! Base, lid and plungers around a board; see "Enclosure" in docs/FAB.md.

use crate::Solid;
use nihilo_ir::{Design, Diags, Layout};

#[derive(Clone, Debug)]
pub struct Enclosure {
    pub base: Solid,
    pub lid: Solid,
    /// `button-<refdes>`, one for every button below the lid.
    pub plungers: Vec<Solid>,
    pub screws: Screws,
}

/// What to buy to close it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screws {
    pub count: u32,
    /// 2.5 for M2.5.
    pub thread_mm: f64,
    pub length_mm: f64,
}

/// None when the source asks for none.
pub fn enclosure(_d: &Design, _l: &Layout) -> Result<Option<Enclosure>, Diags> {
    Ok(None)
}
