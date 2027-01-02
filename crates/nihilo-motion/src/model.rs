//! Links and joints as every stage of this crate sees them. SI units, lengths in metres.

use crate::space::*;
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// What `rt/nh_bodies.h` has room for: `NH_LINKS`, and degrees of freedom beside two per link.
const LINKS: usize = 64;
/// `NH_TIES` and `NH_OVER`.
const TIES: usize = 40;
const OVER: usize = 2;

/// The engine, C files for the simulator. It needs [`MATH`] beside it.
pub const ENGINE: &[(&str, &str)] = &[
    ("nh_bodies.h", include_str!("../../nihilo-native/rt/nh_bodies.h")),
    ("nh_bodies.c", include_str!("../../nihilo-native/rt/nh_bodies.c")),
];

/// What the engine calculates with.
pub const MATH: &[(&str, &str)] =
    &[("nh_math.h", include_str!("../../nihilo-native/rt/nh_math.h")), ("nh_math.c", include_str!("../../nihilo-native/rt/nh_math.c"))];

/// Trees of links: a machine and what it can move, in this order. A link stands behind the one that carries it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bodies {
    pub name: String,
    pub gravity: V3,
    pub links: Vec<Link>,
    /// What stands still in the world.
    pub around: Vec<Solid>,
    /// Places with a name, such as the tip of a tool.
    pub frames: Vec<Frame>,
    /// What can touch the blocks. Without pads everything passes through everything.
    #[serde(default)]
    pub pads: Vec<Pad>,
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// What counts for a pad and a block instead of the friction of the pad.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grips: Vec<Grip>,
    /// They close chains that the tree of the links leaves open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rods: Vec<Rod>,
}

/// How a pad holds on one block.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grip {
    /// Indices in [`Bodies::pads`] and [`Bodies::blocks`].
    pub pad: usize,
    pub block: usize,
    /// Force along the face for each newton across it.
    pub friction: f64,
}

/// A ball on one link at a distance from a ball on another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rod {
    pub name: String,
    /// `None`: the world.
    pub link: [Option<usize>; 2],
    /// In the frame of each.
    pub at: [V3; 2],
    /// m, when nothing pulls.
    pub length: f64,
    /// N/m and N s/m.
    pub stiffness: f64,
    pub damping: f64,
    /// m, of a round one: to draw it. It touches nothing.
    pub radius: Option<f64>,
}

/// A ball on a link, or with radius 0 a corner, that gives way like a spring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    /// `None`: a corner of something that stands still in the world.
    pub link: Option<usize>,
    pub at: V3,
    pub radius: f64,
    pub rubber: Rubber,
}

/// How a pad gives way and holds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rubber {
    /// Force along the face for each newton across it.
    pub friction: f64,
    /// N/m and N s/m.
    pub stiffness: f64,
    pub damping: f64,
}

/// A box or a cylinder that pads touch, on a link or in the world.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub link: Option<usize>,
    pub pose: Pose,
    /// Half of each edge; `None`: everything below the plane z = 0.
    pub half: Option<V3>,
    /// A cylinder about z: the first two halves are both its radius.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    pub parent: Option<usize>,
    /// Where it stands in its parent, or in the world, when the joint is at its zero. A
    /// hinge turns about a line through the origin.
    pub pose: Pose,
    pub joint: Joint,
    pub mass: Mass,
    /// Simple shapes, for pictures and for what must not touch.
    pub solids: Vec<Solid>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Joint {
    #[default]
    Fixed,
    /// Flies and tumbles; only a link without a parent.
    Free,
    Hinge(Axis),
    Slide(Axis),
}

/// A joint with one degree of freedom. For a slide read N for N m and m for rad.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    pub name: String,
    /// Unit vector in the frame of the link.
    pub along: V3,
    /// The angle at which the link stands as `pose` says.
    pub zero: f64,
    pub range: Option<(f64, f64)>,
    /// N m s, and N m of dry friction.
    pub damping: f64,
    pub friction: f64,
    /// N m per rad, pulling towards `rest`.
    pub spring: f64,
    pub rest: f64,
    pub motor: Option<Motor>,
}

