//! Measures a finished layout against the rules of docs/FAB.md. Shares nothing
//! with the router but the geometry.

pub mod keepout;
pub mod sound;

use nihilo_ir::{Design, Diags, Layout};

pub fn drc(d: &Design, l: &Layout) -> Diags {
    let (_, out) = sound::sound(d, l);
    out
}
