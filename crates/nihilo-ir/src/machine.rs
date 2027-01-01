//! Machines: devices, used once or several times, on bodies that joints hold together, with
//! cables between them and channels that stop everything.
//!
//! Every use of a device is a unit and a circuit of its own; cables couple their supplies and
//! carry messages. Reports name the unit first: `elbow/q3`. Angles are radians and torques
//! newton metres here; a slide has metres and newtons in the same places.

use crate::math::Exact as _;
use crate::solid::{Form, Pose};
use crate::{Action, Design, Expectation, NetId, Part, PartDef, PartId, PinRef, Range, Span};
use crate::{Unit as Measure, format_si};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type UnitId = usize;
pub type LinkId = usize;
pub type JointId = usize;
pub type CableId = usize;
pub type StopId = usize;

/// What presses a button.
const PRESSED: &str = "pressed";
/// So long a net that a stop cuts is watched at the least, seconds. A choice of ours.
const LOOKED_AT: f64 = 0.1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub name: String,
    pub version: String,
    pub brief: String,
    /// What whoever designed it says to those who order it and put it together, one sentence or more each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub says: Vec<String>,
    /// Each device once, however often it is used.
    pub designs: Vec<Design>,
    /// Directory of the project of each design, as the source names it.
    pub places: Vec<String>,
    pub units: Vec<Unit>,
    /// The first one that hangs on no joint stands still: see [`Machine::base`].
    pub links: Vec<Link>,
    /// They make a tree of the links.
    pub joints: Vec<Joint>,
    /// They close chains of links, which the tree does not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rods: Vec<Rod>,
    pub cables: Vec<Cable>,
    pub stops: Vec<Stop>,
    pub buses: Vec<Traffic>,
    /// Nets that get their supply from outside, as those of a machine do that is made to stand in another one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fed: Vec<(UnitId, NetId)>,
    /// Machines that say themselves what may get lost in the cables between their units: how their units' names begin, and the share. This one has
    /// no name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drops: Vec<(String, f64)>,
    /// `None`: no board has said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<Commands>,
    pub scenarios: Vec<MachineScenario>,
    pub limits: MachineLimits,
    /// The assembly that is the whole body, in the order in which somebody puts it together.
    #[serde(default)]
    pub body: Option<String>,
    /// Nothing holds the base: here it is above the ground when a scenario begins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loose: Option<Pose>,
    /// The plane z = 0 of the world.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<Ground>,
    /// What stands around the machine and belongs to none: not bought, not weighed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<Scene>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// How it holds the pads of a machine that has no ground. With one that counts here, too.
    pub hold: Option<Ground>,
    pub stands: Vec<Still>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loose: Vec<Loose>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frictions: Vec<Friction>,
    /// On what stands there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light_lx: Option<f64>,
}

/// Something that nothing moves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Still {
    pub name: String,
    /// In the world.
    pub forms: Vec<(Form, Pose)>,
    /// `#rrggbb`, for whoever looks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub origin: Option<Span>,
}

/// Something that falls, slides and can be gripped. It belongs to no machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loose {
    pub name: String,
    pub shapes: Vec<Shape>,
    /// `#rrggbb`, for whoever looks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The solid of the source that it looks like. What touches it meets its shapes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    pub mass: Mass,
    /// In the world, when a scenario begins that says nothing else.
    pub at: Pose,
    pub origin: Option<Span>,
}

/// How well two things hold each other, or one of them whatever it touches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Friction {
    pub of: Object,
    pub on: Option<Object>,
    /// Force along the face for each newton across it.
    pub friction: f64,
}

/// What is there in the world of a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Object {
    Link(LinkId),
    /// Index in [`Scene::stands`].
    Still(usize),
    /// Index in [`Scene::loose`].
    Loose(usize),
    /// The plane z = 0, where the machine has a `ground`.
    Ground,
}

/// What the pads of links stand on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ground {
    /// Force along it for each newton across it.
    pub friction: f64,
    /// N/m of each pad. `None`: nobody has said it.
    pub stiffness: Option<f64>,
}

/// A ball on a link that the ground holds up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    pub at_mm: [f64; 3],
    pub radius_mm: f64,
}

/// One use of a device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub name: String,
    /// Index into [`Machine::designs`].
    pub design: usize,
    /// Macros for the firmware of this one, beside those of its project.
    pub defines: BTreeMap<String, String>,
    pub mount: Option<(LinkId, Pose)>,
    /// What it weighs on its link; `None` where nobody has said it.
    pub mass_kg: Option<f64>,
    /// The solid that holds its place in the body of the link: whoever puts that together has its weight and its step there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand_in: Option<String>,
    /// What keeps the board in its place where it has no screws, such as the rails of a carrier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
    /// Parts of its `harness` that are not there in the machine, because a cable comes to
    /// where they were.
    pub replaced: Vec<PartId>,
    /// Parts of its `harness` that somebody says have to be there in the machine as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<PartId>,
    /// Parts of its `harness` that have other parameters in the machine than beside the board alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<Given>,
    /// How whoever builds the machine sets what can be set on this one, such as a switch.
    pub set: Vec<Setting>,
    /// s from when a picture of its camera is taken until whoever looks has it, if somebody has said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub late: Option<f64>,
    pub origin: Option<Span>,
}

