//! URDF, which nearly every robot program reads, in both directions
//! (<http://wiki.ros.org/urdf/XML>). It has no word for rotors, springs, play and servos.

use crate::model::*;
use crate::read::Reading;
use crate::space::*;
use crate::write::*;
use crate::xml::{self, Element, escaped};
use nihilo_ir::{Diag, Diags};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// `None` with an error among what is said. The link that nothing carries is fixed in the world.
pub fn read(file: &str, text: &str) -> (Option<Bodies>, Diags) {
    let root = match xml::parse(file, text) {
        Ok(root) => root,
        Err(d) => return (None, d.into()),
    };
    let mut u = Urdf { r: Reading { file, said: Diags::default() }, bodies: Bodies::default() };
    if root.name != "robot" {
        u.r.wrong(&root, "this is not a robot in URDF", "its outermost element is `<robot>`");
        return (None, u.r.said);
    }
    u.bodies.name = root.get("name").unwrap_or("robot").into();
    u.bodies.gravity = [0.0, 0.0, -9.81];
    u.robot(&root);
    if !u.r.said.has_errors() {
        u.r.said.extend(u.bodies.check());
    }
    ((!u.r.said.has_errors()).then_some(u.bodies), u.r.said)
}

struct Urdf<'a> {
    r: Reading<'a>,
    bodies: Bodies,
}

fn end<'e>(joint: &'e Element, which: &str) -> &'e str {
    joint.children.iter().find(|c| c.name == which).and_then(|c| c.get("link")).unwrap_or_default()
}