/// What drives a joint, with the gear between.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motor {
    /// Turns of the shaft for one of the joint; negative: the other way round.
    pub ratio: f64,
    /// Where the shaft stands when the joint is at 0, rad.
    pub zero: f64,
    /// kg m2 of all that turns with the shaft, at the shaft.
    pub rotor: f64,
    /// N m of dry friction and N m s of all that turns with the shaft, before the gear, but as seen at the joint.
    pub friction: f64,
    pub damping: f64,
    /// Greatest torque at the shaft, N m.
    pub torque: Option<f64>,
    /// The torque that it can give for good without getting too hot, N m at the shaft.
    pub lasting: Option<f64>,
    /// Share of the power that arrives, from the motor to the joint and back. A gear that
    /// locks itself has less than 0 back; friction alone makes that 2 - 1 / efficiency.
    pub efficiency: f64,
    pub efficiency_back: f64,
    /// `None`: a rigid gear without play.
    pub gear: Option<Gear>,
    pub servo: Option<Servo>,
    /// Seconds from a command to its torque. The engine leaves it to whoever drives it.
    pub delay: f64,
    /// Joints that carry this one and over which its belt runs: each turns the shaft as well, by this share of what this joint does for the
    /// same angle.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over: Vec<(usize, f64)>,
}

/// A gear that gives way. All values as seen at the joint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    /// N m per rad.
    pub stiffness: f64,
    pub damping: f64,
    /// rad from one end to the other.
    pub backlash: f64,
}

/// A loop that holds an angle: torque at the joint = kp (wanted - angle) - kd speed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Servo {
    pub kp: f64,
    pub kd: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub name: String,
    /// `None`: fixed in the world.
    pub link: Option<usize>,
    pub pose: Pose,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    pub name: String,
    pub pose: Pose,
    pub shape: Shape,
    /// Whether it can touch others.
    pub hard: bool,
    /// `#rrggbb`; without one that of the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

/// Lengths in metres, along z where one direction is special.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// Half of each edge.
    Box {
        half: V3,
    },
    Ball {
        radius: f64,
    },
    Cylinder {
        radius: f64,
        half: f64,
    },
    /// `half` without the round ends.
    Capsule {
        radius: f64,
        half: f64,
    },
    Ellipsoid {
        half: V3,
    },
}

impl Shape {
    /// Points that, as balls of this radius, touch where the shape does when it lies on something flat. Of a cylinder each rim is an
    /// octagon: it tips over by up to 8 % of its radius sooner than a circle.
    pub fn corners(self) -> (Vec<V3>, f64) {
        let ends = |half: f64| [-half, half].map(|z| [0.0, 0.0, z]).to_vec();
        match self {
            Shape::Box { half } => {
                let sign = |i: usize, k: usize| if i >> k & 1 == 1 { half[k] } else { -half[k] };
                ((0..8).map(|i| [0, 1, 2].map(|k| sign(i, k))).collect(), 0.0)
            }
            Shape::Ball { radius } => (vec![[0.0; 3]], radius),
            Shape::Capsule { radius, half } => (ends(half), radius),
            Shape::Cylinder { radius, half } => {
                let d = std::f64::consts::FRAC_1_SQRT_2;
                let rim = [[1.0, 0.0], [d, d], [0.0, 1.0], [-d, d], [-1.0, 0.0], [-d, -d], [0.0, -1.0], [d, -d]];
                ([-half, half].into_iter().flat_map(|z| rim.map(|[x, y]| [radius * x, radius * y, z])).collect(), 0.0)
            }
            Shape::Ellipsoid { .. } => (Vec::new(), 0.0),
        }
    }

