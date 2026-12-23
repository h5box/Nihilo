use crate::Solid;
use crate::print::Bed;
use nihilo_geom::exact::Area;

/// A plate on one side of the board with everything that stands on it: floor or
/// lid, bed or clamp. Heights count from the surface of the board outwards, so
/// that both sides are built the same way.
pub struct Half {
    pub solid: Solid,
    pub below: bool,
    /// z of the surface of the board.
    pub face: f64,
    /// Heights of the two faces of the plate.
    pub inside: f64,
    pub outside: f64,
}

impl Half {
    pub fn z(&self, height: f64) -> f64 {
        if self.below { self.face - height } else { self.face + height }
    }

    pub fn height(&self, z: f64) -> f64 {
        if self.below { self.face - z } else { z - self.face }
    }

    pub fn span(&self, from: f64, to: f64) -> (f64, f64) {
        let (a, b) = (self.z(from), self.z(to));
        (a.min(b), a.max(b))
    }

    pub fn add(&mut self, from: f64, to: f64, area: &[Area]) {
        let (a, b) = self.span(from, to);
        self.solid.add(a, b, area);
    }

    pub fn cut(&mut self, from: f64, to: f64, area: &[Area]) {
        let (a, b) = self.span(from, to);
        self.solid.cut(a, b, area);
    }

    /// It is printed on its outer face.
    pub fn bed(&self) -> Bed {
        if self.below { Bed::Lowest } else { Bed::Highest }
    }
}
