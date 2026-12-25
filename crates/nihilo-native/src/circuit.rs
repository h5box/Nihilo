//! The circuit of one design as C: tables and a solver for every cluster. The
//! equations and rules are in `rt/analog.md`.

mod follow;
mod plan;
mod solver;
mod tables;

pub(crate) use follow::followers;
pub(crate) use tables::{DRIVE_OHMS, PULL_OHMS};

use nihilo_ir::{Design, Diags};

/// Files of the runtime that do not depend on the design.
pub const FILES: &[(&str, &str)] = &[
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("circuit_tables.h", include_str!("../rt/circuit_tables.h")),
    ("circuit.c", include_str!("../rt/circuit.c")),
];

/// One C file. The same text for designs that differ in values only.
pub fn source(d: &Design) -> Result<String, Diags> {
    Ok(tables::source(&plan::Plan::of(d)))
}
