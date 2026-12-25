//! The circuit of one design as C: tables and a solver for every cluster. The
//! equations and rules are in `rt/analog.md`.

mod follow;
mod plan;
mod solver;
mod tables;

pub(crate) use follow::followers;
pub(crate) use tables::{DRIVE_OHMS, PULL_OHMS};

use nihilo_ir::{Design, Diags, ElementKind, Fidelity};

/// Files of the runtime that do not depend on the design.
pub const FILES: &[(&str, &str)] = &[
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("circuit_tables.h", include_str!("../rt/circuit_tables.h")),
    ("circuit.c", include_str!("../rt/circuit.c")),
];

/// The fidelity for the final word on this circuit: `Exact`, unless it has a bridge with a coil or a motor
/// behind it. Such a converter makes half a million pulses in a second, and a second of it would take
/// a quarter of an hour. It depends on the circuit alone, so every machine judges in the same way.
pub fn final_word(d: &Design) -> Fidelity {
    if fastest_mean(d).is_some() { Fidelity::Fine } else { Fidelity::Exact }
}

/// Pulses in a second of two transistors whose gates a part drives: its firmware decides, and motors want so many.
const PAIR_HERTZ: f64 = 20e3;

/// Pulses in a second of the fastest bridge that goes by its mean in `Fast` and `Fine`, if there is one.
pub(crate) fn fastest_mean(d: &Design) -> Option<f64> {
    let plan = plan::Plan::of(d);
    let averaged = plan.elements.iter().filter(|e| e.kind == ElementKind::Bridge && e.choke.is_some());
    let hertz = averaged.map(|e| match e.pair {
        Some(_) => PAIR_HERTZ,
        None => plan.definition(e).params.get("hertz").copied().filter(|h| *h > 0.0).unwrap_or(PAIR_HERTZ),
    });
    hertz.max_by(f64::total_cmp)
}

/// One C file. The same text for designs that differ in values only.
pub fn source(d: &Design) -> Result<String, Diags> {
    Ok(tables::source(&plan::Plan::of(d)))
}
