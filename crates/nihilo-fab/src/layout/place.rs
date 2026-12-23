//! Finds a place for every part.

use nihilo_ir::{Design, Diag, Diags, Placement};

/// One placement per real part, ascending by part.
pub fn place(_d: &Design, _seed: u64) -> Result<Vec<Placement>, Diags> {
    Err(Diag::error("F001", "the placer is not built yet").into())
}
