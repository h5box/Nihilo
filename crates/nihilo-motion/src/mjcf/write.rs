//! From bodies to MJCF.

use crate::model::*;
use crate::space::*;
use crate::write::*;
use crate::xml::escaped;
use nihilo_ir::Diags;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Step of the simulation that the file asks for. Stops and dry friction are as stiff as it allows.
const STEP: f64 = 1e-3;

/// ` name="value"` unless it is the usual one.
fn unless(usual: f64, name: &str, value: f64) -> String {
    if value == usual { String::new() } else { format!(" {name}=\"{}\"", short(value)) }
}

fn place(p: Pose) -> String {
    let at = if p.at == [0.0; 3] { String::new() } else { format!(" pos=\"{}\"", list(&p.at)) };
    let turn = if p.turn == Turn::NONE { String::new() } else { format!(" quat=\"{}\"", list(&p.turn.0)) };
    at + &turn
}

struct Writer<'a> {
    b: &'a Bodies,
    out: String,
    /// Links whose joint stands in the body of the link behind them.
    merged: BTreeSet<usize>,
    said: Diags,
}

/// The robot for MuJoCo: masses, joints, friction, rotors, gears, servos with their limits and delay. What
/// MuJoCo has no word for is left out and said (B004).
pub fn write(b: &Bodies) -> (String, Diags) {
    let mut w = Writer { b, out: String::new(), merged: BTreeSet::new(), said: Diags::default() };
    w.said.0.extend(crate::write::without_pads(b));
    for (i, l) in b.links.iter().enumerate() {
        let mut behind = b.links.iter().filter(|c| c.parent == Some(i));
        let only = behind.next().filter(|_| behind.next().is_none());
        // Nothing that moves may be without mass there, but a body may have several joints.
        let bare = l.mass.kg == 0.0
            && l.solids.is_empty()
            && !b.frames.iter().any(|f| f.link == Some(i))
            && !b.rods.iter().any(|r| r.link.contains(&Some(i)));
        if bare && l.joint.axis().is_some_and(rigid) && only.is_some_and(|c| c.joint.axis().is_some_and(rigid)) {
            w.merged.insert(i);
        }
    }
    let gravity = list(&b.gravity);
    let _ = write!(
        w.out,
        "<mujoco model=\"{}\">\n  <compiler angle=\"radian\"/>\n  <option timestep=\"{STEP}\" integrator=\"implicitfast\" gravity=\"{gravity}\"/>\n",
        escaped(&b.name)
    );
    let hard = format!("{} 2", 2.0 * STEP);
    let _ = write!(
        w.out,
        "  <default>\n    <joint solreflimit=\"{hard}\" solreffriction=\"{hard}\"/>\n    <geom mass=\"0\"/>\n  </default>\n  <worldbody>\n"
    );
    b.around.iter().for_each(|s| w.solid(s, 2));
    b.frames.iter().filter(|f| f.link.is_none()).for_each(|f| w.frame(f, 2));
    w.balls(None, 2);
    for i in (0..b.links.len()).filter(|&i| b.links[i].parent.is_none()) {
        w.link(i, 2, Vec::new());
    }
    w.out.push_str("  </worldbody>\n");
    w.motors();
    w.out.push_str("</mujoco>\n");
    (w.out, w.said)
}

fn rigid(a: &Axis) -> bool {
    a.motor.as_ref().is_none_or(|m| m.gear.is_none())
}

/// Name of the joint between the link before the gear and the rotor.
fn rotor(a: &Axis) -> String {
    format!("{}/rotor", a.name)
}

/// Name of the place where a rod ends.
fn ball(r: &Rod, end: usize) -> String {
    format!("{}/{}", r.name, ["from", "to"][end])
}

