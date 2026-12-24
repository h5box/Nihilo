//! The circuit of one design as C: tables and a solver for every cluster. The
//! equations and rules are in `rt/analog.md`.

mod plan;
mod solver;
mod tables;

pub(crate) use tables::{DRIVE_OHMS, PULL_OHMS};

use nihilo_ir::{Design, Diag, Diags};

/// Files of the runtime that do not depend on the design.
pub const FILES: &[(&str, &str)] = &[
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("circuit_tables.h", include_str!("../rt/circuit_tables.h")),
    ("circuit.c", include_str!("../rt/circuit.c")),
];

/// One C file. The same text for designs that differ in values only.
pub fn source(d: &Design) -> Result<String, Diags> {
    let mut missing = Diags::default();
    for p in &d.parts {
        for e in p.elements.iter().filter(|e| solver::is_missing(e.kind)) {
            let text = format!("{}.{} is a `{}`, which the simulation cannot compute yet", p.path, e.name, e.kind.name());
            let help = "leave the element out of the model until then, or simulate a device without this part";
            missing.push(Diag::error("S014", text).about(&p.path).help(help));
        }
    }
    if missing.has_errors() {
        return Err(missing);
    }
    Ok(tables::source(&plan::Plan::of(d)))
}
