//! Searches the variants the source allows for those that no other beats.

use crate::Watch;
use nihilo_ir::{Design, Diag, Diags, EvolveReport};
use nihilo_lang::Project;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvolveOptions {
    pub seed: u64,
    /// How many variants to simulate at most.
    pub budget: usize,
}

impl Default for EvolveOptions {
    fn default() -> Self {
        EvolveOptions { seed: 1, budget: 200 }
    }
}

pub fn evolve(_p: &Project, _d: &Design, _o: &EvolveOptions, _w: &mut Watch) -> Result<EvolveReport, Diags> {
    Err(Diag::error("S020", "the search is not built yet").into())
}
