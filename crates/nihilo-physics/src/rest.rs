//! How warm copper gets for good while a current flows, before anybody has solved the board.
//! docs/PHYSICS.md, "Tracks and vias by themselves", has the equations and what others measured.

use crate::air::{self, Cuboid, EMISSIVITY};
use crate::copper::{PLATING_MM, RESISTIVITY, warmer};
use crate::heat::{COPPER, LAMINATE_ACROSS, LAMINATE_ALONG};
use crate::pulse::Strip;
use nihilo_ir::math::Exact as _;
use std::f64::consts::PI;

const KELVIN: f64 = 273.15;
/// Metres along each edge of the board around a track. A smaller one gives more heat to the air
/// per square metre, and the heat of a track does not get farther than two or three centimetres.
const BOARD_M: f64 = 0.1;
/// Far beyond anything that exists: whoever is not at rest by then never is.
const ENDLESS_K: f64 = 1e5;

/// Watts per square metre and kelvin of the two faces of a level board together.
fn both_faces(kelvin: f64, room_c: f64, board_m: f64) -> f64 {
    let (warm, cold) = (room_c + KELVIN + kelvin, room_c + KELVIN);
    2.0 * (Cuboid::new(BOARD_M, BOARD_M, board_m).coefficient(warm, cold) + air::glow(EMISSIVITY, warm, cold))
}

/// The largest number below `most` of which `under` still holds, if it holds of all below that.
fn edge(most: f64, under: impl Fn(f64) -> bool) -> f64 {
    let (mut low, mut high) = (0.0, most);
    for _ in 0..80 {
        let middle = (low + high) / 2.0;
        if under(middle) { low = middle } else { high = middle }
    }
    high
}

impl Strip {
    /// Watts that a metre of it gives away when it is `kelvin` warmer than the room: through the
    /// laminate below, as [`Strip::after`] has it, and along the board to both sides, from where
    /// both faces give it to the air.
    fn gives(&self, kelvin: f64, room_c: f64) -> f64 {
        let (wide, thick) = (self.width_mm * 1e-3, self.board_mm * 1e-3);
        let stretch = (LAMINATE_ACROSS / LAMINATE_ALONG).sqrt();
        let near = stretch / (LAMINATE_ACROSS * PI) * (1.0 + 4.0 * thick / (wide * stretch)).ln_();
        let far = |board: f64| {
            let air = both_faces(board, room_c, thick);
            board * (air * wide + 2.0 * (air * LAMINATE_ALONG * thick).sqrt())
        };
        let board = edge(kelvin, |board| board + near * far(board) < kelvin);
        far(board)
    }

    /// Amperes that keep it `kelvin` warmer than the room.
    pub fn amps(&self, kelvin: f64, room_c: f64) -> f64 {
        let section = self.width_mm * self.copper_um * 1e-9;
        (self.gives(kelvin, room_c) * section / (RESISTIVITY * warmer(room_c + kelvin))).sqrt()
    }

    /// Kelvin by which `amps` warm it for good. Endless where it makes more heat with every kelvin
    /// than the board takes away.
    pub fn rise(&self, amps: f64, room_c: f64) -> f64 {
        if amps <= 0.0 {
            return 0.0;
        }
        if self.amps(ENDLESS_K, room_c) < amps {
            return f64::INFINITY;
        }
        edge(ENDLESS_K, |kelvin| self.amps(kelvin, room_c) < amps)
    }

    /// Millimetres of the same copper that `amps` make no more than `kelvin` warmer.
    pub fn width_for(&self, amps: f64, kelvin: f64, room_c: f64) -> f64 {
        const WIDEST_MM: f64 = 1e4;
        edge(WIDEST_MM, |width_mm| Strip { width_mm, ..*self }.amps(kelvin, room_c) < amps)
    }
}

/// The wall of a plated hole between two layers of copper, and that copper around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Barrel {
    pub drill_mm: f64,
    /// What the current passes along the hole.
    pub long_mm: f64,
    /// Of the thinner one of the two layers.
    pub copper_um: f64,
    pub board_mm: f64,
}

impl Barrel {
    /// Kelvin by which a watt in the wall warms its middle against copper farther away. The wall
    /// is cooled at both ends, and each half of the heat spreads in a layer until the board has
    /// given it away: a source in a sheet, `K0(x) = ln(2 / x) - 0.5772`.
    fn kelvin_per_watt(&self, room_c: f64) -> f64 {
        const USUAL_K: f64 = 10.0;
        let along = self.long_mm * 1e-3 / (8.0 * COPPER * self.section());
        let board = self.board_mm * 1e-3;
        let sheet = COPPER * self.copper_um * 1e-6 + LAMINATE_ALONG * board / 2.0;
        let reach = (sheet / (both_faces(USUAL_K, room_c, board) / 2.0)).sqrt();
        let radius = (self.drill_mm / 2.0 + PLATING_MM) * 1e-3;
        along + ((2.0 * reach / radius).ln_() - 0.5772) / (2.0 * PI * sheet) / 2.0
    }

    /// Square metres of its wall.
    fn section(&self) -> f64 {
        PI * (self.drill_mm + PLATING_MM) * PLATING_MM * 1e-6
    }

    pub fn amps(&self, kelvin: f64, room_c: f64) -> f64 {
        let ohms = RESISTIVITY * warmer(room_c + kelvin) * self.long_mm * 1e-3 / self.section();
        (kelvin / self.kelvin_per_watt(room_c) / ohms).sqrt()
    }

    /// Kelvin by which `amps` make it warmer than the copper around it. Endless where it makes
    /// more heat with every kelvin than that copper takes away.
    pub fn rise(&self, amps: f64, room_c: f64) -> f64 {
        if self.amps(ENDLESS_K, room_c) < amps { f64::INFINITY } else { edge(ENDLESS_K, |kelvin| self.amps(kelvin, room_c) < amps) }
    }
}
