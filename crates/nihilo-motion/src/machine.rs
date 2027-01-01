//! From a machine as its source describes it to bodies on joints, and from its scenarios to what acts on them.

use crate::film::{Film, Quantity};
use crate::model::*;
use crate::space::*;
use crate::write::Lost;
use nihilo_ir::machine::{Drive, JointId, JointKind, LinkId, Machine, MachineAction, MachineScenario, Object};
use nihilo_ir::solid::Form;
use nihilo_ir::{Diag, Diags, PinRef};
use std::fmt::Write as _;

/// C files that play the acts of a scenario to the bodies, beside [`ENGINE`].
pub const ACTS: &[(&str, &str)] =
    &[("nh_acts.h", include_str!("../../nihilo-native/rt/nh_acts.h")), ("nh_acts.c", include_str!("../../nihilo-native/rt/nh_acts.c"))];

/// Share of the critical damping in a gear that gives way. An estimate: metal and plastic gear trains swing for some
/// periods after a blow, and no data sheet of one says for how many.
const GEAR_DAMPING: f64 = 0.05;
/// N m/rad per kg m2 of a gear with play of which nobody says that it gives way: 300 Hz, stiffer than any joint
/// that a source would call stiff.
const STIFF: f64 = 1885.0 * 1885.0;
/// A rotor of which only the model of its motor says how heavy it is counts as this share of what hangs on the joint until that
/// speaks: little enough to change nothing about how the joint moves by itself.
const UNTOLD: f64 = 0.01;
/// How far a pad gives way under the whole weight, m, and its share of the critical damping, where the source does not say how stiff it is.
/// Estimates, about those of a sole of soft plastic.
const SINKS: f64 = 1e-3;
const PAD_DAMPING: f64 = 0.5;
/// The same for something in the scene, which is hard. An estimate: stiffer and it only bounces at a shorter time.
const THING_SINKS: f64 = 1e-4;

/// The bodies of a machine, and which is which.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moving {
    pub bodies: Bodies,
    /// Index in [`Bodies::links`] for each link of the machine. There a link comes after the one that carries it.
    pub links: Vec<usize>,
    /// The same for the link that each joint moves.
    pub joints: Vec<usize>,
    /// The same for what is loose in the scene. It stands behind all links of the machine.
    pub things: Vec<usize>,
    /// What each of [`Bodies::pads`] and [`Bodies::blocks`] is of.
    pub pads: Vec<Object>,
    pub blocks: Vec<Object>,
}

/// Something done to the bodies at some moment, a line of the table for `nh_acts.c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Act {
    /// Seconds since the scenario began; `None`: until something else is said about the same thing.
    pub from: f64,
    pub until: Option<f64>,
    /// Index in [`Bodies::links`].
    pub link: usize,
    pub deed: Deed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Hold,
    LetGo,
    /// N m about the axis of the joint, or N along it.
    Twist(f64),
    /// N along the world at a point of the link, m.
    Push {
        force: V3,
        point: V3,
    },
    Pinch(Thing),
}

/// Something in the way of a joint: `nh_thing` of nh_bodies.h.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thing {
    /// rad or m at which the joint reaches it.
    pub angle: f64,
    /// 1: it holds the joint above that angle, -1: below.
    pub side: i32,
    /// N/m
    pub stiffness: f64,
    /// m from the axis; 1 of a slide.
    pub lever: f64,
}

