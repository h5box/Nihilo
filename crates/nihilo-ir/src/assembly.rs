//! How solids and what is bought for them are put together, step by step.

use crate::Span;
use crate::solid::Pose;
use serde::{Deserialize, Serialize};

/// Something that comes finished, such as a bearing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stock {
    /// What to order.
    pub what: String,
    pub kg: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssemblySpec {
    pub name: String,
    /// What people call it, or empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brief: String,
    pub steps: Vec<Step>,
    /// What everything else in it lies inside of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<Skin>,
    pub span: Option<Span>,
}

/// What is seen from outside, by the names of what was put.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub of: Vec<String>,
    /// May look out of it.
    pub shows: Vec<String>,
    /// Boards and parts of boards that nobody has to get at from outside: `hub`, `hub/usb`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hides: Vec<String>,
    /// What is behind an opening as wide as this still counts as inside.
    pub openings_mm: f64,
    pub span: Option<Span>,
}

/// Wider than the opening for a plug, a servo's horn or a wrist.
pub const OPENINGS_MM: f64 = 50.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Put(Put),
    Screws(Screws),
    Out(Unscrew),
    Do(Do),
}

/// Screws that held something for a while come out again, all of one step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unscrew {
    /// `rim`, or `base.rim` for those of an assembly that was put here.
    pub screws: String,
    pub span: Option<Span>,
}

/// What hands do that is neither: a plug, an insert, a drop of glue. Nobody computes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Do {
    pub text: String,
    /// What it is done to, as `Screws::part`.
    pub at: Vec<String>,
    pub span: Option<Span>,
}

/// Moves something along a straight line to where it belongs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Put {
    pub name: String,
    /// A solid, an assembly before this one, or the device: `Lamp`, `Lamp.board`.
    pub what: String,
    /// It is the device or one of its [`PIECES`].
    #[serde(default)]
    pub device: bool,
    /// In the axes of the assembly.
    pub places: Vec<Pose>,
    /// The axis it comes along, and whether from its positive end.
    pub from: (usize, bool),
    /// Where it comes from if that is no axis, of length 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub askew: Option<[f64; 3]>,
    /// Corners on its way before it comes `from` there, in the order in which it comes to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<Bend>,
    /// It arrives turned and is then swung into its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swung: Option<Swing>,
    /// It turns or tilts on its way, which nobody follows: only its place is looked at.
    #[serde(default)]
    pub tilted: bool,
    pub fast: Fast,
    pub span: Option<Span>,
}

/// A corner on the way of a part.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bend {
    /// Where it comes from until there, as `Put::from`.
    pub from: (usize, bool),
    /// How far it goes on behind it.
    pub mm: f64,
}

/// A part comes straight to where it stands turned about a line, and is turned back about it into its place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swing {
    /// The axis that the line points along, and whether to its positive end.
    pub about: (usize, bool),
    pub degrees: f64,
    /// A point of the line, in the axes of the assembly.
    pub over_mm: [f64; 3],
}

impl Swing {
    /// Where it stands with a share of the turn still to come.
    pub fn before(&self, place: &crate::solid::Pose, share: f64) -> crate::solid::Pose {
        let mut axis = [0.0; 3];
        axis[self.about.0] = if self.about.1 { 1.0 } else { -1.0 };
        place.swung(self.over_mm, axis, self.degrees * share)
    }
}

/// What the device can be put as, each in the axes of its board: x and y from its lower left corner, z from its upper
/// face. Its name alone is all of it, closed.
pub const PIECES: [&str; 6] = ["board", "base", "lid", "buttons", "doors", "stand"];

/// What holds a part besides screws and its neighbours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Fast {
    #[default]
    Loose,
    Glued,
    /// Its surfaces reach so far into those around it.
    Pressed {
        over_mm: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    /// Head with a socket, and the class that stands on it.
    Socket(String),
    /// Low and round.
    Button(String),
    /// Forms its own thread in plastic.
    Tapping,
}

/// One screw in every place of a hole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Screws {
    pub name: String,
    /// 4 for M4.
    pub wide_mm: f64,
    pub long_mm: f64,
    pub kind: Kind,
    /// What was put, `base.Cover` for the cover in an assembly.
    pub part: String,
    /// The feature that makes the holes.
    pub hole: String,
    /// They come from the end where the hole stops.
    #[serde(default)]
    pub back: bool,
    pub span: Option<Span>,
}
