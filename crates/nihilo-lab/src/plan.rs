//! The production test: what it does, and which mistakes it finds.

use crate::Watch;
use nihilo_ir::{Coverage, Design, Diag, Diags, Layout, TestPlan};
use nihilo_lang::Project;
use nihilo_native::Firmware;

pub fn test_plan(_p: &Project, _d: &Design, _l: &Layout, _f: Option<&Firmware>, _w: &mut Watch) -> Result<TestPlan, Diags> {
    Err(Diag::error("S020", "the production test is not built yet").into())
}

pub fn coverage(
    _p: &Project,
    _d: &Design,
    _l: &Layout,
    _plan: &TestPlan,
    _f: Option<&Firmware>,
    _w: &mut Watch,
) -> Result<Coverage, Diags> {
    Err(Diag::error("S020", "the production test is not built yet").into())
}