impl Moving {
    /// The base stands still in the world and its z points up, unless the machine is loose. `rotor` knows the moment of inertia of what turns with the shaft of a drive,
    /// kg m2, usually [`rotor`]; the machine itself does not say it. Without it only a simulation knows, from the model of the
    /// motor, and that is said (B009).
    pub fn new(m: &Machine, rotor: impl Fn(&Drive) -> Option<f64>) -> (Moving, Diags) {
        let mut said = Diags::default();
        let mut out = Moving { links: vec![usize::MAX; m.links.len()], ..Moving::default() };
        out.bodies = Bodies { name: m.name.clone(), gravity: [0.0, 0.0, -9.81], ..Bodies::default() };
        // From the base outwards, children in the order of the source.
        let mut open: Vec<LinkId> = m.base().into_iter().collect();
        while !open.is_empty() {
            let mut next = Vec::new();
            for id in open {
                let place = out.bodies.links.len();
                out.links[id] = place;
                out.bodies.links.push(link(m, id, &out.links, &rotor, &mut said));
                next.extend(m.joints.iter().filter(|j| j.parent == id).map(|j| j.child));
            }
            open = next;
        }
        out.joints = m.joints.iter().map(|j| out.links[j.child]).collect();
        for (j, &link) in m.joints.iter().zip(&out.joints) {
            let over = j.drive.iter().flat_map(|d| &d.over).map(|o| (out.joints[o.joint], o.by)).collect();
            if let Some(motor) = out.bodies.links[link].joint.axis_mut().and_then(|a| a.motor.as_mut()) {
                motor.over = over;
            }
        }
        out.bodies.rods = (m.rods.iter())
            .map(|r| Rod {
                name: r.name.clone(),
                link: r.ends.map(|e| Some(out.links[e.link])),
                at: r.ends.map(|e| scale(e.at_mm, 1e-3)),
                length: r.length_mm * 1e-3,
                stiffness: r.stiffness,
                damping: 0.0,
                radius: r.round_mm.map(|d| d * 0.5e-3),
            })
            .collect();
        out.stiffen();
        out.stand(m);
        for u in &m.units {
            if let Some((on, at)) = u.mount {
                out.bodies.frames.push(Frame { name: u.name.clone(), link: Some(out.links[on]), pose: at.into() });
            }
        }
        (out, said)
    }

    /// Whether nothing holds the base.
    pub fn loose(&self) -> bool {
        self.bodies.links.first().is_some_and(|l| l.joint == Joint::Free)
    }

    /// Index in [`Bodies::links`] of something that moves.
    pub fn link(&self, what: Object) -> Option<usize> {
        match what {
            Object::Link(l) => self.links.get(l).copied(),
            Object::Loose(i) => self.things.get(i).copied(),
            Object::Still(_) | Object::Ground => None,
        }
    }

    /// The ground, what stands on it, and what is loose there.
    fn stand(&mut self, m: &Machine) {
        if let (Some(at), Some(base)) = (m.loose, self.bodies.links.first_mut()) {
            (base.pose, base.joint) = (at.into(), Joint::Free);
        }
        for (i, (s, (f, at))) in m.stands().iter().flat_map(|s| s.forms.iter().map(move |f| (s, f))).enumerate() {
            let Some((shape, pose)) = solid(f, *at) else { continue };
            self.bodies.around.push(Solid { name: format!("{}/{i}", s.name), pose, shape, hard: true, colour: s.color.clone() });
        }
        self.bodies.block(None);
        for (i, s) in m.stands().iter().enumerate() {
            self.blocks.extend(s.forms.iter().filter(|(f, at)| solid(f, *at).is_some()).map(|_| Object::Still(i)));
        }
        let hold = m.ground.or(m.scene.as_ref().and_then(|s| s.hold));
        let rubber = |kg: f64, sinks: f64| {
            let hold = hold?;
            let stiffness = hold.stiffness.unwrap_or(kg * 9.81 / sinks);
            Some(Rubber { friction: hold.friction, stiffness, damping: 2.0 * PAD_DAMPING * (stiffness * kg).sqrt() })
        };
        let of_machine = rubber(self.bodies.links.iter().map(|l| l.mass.kg).sum(), SINKS);
        for l in m.loose_things() {
            self.things.push(self.bodies.links.len());
            self.bodies.links.push(Link {
                name: l.name.clone(),
                parent: None,
                pose: l.at.into(),
                joint: Joint::Free,
                mass: l.mass.into(),
                solids: solids(&l.name, &l.shapes, l.color.as_ref()),
            });
        }
        let Some(rubber_of_machine) = of_machine else { return };
        self.touchable(m, rubber_of_machine, rubber);
    }