    /// Of a density in kg/m3, about its own centre.
    pub fn mass(self, density: f64) -> Mass {
        use std::f64::consts::PI;
        let solid = |kg: f64, [x, y, z]: V3| Mass { kg, centre: [0.0; 3], inertia: [x, y, z, 0.0, 0.0, 0.0] };
        match self {
            Shape::Box { half: [x, y, z] } => {
                let kg = 8.0 * x * y * z * density;
                solid(kg, [y * y + z * z, x * x + z * z, x * x + y * y].map(|s| kg * s / 3.0))
            }
            Shape::Ellipsoid { half: [x, y, z] } => {
                let kg = 4.0 / 3.0 * PI * x * y * z * density;
                solid(kg, [y * y + z * z, x * x + z * z, x * x + y * y].map(|s| kg * s / 5.0))
            }
            Shape::Ball { radius } => Shape::Ellipsoid { half: [radius; 3] }.mass(density),
            Shape::Cylinder { radius: r, half: h } => {
                let kg = 2.0 * PI * r * r * h * density;
                let across = kg * (r * r / 4.0 + h * h / 3.0);
                solid(kg, [across, across, kg * r * r / 2.0])
            }
            Shape::Capsule { radius: r, half: h } => {
                let tube = Shape::Cylinder { radius: r, half: h }.mass(density);
                let kg = 4.0 / 3.0 * PI * r * r * r * density;
                // Two half balls, whose centres are 3/8 r away from their flat sides.
                let across = kg * (0.4 * r * r + h * h + 0.75 * h * r);
                let [x, y, z] = [tube.inertia[0] + across, tube.inertia[1] + across, tube.inertia[2] + 0.4 * kg * r * r];
                solid(tube.kg + kg, [x, y, z])
            }
        }
    }
    /// The same shape with a mass of its own.
    pub fn weighing(self, kg: f64) -> Mass {
        let one = self.mass(1.0);
        let more = if one.kg > 0.0 { kg / one.kg } else { 0.0 };
        Mass { kg, inertia: one.inertia.map(|i| i * more), ..one }
    }
}

impl Joint {
    pub fn axis(&self) -> Option<&Axis> {
        match self {
            Joint::Hinge(a) | Joint::Slide(a) => Some(a),
            _ => None,
        }
    }
    pub fn axis_mut(&mut self) -> Option<&mut Axis> {
        match self {
            Joint::Hinge(a) | Joint::Slide(a) => Some(a),
            _ => None,
        }
    }
}

impl Axis {
    pub fn new(name: &str, along: V3) -> Axis {
        let name = name.into();
        Axis { name, along, zero: 0.0, range: None, damping: 0.0, friction: 0.0, spring: 0.0, rest: 0.0, motor: None }
    }
}

impl Default for Motor {
    fn default() -> Motor {
        Motor {
            ratio: 1.0,
            zero: 0.0,
            rotor: 0.0,
            friction: 0.0,
            damping: 0.0,
            torque: None,
            lasting: None,
            efficiency: 1.0,
            efficiency_back: 1.0,
            gear: None,
            servo: None,
            delay: 0.0,
            over: Vec::new(),
        }
    }
}

impl Bodies {
    /// Links that turn or slide, with their joints.
    pub fn axes(&self) -> impl Iterator<Item = (usize, &Axis)> {
        self.links.iter().enumerate().filter_map(|(i, l)| Some((i, l.joint.axis()?)))
    }
    /// The link that a joint of this name moves.
    pub fn joint(&self, name: &str) -> Option<usize> {
        self.axes().find(|(_, a)| a.name == name).map(|(i, _)| i)
    }
    pub fn link(&self, name: &str) -> Option<usize> {
        self.links.iter().position(|l| l.name == name)
    }

    /// Puts pads where the hard solids of a link, or of the world, have corners, rims and round ends. Ellipsoids get none.
    pub fn pad(&mut self, link: Option<usize>, rubber: Rubber) {
        let solids = link.map_or(&self.around, |l| &self.links[l].solids);
        let pads = solids.iter().filter(|s| s.hard).flat_map(|s| {
            let (points, radius) = s.shape.corners();
            points.into_iter().map(move |p| Pad { link, at: s.pose.apply(p), radius, rubber })
        });
        self.pads.extend(pads);
    }

    /// Lets pads touch the hard boxes and cylinders of a link, or of the world.
    pub fn block(&mut self, link: Option<usize>) {
        let solids = link.map_or(&self.around, |l| &self.links[l].solids);
        let blocks = solids.iter().filter(|s| s.hard).filter_map(|s| {
            let (half, round) = match s.shape {
                Shape::Box { half } => (half, false),
                Shape::Cylinder { radius, half } => ([radius, radius, half], true),
                _ => return None,
            };
            Some(Block { link, pose: s.pose, half: Some(half), round })
        });
        self.blocks.extend(blocks);
    }

