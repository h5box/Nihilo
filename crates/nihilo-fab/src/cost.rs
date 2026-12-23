//! What one device costs at a quantity; the tables are in docs/FAB.md.

use nihilo_ir::{CostReport, Design, Layout};

/// `plastic_cm3`: volume of the printed parts of one device.
pub fn cost(_d: &Design, _l: &Layout, _plastic_cm3: f64, devices: u32) -> CostReport {
    CostReport { quantity: devices, ..CostReport::default() }
}
