//! The fixture that holds a finished board on spring contacts while it is tested.

use crate::Solid;
use nihilo_ir::{Design, Diags, Layout, TestPlan};

/// The printed parts of the jig for the probes of `plan`.
pub fn jig(_d: &Design, _l: &Layout, _plan: &TestPlan) -> Result<Vec<Solid>, Diags> {
    Ok(Vec::new())
}
