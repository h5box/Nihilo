//! Result of placement and routing. Board coordinates: millimetres, lower-left
//! corner of the outline at (0, 0), y up, seen from the component side.

use crate::{CplFrame, Footprint, NetId, Pad, PadKind, PartId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Top,
    Bottom,
}

impl Layer {
    pub const ALL: [Layer; 2] = [Layer::Top, Layer::Bottom];
    pub fn other(self) -> Layer {
        match self {
            Layer::Top => Layer::Bottom,
            Layer::Bottom => Layer::Top,
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// One per real part, ascending by `part`.
    pub placements: Vec<Placement>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub pours: Vec<Pour>,
    pub texts: Vec<SilkText>,
    /// Connections the router could not make. Empty for a usable layout.
    pub unrouted: Vec<Unrouted>,
}

impl Layout {
    pub fn placement(&self, part: PartId) -> Option<&Placement> {
        self.placements.binary_search_by_key(&part, |p| p.part).ok().map(|i| &self.placements[i])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub part: PartId,
    pub x_mm: f64,
    pub y_mm: f64,
    /// Counter-clockwise, seen from the component side of the board.
    pub rot_deg: f64,
    pub layer: Layer,
}

/// Straight copper segment with round ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub net: NetId,
    pub layer: Layer,
    pub width_mm: f64,
    pub from: (f64, f64),
    pub to: (f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Via {
    pub net: NetId,
    pub x_mm: f64,
    pub y_mm: f64,
    pub drill_mm: f64,
    pub diameter_mm: f64,
}

/// Filled copper area, already clear of everything that belongs to other nets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pour {
    pub net: NetId,
    pub layer: Layer,
    pub polygons: Vec<Polygon>,
}

/// A reference designator or a [`BoardText`](crate::BoardText) in its final
/// place, `silk_text_mm` high.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SilkText {
    pub text: String,
    /// Read from this side.
    pub layer: Layer,
    /// Centre of the text.
    pub x_mm: f64,
    pub y_mm: f64,
    /// Counter-clockwise, seen from the component side, as for a part.
    pub rot_deg: f64,
}

/// Outer ring counter-clockwise, holes clockwise. Rings do not repeat their first point
/// at the end. They may touch themselves or each other in single points: whoever needs
/// contours that do not has to split them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Polygon {
    pub outer: Vec<(f64, f64)>,
    pub holes: Vec<Vec<(f64, f64)>>,
}

impl From<Vec<(f64, f64)>> for Polygon {
    fn from(outer: Vec<(f64, f64)>) -> Polygon {
        Polygon { outer, holes: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unrouted {
    pub net: NetId,
    pub from: (f64, f64),
    pub to: (f64, f64),
}

impl Placement {
    /// Maps a point from the footprint's frame to the board. Parts on the
    /// bottom are mirrored in x before they are rotated, as if the board were
    /// turned over around its vertical axis.
    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let x = if self.layer == Layer::Bottom { -x } else { x };
        let (s, c) = sin_cos_deg(self.rot_deg);
        (self.x_mm + c * x - s * y, self.y_mm + s * x + c * y)
    }

    /// Pads of `fp` in board coordinates. `w` and `h` stay in the pad's own
    /// frame; the third value is the pad's rotation on the board.
    pub fn pads<'a>(&'a self, fp: &'a Footprint) -> impl Iterator<Item = (&'a Pad, (f64, f64), f64)> + 'a {
        fp.pads.iter().map(move |p| (p, self.apply((p.x, p.y)), self.rot_deg))
    }

    /// Position and angle for the assembler's placement list, `Mid X`, `Mid Y` and
    /// `Rotation`: seen from the component side, counter-clockwise, 0..360.
    pub fn cpl(&self, frame: &CplFrame) -> (f64, f64, f64) {
        let (x, y) = self.apply((frame.x_mm, frame.y_mm));
        let turn = if self.layer == Layer::Bottom { -self.rot_deg } else { self.rot_deg };
        (x, y, (turn + frame.rot_deg).rem_euclid(360.0))
    }

    /// Layers on which a pad of this placement has copper.
    pub fn pad_layers(&self, pad: &Pad) -> &'static [Layer] {
        match (pad.kind, self.layer) {
            (PadKind::Smd, Layer::Top) => &[Layer::Top],
            (PadKind::Smd, Layer::Bottom) => &[Layer::Bottom],
            (PadKind::Tht | PadKind::Via, _) => &Layer::ALL,
            (PadKind::Npth, _) => &[],
        }
    }
}

/// Exact for multiples of 90°, which is what placement mostly uses.
pub fn sin_cos_deg(deg: f64) -> (f64, f64) {
    let d = deg.rem_euclid(360.0);
    if d == 0.0 {
        (0.0, 1.0)
    } else if d == 90.0 {
        (1.0, 0.0)
    } else if d == 180.0 {
        (0.0, -1.0)
    } else if d == 270.0 {
        (-1.0, 0.0)
    } else {
        d.to_radians().sin_cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_rotates_and_mirrors() {
        let top = Placement { part: 0, x_mm: 10.0, y_mm: 20.0, rot_deg: 90.0, layer: Layer::Top };
        assert_eq!(top.apply((1.0, 0.0)), (10.0, 21.0));
        let bottom = Placement { layer: Layer::Bottom, rot_deg: 0.0, ..top };
        assert_eq!(bottom.apply((1.0, 2.0)), (9.0, 22.0));
    }

    /// The angles agree with what KiCad 7 and the assembler's preview make of a
    /// part turned over.
    #[test]
    fn placement_list() {
        let top = Placement { part: 0, x_mm: 10.0, y_mm: 20.0, rot_deg: 90.0, layer: Layer::Top };
        let socket = CplFrame { y_mm: 1.4, ..Default::default() };
        assert_eq!(top.cpl(&socket), (8.6, 20.0, 90.0));
        assert_eq!(top.cpl(&CplFrame { rot_deg: 270.0, ..Default::default() }).2, 0.0);
        let bottom = Placement { layer: Layer::Bottom, ..top };
        assert_eq!(bottom.cpl(&CplFrame::default()).2, 270.0);
        assert_eq!(bottom.cpl(&CplFrame { rot_deg: 180.0, ..Default::default() }).2, 90.0);
    }
}
