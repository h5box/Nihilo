//! The bodies of a machine from its source.

use crate::model::{Axis, Bodies, Frame, Gear, Joint, Link, Motor, Shape, Solid};
use crate::space::{Mass, Pose, Turn};
use nihilo_ir::machine::{JointKind, LinkId, Machine};
use nihilo_ir::solid::Form;
use nihilo_ir::{Diag, Diags};

/// m/s2, by agreement (CGPM 1901). The source has z pointing up.
const GRAVITY: f64 = 9.80665;
const MM: f64 = 1e-3;

fn pose(p: &nihilo_ir::solid::Pose) -> Pose {
    Pose { at: p.at_mm.map(|v| v * MM), turn: Turn(p.quat) }
}

/// Links in an order in which each stands behind the one that carries it.
fn order(m: &Machine) -> Vec<LinkId> {
    let mut out: Vec<LinkId> = m.base().into_iter().collect();
    let mut next = 0;
    while next < out.len() {
        let parent = out[next];
        out.extend(m.joints.iter().filter(|j| j.parent == parent).map(|j| j.child));
        next += 1;
    }
    out
}

/// The machine without its circuits: each link weighs what is mounted on it as well. Every unit
/// is a frame by its name, so that one can ask where a board is. A drive that does not say what its
/// rotor weighs gets a rigid gear and a rotor without mass (B007).
pub fn bodies(m: &Machine) -> (Bodies, Diags) {
    let order = order(m);
    let place = |link: LinkId| order.iter().position(|l| *l == link);
    let links = order.iter().map(|&id| {
        let link = &m.links[id];
        let held = m.joints.iter().find(|j| j.child == id);
        let whole = m.mass(id);
        let solids = link.shapes.iter().enumerate().filter_map(|(i, s)| {
            // A box may stand beside its place, a cylinder stands on it.
            let (shape, middle) = match &s.form {
                Form::Box { low, high } => {
                    let half = [0, 1, 2].map(|k| (high[k] - low[k]) / 2.0 * MM);
                    (Shape::Box { half }, [0, 1, 2].map(|k| (high[k] + low[k]) / 2.0 * MM))
                }
                Form::Cylinder { radius, height } => {
                    (Shape::Cylinder { radius: radius * MM, half: height / 2.0 * MM }, [0.0, 0.0, height / 2.0 * MM])
                }
                Form::Prism { .. } | Form::Turned { .. } => return None,
            };
            let at = pose(&s.at).then(Pose { at: middle, turn: Turn::NONE });
            Some(Solid { name: format!("{}{}", link.name, i + 1), pose: at, shape, hard: true })
        });
        Link {
            name: link.name.clone(),
            parent: held.and_then(|j| place(j.parent)),
            pose: held.map_or(Pose::NONE, |j| pose(&j.at)),
            joint: held.map_or(Joint::Fixed, joint),
            mass: Mass { kg: whole.kg, centre: whole.centre_mm.map(|v| v * MM), inertia: whole.inertia },
            solids: solids.collect(),
        }
    });
    let links = links.collect();
    let mounted = m.units.iter().filter_map(|u| Some((u, u.mount.as_ref()?)));
    let frames = mounted.map(|(u, (link, at))| Frame { name: u.name.clone(), link: place(*link), pose: pose(at) }).collect();
    let light = m.joints.iter().filter(|j| j.drive.as_ref().is_some_and(|d| d.rotor.is_none()));
    let said = light.map(|j| {
        let lost = if j.drive.as_ref().is_some_and(|d| d.stiffness.is_some()) { ", and its gear became rigid without play" } else { "" };
        Diag::warning("B007", format!("the rotor that drives {} weighs nothing{lost}: the source does not say its inertia", j.name))
            .at_opt(j.origin.as_ref())
            .about(&j.name)
            .help("write it behind the shaft, from the datasheet of the motor: `drive elbow/motor.shaft ratio 15 rotor 35gcm2`")
    });
    let said = Diags(said.collect());
    (Bodies { name: m.name.clone(), gravity: [0.0, 0.0, -GRAVITY], links, frames, ..Bodies::default() }, said)
}

fn joint(j: &nihilo_ir::machine::Joint) -> Joint {
    let motor = j.drive.as_ref().map(|d| Motor {
        ratio: d.ratio,
        rotor: d.rotor.unwrap_or(0.0),
        // The limit of the source is that of the joint.
        torque: j.max_torque.map(|t| t / (d.ratio.abs() * d.efficiency)),
        lasting: None,
        efficiency: d.efficiency,
        // As if all losses were friction, which takes the same share either way.
        efficiency_back: 2.0 - 1.0 / d.efficiency,
        gear: d.stiffness.filter(|_| d.rotor.is_some()).map(|stiffness| Gear {
            stiffness,
            damping: 0.0,
            backlash: d.backlash,
            friction: 0.0,
            rotor_damping: 0.0,
        }),
        servo: None,
        delay: 0.0,
    });
    let axis = Axis {
        range: (j.range.min.is_finite() && j.range.max.is_finite()).then_some((j.range.min, j.range.max)),
        damping: j.damping,
        friction: j.friction,
        motor,
        ..Axis::new(&j.name, j.axis)
    };
    match j.kind {
        JointKind::Fixed => Joint::Fixed,
        JointKind::Hinge => Joint::Hinge(axis),
        JointKind::Slide => Joint::Slide(axis),
    }
}