/// `with fan(inertia: 0)`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Given {
    pub part: PartId,
    /// As it is written: `fan(inertia: 0)`.
    pub said: String,
    /// What it is with them. Its nets and its type are those of the design.
    pub is: Part,
    pub def: PartDef,
}

/// `held by Cradle "Slide it into the two rails until it stops."`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Held {
    /// A solid or an assembly, and how its source calls it for people.
    pub by: String,
    pub called: String,
    /// What is done for it. Empty if nobody has said more.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub how: String,
}

/// A stimulus of a part that is not at its default when the machine starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub part: PartId,
    pub stimulus: String,
    pub value: f64,
}

/// What a link weighs besides its body: screws, wires, glue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Besides {
    pub kg: f64,
    /// `None`: spread as the body itself.
    pub at_mm: Option<[f64; 3]>,
}

/// A body that does not bend.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub shapes: Vec<Shape>,
    /// Mass, centre and inertia are 0 as long as [`Link::weighed`] waits for whoever builds the solids.
    pub mass_kg: f64,
    pub centre_mm: [f64; 3],
    /// xx yy zz xy xz yz about the centre, kg m2.
    pub inertia: [f64; 6],
    /// They are those of its body and this, instead of numbers in the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weighed: Option<Besides>,
    /// The solid or assembly of the source that it is, in the axes of the link.
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<Pad>,
    pub origin: Option<Span>,
}

/// A simple solid, for the mass, for collisions and to look at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    /// Either a box or a cylinder.
    pub form: Form,
    pub at: Pose,
    pub material: Material,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    /// Grams per cubic centimetre.
    pub density: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointKind {
    Fixed,
    Hinge,
    Slide,
}

/// What a joint does when its unit has no supply, no orders or a fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Safe {
    /// Turns freely.
    Coast,
    /// The shorted windings of its motor slow it down.
    Damp,
    /// The controller goes on holding its place; needs supply.
    Hold,
    /// A mechanical brake holds it without supply.
    Brake,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub parent: LinkId,
    pub child: LinkId,
    /// Where the origin of the child lies in the parent while the joint is at 0.
    pub at: Pose,
    /// In the frame of the child, of length 1.
    pub axis: [f64; 3],
    pub kind: JointKind,
    /// rad or m; open at both ends if it turns without end.
    pub range: Range,
    /// The fastest it may go, rad/s or m/s.
    pub max_speed: Option<f64>,
    /// The most that may act on it, N m or N.
    pub max_torque: Option<f64>,
    /// Dry friction, N m or N.
    pub friction: f64,
    /// Viscous friction, N m s/rad or N s/m.
    pub damping: f64,
    pub drive: Option<Drive>,
    /// What it takes along behind the gear, such as a sensor for its angle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<Turned>,
    pub safe: Safe,
    pub origin: Option<Span>,
}

/// What turns a joint, and the gear between the two.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drive {
    pub unit: UnitId,
    /// The part with the shaft, and which of its pins that is.
    pub part: PartId,
    pub pin: usize,
    /// Radians of the shaft for one of the joint, or for one metre. Negative if they turn
    /// against each other.
    pub ratio: f64,
    /// Where the shaft stands when the joint is at 0, rad: how somebody has put the two together.
    pub zero: f64,
    /// Share of the power that comes through.
    pub efficiency: f64,
    /// N m/rad or N/m at the joint; `None` is stiff.
    pub stiffness: Option<f64>,
    /// rad or m at the joint.
    pub backlash: f64,
    /// Joints between the one that carries the motor and this one, over which its belt runs: they turn the shaft as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over: Vec<Over>,
}

/// A joint over which a belt runs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Over {
    pub joint: JointId,
    /// What it turns the shaft, as a share of what the driven joint does for the same angle. Negative if they turn about opposite axes.
    pub by: f64,
}

/// Holds a place on one link at its distance from one on another, with a ball at each end. It turns about itself as it likes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rod {
    pub name: String,
    pub ends: [RodEnd; 2],
    /// From ball to ball: how far the two places are apart while all joints are at 0.
    pub length_mm: f64,
    /// N/m from ball to ball.
    pub stiffness: f64,
    /// Half of it goes with each end.
    pub mass_kg: f64,
    /// The most that it bears, drawn or pushed, N; `None`: nobody has said it.
    pub force: Option<f64>,
    /// Of a full round rod, and what that is made of.
    pub round_mm: Option<f64>,
    pub material: Option<String>,
    pub origin: Option<Span>,
}

impl Rod {
    /// Where it is while the links stand there, from the ball of its first end up along its z, millimetres.
    pub fn stands(&self, links: &[Pose]) -> Pose {
        let [a, b] = self.ends.map(|e| links[e.link].point(e.at_mm));
        let turned = Pose::towards([0, 1, 2].map(|i| b[i] - a[i])).unwrap_or_default();
        Pose { at_mm: a, ..turned }
    }