    /// Pads and what they touch.
    fn touchable(&mut self, m: &Machine, rubber: Rubber, of_thing: impl Fn(f64, f64) -> Option<Rubber>) {
        for (i, (l, &link)) in m.links.iter().zip(&self.links).enumerate() {
            let pads = l.pads.iter().map(|p| Pad { link: Some(link), at: scale(p.at_mm, 1e-3), radius: p.radius_mm * 1e-3, rubber });
            self.bodies.pads.extend(pads);
            self.pads.resize(self.bodies.pads.len(), Object::Link(i));
        }
        if m.ground.is_some() {
            self.bodies.blocks.push(Block { link: None, pose: Pose::NONE, half: None, round: false });
            self.blocks.push(Object::Ground);
        }
        for (i, (l, &link)) in m.loose_things().iter().zip(&self.things).enumerate() {
            let Some(rubber) = of_thing(l.mass.kg, THING_SINKS) else { continue };
            self.bodies.pad(Some(link), rubber);
            self.pads.resize(self.bodies.pads.len(), Object::Loose(i));
            self.bodies.block(Some(link));
            self.blocks.resize(self.bodies.blocks.len(), Object::Loose(i));
        }
        // What stands still has corners for what is larger than it. They meet nothing but things.
        let heaviest = m.loose_things().iter().map(|l| l.mass.kg).reduce(f64::max);
        if let Some(rubber) = heaviest.and_then(|kg| of_thing(kg, THING_SINKS)) {
            self.bodies.pad(None, rubber);
            for (i, s) in m.stands().iter().enumerate() {
                let corners = s.forms.iter().filter_map(|(f, at)| solid(f, *at)).map(|(shape, _)| shape.corners().0.len());
                self.pads.extend(std::iter::repeat_n(Object::Still(i), corners.sum()));
            }
        }
        for (pad, &a) in self.pads.iter().enumerate() {
            for (block, &b) in self.blocks.iter().enumerate() {
                self.bodies.grips.extend(m.friction(a, b).map(|friction| Grip { pad, block, friction }));
            }
        }
    }

    /// Gears with a rotor behind them: what nobody has said about them follows from what they carry.
    fn stiffen(&mut self) {
        let felt = self.bodies.felt(&self.bodies.at_start());
        for (l, felt) in self.bodies.links.iter_mut().zip(felt) {
            let Some(m) = l.joint.axis_mut().and_then(|a| a.motor.as_mut()) else { continue };
            let rotor = m.rotor * m.ratio * m.ratio;
            let Some(g) = &mut m.gear else { continue };
            // The two sides swing against each other. Of an unknown rotor: as if it weighed as much as the other side.
            let swings = if rotor > 0.0 { rotor * (felt - rotor).max(0.0) / felt } else { felt / 2.0 };
            if rotor == 0.0 {
                m.rotor = UNTOLD * felt / (m.ratio * m.ratio);
            }
            if g.stiffness == 0.0 {
                g.stiffness = STIFF * swings;
            }
            g.damping = 2.0 * GEAR_DAMPING * (g.stiffness * swings).sqrt();
        }
    }

    /// Where everything is: the joints at these angles, the base if nothing holds it, and each of [`Moving::things`]. What nobody
    /// knows stands where it begins.
    pub fn poses(&self, angles: &[f64], base: Option<Pose>, thing: impl Fn(usize) -> Option<Pose>) -> Vec<Pose> {
        let mut out = self.bodies.poses_on(angles, base);
        for (k, &link) in self.things.iter().enumerate() {
            out[link] = thing(k).unwrap_or(out[link]);
        }
        out
    }

    /// Where each of [`Moving::things`] stands when a scenario begins.
    pub fn places(&self, s: &MachineScenario) -> Vec<Pose> {
        let at = |(k, &link): (usize, &usize)| s.places.get(&k).map_or(self.bodies.links[link].pose, |p| (*p).into());
        self.things.iter().enumerate().map(at).collect()
    }

    /// Where the joints stand when a scenario begins, one number for each link of the bodies. Those that rods move follow the ones that have a `pose`.
    pub fn start(&self, s: &MachineScenario) -> Result<Vec<f64>, Diag> {
        let mut angles = self.bodies.at_start();
        let mut held = vec![false; angles.len()];
        for (&j, &angle) in &s.pose {
            (angles[self.joints[j]], held[self.joints[j]]) = (angle, true);
        }
        match self.bodies.close(&mut angles, &held) {
            Ok(()) => Ok(angles),
            Err(apart) => Err(self.bodies.stuck(&apart, &format!("no pose of the scenario `{}`", s.name)).at_opt(s.origin.as_ref())),
        }
    }

