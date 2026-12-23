//! Places parts, routes connections, pours ground, puts letters where there is
//! room.

use nihilo_ir::{Design, Diag, Diags, Layout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutOptions {
    pub seed: u64,
    /// How many complete attempts to compare.
    pub effort: u32,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        LayoutOptions { seed: 1, effort: 8 }
    }
}

/// Fails only when the parts do not fit. Connections it cannot make are listed
/// in `unrouted`.
pub fn layout(_d: &Design, _o: &LayoutOptions) -> Result<Layout, Diags> {
    Err(Diag::error("F001", "the placer is not built yet").into())
}
