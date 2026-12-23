//! From factory files back to a source.

mod board;
mod drills;
pub mod excellon;
mod geometry;
pub mod gerber;
mod intake;
mod lands;
mod layers;
mod locate;
mod names;
mod nets;
mod outline;
mod tables;
mod text;
mod values;

pub use board::Board;

use nihilo_ir::{Diag, Diags};
use nihilo_lang::Registry;

#[derive(Clone, Debug, Default)]
pub struct Recovered {
    /// Files by path below the project directory.
    pub project: Vec<(String, Vec<u8>)>,
    /// What was assumed, and what is left to answer.
    pub notes: Diags,
}

/// `files` by name: Gerber, drill, BOM and placement files, alone or in archives.
pub fn decompile(files: &[(String, Vec<u8>)], _registry: &Registry) -> Result<Recovered, Diags> {
    let (_files, _notes) = intake::take(files);
    Err(Diag::error("D001", "reading boards back is not built yet").into())
}
