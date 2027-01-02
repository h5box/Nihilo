//! Result of placement and routing. Board coordinates: millimetres, lower-left
//! corner of the outline at (0, 0), y up, seen from the component side.

use crate::math::Exact as _;
use crate::{BoardSpec, CplFrame, Footprint, NetId, Pad, PadKind, PartId};
use serde::{Deserialize, Serialize};

/// The side of the board on which a part stands, a letter is printed or a mask opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Top,
    Bottom,
}

impl Face {
    pub const ALL: [Face; 2] = [Face::Top, Face::Bottom];
    pub fn other(self) -> Face {
        match self {
            Face::Top => Face::Bottom,
            Face::Bottom => Face::Top,
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
}

/// So far apart, middle to middle, stand two spring contacts (P75) of a test jig on the same side.
pub const CONTACTS_APART_MM: f64 = 2.4;

/// A layer of copper, counted from the component side downwards. Which one is the last
/// only the board knows: [`BoardSpec::copper`], [`BoardSpec::face`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Copper(pub u8);

impl Copper {
    pub const TOP: Copper = Copper(0);
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

impl BoardSpec {
    /// Every layer of copper, from the component side downwards.
    pub fn coppers(&self) -> impl DoubleEndedIterator<Item = Copper> + ExactSizeIterator + Clone + use<> {
        (0..self.layers).map(Copper)
    }

    /// The layer of copper that lies on this side of the board.
    pub fn copper(&self, face: Face) -> Copper {
        match face {
            Face::Top => Copper::TOP,
            Face::Bottom => Copper(self.layers.saturating_sub(1)),
        }
    }

    /// The side on which a layer of copper lies, none for one inside.
    pub fn face(&self, copper: Copper) -> Option<Face> {
        Face::ALL.into_iter().find(|f| self.copper(*f) == copper)
    }

    /// What reports call a layer of copper.
    pub fn copper_name(&self, copper: Copper) -> CopperName {
        self.face(copper).map_or(CopperName::Inner(copper.0), CopperName::from)
    }
}

/// A layer of copper as reports name it, for readers that do not know how many the board
/// has: `top`, `in1`, `in2`, `bottom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum CopperName {
    Top,
    /// Counted like [`Copper`]: the first one inside is 1.
    Inner(u8),
    Bottom,
}

impl From<Face> for CopperName {
    fn from(face: Face) -> CopperName {
        match face {
            Face::Top => CopperName::Top,
            Face::Bottom => CopperName::Bottom,
        }
    }
}

impl From<CopperName> for String {
    fn from(name: CopperName) -> String {
        match name {
            CopperName::Top => "top".into(),
            CopperName::Inner(n) => format!("in{n}"),
            CopperName::Bottom => "bottom".into(),
        }
    }
}

impl TryFrom<String> for CopperName {
    type Error = String;
    fn try_from(s: String) -> Result<CopperName, String> {
        match (s.as_str(), s.strip_prefix("in").and_then(|n| n.parse().ok())) {
            ("top", _) => Ok(CopperName::Top),
            ("bottom", _) => Ok(CopperName::Bottom),
            (_, Some(n)) => Ok(CopperName::Inner(n)),
            _ => Err(format!("`{s}` is no layer of copper")),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// One per real part, ascending by `part`.
    pub placements: Vec<Placement>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// Bare copper outside, for the contacts of a jig.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spots: Vec<Spot>,
    pub pours: Vec<Pour>,
    pub texts: Vec<SilkText>,
    /// Connections the router could not make. Empty for a usable layout.
    pub unrouted: Vec<Unrouted>,
    #[serde(default, skip_serializing_if = "Filling::is_empty")]
    pub filling: Filling,
}

/// What the areas took their shape from beyond what is on the board: with it they can be filled anew. Nothing of it is made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Filling {
    /// Tracks that lay there first, and were taken away once the areas joined the same. One without length was the copper of a via.
    pub under: Vec<Track>,
    /// Nets that had the first choice of room.
    pub first: Vec<NetId>,
    pub cuts: Vec<Neck>,
    /// So many of the vias, the last ones, came when the areas were there already, with the tracks that end on them.
    pub late: usize,
}

/// A place where a narrow piece of an area was taken out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Neck {
    pub net: NetId,
    pub layer: Copper,
    pub x_mm: f64,
    pub y_mm: f64,
}

impl Filling {
    pub fn is_empty(&self) -> bool {
        self.under.is_empty() && self.first.is_empty() && self.cuts.is_empty() && self.late == 0
    }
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
    pub face: Face,
}

/// Straight copper segment with round ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub net: NetId,
    pub layer: Copper,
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

/// A round piece of copper that no mask covers, and that no part stands on: a jig touches the net there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub net: NetId,
    pub face: Face,
    pub x_mm: f64,
    pub y_mm: f64,
    pub diameter_mm: f64,
}

/// Filled copper area, already clear of everything that belongs to other nets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pour {
    pub net: NetId,
    pub layer: Copper,
    pub polygons: Vec<Polygon>,
}