    /// Where every link stands at these angles, one per link; those of joints without an
    /// angle do not matter. A free link stands where it starts.
    pub fn poses(&self, angles: &[f64]) -> Vec<Pose> {
        let mut out: Vec<Pose> = Vec::with_capacity(self.links.len());
        for (l, &angle) in self.links.iter().zip(angles) {
            let moved = match &l.joint {
                Joint::Hinge(a) => Pose { at: [0.0; 3], turn: Turn::about(a.along, angle - a.zero) },
                Joint::Slide(a) => Pose::NONE.moved(scale(a.along, angle - a.zero)),
                _ => Pose::NONE,
            };
            let inside = l.pose.carry(moved);
            out.push(l.parent.map_or(inside, |p| out[p].carry(inside)));
        }
        out
    }

    /// The same with the base, the first link, somewhere else than where it starts. What does not hang on it stays where it was.
    pub fn poses_on(&self, angles: &[f64], base: Option<Pose>) -> Vec<Pose> {
        let out = self.poses(angles);
        let (Some(base), Some(first)) = (base, self.links.first()) else { return out };
        let way = base.carry(first.pose.back());
        let mut hangs = vec![false; out.len()];
        for (i, l) in self.links.iter().enumerate() {
            hangs[i] = l.parent.map_or(i == 0, |p| hangs[p]);
        }
        out.into_iter().zip(hangs).map(|(p, hangs)| if hangs { way.carry(p) } else { p }).collect()
    }

    /// All joints at 0 or at the end of their range that is nearest to it, and then so that the rods have their length, if that can be.
    pub fn at_start(&self) -> Vec<f64> {
        let start = |l: &Link| l.joint.axis().and_then(|a| a.range).map_or(0.0, |(low, high)| 0f64.clamp(low, high));
        let mut all: Vec<f64> = self.links.iter().map(start).collect();
        // If not, `check` says so.
        _ = self.close(&mut all, &vec![false; self.links.len()]);
        all
    }

    /// What each joint moves, seen from the world: the link and all that hangs on it.
    pub fn carried(&self, poses: &[Pose]) -> Vec<Mass> {
        let mut all: Vec<Mass> = self.links.iter().zip(poses).map(|(l, &p)| l.mass.at(p)).collect();
        for i in (0..self.links.len()).rev() {
            if let Some(p) = self.links[i].parent {
                all[p] = all[p].plus(all[i]);
            }
        }
        all
    }

    /// Inertia that each joint feels at these angles, its own rotor included; 0 for others.
    pub fn felt(&self, angles: &[f64]) -> Vec<f64> {
        let poses = self.poses(angles);
        let carried = self.carried(&poses);
        let one = |i: usize| {
            let Some(a) = self.links[i].joint.axis() else { return 0.0 };
            let rotor = a.motor.as_ref().map_or(0.0, |m| m.rotor * m.ratio * m.ratio);
            let along = poses[i].turn.apply(a.along);
            let hinge = matches!(self.links[i].joint, Joint::Hinge(_));
            rotor + if hinge { carried[i].around(poses[i].at, along) } else { carried[i].kg }
        };
        (0..self.links.len()).map(one).collect()
    }

