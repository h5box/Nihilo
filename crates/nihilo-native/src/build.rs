//! From a design to an executable.

use crate::firmware::Firmware;
use nihilo_ir::{Design, Diag, Diags};
use nihilo_lang::Project;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Image {
    pub exe: PathBuf,
    /// Over everything that went into it.
    pub hash: String,
}

/// Firmware and simulator in one step.
pub fn build(p: &Project, d: &Design) -> Result<Image, Diags> {
    build_with(p, d, crate::build_firmware(p, d)?.as_ref())
}

/// `d` may be a damaged copy of the design the firmware was built for: a pin
/// without a net is an open joint, a part without any a missing part, an added
/// harness resistor of 50 mΩ a solder bridge. `Part::pins` and `Net::pins` are
/// changed together. Dangling nets and unpowered parts are fine here, and only
/// the board object is new.
pub fn build_with(_p: &Project, _d: &Design, _f: Option<&Firmware>) -> Result<Image, Diags> {
    Err(Diag::error("S020", "the simulator is not built yet").into())
}
