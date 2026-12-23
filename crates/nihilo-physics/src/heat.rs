//! Temperatures of board and parts.

use nihilo_ir::{Design, Layout, ThermalReport};

/// Steady state. `watts` per part, by id.
pub fn heat(_d: &Design, _l: &Layout, _watts: &[f64], ambient_c: f64) -> ThermalReport {
    ThermalReport {
        ambient_c,
        inside_c: ambient_c,
        cell_mm: 1.0,
        columns: 0,
        rows: 0,
        board_c: Vec::new(),
        parts: Vec::new(),
        imbalance: 0.0,
    }
}
