//! Places parts, routes connections, pours ground, puts letters where there is
//! room.

mod letters;
mod place;
mod pour;
mod route;

pub use route::route;

use nihilo_ir::{Design, Diags, Layout};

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
pub fn layout(d: &Design, o: &LayoutOptions) -> Result<Layout, Diags> {
    let mut l = route(d, place::place(d, o.seed)?, o.seed);
    l.texts = letters::letters(d, &l);
    Ok(l)
}
