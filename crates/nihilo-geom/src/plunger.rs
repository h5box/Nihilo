//! How large plungers are, which carry the press of a finger down to a button that
//! sits deep under the lid. The enclosure makes them, and the placer keeps the room
//! beside them free.
//!
//! Heights count from the surface of the board that the button stands on.

use nihilo_ir::{Design, Opening, OpeningKind, PartId};

/// Height of one step of what grows wider as it is printed.
pub const STEP_MM: f64 = 0.2;
/// A button this close to the outer face needs no plunger.
const NEAR_MM: f64 = 1.0;
/// How much thinner the shaft is than its hole.
pub const LOOSE_MM: f64 = 0.4;
/// Between plunger and button, and between collar and lid: a little play, so that
/// no error of the printer presses the button for good.
pub const REST_MM: f64 = 0.2;
const PLAY_MM: f64 = 0.1;
/// The collar keeps the plunger in: how far it reaches over the edge of the
/// hole, and how thick it is.
pub const COLLAR_MM: f64 = 1.0;
/// Way of the plunger until the button has given way, and more.
const TRAVEL_MM: f64 = 0.6;
/// Between the collar and what stands beside it.
pub const BESIDE_MM: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plunger {
    /// Diameter of the hole.
    pub hole: f64,
    /// Radii.
    pub shaft: f64,
    pub collar: f64,
    /// Its lower end, and the upper face of the collar.
    pub foot: f64,
    pub top: f64,
    /// How deep the lid gives way to the collar.
    pub pocket: f64,
    /// The collar grows out of the shaft in so many steps, the first at `start`.
    /// Below them the shaft has the radius `tip`.
    pub steps: usize,
    pub tip: f64,
    pub start: f64,
    /// From here on it is wider than the shaft.
    widens: f64,
}

impl Plunger {
    /// `None` for what is no button, for one that a finger reaches, and without an
    /// enclosure. Whether the case has room for it is another question.
    pub fn of(d: &Design, part: PartId, o: &Opening) -> Option<Plunger> {
        let spec = d.enclosure.as_ref()?;
        let inside = inside(d, d.is_below(part))?;
        let height = o.at_mm.2;
        if o.kind != OpeningKind::Button || inside + spec.wall_mm - height <= NEAR_MM {
            return None;
        }
        let hole = o.size_mm.0.min(o.size_mm.1);
        let (shaft, collar) = ((hole - LOOSE_MM) / 2.0, hole / 2.0 + COLLAR_MM);
        // Where lid and button are too close for the collar, a pocket takes it.
        let foot = height + REST_MM;
        let pocket = (foot + COLLAR_MM + PLAY_MM - inside).max(0.0);
        let top = inside + pocket - PLAY_MM;
        // The collar grows out of the shaft in steps, so that it prints standing on
        // its lower end. With little height for them the shaft is wider instead.
        let steps = ((collar - shaft) / STEP_MM).round().min(((top - foot - COLLAR_MM) / STEP_MM + 1e-6).floor());
        let tip = collar - steps * STEP_MM;
        // Where they start right above the foot, what is left goes to the collar.
        let short = tip > shaft + 1e-9;
        let start = if short { foot + STEP_MM } else { top - COLLAR_MM - steps * STEP_MM };
        let widens = if short { foot } else { start };
        Some(Plunger { hole, shaft, collar, foot, top, pocket, steps: steps as usize, tip, start, widens })
    }

    /// With so much free around its middle the collar holds, whatever stands there. It
    /// may do with less on one side.
    pub fn room(&self) -> f64 {
        self.hole / 2.0 + COLLAR_MM / 2.0 + BESIDE_MM
    }

    /// What ends below this height is never in its way, not even while it is pressed.
    pub fn clear_below(&self) -> f64 {
        self.widens - TRAVEL_MM - BESIDE_MM
    }
}

/// Height of the inner face of the lid, or of the floor below the board; `None`
/// without an enclosure.
pub fn inside(d: &Design, below: bool) -> Option<f64> {
    let spec = d.enclosure.as_ref()?;
    Some(if below { spec.below_mm } else { d.stack().above_mm + spec.above_mm })
}

/// How far apart the middles of two plungers have to be in the same half of the case:
/// they share the way from one to the other evenly.
pub fn apart(a: &Plunger, b: &Plunger) -> f64 {
    2.0 * a.room().max(b.room()) - BESIDE_MM
}
