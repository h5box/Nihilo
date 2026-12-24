//! Bridges, motors and what goes with them, against ngspice and against formulas.

#[path = "circuit/bench.rs"]
#[allow(dead_code)]
mod bench;

use bench::*;
use nihilo_ir::ElementKind::*;

/// What has a name and no equations is refused, with the name of the part.
#[test]
fn what_is_not_known_yet_is_refused() {
    let mut b = Bench::new();
    b.supply("V24", 24.0).source("source", "V24", 24.0, 0.1);
    b.element("amp", Opamp, &["A", "GND", "OUT", "V24", "GND"], &[("gbw", 1e6)]);
    let said = nihilo_native::circuit::source(&b.design).unwrap_err();
    assert_eq!(said.0.iter().map(|d| (d.code.as_str(), d.subject[0].as_str())).collect::<Vec<_>>(), [("S014", "amp")]);
}