    /// Everything that keeps the engine from moving this.
    pub fn check(&self) -> Diags {
        let mut said = Diags::default();
        let mut free = 0;
        let mut names = std::collections::BTreeSet::new();
        for (i, l) in self.links.iter().enumerate() {
            let wrong = |what: String, help: &str| Diag::error("B005", format!("link `{}` {what}", l.name)).about(&l.name).help(help);
            if !names.insert(&l.name) {
                said.push(wrong("exists twice".into(), "give each link a name of its own"));
            }
            if l.parent.is_some_and(|p| p >= i) {
                said.push(wrong("comes before the one that carries it".into(), "order the links from the base outwards"));
                return said;
            }
            if !l.mass.possible() {
                let help = "the moments of inertia are about the centre of mass, and none is larger than the two others together";
                said.push(wrong("has a mass that nothing can have".into(), help));
            }
            if l.joint == Joint::Free {
                free += 1;
                if l.parent.is_some() {
                    said.push(wrong("is free but hangs on another".into(), "only a link without a parent can be free"));
                }
            }
            let Some(a) = l.joint.axis() else { continue };
            let m = a.motor.clone().unwrap_or_default();
            let g = m.gear.unwrap_or(Gear { stiffness: 1.0, damping: 0.0, backlash: 0.0 });
            let not_negative =
                [a.damping, a.friction, a.spring, m.rotor, m.delay, g.stiffness, g.damping, g.backlash, m.friction, m.damping];
            let finite = [a.zero, a.rest, m.ratio, m.zero, m.torque.unwrap_or(0.0)];
            let wrong = |what: String, help: &str| Diag::error("B005", format!("joint `{}` {what}", a.name)).about(&a.name).help(help);
            if not_negative.iter().any(|&x| !(x >= 0.0 && x.is_finite())) || finite.iter().any(|x| !x.is_finite()) {
                said.push(wrong("has a negative friction, stiffness, inertia or delay, or one without a value".into(), "0 leaves it out"));
            }
            if (norm(a.along) - 1.0).abs() > 1e-9 {
                said.push(wrong("has no direction".into(), "give an axis other than 0 0 0"));
            }
            if a.range.is_some_and(|(low, high)| low.is_nan() || high.is_nan() || low >= high) {
                said.push(wrong("has a range whose lower end is not below the upper one".into(), "give the lower end first"));
            }
            if m.lasting.is_some_and(|t| !(t > 0.0 && t.is_finite())) {
                said.push(wrong("has a motor that can do nothing for good".into(), "give more than 0, or leave it out"));
            }
            if m.ratio == 0.0 || !(m.efficiency > 0.0 && m.efficiency <= 1.0 && m.efficiency_back.is_finite() && m.efficiency_back <= 1.0) {
                let help = "the ratio is not 0, the efficiency above 0 and up to 1, the one backwards up to 1";
                said.push(wrong("has a gear that nobody can build".into(), help));
            }
            if m.gear.is_some_and(|g| !(m.rotor > 0.0 && g.stiffness > 0.0)) {
                said.push(wrong("has an elastic gear without a rotor or without stiffness".into(), "give both, or take a rigid gear"));
            }
        }
        for (i, l) in self.links.iter().enumerate() {
            let Some((a, m)) = l.joint.axis().and_then(|a| Some((a, a.motor.as_ref()?))) else { continue };
            let carries = |k: usize| std::iter::successors(l.parent, |p| self.links[*p].parent).any(|p| p == k);
            let fine = |&(k, by): &(usize, f64)| k < i && carries(k) && self.links[k].joint.axis().is_some() && by != 0.0 && by.is_finite();
            if m.over.len() > OVER || !m.over.iter().all(fine) || !m.over.is_empty() && m.gear.is_none() {
                let text = format!("joint `{}` has a belt that no engine can move", a.name);
                let help = "it runs over one or two joints that carry this one, and gives like an elastic gear";
                said.push(Diag::error("B005", text).about(&a.name).help(help));
            }
        }
        for r in &self.rods {
            let there = r.link.iter().flatten().all(|l| *l < self.links.len()) && r.link[0] != r.link[1];
            if !there || !(r.length > 0.0 && r.stiffness > 0.0 && r.damping >= 0.0 && (r.length + r.stiffness + r.damping).is_finite()) {
                let help = "a rod joins two links, has a length and a stiffness above 0 and no negative damping";
                said.push(Diag::error("B005", format!("rod `{}` holds nothing", r.name)).about(&r.name).help(help));
            }
        }
        let belts = self.axes().filter(|(_, a)| a.motor.as_ref().is_some_and(|m| !m.over.is_empty())).count();
        if self.rods.len() + belts > TIES {
            let text = format!("{} rods and belts over joints are more than the {TIES} there is room for", self.rods.len() + belts);
            said.push(Diag::error("B005", text).help("leave out rods that hold what others hold already"));
        }
        let help = "a pad needs a link, a stiffness above 0 and no negative values, a block three edges or none";
        for (i, p) in self.pads.iter().enumerate() {
            let Rubber { friction, stiffness, damping } = p.rubber;
            let fine = [p.radius, friction, stiffness, damping].iter().all(|x| *x >= 0.0 && x.is_finite());
            if p.link.is_some_and(|l| l >= self.links.len()) || !fine || stiffness == 0.0 {
                said.push(Diag::error("B005", format!("pad {i} cannot touch anything")).help(help));
            }
        }
        for (i, b) in self.blocks.iter().enumerate() {
            let whole = b.half.is_none_or(|h| h.iter().all(|x| *x > 0.0 && x.is_finite()));
            let round = !b.round || b.half.is_some_and(|h| h[0] == h[1]);
            if b.link.is_some_and(|l| l >= self.links.len()) || !whole || !round {
                said.push(Diag::error("B005", format!("block {i} cannot be touched")).help(help));
            }
        }
        for g in &self.grips {
            if g.pad >= self.pads.len() || g.block >= self.blocks.len() || !(g.friction >= 0.0 && g.friction.is_finite()) {
                said.push(Diag::error("B005", format!("pad {} cannot hold on block {}", g.pad, g.block)).help(help));
            }
        }
        if self.links.len() > LINKS || free * 5 + self.links.len() * 2 > 2 * LINKS + 6 {
            let help = "join links that do not move against each other";
            said.push(Diag::error("B005", format!("{} links are more than the {LINKS} there is room for", self.links.len())).help(help));
        }
        if !said.has_errors() {
            let mut start = self.at_start();
            if let Err(apart) = self.close(&mut start, &vec![false; self.links.len()]) {
                said.push(self.stuck(&apart, "no place within the ranges of the joints"));
            }
            for ((l, felt), angle) in self.links.iter().zip(self.felt(&self.at_start())).zip(self.at_start()) {
                if let Some(a) = l.joint.axis().filter(|_| !(felt > 0.0 && angle.is_finite())) {
                    let help = "give the link a mass, or the joint the inertia of its rotor";
                    said.push(Diag::error("B005", format!("joint `{}` moves nothing that weighs", a.name)).about(&a.name).help(help));
                }
            }
        }
        said
    }