    /// The push in N under which a full round one bends aside, both ends free to turn (Euler). `None` if nobody says what it is made of.
    pub fn bends(&self) -> Option<f64> {
        let round = self.round_mm.filter(|_| self.material.is_some())?;
        // E I / l2 from its stiffness: E A / l, and I / A = d2 / 16.
        let across = std::f64::consts::PI * round;
        Some(across * across * self.stiffness / (16.0 * self.length_mm) * 1e-3)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RodEnd {
    pub link: LinkId,
    /// Middle of the ball in the frame of the link.
    pub at_mm: [f64; 3],
}

/// A shaft that goes with a joint without turning it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turned {
    pub unit: UnitId,
    pub part: PartId,
    pub pin: usize,
    /// Radians of the shaft for one of the joint, or for one metre.
    pub ratio: f64,
    /// Where the shaft stands when the joint is at 0, rad.
    pub zero: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cable {
    pub name: String,
    pub from: CableEnd,
    pub to: CableEnd,
    pub wires: Vec<Wire>,
    pub length_mm: f64,
    /// Joints that bend or twist it.
    pub over: Vec<JointId>,
    /// What the source says it is cut from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bought: Option<CableStock>,
    pub origin: Option<Span>,
}

/// Where a cable ends on a unit: one connector as a rule, or the parts whose holes its wires are soldered into, in the order of the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CableEnd {
    pub unit: UnitId,
    pub parts: Vec<PartId>,
}

impl CableEnd {
    pub fn has(&self, unit: UnitId, part: PartId) -> bool {
        self.unit == unit && self.parts.contains(&part)
    }
}

/// `bought "LiYY 4 x 0.5" 0.62USD`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CableStock {
    pub what: String,
    /// As somebody has found it out; `None` if nobody has.
    pub usd_per_metre: Option<f64>,
}

/// A copper wire from a contact of the one end to one of the other.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    /// A pin of a part of `Cable::from`, and one of `Cable::to`.
    pub from: PinRef,
    pub to: PinRef,
    pub section_mm2: f64,
}

/// Ohm metres of annealed copper at 20 °C, IEC 60028.
pub const COPPER_OHM_M: f64 = 1.7241e-8;

impl Cable {
    /// Of one wire at 20 °C, without the contacts.
    pub fn ohms(&self, wire: &Wire) -> f64 {
        COPPER_OHM_M * self.length_mm * 1e-3 / (wire.section_mm2 * 1e-6)
    }
}

/// What goes over a bus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Traffic {
    pub name: String,
    /// One of its wires, where one of the units has it.
    pub unit: UnitId,
    pub net: NetId,
    /// Bits in a second, and those of the data of a CAN FD frame that switches.
    pub rate: f64,
    pub fast: Option<f64>,
    /// Share of the time that may be taken.
    pub most: f64,
    pub frames: Vec<Frames>,
    pub origin: Option<Span>,
}

/// So many frames of this length in every period.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frames {
    pub count: u32,
    pub bytes: u32,
    pub every: f64,
}

/// Something that somebody presses, and what loses its power by that, whatever the
/// controllers do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub name: String,
    pub unit: UnitId,
    /// The part that can be pressed.
    pub part: PartId,
    pub cuts: Vec<Cut>,
    /// Seconds from the press until all of it holds.
    pub within: f64,
    pub origin: Option<Span>,
}

/// A net that has to be in this range after a stop, and to stay there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub unit: UnitId,
    pub net: NetId,
    /// Volts against the ground of its unit.
    pub range: Range,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MachineLimits {
    /// °C of the air.
    pub ambient: Range,
    /// Share of a supply that may get lost in cables between its source and a unit, there
    /// and back.
    pub cable_drop: f64,
    /// How many are built.
    pub quantity: u32,
    pub mass_kg: Option<f64>,
}