    /// The machine as it moved. For each joint its angle and what its gear gave it, at moments `every` seconds apart; a joint
    /// that does not move has no angles. The curves of the torques show the most that the source allows.
    /// `base`: where that is in each picture, if nothing holds it, and `things` the same of each of [`Moving::things`].
    pub fn film(&self, m: &Machine, every: f64, angles: &[Vec<f64>], torques: &[Vec<f64>], base: &[Pose], things: &[Vec<Pose>]) -> Film {
        let count = angles.iter().chain(torques).map(Vec::len).max().unwrap_or(0).max(base.len());
        let count = things.iter().map(Vec::len).fold(count, usize::max);
        let pictures: Vec<Vec<Pose>> = (0..count)
            .map(|i| {
                let mut all = vec![0.0; self.bodies.links.len()];
                self.joints.iter().zip(angles).for_each(|(&link, a)| all[link] = a.get(i).copied().unwrap_or(0.0));
                self.poses(&all, base.get(i).copied(), |k| things.get(k)?.get(i).copied())
            })
            .collect();
        let mut film = Film::new(&self.bodies, every, &pictures);
        for ((j, &link), torque) in m.joints.iter().zip(&self.joints).zip(torques) {
            let what = if j.kind == JointKind::Slide { Quantity::Force } else { Quantity::Torque };
            if j.drive.is_some() && !torque.is_empty() {
                film.curve(link, what, torque, j.max_torque);
            }
        }
        film
    }

    /// What a scenario does to joints and links. Everything else it does is no matter of the bodies.
    pub fn acts(&self, m: &Machine, s: &MachineScenario) -> Vec<Act> {
        let mut out: Vec<Act> = Vec::new();
        for step in &s.steps {
            let of = |joint: JointId, deed: Deed, hold: Option<f64>| (self.joints[joint], deed, hold);
            let (link, deed, hold) = match &step.action {
                MachineAction::Block { joint, hold } => of(*joint, Deed::Hold, *hold),
                MachineAction::Release { joint } => of(*joint, Deed::LetGo, None),
                MachineAction::Load { joint, torque, hold } => of(*joint, Deed::Twist(*torque), *hold),
                MachineAction::Push { of, newtons, at_mm, hold } => {
                    // The world of the bodies is the frame of the base, or what a loose machine stands on.
                    let point = scale(*at_mm, 1e-3);
                    let Some(link) = self.link(*of) else { continue };
                    (link, Deed::Push { force: *newtons, point }, *hold)
                }
                MachineAction::Pinch { joint, thing, hold } => {
                    let (angle, side) = m.touches(*joint, thing);
                    let lever = if m.joints[*joint].kind == JointKind::Slide { 1.0 } else { thing.lever };
                    of(*joint, Deed::Pinch(Thing { angle, side: side as i32, stiffness: thing.stiffness, lever }), *hold)
                }
                MachineAction::Unit { .. }
                | MachineAction::Ambient { .. }
                | MachineAction::Cut { .. }
                | MachineAction::Stop { .. }
                | MachineAction::Go { .. }
                | MachineAction::Follow { .. }
                | MachineAction::LetGo => continue,
            };
            out.push(Act { from: step.at, until: hold.map(|h| step.at + h), link, deed });
        }
        out
    }
}