impl Urdf<'_> {
    fn robot(&mut self, root: &Element) {
        let mut links = BTreeMap::new();
        for l in root.all("link") {
            let Some(name) = l.get("name") else {
                self.r.wrong(l, "it has no `name`", "give each link one of its own");
                continue;
            };
            if links.insert(name, l).is_some() {
                self.r.wrong(l, format!("link `{name}` exists twice"), "give each link a name of its own");
            }
        }
        // By parent, in the order of the file.
        let mut behind: BTreeMap<&str, Vec<&Element>> = BTreeMap::new();
        let mut carried = BTreeMap::new();
        for j in root.all("joint") {
            let (parent, child) = (end(j, "parent"), end(j, "child"));
            for name in [parent, child] {
                if !links.contains_key(name) {
                    self.r.wrong(
                        j,
                        format!("there is no link `{name}`"),
                        "name the links in `<parent link=\"..\"/>` and `<child link=\"..\"/>`",
                    );
                }
            }
            if carried.insert(child, j).is_some() {
                self.r.refused(j, format!("a second joint that carries `{child}`"), "only trees are; keep one of the two");
            }
            behind.entry(parent).or_default().push(j);
        }
        if self.r.said.has_errors() {
            return;
        }
        let roots: Vec<&Element> = root.all("link").filter(|l| !carried.contains_key(l.get("name").unwrap_or_default())).collect();
        // Outwards, each branch to its end before the next one.
        let mut open: Vec<(&Element, Option<usize>, Option<&Element>)> = roots.into_iter().rev().map(|l| (l, None, None)).collect();
        while let Some((l, parent, joint)) = open.pop() {
            let name = l.get("name").unwrap_or_default();
            let mut link = self.link(l, name);
            link.parent = parent;
            if let Some(j) = joint {
                link.pose = self.origin(j);
                link.joint = self.joint(j);
            }
            if link.joint == Joint::Free && parent.is_some_and(|p| self.bodies.links[p].parent.is_none()) {
                // What it leaves stands still, so it flies from the world.
                link.parent = None;
            }
            let bare = link.joint == Joint::Fixed && link.mass.kg == 0.0 && link.solids.is_empty();
            if bare && link.parent.is_some() && !behind.contains_key(name) {
                // Only a place with a name.
                self.bodies.frames.push(Frame { name: link.name, link: parent, pose: link.pose });
                continue;
            }
            self.bodies.links.push(link);
            let here = self.bodies.links.len() - 1;
            for j in behind.get(name).into_iter().flatten().rev() {
                open.push((links[end(j, "child")], Some(here), Some(j)));
            }
        }
        if self.bodies.links.len() + self.bodies.frames.len() < links.len() {
            self.r.refused(root, "a ring of links", "one link has to be carried by none");
        }
    }

    fn list<const N: usize>(&mut self, e: &Element, name: &str) -> Option<[f64; N]> {
        let text = e.get(name)?;
        self.r.exactly(e, name, text)
    }
    fn one(&mut self, e: &Element, name: &str) -> Option<f64> {
        self.list::<1>(e, name).map(|[x]| x)
    }
    fn needed(&mut self, e: &Element, name: &str) -> f64 {
        if e.get(name).is_none() {
            self.r.wrong(e, format!("`{name}` is missing"), "see the documentation of URDF");
        }
        self.one(e, name).unwrap_or(0.0)
    }
    fn origin(&mut self, e: &Element) -> Pose {
        let Some(o) = e.child("origin") else { return Pose::NONE };
        let turn = self.list(o, "rpy").map_or(Turn::NONE, Turn::from_roll_pitch_yaw);
        Pose { at: self.list(o, "xyz").unwrap_or_default(), turn }
    }

    fn link(&mut self, e: &Element, name: &str) -> Link {
        let mut link =
            Link { name: name.into(), parent: None, pose: Pose::NONE, joint: Joint::Fixed, mass: Mass::default(), solids: Vec::new() };
        if let Some(i) = e.child("inertial") {
            let mut mass = Mass::default();
            match i.child("mass") {
                Some(m) => mass.kg = self.needed(m, "value"),
                None => self.r.wrong(i, "`<mass>` is missing", "add `<mass value=\"..\"/>` in kg"),
            }
            match i.child("inertia") {
                Some(m) => mass.inertia = ["ixx", "iyy", "izz", "ixy", "ixz", "iyz"].map(|n| self.needed(m, n)),
                None => self.r.wrong(i, "`<inertia>` is missing", "add the moments about the centre of mass in kg m2"),
            }
            link.mass = mass.at(self.origin(i));
        }
        for (kind, hard) in [("collision", true), ("visual", false)] {
            for s in e.all(kind) {
                let Some(shape) = s.child("geometry").and_then(|g| self.shape(g)) else { continue };
                let pose = self.origin(s);
                link.solids.push(Solid { name: s.get("name").unwrap_or_default().into(), pose, shape, hard, colour: None });
            }
        }
        link
    }

    /// `None` for meshes, which are left out.
    fn shape(&mut self, e: &Element) -> Option<Shape> {
        let s = e.children.first()?;
        let shape = match s.name.as_str() {
            "box" => Shape::Box { half: self.list::<3>(s, "size")?.map(|x| x / 2.0) },
            "sphere" => Shape::Ball { radius: self.needed(s, "radius") },
            "cylinder" => Shape::Cylinder { radius: self.needed(s, "radius"), half: self.needed(s, "length") / 2.0 },
            "capsule" => Shape::Capsule { radius: self.needed(s, "radius"), half: self.needed(s, "length") / 2.0 },
            _ => return None,
        };
        Some(shape)
    }

    fn joint(&mut self, e: &Element) -> Joint {
        let name = e.get("name").unwrap_or_else(|| {
            self.r.wrong(e, "it has no `name`", "give each joint one of its own");
            ""
        });
        let kind = e.get("type").unwrap_or_default();
        match kind {
            "fixed" => return Joint::Fixed,
            "floating" => return Joint::Free,
            "revolute" | "continuous" | "prismatic" => {}
            "planar" => {
                self.r.refused(e, "a planar joint", "use two sliding joints and one that turns");
                return Joint::Fixed;
            }
            _ => {
                self.r.wrong(e, format!("there is no joint `{kind}`"), "use `revolute`, `continuous`, `prismatic`, `fixed` or `floating`");
                return Joint::Fixed;
            }
        }
        if let Some(m) = e.child("mimic") {
            self.r.refused(m, "a joint that follows another", "take `<mimic>` out and drive the joint by itself");
        }
        let along = e.child("axis").map_or(Some([1.0, 0.0, 0.0]), |a| self.list(a, "xyz"));
        // Without a direction `check` complains.
        let mut a = Axis::new(name, along.and_then(unit).unwrap_or_default());
        if let Some(d) = e.child("dynamics") {
            a.damping = self.one(d, "damping").unwrap_or(0.0);
            a.friction = self.one(d, "friction").unwrap_or(0.0);
        }
        match e.child("limit") {
            Some(l) => {
                if kind != "continuous" {
                    a.range = Some((self.one(l, "lower").unwrap_or(0.0), self.one(l, "upper").unwrap_or(0.0)));
                }
                let effort = self.one(l, "effort").unwrap_or(0.0);
                if effort != 0.0 {
                    a.motor = Some(Motor { torque: Some(effort), ..Default::default() });
                }
            }
            None if kind != "continuous" => self.r.wrong(e, "`<limit>` is missing", "give `lower` and `upper`, or call it `continuous`"),
            None => {}
        }
        if kind == "prismatic" { Joint::Slide(a) } else { Joint::Hinge(a) }
    }
}

