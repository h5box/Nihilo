//! Edges of signals, and what they radiate.

use nihilo_ir::{Design, EdgeReport, EmissionReport, Layout, SimReport};

/// From the slowest edges and worst levels of the runs.
pub fn edges(_d: &Design, _runs: &[SimReport]) -> Vec<EdgeReport> {
    Vec::new()
}

pub fn emissions(_d: &Design, _l: &Layout, _runs: &[SimReport]) -> Vec<EmissionReport> {
    Vec::new()
}
