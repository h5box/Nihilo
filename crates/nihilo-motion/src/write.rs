//! Numbers in files for other programs.

use crate::model::Bodies;
use crate::space::Mass;
use nihilo_ir::Diag;
use nihilo_ir::math::Exact as _;

/// Twelve digits, which is more than anybody can measure and hides the noise of calculating.
pub fn short(x: f64) -> String {
    let x: f64 = format!("{x:.11e}").parse().unwrap_or(x);
    // No -0.
    (x + 0.0).to_string()
}

pub fn list(v: &[f64]) -> String {
    let largest = v.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    v.iter().map(|&x| short(if x.abs() < 1e-14 * largest { 0.0 } else { x })).collect::<Vec<_>>().join(" ")
}

/// MuJoCo and others take neither points nor lines nor nothing at all: those get the least that
/// changes nothing.
pub fn some_inertia(m: Mass) -> [f64; 6] {
    let mut i = m.inertia;
    let size = i[0] + i[1] + i[2];
    let whole = i[0] * (i[1] * i[2] - i[5] * i[5]) - i[3] * (i[3] * i[2] - i[5] * i[4]) + i[4] * (i[3] * i[5] - i[1] * i[4]);
    if whole <= 1e-9 * size.powi_(3) || whole < 1e-40 {
        i[..3].iter_mut().for_each(|x| *x += (1e-6 * size).max(1e-12));
    }
    i
}

/// Neither format knows springs at the corners of a link: whatever loads the file has rules of its own for what touches.
pub fn without_pads(b: &Bodies) -> Option<Diag> {
    let some = !b.pads.is_empty() || !b.blocks.is_empty();
    some.then(|| {
        let text = "the pads and the blocks that they touch were left out: this file only has the solids of the links";
        Diag::warning("B004", text).help("set friction and stiffness of what touches in the program that loads the file")
    })
}
