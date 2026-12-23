//! Translates a firmware image into C; see `rt/nh_cpu.h`.

use crate::firmware::Firmware;
use nihilo_ir::{Diag, Diags, McuInfo};

/// Files the translated code includes.
pub const FILES: &[(&str, &str)] = &[];

/// C files by name, which together define `nh_image`. `soc` is the symbol of the
/// SoC model.
pub fn translate(_f: &Firmware, _mcu: &McuInfo, _soc: &str) -> Result<Vec<(String, String)>, Diags> {
    Err(Diag::error("S020", "the translator is not built yet").into())
}
