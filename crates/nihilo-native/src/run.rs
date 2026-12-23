//! Whole scenarios.

use crate::session::{RunOptions, Session};
use nihilo_ir::{Design, Diag, Scenario, SimReport};

/// `begin`, `run_until` its end, `finish`.
pub fn run_scenario(s: &mut Session, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<SimReport, Diag> {
    s.begin(d, sc, o)?;
    s.run_until(s.now() + sc.duration)?;
    s.finish()
}