    /// The table that the engine works on: C text that defines `const nh_machine <symbol>`.
    /// Call [`Bodies::check`] first.
    pub fn table(&self, symbol: &str) -> String {
        let list = |v: &[f64]| format!("{{{}}}", v.iter().map(|x| number(*x)).collect::<Vec<_>>().join(", "));
        let mut out = format!("#include \"nh_bodies.h\"\n\nstatic const nh_link {symbol}_link[] = {{\n");
        for (l, stop) in self.links.iter().zip(self.stops()) {
            let kind = match l.joint {
                Joint::Fixed => "NH_FIXED",
                Joint::Free => "NH_FREE",
                Joint::Hinge(_) => "NH_HINGE",
                Joint::Slide(_) => "NH_SLIDE",
            };
            let parent = l.parent.map_or(-1, |p| p as i64);
            let _ = write!(out, "    {{.parent = {parent}, .joint = {kind}, .at = {}, .turn = {}", list(&l.pose.at), list(&l.pose.turn.0));
            let _ =
                write!(out, ", .mass = {}, .centre = {}, .inertia = {}", number(l.mass.kg), list(&l.mass.centre), list(&l.mass.inertia));
            if let Some(a) = l.joint.axis() {
                let _ = write!(out, ",\n     .axis = {}", list(&a.along));
                let mut field = |name: &str, x: f64| {
                    if x != 0.0 {
                        let _ = write!(out, ", .{name} = {}", number(x));
                    }
                };
                field("zero", a.zero);
                field("damping", a.damping);
                field("friction", a.friction);
                field("spring", a.spring);
                field("rest", a.rest);
                if let Some((low, high)) = a.range {
                    field("lower", low);
                    field("upper", high);
                    field("stop_stiffness", stop.0);
                    field("stop_damping", stop.1);
                }
                if let Some(m) = &a.motor {
                    field("ratio", m.ratio);
                    field("shift", m.zero);
                    field("rotor", m.rotor);
                    field("rotor_friction", m.friction);
                    field("rotor_damping", m.damping);
                    field("efficiency", m.efficiency);
                    field("efficiency_back", m.efficiency_back);
                    if let Some(g) = m.gear {
                        field("stiffness", g.stiffness);
                        field("gear_damping", g.damping);
                        field("backlash", g.backlash);
                    }
                    if !m.over.is_empty() {
                        let joints = m.over.iter().map(|o| o.0.to_string()).collect::<Vec<_>>().join(", ");
                        let shares: Vec<f64> = m.over.iter().map(|o| o.1).collect();
                        let _ = write!(out, ", .over = {{{joints}}}, .by = {}", list(&shares));
                    }
                }
            }
            out.push_str("}, /* ");
            out.push_str(&l.name.replace(['*', '\\', '\n'], "."));
            out.push_str(" */\n");
        }
        out.push_str("};\n");
        if !self.pads.is_empty() {
            let _ = writeln!(out, "\nstatic const nh_pad {symbol}_pad[] = {{");
            for p in &self.pads {
                let r = p.rubber;
                let values = [p.radius, r.friction, r.stiffness, r.damping].map(number).join(", ");
                let link = p.link.map_or(-1, |l| l as i64);
                let _ = writeln!(out, "    {{{link}, {}, {values}}},", list(&p.at));
            }
            out.push_str("};\n");
        }
        if !self.blocks.is_empty() {
            let _ = writeln!(out, "\nstatic const nh_block {symbol}_block[] = {{");
            for b in &self.blocks {
                let link = b.link.map_or(-1, |l| l as i64);
                let half = list(&b.half.unwrap_or_default());
                let _ = writeln!(out, "    {{{link}, {}, {}, {half}, {}}},", list(&b.pose.at), list(&b.pose.turn.0), b.round);
            }
            out.push_str("};\n");
        }
        if !self.grips.is_empty() {
            let mut all: Vec<f64> = self.pads.iter().flat_map(|p| self.blocks.iter().map(|_| p.rubber.friction)).collect();
            self.grips.iter().for_each(|g| all[g.pad * self.blocks.len() + g.block] = g.friction);
            let _ = writeln!(out, "\nstatic const double {symbol}_friction[] = {};", list(&all));
        }
        let friction = if self.grips.is_empty() { "0".into() } else { format!("{symbol}_friction") };
        if !self.rods.is_empty() {
            let _ = writeln!(out, "\nstatic const nh_rod {symbol}_rod[] = {{");
            for r in &self.rods {
                let [a, b] = r.link.map(|l| l.map_or(-1, |l| l as i64));
                let values = [r.length, r.stiffness, r.damping].map(number).join(", ");
                let _ = writeln!(out, "    {{{{{a}, {b}}}, {{{}, {}}}, {values}}},", list(&r.at[0]), list(&r.at[1]));
            }
            out.push_str("};\n");
        }
        let some = |what: &str, count: usize| if count > 0 { format!("{count}, {symbol}_{what}") } else { "0, 0".into() };
        let (pads, blocks) = (some("pad", self.pads.len()), some("block", self.blocks.len()));
        let rods = some("rod", self.rods.len());
        let _ = writeln!(
            out,
            "\nconst nh_machine {symbol} = {{{}, {symbol}_link, {}, {pads}, {blocks}, {friction}, {rods}}};",
            self.links.len(),
            list(&self.gravity)
        );
        out
    }

    /// Stiffness and damping of the stop of each joint. No drawing says how much a stop gives
    /// way, so it is as good as rigid here: what hits it neither sinks in by more than some hundredths of
    /// a degree nor bounces. The force of the blow is that of a step of the engine, not the real one.
    fn stops(&self) -> Vec<(f64, f64)> {
        const RATE: f64 = 20000.0; // 1/s
        self.felt(&self.at_start()).iter().map(|i| (i * RATE * RATE, 4.0 * i * RATE)).collect()
    }
}

/// So that C reads back the same bits.
fn number(x: f64) -> String {
    format!("{x:e}")
}
