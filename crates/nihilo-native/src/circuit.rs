//! The circuit of one design as C: tables and a solver for every cluster. The
//! equations and rules are in `rt/analog.md`.

use nihilo_ir::{Design, Diag, Diags};

/// Files of the runtime that do not depend on the design.
pub const FILES: &[(&str, &str)] = &[];

/// One C file. The same text for designs that differ in values only.
pub fn source(_d: &Design) -> Result<String, Diags> {
    Err(Diag::error("S020", "the circuit solver is not built yet").into())
}
