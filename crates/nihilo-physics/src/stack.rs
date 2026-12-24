//! Where the layers of copper lie in the board and how thick they are.

use nihilo_ir::BoardSpec;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foil {
    /// Laminate between it and the component side. The foils themselves count as thin: with
    /// theirs the way from one to the next would be up to a tenth longer.
    pub depth_mm: f64,
    pub um: f64,
}

impl Foil {
    pub fn mm(&self) -> f64 {
        self.um * 1e-3
    }
}

/// From the component side downwards. Two layers are apart by the thickness of the board.
pub fn foils(b: &BoardSpec) -> Vec<Foil> {
    let gaps: Vec<f64> = b.pressed().map_or_else(|| vec![b.thickness_mm], |s| s.between.iter().map(|d| d.mm).collect());
    let depths = std::iter::once(0.0).chain(gaps.iter().scan(0.0, |sum, gap| {
        *sum += gap;
        Some(*sum)
    }));
    b.coppers().zip(depths).map(|(layer, depth_mm)| Foil { depth_mm, um: b.copper_um_of(layer) }).collect()
}
