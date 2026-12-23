//! Attacks a device the way the world will.

use crate::Watch;
use nihilo_ir::{Design, Diag, Diags, RedteamReport};
use nihilo_lang::Project;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedteamOptions {
    pub seed: u64,
    /// Names or categories of the attacks to run; all when empty.
    pub only: Vec<String>,
}

impl Default for RedteamOptions {
    fn default() -> Self {
        RedteamOptions { seed: 1, only: Vec::new() }
    }
}

pub fn redteam(_p: &Project, _d: &Design, _o: &RedteamOptions, _w: &mut Watch) -> Result<RedteamReport, Diags> {
    Err(Diag::error("S020", "the attacks are not built yet").into())
}