/// The robot for other programs, and what URDF could not take along (B004).
pub fn write(b: &Bodies) -> (String, Diags) {
    let mut out = format!("<?xml version=\"1.0\"?>\n<robot name=\"{}\">\n", escaped(&b.name));
    let mut said = Diags::default();
    said.0.extend(crate::write::without_pads(b));
    let roots: Vec<&Link> = b.links.iter().filter(|l| l.parent.is_none()).collect();
    // One link has to carry all others, and it stands still at the origin. If none does, that is the world.
    let one = roots.len() == 1 && roots[0].joint == Joint::Fixed && roots[0].pose == Pose::NONE;
    let needed = !one || b.frames.iter().any(|f| f.link.is_none()) || !b.around.is_empty();
    let mut world = String::from("world");
    while b.link(&world).is_some() || b.frames.iter().any(|f| f.name == world) {
        world.push('_');
    }
    if needed {
        let _ = writeln!(out, "  <link name=\"{world}\">");
        b.around.iter().for_each(|s| solid(&mut out, s));
        out += "  </link>\n";
    }
    let mut lost = Lost::default();
    for (i, l) in b.links.iter().enumerate() {
        let _ = writeln!(out, "  <link name=\"{}\">", escaped(&l.name));
        if l.mass.kg > 0.0 || l.joint != Joint::Fixed {
            let [xx, yy, zz, xy, xz, yz] = some_inertia(l.mass).map(short);
            let at = origin(Pose::NONE.moved(l.mass.centre));
            let kg = short(l.mass.kg.max(1e-9));
            let _ = write!(
                out,
                "    <inertial>\n      {at}\n      <mass value=\"{kg}\"/>\n      <inertia ixx=\"{xx}\" iyy=\"{yy}\" izz=\"{zz}\" ixy=\"{xy}\" ixz=\"{xz}\" iyz=\"{yz}\"/>\n    </inertial>\n"
            );
        }
        l.solids.iter().for_each(|s| solid(&mut out, s));
        out += "  </link>\n";
        if l.parent.is_some() || needed {
            joint(&mut out, b, i, &world);
        }
        if let Some(a) = l.joint.axis() {
            left_out(a, &mut lost);
            if a.motor.as_ref().is_some_and(|m| !m.over.is_empty()) {
                let text = "that the belt of @ runs over other joints was left out: URDF knows no such gear";
                lost.add(
                    text,
                    "take the MJCF file, or turn the motor in your program by what those joints do",
                    &a.name,
                    &format!("`{}`", a.name),
                    None,
                );
            }
        }
    }
    for r in &b.rods {
        let text = "URDF is a tree and has no word for @: without it the joints that it moves swing freely";
        lost.add(
            text,
            "take the MJCF file, or work out in your program where those joints stand",
            &r.name,
            &format!("the rod `{}`", r.name),
            None,
        );
    }
    said.0.extend(lost.said());
    if b.links.iter().flat_map(|l| &l.solids).chain(&b.around).any(|s| matches!(s.shape, Shape::Ellipsoid { .. })) {
        said.push(
            Diag::warning("B004", "ellipsoids became boxes: URDF has none")
                .help("put boxes or balls into the source where the shape matters"),
        );
    }
    // Places are links without mass, as usual.
    for f in &b.frames {
        let name = escaped(&f.name);
        let parent = f.link.map_or(world.clone(), |l| escaped(&b.links[l].name));
        let at = origin(f.pose);
        let _ = write!(
            out,
            "  <link name=\"{name}\"/>\n  <joint name=\"{name}/fixed\" type=\"fixed\">\n    {at}\n    <parent link=\"{parent}\"/>\n    <child link=\"{name}\"/>\n  </joint>\n"
        );
    }
    out += "</robot>\n";
    (out, said)
}

fn origin(p: Pose) -> String {
    format!("<origin xyz=\"{}\" rpy=\"{}\"/>", list(&p.at), list(&p.turn.roll_pitch_yaw()))
}

