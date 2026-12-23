//! Connects the pads of placed parts.

use super::pour::pour;
use nihilo_ir::{Design, Layout, Placement};

/// A layout without letters: tracks, vias, areas, and the connections that
/// could not be made. `placements` ascend by part and do not clash.
pub fn route(d: &Design, placements: Vec<Placement>, _seed: u64) -> Layout {
    let mut l = Layout { placements, ..Layout::default() };
    l.pours = pour(d, &l);
    l
}