impl Default for MachineLimits {
    fn default() -> Self {
        MachineLimits { ambient: Range::new(15.0, 35.0), cable_drop: 0.05, quantity: 1, mass_kg: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MachineScenario {
    pub name: String,
    /// Simulated seconds.
    pub duration: f64,
    pub ambient_c: f64,
    /// Where the joints stand at the beginning, rad or m. All others are at 0, or at the end
    /// of their range that is nearest to it.
    pub pose: BTreeMap<JointId, f64>,
    /// Where things of [`Scene::loose`] stand at the beginning. All others stand where the scene has them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<usize, Pose>,
    /// Sorted by time.
    pub steps: Vec<MachineStep>,
    pub expects: Vec<MachineExpect>,
    pub origin: Option<Span>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MachineStep {
    pub at: f64,
    pub action: MachineAction,
}

/// What has no `hold` stays until something else is said about the same thing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum MachineAction {
    /// Whatever can happen to a device.
    Unit {
        unit: UnitId,
        action: Action,
    },
    /// The air around everything.
    Ambient {
        celsius: f64,
        over: f64,
    },
    /// Holds a joint where it is, whatever acts on it.
    Block {
        joint: JointId,
        hold: Option<f64>,
    },
    Release {
        joint: JointId,
    },
    /// A torque or force along the axis of a joint, from outside.
    Load {
        joint: JointId,
        torque: f64,
        hold: Option<f64>,
    },
    /// A force on a point of a link or of something loose. The direction is that of the base, the point moves with
    /// the link.
    Push {
        of: Object,
        newtons: [f64; 3],
        at_mm: [f64; 3],
        hold: Option<f64>,
    },
    /// Something lies in the way of a joint.
    Pinch {
        joint: JointId,
        thing: Thing,
        hold: Option<f64>,
    },
    /// Interrupts one wire of a cable, or all.
    Cut {
        cable: CableId,
        wire: Option<usize>,
        hold: Option<f64>,
    },
    /// Presses a stop; it stays pressed.
    Stop {
        stop: StopId,
    },
    /// Orders joints to places, rad or m, where they arrive together; the others keep theirs. If boards hear it, [`Machine::commands`] says how, and
    /// the line that they get stands beside it as a `Send`.
    Go {
        to: Vec<(JointId, f64)>,
    },
    /// Orders all joints along a way that a file holds, as `motion.csv` has it: its path from the directory of the machine.
    Follow {
        file: String,
    },
    /// Takes the power from all joints of a machine whose source has no stop yet.
    LetGo,
}

/// How a board hears where joints have to go: `go {turn} {shoulder}`, degrees or millimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Commands {
    pub unit: UnitId,
    pub part: PartId,
    /// What stands in front of the place of each joint.
    pub words: Vec<(String, JointId)>,
    pub end: String,
}

impl Commands {
    /// `at`: rad or m, for each of `words`.
    pub fn say(&self, joints: &[Joint], at: &[f64]) -> String {
        let one = |((word, joint), x): (&(String, JointId), &f64)| {
            let shown = if joints[*joint].kind == JointKind::Slide { x * 1e3 } else { x.to_degrees() };
            // Rounding of radians is no part of an order.
            format!("{word}{}", (shown * 1e6).round() / 1e6 + 0.0)
        };
        self.words.iter().zip(at).map(one).collect::<String>() + &self.end
    }

    /// The other way round: where this line sends each of `words`.
    pub fn hear(&self, joints: &[Joint], line: &str) -> Option<Vec<(JointId, f64)>> {
        let mut rest = line;
        let mut out = Vec::new();
        for (word, joint) in &self.words {
            rest = rest.strip_prefix(word.as_str())?;
            let end = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))).unwrap_or(rest.len());
            let x: f64 = rest[..end].parse().ok()?;
            out.push((*joint, if joints[*joint].kind == JointKind::Slide { x * 1e-3 } else { x.to_radians() }));
            rest = &rest[end..];
        }
        (rest == self.end).then_some(out)
    }
}

/// What lies between a link and what carries it, where the two would meet at `closed`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    /// m
    pub thick: f64,
    /// rad or m at which nothing would be left of the gap.
    pub closed: f64,
    /// m from the axis of a hinge; 0 of a slide.
    pub lever: f64,
    /// N/m
    pub stiffness: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MachineExpect {
    pub check: MachineExpectation,
    /// As written, for reports.
    pub text: String,
    pub origin: Option<Span>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    /// Of a hinge, rad.
    Angle,
    /// Of a slide, m.
    Position,
    Speed,
    /// What the drive gives to the joint, after its gear; for a slide the force.
    Torque,
    /// How hard it presses on a [`Thing`], N.
    Pinch,
}

/// How a link stands in the world: that of a machine that is held is its base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    /// Of its origin above z = 0, m.
    Height,
    /// Between its z axis and that of the world, rad.
    Tilt,
    /// Of its origin along x, m.
    Ahead,
    /// Of its origin along y, m.
    Aside,
}

/// Times are seconds since the scenario began and never lie beyond its end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MachineExpectation {
    /// Whatever can be expected of a device.
    Unit { unit: UnitId, check: Expectation },
    /// At every moment of the window.
    Motion { joint: JointId, what: Motion, range: Range, from: f64, to: f64 },
    /// At some moment between them.
    MotionBy { joint: JointId, what: Motion, range: Range, from: f64, by: f64 },
    /// At every moment of the window.
    Stands { of: Object, what: Stance, range: Range, from: f64, to: f64 },
    /// At some moment between them.
    StandsBy { of: Object, what: Stance, range: Range, from: f64, by: f64 },
    /// At every moment of the window the middle of the link is in the picture of the camera, and nothing stands before it.
    Sees { unit: UnitId, part: PartId, what: Object, from: f64, to: f64 },
    /// At some moment between them.
    SeesBy { unit: UnitId, part: PartId, what: Object, from: f64, by: f64 },
    /// At every moment of the window the two press on each other, so hard in N, or at all.
    Touch { of: [Object; 2], range: Option<Range>, from: f64, to: f64 },
    /// At some moment between them.
    TouchBy { of: [Object; 2], range: Option<Range>, from: f64, by: f64 },
    /// At every moment of the window so much draws at the rod, N; less than 0 where it is pushed.
    Bears { rod: usize, range: Range, from: f64, to: f64 },
    /// At some moment between them.
    BearsBy { rod: usize, range: Range, from: f64, by: f64 },
    /// °C of a part.
    Temperature { unit: UnitId, part: PartId, range: Range, from: f64, to: f64 },
    /// From then until the end no joint, or not this one, is faster than [`REST_SPEED`].
    Rest { joint: Option<JointId>, by: f64 },
}