impl Writer<'_> {
    fn line(&mut self, depth: usize, text: &str) {
        self.out.push_str(&"  ".repeat(depth));
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// `before` are the joints of merged links with where they stand in this one, outermost first.
    fn link(&mut self, i: usize, depth: usize, before: Vec<(usize, Pose)>) {
        let l = &self.b.links[i];
        let children = || (0..self.b.links.len()).filter(|&c| self.b.links[c].parent == Some(i));
        if self.merged.contains(&i) {
            for c in children() {
                let back = self.b.links[c].pose.back();
                let mut all: Vec<(usize, Pose)> = before.iter().map(|&(j, p)| (j, back.carry(p))).collect();
                all.push((i, back));
                self.link(c, depth, all);
            }
            return;
        }
        // Where the body stands when all its joints are at zero.
        let first = before.first().map_or(l.pose, |&(j, p)| self.b.links[j].pose.carry(p.back()));
        if let Some(a) = l.joint.axis().filter(|a| !rigid(a)) {
            self.rotor(a, &l.joint, first, depth);
        }
        self.line(depth, &format!("<body name=\"{}\"{}>", escaped(&l.name), place(first)));
        for (j, p) in before.into_iter().chain([(i, Pose::NONE)]) {
            self.joint(&self.b.links[j].joint, p, depth + 1);
        }
        self.inertial(l, depth + 1);
        l.solids.iter().for_each(|s| self.solid(s, depth + 1));
        self.b.frames.iter().filter(|f| f.link == Some(i)).for_each(|f| self.frame(f, depth + 1));
        self.balls(Some(i), depth + 1);
        for c in children().collect::<Vec<_>>() {
            self.link(c, depth + 1, Vec::new());
        }
        self.line(depth, "</body>");
    }

    /// The rotor behind a gear that gives way: a body without weight worth mentioning.
    fn rotor(&mut self, a: &Axis, joint: &Joint, pose: Pose, depth: usize) {
        let Some(m) = a.motor.as_ref().filter(|m| m.gear.is_some()) else { return };
        let kind = if matches!(joint, Joint::Slide(_)) { " type=\"slide\"" } else { "" };
        let name = escaped(&rotor(a));
        self.line(depth, &format!("<body name=\"{name}\"{}>", place(pose)));
        let joint = format!("<joint name=\"{name}\"{kind} axis=\"{}\" armature=\"{}\"", list(&a.along), short(m.rotor * m.ratio * m.ratio));
        let more = unless(0.0, "ref", a.zero) + &unless(0.0, "damping", m.damping) + &unless(0.0, "frictionloss", m.friction);
        self.line(depth + 1, &format!("{joint}{more}/>"));
        self.line(depth + 1, "<inertial pos=\"0 0 0\" mass=\"1e-9\" diaginertia=\"1e-12 1e-12 1e-12\"/>");
        self.line(depth, "</body>");
    }

    fn joint(&mut self, joint: &Joint, at: Pose, depth: usize) {
        let (a, kind) = match joint {
            Joint::Fixed => return,
            Joint::Free => return self.line(depth, "<freejoint/>"),
            Joint::Hinge(a) => (a, ""),
            Joint::Slide(a) => (a, " type=\"slide\""),
        };
        let pos = if at.at == [0.0; 3] { String::new() } else { format!(" pos=\"{}\"", list(&at.at)) };
        let axis = list(&at.turn.apply(a.along));
        let range = a.range.map_or(String::new(), |(low, high)| format!(" range=\"{}\"", list(&[low, high])));
        // What turns with a rigid gear is part of the joint.
        let rigid = a.motor.clone().filter(|m| m.gear.is_none()).unwrap_or_default();
        let armature = rigid.rotor * rigid.ratio * rigid.ratio;
        let more = [
            unless(0.0, "ref", a.zero),
            unless(0.0, "damping", a.damping + rigid.damping),
            unless(0.0, "frictionloss", a.friction + rigid.friction),
            unless(0.0, "armature", armature),
            unless(0.0, "stiffness", a.spring),
            unless(0.0, "springref", a.rest),
        ];
        self.line(depth, &format!("<joint name=\"{}\"{kind}{pos} axis=\"{axis}\"{range}{}/>", escaped(&a.name), more.concat()));
    }

    fn inertial(&mut self, l: &Link, depth: usize) {
        let (m, i) = (l.mass, some_inertia(l.mass));
        let text = format!("<inertial pos=\"{}\" mass=\"{}\" fullinertia=\"{}\"/>", list(&m.centre), short(m.kg.max(1e-9)), list(&i));
        self.line(depth, &text);
    }

    fn solid(&mut self, s: &Solid, depth: usize) {
        let (kind, size) = match s.shape {
            Shape::Box { half } => ("box", list(&half)),
            Shape::Ellipsoid { half } => ("ellipsoid", list(&half)),
            Shape::Ball { radius } => ("sphere", short(radius)),
            Shape::Cylinder { radius, half } => ("cylinder", list(&[radius, half])),
            Shape::Capsule { radius, half } => ("capsule", list(&[radius, half])),
        };
        let name = if s.name.is_empty() { String::new() } else { format!(" name=\"{}\"", escaped(&s.name)) };
        let soft = if s.hard { "" } else { " contype=\"0\" conaffinity=\"0\"" };
        self.line(depth, &format!("<geom{name} type=\"{kind}\" size=\"{size}\"{}{soft}/>", place(s.pose)));
    }

    fn frame(&mut self, f: &Frame, depth: usize) {
        self.line(depth, &format!("<site name=\"{}\"{}/>", escaped(&f.name), place(f.pose)));
    }

    /// The ends of rods on a link.
    fn balls(&mut self, link: Option<usize>, depth: usize) {
        for r in &self.b.rods {
            for e in (0..2).filter(|e| r.link[*e] == link) {
                self.line(depth, &format!("<site name=\"{}\" pos=\"{}\"/>", escaped(&ball(r, e)), list(&r.at[e])));
            }
        }
    }

    /// Gears that give way, then what drives.
    fn motors(&mut self) {
        let axes: Vec<&Axis> = self.b.axes().map(|(_, a)| a).collect();
        let gears: Vec<(&Axis, Gear)> = axes.iter().filter_map(|a| Some((*a, a.motor.as_ref()?.gear?))).collect();
        if !gears.is_empty() || !self.b.rods.is_empty() {
            self.line(1, "<tendon>");
            for r in &self.b.rods {
                self.line(2, &format!("<spatial name=\"{}\">", escaped(&r.name)));
                (0..2).for_each(|e| self.line(3, &format!("<site site=\"{}\"/>", escaped(&ball(r, e)))));
                self.line(2, "</spatial>");
            }
            for (a, g) in gears {
                let half = g.backlash / 2.0;
                let head = format!(
                    "<fixed name=\"{}/gear\" stiffness=\"{}\" damping=\"{}\"",
                    escaped(&a.name),
                    short(g.stiffness),
                    short(g.damping)
                );
                self.line(2, &format!("{head} springlength=\"{}\">", list(&[-half, half])));
                self.line(3, &format!("<joint joint=\"{}\" coef=\"1\"/>", escaped(&rotor(a))));
                self.line(3, &format!("<joint joint=\"{}\" coef=\"-1\"/>", escaped(&a.name)));
                for &(over, by) in a.motor.iter().flat_map(|m| &m.over) {
                    if let Some(o) = self.b.links[over].joint.axis() {
                        self.line(3, &format!("<joint joint=\"{}\" coef=\"{}\"/>", escaped(&o.name), short(-by)));
                    }
                }
                self.line(2, "</fixed>");
            }
            self.line(1, "</tendon>");
        }
        if !self.b.rods.is_empty() {
            // As stiff as its step allows: the real ones are stiffer. Its length is that of the file's own pose, where all joints are at 0.
            self.line(1, "<equality>");
            for r in &self.b.rods {
                let name = escaped(&r.name);
                self.line(
                    2,
                    &format!("<tendon name=\"{name}\" tendon1=\"{name}\" solref=\"{} 1\" solimp=\"0.99 0.9999 0.0001\"/>", 2.0 * STEP),
                );
            }
            self.line(1, "</equality>");
        }
        let driven: Vec<(&Axis, &Motor)> = axes.iter().filter_map(|a| Some((*a, a.motor.as_ref()?))).collect();
        let mut lost = Lost::default();
        for (a, m) in &driven {
            let name = format!("`{}`", a.name);
            if m.lasting.is_some() {
                let text = "what the motor of @ can do for good was left out: this file has no word for it";
                let help = "the greatest torque of the motor is written; keep the mean below the other one yourself";
                lost.add(text, help, &a.name, &name, None);
            }
            if m.efficiency != 1.0 || m.efficiency_back != 1.0 {
                let text = "the losses of the gear of @ were left out: MuJoCo knows none that follow the torque";
                let help = "add them to the dry friction of the joint, at the torque that matters most";
                lost.add(text, help, &a.name, &name, None);
            }
        }
        self.said.0.extend(lost.said());
        // An inertia alone is no motor.
        let acts = |m: &Motor| m.servo.is_some() || m.torque.is_some() || m.ratio != 1.0 || m.friction != 0.0 || m.damping != 0.0;
        let driven: Vec<(&Axis, &Motor)> = driven.into_iter().filter(|(_, m)| acts(m)).collect();
        if driven.is_empty() {
            return;
        }
        self.line(1, "<actuator>");
        for (a, m) in driven {
            let joint = if m.gear.is_some() { rotor(a) } else { a.name.clone() };
            let (joint, name) = (escaped(&joint), escaped(&a.name));
            let late = match (m.delay / STEP).ceil() as usize {
                0 => String::new(),
                n => format!(" delay=\"{}\" nsample=\"{n}\"", short(m.delay)),
            };
            let gear = unless(1.0, "gear", m.ratio);
            let limit = |what: &str| m.torque.map_or(String::new(), |t| format!(" {what}=\"{}\"", list(&[-t, t])));
            let text = match m.servo {
                Some(s) => {
                    let square = m.ratio * m.ratio;
                    let gains = format!("kp=\"{}\" kv=\"{}\"", short(s.kp / square), short(s.kd / square));
                    format!("<position name=\"{name}\" joint=\"{joint}\" {gains}{gear}{}{late}/>", limit("forcerange"))
                }
                None => format!("<motor name=\"{name}\" joint=\"{joint}\"{gear}{}{late}/>", limit("ctrlrange")),
            };
            self.line(2, &text);
        }
        self.line(1, "</actuator>");
    }
}