fn solid(out: &mut String, s: &Solid) {
    let mut pose = s.pose;
    let shape = match s.shape {
        Shape::Box { half } => format!("<box size=\"{}\"/>", list(&half.map(|x| 2.0 * x))),
        Shape::Ball { radius } => format!("<sphere radius=\"{}\"/>", short(radius)),
        Shape::Cylinder { radius, half } => format!("<cylinder radius=\"{}\" length=\"{}\"/>", short(radius), short(2.0 * half)),
        Shape::Capsule { radius, half } => format!("<capsule radius=\"{}\" length=\"{}\"/>", short(radius), short(2.0 * half)),
        // The box around it: there is no such shape.
        Shape::Ellipsoid { half } => format!("<box size=\"{}\"/>", list(&half.map(|x| 2.0 * x))),
    };
    pose.turn = Turn::new(pose.turn.0).unwrap_or(Turn::NONE);
    let kind = if s.hard { "collision" } else { "visual" };
    let name = if s.name.is_empty() { String::new() } else { format!(" name=\"{}\"", escaped(&s.name)) };
    let _ = write!(out, "    <{kind}{name}>\n      {}\n      <geometry>{shape}</geometry>\n    </{kind}>\n", origin(pose));
}

fn joint(out: &mut String, b: &Bodies, i: usize, world: &str) {
    let l = &b.links[i];
    let parent = l.parent.map_or(world.into(), |p| escaped(&b.links[p].name));
    // Angles count from where the link stands as `origin` says.
    let (kind, pose) = match &l.joint {
        Joint::Fixed => ("fixed", l.pose),
        Joint::Free => ("floating", l.pose),
        Joint::Hinge(a) => {
            let back = Pose { at: [0.0; 3], turn: Turn::about(a.along, -a.zero) };
            (if a.range.is_some() { "revolute" } else { "continuous" }, if a.zero == 0.0 { l.pose } else { l.pose.carry(back) })
        }
        Joint::Slide(a) => ("prismatic", l.pose.carry(Pose::NONE.moved(scale(a.along, -a.zero)))),
    };
    let name = l.joint.axis().map_or_else(|| format!("{}/joint", l.name), |a| a.name.clone());
    let _ = write!(out, "  <joint name=\"{}\" type=\"{kind}\">\n    {}\n", escaped(&name), origin(pose));
    let _ = write!(out, "    <parent link=\"{parent}\"/>\n    <child link=\"{}\"/>\n", escaped(&l.name));
    if let Some(a) = l.joint.axis() {
        let _ = writeln!(out, "    <axis xyz=\"{}\"/>", list(&a.along));
        let effort = a.motor.as_ref().and_then(|m| Some(m.torque? * m.ratio.abs()));
        let slide = matches!(l.joint, Joint::Slide(_));
        if effort.is_some() || a.range.is_some() || slide {
            // The format wants a slide to have ends, and a speed: the one at which damping takes the whole torque.
            let ends = a.range.or(slide.then_some((-1e3, 1e3)));
            let ends = ends.map_or(String::new(), |(low, high)| format!("lower=\"{}\" upper=\"{}\" ", short(low), short(high)));
            let speed = effort.filter(|_| a.damping > 0.0).map_or(1e3, |t| t / a.damping);
            let _ = writeln!(out, "    <limit {ends}effort=\"{}\" velocity=\"{}\"/>", short(effort.unwrap_or(0.0)), short(speed));
        }
        // The format has one body for the joint and its motor.
        let motor = a.motor.clone().unwrap_or_default();
        let (damping, friction) = (a.damping + motor.damping, a.friction + motor.friction);
        if damping != 0.0 || friction != 0.0 {
            let _ = writeln!(out, "    <dynamics damping=\"{}\" friction=\"{}\"/>", short(damping), short(friction));
        }
    }
    *out += "  </joint>\n";
}

/// What of a joint does not fit into the format.
fn left_out(a: &Axis, lost: &mut Lost) {
    let mut what = Vec::new();
    if a.spring != 0.0 {
        what.push("its spring");
    }
    if let Some(m) = &a.motor {
        if m.rotor != 0.0 {
            what.push("the inertia of its rotor");
        }
        if m.gear.is_some() {
            what.push("play and stiffness of its gear");
        }
        if m.efficiency != 1.0 || m.efficiency_back != 1.0 {
            what.push("the losses of its gear");
        }
        if m.servo.is_some() {
            what.push("its servo");
        }
        if m.delay != 0.0 {
            what.push("its delay");
        }
    }
    if !what.is_empty() {
        let text = format!("URDF has no word for this of joint @: {}", what.join(", "));
        let help = "give MJCF to programs that read it, or enter these values there by hand";
        lost.add(&text, help, &a.name, &format!("`{}`", a.name), None);
    }
}