/// What counts as standing still: 1 mrad/s, or 1 mm/s.
pub const REST_SPEED: f64 = 1e-3;

impl Motion {
    pub fn measure(self, kind: JointKind) -> Measure {
        match (self, kind) {
            (Motion::Pinch, _) => Measure::Newton,
            (Motion::Angle, _) => Measure::Degree,
            (Motion::Position, _) => Measure::Metre,
            (Motion::Speed, JointKind::Slide) => Measure::MetrePerSecond,
            (Motion::Speed, _) => Measure::RadianPerSecond,
            (Motion::Torque, JointKind::Slide) => Measure::Newton,
            (Motion::Torque, _) => Measure::NewtonMetre,
        }
    }
}

impl Machine {
    /// What a contact at the end of a cable is called there: `CANH`, or `bat_p.P` where the end has several parts, and `bat_p` if that has no
    /// other contact.
    pub fn contact(&self, end: &CableEnd, at: PinRef) -> String {
        let d = self.design(end.unit);
        let (path, pins) = (&d.parts[at.part].path, &d.def(at.part).pins);
        match (&end.parts[..], &pins[..]) {
            ([_], _) => pins[at.pin].name.clone(),
            (_, [_]) => path.clone(),
            _ => format!("{path}.{}", pins[at.pin].name),
        }
    }
    /// What stands around it.
    pub fn stands(&self) -> &[Still] {
        self.scene.as_ref().map_or(&[], |s| &s.stands)
    }

    /// What in the scene falls, slides and can be gripped.
    pub fn loose_things(&self) -> &[Loose] {
        self.scene.as_ref().map_or(&[], |s| &s.loose)
    }

    /// What it is called in the source.
    pub fn called(&self, what: Object) -> &str {
        match what {
            Object::Link(l) => &self.links[l].name,
            Object::Still(i) => &self.stands()[i].name,
            Object::Loose(i) => &self.loose_things()[i].name,
            Object::Ground => "ground",
        }
    }

    /// The friction between two of them, where the scene says another one than for all: that of the pair, or the lesser of what it says
    /// about each.
    pub fn friction(&self, a: Object, b: Object) -> Option<f64> {
        let all = self.scene.as_ref().map_or(&[][..], |s| &s.frictions);
        let pair = all.iter().find(|f| f.on.is_some_and(|on| (f.of, on) == (a, b) || (f.of, on) == (b, a)));
        let each = all.iter().filter(|f| f.on.is_none() && (f.of == a || f.of == b)).map(|f| f.friction);
        pair.map(|f| f.friction).or_else(|| each.reduce(f64::min))
    }

    /// Where a joint touches a thing in its way, rad or m, and from which side: 1 from above, -1 from below. It closes towards the end of its
    /// range that is nearer.
    pub fn touches(&self, joint: JointId, t: &Thing) -> (f64, f64) {
        let j = &self.joints[joint];
        let side = if t.closed - j.range.min <= j.range.max - t.closed { 1.0 } else { -1.0 };
        let opened = if j.kind == JointKind::Slide { t.thick } else { 2.0 * (0.5 * t.thick / t.lever).min(1.0).asin_() };
        (t.closed + side * opened, side)
    }

    /// The machines that stand in this one, on all levels: `line/cabinet3` is one if `line/cabinet3/pump` is the name of something.
    pub fn parts(&self) -> BTreeSet<&str> {
        let names = (self.units.iter().map(|x| &x.name))
            .chain(self.links.iter().map(|x| &x.name))
            .chain(self.joints.iter().map(|x| &x.name))
            .chain(self.cables.iter().map(|x| &x.name))
            .chain(self.stops.iter().map(|x| &x.name));
        names.flat_map(|name| name.match_indices('/').map(|(i, _)| &name[..i])).collect()
    }

    pub fn design(&self, unit: UnitId) -> &Design {
        &self.designs[self.units[unit].design]
    }

    /// The device as this unit is built: with its own macros, and without what the machine
    /// has instead of its `harness`, which is as the machine says.
    pub fn device(&self, unit: UnitId) -> Design {
        let mut d = self.design(unit).clone();
        for g in &self.units[unit].given {
            let def = d.defs.iter().position(|def| *def == g.def).unwrap_or(d.defs.len());
            if def == d.defs.len() {
                d.defs.push(g.def.clone());
            }
            d.parts[g.part] = Part { def, ..g.is.clone() };
        }
        for f in &mut d.firmware {
            f.defines.extend(self.units[unit].defines.clone());
        }
        d
    }

