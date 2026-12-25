//! The circuit of one design as C: tables and a solver for every cluster. The
//! equations and rules are in `rt/analog.md`.

mod follow;
mod plan;
mod solver;
mod tables;

pub(crate) use follow::followers;
pub(crate) use tables::{DRIVE_OHMS, PULL_OHMS};

use nihilo_ir::{Design, Diags, PartId, PinKind};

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

/// Where the current of a part with a model enters it: at the supply that starts and stops the model,
/// or at the only one it has if it is there without a supply too, as a motor is.
pub fn fed_at(d: &Design, part: PartId) -> Option<usize> {
    let def = d.def(part);
    def.behavior.as_ref()?.supply.or_else(|| {
        let mut fed = (0..def.pins.len()).filter(|&i| def.pins[i].kind == PinKind::PowerIn);
        fed.next().filter(|_| fed.next().is_none())
    })
}
