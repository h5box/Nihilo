//! What a board is pressed from: sheets of copper and what lies between them. The numbers
//! are those of the reference factory, <https://jlcpcb.com/impedance>, read on 2026-12-24.

use crate::{BoardSpec, Copper};

/// What insulates one layer of copper from the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dielectric {
    /// As the factory calls it: `core`, or the number of the glass cloth of a prepreg.
    pub material: &'static str,
    pub mm: f64,
    /// Permittivity against that of nothing.
    pub er: f64,
}

/// A build that the factory sells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stackup {
    pub name: &'static str,
    /// Thickness of the finished board, as it is sold.
    pub board_mm: f64,
    /// Copper of the layers inside, micrometres. Half an ounce, as it is left by etching.
    pub inner_um: f64,
    /// From the component side downwards, one less than there are layers of copper.
    pub between: &'static [Dielectric],
}

const fn core(mm: f64) -> Dielectric {
    Dielectric { material: "core", mm, er: 4.6 }
}

const P7628: f64 = 4.4;
const P3313: f64 = 4.1;
const P2116: f64 = 4.16;
const P1080: f64 = 3.91;

const fn prepreg(material: &'static str, mm: f64, er: f64) -> Dielectric {
    Dielectric { material, mm, er }
}

const fn build(name: &'static str, between: &'static [Dielectric]) -> Stackup {
    Stackup { name, board_mm: 1.6, inner_um: 15.2, between }
}

impl Stackup {
    /// Those known here. The first with so many layers is what the factory presses if
    /// nobody asks for another.
    pub const ALL: &[Stackup] = &[
        build("JLC04161H-7628", &[prepreg("7628", 0.2104, P7628), core(1.065), prepreg("7628", 0.2104, P7628)]),
        build("JLC04161H-3313", &[prepreg("3313", 0.0994, P3313), core(1.265), prepreg("3313", 0.0994, P3313)]),
        build("JLC04161H-2116", &[prepreg("2116", 0.1164, P2116), core(1.265), prepreg("2116", 0.1164, P2116)]),
        build("JLC04161H-1080", &[prepreg("1080", 0.0764, P1080), core(1.265), prepreg("1080", 0.0764, P1080)]),
        build(
            "JLC06161H-3313",
            &[prepreg("3313", 0.0994, P3313), core(0.55), prepreg("2116", 0.1088, P2116), core(0.55), prepreg("3313", 0.0994, P3313)],
        ),
        build(
            "JLC06161H-7628",
            &[prepreg("7628", 0.2104, P7628), core(0.4), prepreg("7628", 0.2028, P7628), core(0.4), prepreg("7628", 0.2104, P7628)],
        ),
    ];

    pub fn layers(&self) -> u8 {
        self.between.len() as u8 + 1
    }

    /// All that are sold with so many layers of copper, the usual one first.
    pub fn of(layers: u8) -> impl Iterator<Item = &'static Stackup> {
        Stackup::ALL.iter().filter(move |s| s.layers() == layers)
    }
}

/// Copper of the layers outside with which boards of more than two layers are sold.
pub const OUTER_COPPERS_UM: [f64; 2] = [35.0, 70.0];

impl BoardSpec {
    /// The build that was asked for, else the usual one. None with two layers: these are
    /// one sheet with copper on both sides.
    pub fn pressed(&self) -> Option<&'static Stackup> {
        let asked = self.stackup.as_deref();
        Stackup::of(self.layers).find(|s| asked.is_none_or(|name| s.name == name))
    }

    /// Whether the factory presses these boards without being asked for a build.
    pub fn is_usual_build(&self) -> bool {
        self.pressed() == Stackup::of(self.layers).next()
    }

    /// Thickness of a layer of copper, micrometres.
    pub fn copper_um_of(&self, layer: Copper) -> f64 {
        match (self.face(layer), self.pressed()) {
            (None, Some(s)) => s.inner_um,
            _ => self.copper_um,
        }
    }

    /// What insulates the layers from each other, from the component side downwards.
    pub fn dielectrics(&self) -> Vec<Dielectric> {
        /// FR4 of boards with two layers, <https://jlcpcb.com/capabilities/pcb-capabilities>.
        const SHEET_ER: f64 = 4.5;
        match self.pressed() {
            Some(s) => s.between.to_vec(),
            None => vec![Dielectric { material: "core", mm: (self.thickness_mm - 2e-3 * self.copper_um).max(0.0), er: SHEET_ER }],
        }
    }

    /// How deep the upper side of a layer of copper lies below that of the component side,
    /// millimetres.
    pub fn copper_depth_mm(&self, layer: Copper) -> f64 {
        let above = self.coppers().zip(self.dielectrics()).take(layer.index());
        above.map(|(c, d)| self.copper_um_of(c) * 1e-3 + d.mm).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names say how many layers and which thickness; sheets and copper add up to it.
    #[test]
    fn builds_are_as_thick_as_they_are_called() {
        for s in Stackup::ALL {
            assert_eq!(s.name[3..5].parse(), Ok(s.layers()), "{}", s.name);
            assert_eq!(s.name[5..7].parse::<f64>().unwrap() / 10.0, s.board_mm, "{}", s.name);
            let board = BoardSpec { layers: s.layers(), stackup: Some(s.name.into()), ..BoardSpec::default() };
            assert_eq!(board.pressed(), Some(s));
            let bottom = Copper(s.layers() - 1);
            // Without solder mask. The factory allows ten per cent of the thickness.
            let thick = board.copper_depth_mm(bottom) + board.copper_um_of(bottom) * 1e-3;
            assert!((thick - s.board_mm).abs() < 0.1 * s.board_mm, "{} is {thick} mm", s.name);
            let turned: Vec<_> = s.between.iter().rev().copied().collect();
            assert_eq!(turned, s.between, "{} would warp", s.name);
        }
    }

    #[test]
    fn a_board_knows_its_layers() {
        let two = BoardSpec::default();
        assert!(two.pressed().is_none() && two.is_usual_build());
        assert!((two.copper_depth_mm(Copper(1)) - 1.565).abs() < 1e-9);
        let four = BoardSpec { layers: 4, copper_um: 70.0, ..BoardSpec::default() };
        assert_eq!(four.pressed().unwrap().name, "JLC04161H-7628");
        assert_eq!([0, 1, 2, 3].map(|c| four.copper_um_of(Copper(c))), [70.0, 15.2, 15.2, 70.0]);
        assert!((four.copper_depth_mm(Copper(1)) - 0.2804).abs() < 1e-9);
        let thin = BoardSpec { stackup: Some("JLC04161H-3313".into()), ..four };
        assert!(!thin.is_usual_build() && (thin.copper_depth_mm(Copper(1)) - 0.1694).abs() < 1e-9);
    }
}
