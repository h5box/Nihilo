//! From the files a factory got back to a source: nets from copper and holes,
//! parts from placement list, part numbers and the shapes of the pads, meaning
//! from the registry. What cannot be known is asked, not guessed.

use nihilo_ir::{Diag, Diags};
use nihilo_lang::Registry;

/// A project that describes the same board.
#[derive(Clone, Debug, Default)]
pub struct Recovered {
    /// Files by path below the project directory.
    pub project: Vec<(String, Vec<u8>)>,
    /// What was assumed, and what is left to answer.
    pub notes: Diags,
}

/// `files` by name: Gerber, drill, BOM and placement files, alone or in archives.
pub fn decompile(_files: &[(String, Vec<u8>)], _registry: &Registry) -> Result<Recovered, Diags> {
    Err(Diag::error("D001", "reading boards back is not built yet").into())
}