impl Moving {
    /// The bodies as a file for other programs needs them. In a simulation the model of a motor brakes its shaft and knows what it can give;
    /// a file has to say both itself: the friction from the package of the motor, the limit from the joint.
    pub fn alone(&self, m: &Machine) -> (Bodies, Diags) {
        let (mut bodies, mut lost) = (self.bodies.clone(), Lost::default());
        for (j, &link) in m.joints.iter().zip(&self.joints) {
            let Some(d) = &j.drive else { continue };
            let Some(motor) = bodies.links[link].joint.axis_mut().and_then(|a| a.motor.as_mut()) else { continue };
            let turns = d.ratio.abs();
            motor.torque = j.max_torque.map(|t| t / turns);
            let name = m.part_name(d.unit, d.part);
            let mut warn = |text: &str, help: &str| lost.add(text, help, &j.name, &name, j.origin.as_ref());
            let on = on_shaft(m, d);
            let params = |p: &PinRef| &m.design(d.unit).parts[p.part].params;
            let value = |p: &PinRef, name: &str| params(p).get(name).map(|q| q.value);
            // `friction` alone may be anything, as in a gear.
            let rubs = |p: &PinRef| {
                let pair = |dry: &str, viscous: &str| Some((value(p, dry)?, value(p, viscous)?));
                pair("drag", "drag-speed").or_else(|| pair("friction", "viscous"))
            };
            let each: Vec<(f64, f64)> = on.iter().filter_map(rubs).collect();
            if each.is_empty() {
                let text = "no package says what brakes the shaft of @: the written file has no friction of it";
                warn(text, "add it to `friction` and `damping` of the joint in the file, or say `drag` and `drag-speed` in the package");
            }
            motor.friction = each.iter().map(|r| r.0).sum::<f64>() * turns;
            motor.damping = each.iter().map(|r| r.1).sum::<f64>() * turns * turns;
            if on.iter().any(|p| value(p, "by_load").is_some()) {
                let text = "what the load adds to the friction of @ was left out: the format knows none that follows the torque";
                warn(text, "add it to the dry friction of the joint, at the torque that matters most");
            }
        }
        (bodies, Diags(lost.said().collect()))
    }
}

/// Moment of inertia of what turns with the shaft of a drive, kg m2: the sum of the parameters `inertia` of all parts on it, and of a gear
/// `in-inertia` or `out-inertia`, for the side that is there. A motor with a gear of its own may say `rotor` instead, before its `gear`.
/// `None` if none has one. What stands for the load on the bench, and is not there in the machine, does not count.
pub fn rotor(m: &Machine, d: &Drive) -> Option<f64> {
    let design = m.design(d.unit);
    let says = |p: &PinRef| {
        let params = &design.parts[p.part].params;
        let side = design.def(p.part).ports.iter().find(|port| port.roles.first().is_some_and(|r| r.1 == p.pin));
        let at_the_shaft = params.get("inertia").or_else(|| params.get(&format!("{}-inertia", side?.name)));
        let before_the_gear = || {
            let gear = params.get("gear").map_or(1.0, |g| g.value);
            Some(params.get("rotor")?.value * gear * gear)
        };
        at_the_shaft.map(|q| q.value).or_else(before_the_gear)
    };
    let each: Vec<f64> = on_shaft(m, d).iter().filter_map(says).collect();
    (!each.is_empty()).then(|| each.iter().sum())
}

/// One pin of each part on the shaft of a drive, without what stands for the load on the bench.
fn on_shaft(m: &Machine, d: &Drive) -> Vec<PinRef> {
    let design = m.design(d.unit);
    let own = PinRef { part: d.part, pin: d.pin };
    let net = design.parts[d.part].pins[d.pin].map(|n| &design.nets[n].pins[..]);
    let mut pins: Vec<PinRef> = net.unwrap_or(&[own]).to_vec();
    pins.sort_unstable_by_key(|p| (p.part, p.pin));
    pins.dedup_by_key(|p| p.part);
    pins.retain(|p| !m.units[d.unit].replaced.contains(&p.part));
    pins
}

/// A form at its place, m.
fn solid(form: &Form, at: nihilo_ir::solid::Pose) -> Option<(Shape, Pose)> {
    let (shape, middle) = match form {
        Form::Box { low, high } => (Shape::Box { half: scale(sub(*high, *low), 0.5e-3) }, scale(add(*high, *low), 0.5e-3)),
        Form::Cylinder { radius, height } => {
            (Shape::Cylinder { radius: radius * 1e-3, half: height * 0.5e-3 }, [0.0, 0.0, height * 0.5e-3])
        }
        // The language has no words for these in a link.
        Form::Prism { .. } | Form::Turned { .. } => return None,
    };
    Some((shape, Pose::from(at).carry(Pose::NONE.moved(middle))))
}

fn solids(name: &str, shapes: &[nihilo_ir::machine::Shape], colour: Option<&String>) -> Vec<Solid> {
    let shapes = shapes.iter().filter_map(|s| solid(&s.form, s.at));
    shapes
        .enumerate()
        .map(|(i, (shape, pose))| Solid { name: format!("{name}/{i}"), pose, shape, hard: true, colour: colour.cloned() })
        .collect()
}