    /// The button that an action presses (`true`) or lets go, and how long it stays so by itself.
    fn hand_on(&self, action: &MachineAction) -> Option<(StopId, bool, Option<f64>)> {
        let of = |unit: &UnitId, part: &PartId| self.stops.iter().position(|s| (s.unit, s.part) == (*unit, *part));
        match action {
            MachineAction::Stop { stop } => Some((*stop, true, None)),
            MachineAction::Unit { unit, action: Action::Set { part, stimulus, value, .. } } if stimulus == PRESSED => {
                Some((of(unit, part)?, *value > 0.5, None))
            }
            MachineAction::Unit { unit, action: Action::Pulse { part, stimulus, value, hold } } if stimulus == PRESSED => {
                Some((of(unit, part)?, *value > 0.5, Some(*hold)))
            }
            _ => None,
        }
    }

    /// Which buttons a scenario presses, from when until when they stay pressed and every cable is whole.
    pub fn presses(&self, sc: &MachineScenario) -> Vec<(StopId, f64, f64)> {
        let cut = sc.steps.iter().filter(|s| matches!(s.action, MachineAction::Cut { .. })).map(|s| s.at).fold(sc.duration, f64::min);
        let mut all = Vec::new();
        for stop in 0..self.stops.len() {
            let mut since = None;
            let hands: Vec<(f64, bool, Option<f64>)> = (sc.steps.iter())
                .filter_map(|s| self.hand_on(&s.action).filter(|(of, ..)| *of == stop).map(|(_, down, hold)| (s.at, down, hold)))
                .collect();
            for (i, (at, down, hold)) in hands.iter().enumerate() {
                let next = hands.get(i + 1).map_or(sc.duration, |h| h.0);
                let until = hold.map_or(next, |hold| next.min(at + hold));
                if *down {
                    let from = *since.get_or_insert(*at);
                    // Pressed again while it is pressed, it stays pressed.
                    if until < next || hands.get(i + 1).is_none_or(|h| !h.1) {
                        all.push((stop, from, until.min(cut)));
                        since = None;
                    }
                }
            }
        }
        all.retain(|(_, from, until)| until > from);
        all
    }

    /// The longest scenario, undisturbed, with nothing at its end but one press of this button. None if there is no scenario.
    pub fn pressing(&self, stop: StopId) -> Option<MachineScenario> {
        let longest = self.scenarios.iter().rev().max_by(|a, b| a.duration.total_cmp(&b.duration))?;
        let mut sc = longest.clone();
        let disturbs =
            |a: &MachineAction| matches!(a, MachineAction::Cut { .. } | MachineAction::Block { .. }) || self.hand_on(a).is_some();
        sc.steps.retain(|s| !disturbs(&s.action));
        sc.name = format!("press-{}", self.stops[stop].name);
        sc.steps.push(MachineStep { at: sc.duration, action: MachineAction::Stop { stop } });
        sc.expects = Vec::new();
        sc.duration += self.stops[stop].within + LOOKED_AT;
        Some(sc)
    }

    /// `elbow/q3`
    pub fn part_name(&self, unit: UnitId, part: PartId) -> String {
        format!("{}/{}", self.units[unit].name, self.design(unit).parts[part].path)
    }

    /// `elbow/V3V3`
    pub fn net_name(&self, unit: UnitId, net: NetId) -> String {
        format!("{}/{}", self.units[unit].name, self.design(unit).nets[net].name)
    }

    pub fn unit_by_name(&self, name: &str) -> Option<UnitId> {
        self.units.iter().position(|u| u.name == name)
    }

    /// The link that stands still: the only one that is no joint's child. `None` without links.
    pub fn base(&self) -> Option<LinkId> {
        (0..self.links.len()).find(|l| self.joints.iter().all(|j| j.child != *l))
    }

    /// The joint that a link hangs on.
    pub fn holds(&self, link: LinkId) -> Option<JointId> {
        self.joints.iter().position(|j| j.child == link)
    }