/// A reference designator or a [`BoardText`](crate::BoardText) in its final
/// place, `silk_text_mm` high.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SilkText {
    pub text: String,
    /// Read from this side.
    pub face: Face,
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
    /// What stood in the way, if the router told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obstacle: Option<Obstacle>,
}

/// Where the way of a missing connection that would disturb others least first meets them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Obstacle {
    /// All nets on that way, in order. None if no way leads out between pads, holes, keep-outs and
    /// the edge, whoever gives way.
    pub nets: Vec<NetId>,
    pub layer: Option<Copper>,
    pub at: (f64, f64),
}

impl Unrouted {
    pub fn new(net: NetId, from: (f64, f64), to: (f64, f64)) -> Unrouted {
        Unrouted { net, from, to, obstacle: None }
    }
}

impl Placement {
    /// Maps a point from the footprint's frame to the board. Parts on the
    /// bottom are mirrored in x before they are rotated, as if the board were
    /// turned over around its vertical axis.
    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let x = if self.face == Face::Bottom { -x } else { x };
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
        let turn = if self.face == Face::Bottom { -self.rot_deg } else { self.rot_deg };
        (x, y, (turn + frame.rot_deg).rem_euclid(360.0))
    }

    /// Sides of the board on which a pad of this placement has copper.
    pub fn pad_faces(&self, pad: &Pad) -> &'static [Face] {
        match (pad.kind, self.face) {
            (PadKind::Smd, Face::Top) => &[Face::Top],
            (PadKind::Smd, Face::Bottom) => &[Face::Bottom],
            (PadKind::Tht | PadKind::Via, _) => &Face::ALL,
            (PadKind::Npth, _) => &[],
        }
    }

    /// Whether a pad of this placement has copper in that layer. A pad with a hole has
    /// some in every one.
    pub fn has_copper(&self, pad: &Pad, board: &BoardSpec, copper: Copper) -> bool {
        match pad.kind {
            PadKind::Smd => board.copper(self.face) == copper,
            PadKind::Tht | PadKind::Via => copper.0 < board.layers,
            PadKind::Npth => false,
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
        d.to_radians().sin_cos_()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_rotates_and_mirrors() {
        let top = Placement { part: 0, x_mm: 10.0, y_mm: 20.0, rot_deg: 90.0, face: Face::Top };
        assert_eq!(top.apply((1.0, 0.0)), (10.0, 21.0));
        let bottom = Placement { face: Face::Bottom, rot_deg: 0.0, ..top };
        assert_eq!(bottom.apply((1.0, 2.0)), (9.0, 22.0));
    }

    #[test]
    fn copper_is_counted_from_the_component_side() {
        let four = BoardSpec { layers: 4, ..BoardSpec::default() };
        let names: Vec<String> = four.coppers().map(|c| four.copper_name(c).into()).collect();
        assert_eq!(names, ["top", "in1", "in2", "bottom"]);
        for c in four.coppers() {
            assert_eq!(CopperName::try_from(String::from(four.copper_name(c))), Ok(four.copper_name(c)));
        }
        assert_eq!(Face::ALL.map(|f| four.copper(f)), [Copper(0), Copper(3)]);
        assert_eq!(Face::ALL.map(|f| BoardSpec::default().copper(f)), [Copper(0), Copper(1)]);
        assert_eq!(four.coppers().map(|c| four.face(c)).collect::<Vec<_>>(), [Some(Face::Top), None, None, Some(Face::Bottom)]);
    }

    /// The angles agree with what KiCad 7 and the assembler's preview make of a
    /// part turned over.
    #[test]
    fn placement_list() {
        let top = Placement { part: 0, x_mm: 10.0, y_mm: 20.0, rot_deg: 90.0, face: Face::Top };
        let socket = CplFrame { y_mm: 1.4, ..Default::default() };
        assert_eq!(top.cpl(&socket), (8.6, 20.0, 90.0));
        assert_eq!(top.cpl(&CplFrame { rot_deg: 270.0, ..Default::default() }).2, 0.0);
        let bottom = Placement { face: Face::Bottom, ..top };
        assert_eq!(bottom.cpl(&CplFrame::default()).2, 270.0);
        assert_eq!(bottom.cpl(&CplFrame { rot_deg: 180.0, ..Default::default() }).2, 90.0);
    }
}