fn link(m: &Machine, id: LinkId, places: &[usize], rotor: &impl Fn(&Drive) -> Option<f64>, said: &mut Diags) -> Link {
    let l = &m.links[id];
    let mut out = Link {
        name: l.name.clone(),
        parent: None,
        pose: Pose::NONE,
        joint: Joint::Fixed,
        mass: m.mass(id).into(),
        solids: solids(&l.name, &l.shapes, None),
    };
    let Some(j) = m.holds(id).map(|j| &m.joints[j]) else { return out };
    out.parent = Some(places[j.parent]);
    out.pose = j.at.into();
    if j.kind == JointKind::Fixed {
        return out;
    }
    let mut a = Axis::new(&j.name, j.axis);
    // Only a hinge without end has none; an end that is open alone is farther than anything goes.
    a.range = (j.range.min.is_finite() || j.range.max.is_finite()).then(|| (j.range.min.max(-1e6), j.range.max.min(1e6)));
    a.friction = j.friction;
    a.damping = j.damping;
    a.motor = j.drive.as_ref().map(|d| {
        let turns = rotor(d);
        let gives = d.stiffness.is_some() || d.backlash > 0.0;
        if turns.is_none() {
            let without = if gives { "a hundredth of what hangs on the joint" } else { "nothing" };
            let name = m.part_name(d.unit, d.part);
            let text = format!(
                "nobody says how heavy what turns with the shaft of {name} is: until a model does so in a simulation, it counts {without}"
            );
            let help = "give its moment of inertia in the package of the motor";
            said.push(Diag::warning("B009", text).at_opt(j.origin.as_ref()).about(&j.name).help(help));
        }
        Motor {
            ratio: d.ratio,
            zero: d.zero,
            rotor: turns.unwrap_or(0.0),
            efficiency: d.efficiency,
            // What is lost is taken for dry friction between the teeth: that takes as much on the way back.
            efficiency_back: 2.0 - 1.0 / d.efficiency,
            gear: (gives && (turns != Some(0.0) || !d.over.is_empty())).then(|| Gear {
                stiffness: d.stiffness.unwrap_or(0.0),
                damping: 0.0,
                backlash: d.backlash,
            }),
            ..Motor::default()
        }
    });
    out.joint = if j.kind == JointKind::Slide { Joint::Slide(a) } else { Joint::Hinge(a) };
    out
}

/// C text that defines `const nh_act <symbol>[]`, sorted by time, and `const int <symbol>_count`.
pub fn acts_table(acts: &[Act], symbol: &str) -> String {
    let picoseconds = |t: f64| (t.max(0.0) * 1e12).round() as u64;
    let mut sorted: Vec<&Act> = acts.iter().collect();
    sorted.sort_by_key(|a| picoseconds(a.from));
    let list = |v: V3| format!("{{{:e}, {:e}, {:e}}}", v[0], v[1], v[2]);
    let mut out = format!("#include \"nh_acts.h\"\n\nconst int {symbol}_count = {};\nconst nh_act {symbol}[] = {{\n", acts.len());
    for a in &sorted {
        let until = a.until.map_or("UINT64_MAX".into(), |t| picoseconds(t).to_string());
        let deed = match a.deed {
            Deed::Hold => "NH_HOLD, .link = ".into(),
            Deed::LetGo => "NH_LET_GO, .link = ".into(),
            Deed::Twist(torque) => format!("NH_TWIST, .torque = {torque:e}, .link = "),
            Deed::Push { force, point } => format!("NH_PUSH, .force = {}, .point = {}, .link = ", list(force), list(point)),
            Deed::Pinch(t) => format!(
                "NH_PINCH, .thing = {{.angle = {:e}, .side = {}, .stiffness = {:e}, .lever = {:e}}}, .link = ",
                t.angle, t.side, t.stiffness, t.lever
            ),
        };
        let _ = writeln!(out, "    {{.from = {}, .until = {until}, .deed = {deed}{}}},", picoseconds(a.from), a.link);
    }
    if acts.is_empty() {
        out.push_str("    {0},\n"); // C has no empty table
    }
    out + "};\n"
}