    /// Mass of a link, its centre and its inertia about it, with the units mounted on it, whose
    /// mass is taken as a point where they are mounted, and half of each rod that ends on it, as a point in its ball.
    pub fn mass(&self, link: LinkId) -> Mass {
        let own = &self.links[link];
        let points = self.units.iter().filter_map(|u| {
            let (on, at) = u.mount.as_ref()?;
            let kg = u.mass_kg.filter(|_| *on == link)?;
            Some(Mass { kg, centre_mm: at.at_mm, inertia: [0.0; 6] })
        });
        let ends =
            (self.rods.iter()).flat_map(|r| r.ends.iter().map(|e| (e, 0.5 * r.mass_kg))).filter(|(e, kg)| e.link == link && *kg > 0.0);
        let points = points.chain(ends.map(|(e, kg)| Mass { kg, centre_mm: e.at_mm, inertia: [0.0; 6] }));
        points.fold(Mass { kg: own.mass_kg, centre_mm: own.centre_mm, inertia: own.inertia }, |a, b| a.with(&b))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mass {
    pub kg: f64,
    pub centre_mm: [f64; 3],
    /// xx yy zz xy xz yz about the centre, kg m2.
    pub inertia: [f64; 6],
}

impl Mass {
    /// What a point of this mass, so far from the axes, adds to the moments of inertia.
    fn point(kg: f64, away_mm: [f64; 3]) -> [f64; 6] {
        let [x, y, z] = away_mm.map(|v| v * 1e-3);
        [y * y + z * z, x * x + z * z, x * x + y * y, -x * y, -x * z, -y * z].map(|v| kg * v)
    }

    /// This body and what comes besides.
    pub fn and(&self, more: &Besides) -> Mass {
        match more.at_mm {
            Some(centre_mm) => self.with(&Mass { kg: more.kg, centre_mm, inertia: [0.0; 6] }),
            None if self.kg > 0.0 => {
                let share = (self.kg + more.kg) / self.kg;
                Mass { kg: self.kg * share, centre_mm: self.centre_mm, inertia: self.inertia.map(|j| j * share) }
            }
            None => *self,
        }
    }

    /// Both together.
    pub fn with(&self, other: &Mass) -> Mass {
        let kg = self.kg + other.kg;
        if kg == 0.0 {
            return *self;
        }
        let centre_mm = [0, 1, 2].map(|i| (self.kg * self.centre_mm[i] + other.kg * other.centre_mm[i]) / kg);
        let mut inertia = [0.0; 6];
        for m in [self, other] {
            let moved = Mass::point(m.kg, [0, 1, 2].map(|i| m.centre_mm[i] - centre_mm[i]));
            (0..6).for_each(|i| inertia[i] += m.inertia[i] + moved[i]);
        }
        Mass { kg, centre_mm, inertia }
    }
}

impl Shape {
    /// By the formulas for a full box and a full cylinder; `None` for any other form.
    pub fn mass(&self) -> Option<Mass> {
        let grams_per_mm3 = self.material.density * 1e-3;
        let (volume, centre, along) = match &self.form {
            Form::Box { low, high } => {
                let [x, y, z] = [0, 1, 2].map(|i| high[i] - low[i]);
                let centre = [0, 1, 2].map(|i| 0.5 * (low[i] + high[i]));
                (x * y * z, centre, [y * y + z * z, x * x + z * z, x * x + y * y].map(|v| v / 12.0))
            }
            Form::Cylinder { radius, height } => {
                let across = (3.0 * radius * radius + height * height) / 12.0;
                (std::f64::consts::PI * radius * radius * height, [0.0, 0.0, 0.5 * height], [across, across, 0.5 * radius * radius])
            }
            Form::Prism { .. } | Form::Turned { .. } => return None,
        };
        let kg = volume * grams_per_mm3 * 1e-3;
        // R diag(along) R^T, from mm2 to m2.
        let m = self.at.matrix();
        let turned = |i: usize, j: usize| (0..3).map(|k| m[i][k] * along[k] * m[j][k]).sum::<f64>() * kg * 1e-6;
        let inertia = [turned(0, 0), turned(1, 1), turned(2, 2), turned(0, 1), turned(0, 2), turned(1, 2)];
        Some(Mass { kg, centre_mm: self.at.point(centre), inertia })
    }
}

impl Machine {
    /// Where each link stands in the axes of the first one while all joints are at 0.
    pub fn at_zero(&self) -> Vec<Pose> {
        let mut out: Vec<Option<Pose>> = vec![None; self.links.len()];
        if let Some(base) = self.base() {
            out[base] = Some(Pose::default());
        }
        // The joints are in no order; each round reaches those that hang on what is known.
        for _ in &self.joints {
            for j in &self.joints {
                if let (Some(parent), None) = (out[j.parent], out[j.child]) {
                    out[j.child] = Some(j.at.then(&parent));
                }
            }
        }
        out.into_iter().map(Option::unwrap_or_default).collect()
    }
}

impl MachineExpectation {
    pub fn window(&self) -> Option<(f64, f64)> {
        match self {
            MachineExpectation::Unit { check, .. } => check.window(),
            MachineExpectation::Motion { from, to, .. }
            | MachineExpectation::Stands { from, to, .. }
            | MachineExpectation::Sees { from, to, .. }
            | MachineExpectation::Touch { from, to, .. }
            | MachineExpectation::Bears { from, to, .. }
            | MachineExpectation::Temperature { from, to, .. } => Some((*from, *to)),
            MachineExpectation::MotionBy { .. }
            | MachineExpectation::StandsBy { .. }
            | MachineExpectation::SeesBy { .. }
            | MachineExpectation::TouchBy { .. }
            | MachineExpectation::BearsBy { .. }
            | MachineExpectation::Rest { .. } => None,
        }
    }
}

/// `-90deg..90deg`, `0mm..200mm`: a range as somebody would write it who thinks in degrees.
pub fn show_range(range: &Range, kind: JointKind) -> String {
    match kind {
        JointKind::Slide => range.show(Measure::Metre),
        _ => Range::new(range.min.to_degrees(), range.max.to_degrees()).show(Measure::Degree),
    }
}

/// `1.571 rad` as `90deg`.
pub fn show_angle(radians: f64) -> String {
    format_si(radians.to_degrees(), Measure::Degree)
}

/// Section of a wire by its American number, AWG: ASTM B258.
pub fn awg_mm2(number: f64) -> f64 {
    let diameter_mm = 0.127 * 92f64.powf_((36.0 - number) / 39.0);
    std::f64::consts::FRAC_PI_4 * diameter_mm * diameter_mm
}

/// Grams per cubic centimetre of what links are cut from; printed ones are in
/// [`PLASTICS`](crate::PLASTICS).
pub const METALS: [(&str, f64); 2] = [
    // EN AW-6082, EN 573-3 and the tables of its makers.
    ("aluminium", 2.70),
    // S235, EN 10025; EN 1991-1-1 table A.4 has 77 to 78.5 kN/m3.
    ("steel", 7.85),
];

/// A material by its name in the source.
pub fn material(name: &str) -> Option<Material> {
    let metal = METALS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(n, d)| (n.to_string(), *d));
    let (name, density) = metal.or_else(|| crate::Plastic::named(name).map(|p| (p.name.to_string(), p.density)))?;
    Some(Material { name, density })
}

/// The longest that a frame with an identifier of 11 bits can take by ISO 11898-1, with the three bits after
/// it: how many bits are stuffed depends on what it says. Beyond 8 bytes, or with `fast`, it is one of CAN FD.
pub fn can_seconds(bytes: u32, rate: f64, fast: Option<f64>) -> f64 {
    // Acknowledge, its delimiter, end of frame, and the pause.
    const AFTER: u32 = 1 + 1 + 7 + 3;
    // Of a row that begins with a bit unlike the one before, the first five bring one bit more, then every four.
    let stuffed = |bits: u32| (bits - 1) / 4;
    if bytes <= 8 && fast.is_none() {
        // Start, identifier, three bits, length, data, checksum; its delimiter.
        let bits = 1 + 11 + 3 + 4 + 8 * bytes + 15;
        return f64::from(bits + stuffed(bits) + 1 + AFTER) / rate;
    }
    let bytes = if bytes <= 8 { bytes } else { [12, 16, 20, 24, 32, 48].into_iter().find(|n| *n >= bytes).unwrap_or(64) };
    // Up to the bit that switches the rate, and from there to the end of the data.
    let (before, after) = (1 + 11 + 5, 1 + 4 + 8 * bytes);
    // Count of stuffed bits, checksum, a fixed bit before every four of them, delimiter.
    let check = if bytes > 16 { 4 + 21 + 7 + 1 } else { 4 + 17 + 6 + 1 };
    let slow = before + stuffed(before) + AFTER;
    let quick = after + stuffed(before + after) - stuffed(before) + check;
    f64::from(slow) / rate + f64::from(quick) / fast.unwrap_or(rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 6], b: [f64; 6]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12)
    }

    #[test]
    fn wires_by_number() {
        // ASTM B258: AWG 24 has 0.2047 mm2, AWG 10 has 5.261 mm2 and AWG 0 53.49 mm2.
        for (number, mm2) in [(24.0, 0.2047), (10.0, 5.261), (0.0, 53.49)] {
            assert!((awg_mm2(number) / mm2 - 1.0).abs() < 1e-3, "AWG {number}: {}", awg_mm2(number));
        }
        // 84.22 mohm per metre, same table.
        let wire = Wire { from: PinRef { part: 0, pin: 0 }, to: PinRef { part: 0, pin: 0 }, section_mm2: awg_mm2(24.0) };
        let c = Cable {
            name: "c".into(),
            from: CableEnd { unit: 0, parts: vec![0] },
            to: CableEnd { unit: 1, parts: vec![0] },
            wires: vec![wire],
            length_mm: 1000.0,
            over: Vec::new(),
            bought: None,
            origin: None,
        };
        assert!((c.ohms(&wire) / 0.08422 - 1.0).abs() < 1e-3, "{}", c.ohms(&wire));
    }

    #[test]
    fn a_box_cut_in_two_weighs_the_same() {
        let part =
            |low: [f64; 3], high: [f64; 3], at: Pose| Shape { form: Form::Box { low, high }, at, material: material("steel").unwrap() };
        let whole = part([0.0; 3], [100.0, 20.0, 10.0], Pose::default()).mass().unwrap();
        assert!((whole.kg - 0.157).abs() < 1e-12);
        // The second half stands on its end and is turned back by its pose.
        let first = part([0.0; 3], [50.0, 20.0, 10.0], Pose::default());
        let second = part([0.0; 3], [20.0, 50.0, 10.0], Pose::at(100.0, 0.0, 0.0).turned([0.0, 0.0, 1.0], 90.0));
        let both = first.mass().unwrap().with(&second.mass().unwrap());
        assert!((both.kg - whole.kg).abs() < 1e-12 && close(both.inertia, whole.inertia), "{both:?} {whole:?}");
        assert!((0..3).all(|i| (both.centre_mm[i] - whole.centre_mm[i]).abs() < 1e-9), "{both:?}");
    }

    #[test]
    fn a_cylinder_about_its_end() {
        let rod =
            Shape { form: Form::Cylinder { radius: 1.0, height: 300.0 }, at: Pose::default(), material: material("aluminium").unwrap() };
        let m = rod.mass().unwrap();
        // A thin rod about its end: m l^2 / 3.
        let end = m.inertia[0] + Mass::point(m.kg, m.centre_mm)[0];
        assert!((end / (m.kg * 0.09 / 3.0) - 1.0).abs() < 1e-4);
    }
}
