//! Where the layers of copper lie in the board and how thick they are.

use nihilo_ir::BoardSpec;

/// Foil inside a board of the reference factory: half an ounce after etching.
const INNER_UM: f64 = 15.2;
/// Its usual build with four and six layers, "7628": laminate below the outer copper, and the
/// two between the four inner layers of six, which leave the rest to the middle one.
const PREPREG_MM: f64 = 0.2104;
const CORE_MM: f64 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foil {
    /// Below the component side.
    pub depth_mm: f64,
    pub um: f64,
}

impl Foil {
    pub fn mm(&self) -> f64 {
        self.um * 1e-3
    }
}

/// From the component side downwards.
pub fn foils(b: &BoardSpec) -> Vec<Foil> {
    let whole = b.thickness_mm;
    let outer = |depth_mm| Foil { depth_mm, um: b.copper_um };
    let inner = |depth_mm| Foil { depth_mm, um: INNER_UM };
    let last = usize::from(b.layers.max(2)) - 1;
    let depth = |i: usize| match (last, i) {
        (_, 0) => 0.0,
        (_, i) if i == last => whole,
        (3 | 5, 1) => PREPREG_MM,
        (3 | 5, i) if i + 1 == last => whole - PREPREG_MM,
        (5, 2) => PREPREG_MM + CORE_MM,
        (5, 3) => whole - PREPREG_MM - CORE_MM,
        (last, i) => whole * i as f64 / last as f64,
    };
    (0..=last).map(|i| if i == 0 || i == last { outer(depth(i)) } else { inner(depth(i)) }).collect()
}
