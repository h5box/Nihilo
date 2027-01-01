//! From MJCF to bodies. What would move the robot otherwise and is not known here is refused;
//! contacts, meshes and pictures are left out.

use crate::model::*;
use crate::read::Reading;
use crate::space::*;
use crate::xml::{self, Element};
use nihilo_ir::Diags;
use std::collections::BTreeMap;

/// Attributes by class and element.
type Defaults = BTreeMap<String, BTreeMap<String, Vec<(String, String)>>>;

struct Mjcf<'a> {
    r: Reading<'a>,
    defaults: Defaults,
    degrees: bool,
    auto_limits: bool,
    euler: Vec<char>,
    /// Masses come from the shapes even where the file gives them.
    from_shapes: bool,
    bodies: Bodies,
}

/// Where in the file and in the robot something is read.
#[derive(Clone, Copy)]
struct Place<'e> {
    link: Option<usize>,
    /// Of the element around, in the frame of the link.
    pose: Pose,
    class: Option<&'e str>,
}

/// `None` with an error among what is said.
pub fn read(file: &str, text: &str) -> (Option<Bodies>, Diags) {
    let root = match xml::parse(file, text) {
        Ok(root) => root,
        Err(d) => return (None, d.into()),
    };
    let bodies = Bodies { name: root.get("model").unwrap_or("robot").into(), gravity: [0.0, 0.0, -9.81], ..Default::default() };
    let mut m = Mjcf {
        r: Reading { file, said: Diags::default() },
        defaults: Defaults::new(),
        degrees: true,
        auto_limits: true,
        euler: "xyz".chars().collect(),
        from_shapes: false,
        bodies,
    };
    if root.name != "mujoco" {
        m.r.wrong(&root, "this is not a description of a robot in MJCF", "its outermost element is `<mujoco>`");
        return (None, m.r.said);
    }
    m.settings(&root);
    m.classes(&root);
    for world in root.all("worldbody") {
        m.inside(world, Place { link: None, pose: Pose::NONE, class: None });
    }
    for actuators in root.all("actuator") {
        for a in &actuators.children {
            m.actuator(a);
        }
    }
    if !m.r.said.has_errors() {
        m.r.said.extend(m.bodies.check());
    }
    ((!m.r.said.has_errors()).then_some(m.bodies), m.r.said)
}

impl<'a> Mjcf<'a> {
    fn settings(&mut self, root: &Element) {
        for e in &root.children {
            match e.name.as_str() {
                "compiler" => self.compiler(e),
                "option" => {
                    if let Some(g) = e.get("gravity") {
                        self.bodies.gravity = self.r.exactly(e, "gravity", g).unwrap_or_default();
                    }
                    for name in ["density", "viscosity"] {
                        let on = e.get(name).is_some_and(|v| self.r.numbers(e, name, v).iter().any(|&x| x != 0.0));
                        if on {
                            self.r.left_out(
                                e,
                                format!("the robot moves without the `{name}` of the air"),
                                "the resistance of the air is not modelled",
                            );
                        }
                    }
                    for flag in e.all("flag").filter(|f| f.get("gravity") == Some("disable")) {
                        let _ = flag;
                        self.bodies.gravity = [0.0; 3];
                    }
                }
                "equality" | "deformable" => {
                    for c in &e.children {
                        self.r.refused(
                            c,
                            format!("`<{}>` in `<{}>`", c.name, e.name),
                            "only trees of rigid links are; take the element out",
                        );
                    }
                }
                "tendon" => {
                    let acts = ["range", "stiffness", "damping", "frictionloss", "armature", "actuatorfrcrange"];
                    for c in e.children.iter().filter(|c| acts.iter().any(|a| c.get(a).is_some())) {
                        self.r.refused(c, "a tendon that pulls", "take it out, or give the stiffness to the joints");
                    }
                }
                "include" => self.r.refused(e, "`<include>`", "put the content of that file here"),
                "extension" => self.r.refused(e, "a plugin", "take it out"),
                "worldbody" | "actuator" | "default" | "asset" | "visual" | "statistic" | "size" | "contact" | "sensor" | "keyframe"
                | "custom" => {}
                _ => self.r.wrong(e, "nobody knows this element", "see the reference of MJCF"),
            }
        }
    }

    fn compiler(&mut self, e: &Element) {
        for (name, value) in &e.attributes {
            match (name.as_str(), value.as_str()) {
                ("angle", v) => self.degrees = v != "radian",
                ("autolimits", v) => self.auto_limits = v != "false",
                ("inertiafromgeom", v) => self.from_shapes = v == "true",
                ("eulerseq", v) if v.len() == 3 && v.chars().all(|c| "xyzXYZ".contains(c)) => self.euler = v.chars().collect(),
                ("eulerseq", _) => self.r.wrong(e, "`eulerseq` is not three of x y z X Y Z", "`xyz` is the usual one"),
                ("settotalmass" | "boundmass" | "boundinertia" | "balanceinertia" | "inertiagrouprange", v) if v != "false" && v != "0" => {
                    self.r.refused(e, format!("`{name}`"), "write the masses that are meant into the bodies");
                }
                _ => {}
            }
        }
    }

    fn classes(&mut self, root: &Element) {
        self.defaults.insert("main".into(), BTreeMap::new());
        for e in root.all("default") {
            let name = e.get("class").unwrap_or("main");
            let start = self.defaults.get("main").cloned().unwrap_or_default();
            self.class(e, name, start);
            // The outermost class counts where none is named, whatever it is called.
            let main = self.defaults.get(name).cloned().unwrap_or_default();
            self.defaults.insert("main".into(), main);
        }
    }
    fn class(&mut self, e: &Element, name: &str, mut have: BTreeMap<String, Vec<(String, String)>>) {
        for c in e.children.iter().filter(|c| c.name != "default") {
            let known = have.entry(c.name.clone()).or_default();
            for (a, v) in &c.attributes {
                known.retain(|(k, _)| k != a);
                known.push((a.clone(), v.clone()));
            }
        }
        for c in e.all("default") {
            match c.get("class") {
                Some(inner) => self.class(c, inner, have.clone()),
                None => self.r.wrong(c, "a class within another has no name", "add `class`"),
            }
        }
        self.defaults.insert(name.into(), have);
    }

    /// The element with what its class says and it does not.
    fn whole(&mut self, e: &Element, class: Option<&str>) -> Element {
        let mut out = Element { children: Vec::new(), ..e.clone() };
        let class = e.get("class").or(class).unwrap_or("main");
        let Some(known) = self.defaults.get(class) else {
            self.r.wrong(e, format!("there is no class `{class}`"), "declare it in `<default>`");
            return out;
        };
        for (name, value) in known.get(&e.name).into_iter().flatten() {
            // One way to say where something points replaces the others.
            const POINTS: [&str; 6] = ["quat", "axisangle", "xyaxes", "zaxis", "euler", "fromto"];
            let other = POINTS.contains(&name.as_str()) && POINTS.iter().any(|p| e.get(p).is_some());
            if out.get(name).is_none() && !other {
                out.attributes.push((name.clone(), value.clone()));
            }
        }
        out
    }

    fn list<const N: usize>(&mut self, e: &Element, name: &str) -> Option<[f64; N]> {
        let text = e.get(name)?;
        self.r.exactly(e, name, text)
    }
    fn one(&mut self, e: &Element, name: &str) -> Option<f64> {
        self.list::<1>(e, name).map(|[x]| x)
    }
    fn angle(&self, x: f64) -> f64 {
        if self.degrees { x.to_radians() } else { x }
    }

    fn turn(&mut self, e: &Element) -> Turn {
        const ALONG: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mut given =
            e.attributes.iter().map(|(n, _)| n.as_str()).filter(|n| ["quat", "axisangle", "xyaxes", "zaxis", "euler"].contains(n));
        let Some(how) = given.next() else { return Turn::NONE };
        if given.next().is_some() {
            self.r.wrong(e, "it says twice where it points", "keep one of `quat`, `axisangle`, `xyaxes`, `zaxis`, `euler`");
        }
        let errors = self.r.said.0.len();
        let turn = match how {
            "quat" => self.list(e, how).and_then(Turn::new),
            "axisangle" => self.list(e, how).and_then(|[x, y, z, a]: [f64; 4]| Some(Turn::about(unit([x, y, z])?, self.angle(a)))),
            "zaxis" => self.list(e, how).and_then(unit).map(Turn::z_to),
            "xyaxes" => self.list(e, how).and_then(|[a, b, c, d, f, g]: [f64; 6]| {
                let x = unit([a, b, c])?;
                let y = unit(sub([d, f, g], scale(x, dot(x, [d, f, g]))))?;
                Some(Turn::from_columns(x, y, cross(x, y)))
            }),
            _ => self.list(e, how).map(|angles: V3| {
                let steps = self.euler.iter().zip(angles);
                steps.fold(Turn::NONE, |t, (c, a)| {
                    let along = ALONG["xyz".find(c.to_ascii_lowercase()).unwrap_or(0)];
                    let step = Turn::about(along, self.angle(a));
                    // Small letters turn with the body, large ones stand still.
                    if c.is_lowercase() { t.carry(step) } else { step.carry(t) }
                })
            }),
        };
        if turn.is_none() && self.r.said.0.len() == errors {
            self.r.wrong(e, format!("`{how}` has no direction"), "it must not be 0");
        }
        turn.unwrap_or(Turn::NONE)
    }
    fn pose(&mut self, e: &Element) -> Pose {
        Pose { at: self.list(e, "pos").unwrap_or_default(), turn: self.turn(e) }
    }

    /// What stands in a body, a frame or the world, but for joints and masses.
    fn inside(&mut self, e: &Element, place: Place) {
        for c in &e.children {
            match c.name.as_str() {
                "body" => self.body(c, place),
                "frame" => {
                    let pose = place.pose.carry(self.pose(c));
                    if let Some(j) = c.children.iter().find(|j| matches!(j.name.as_str(), "joint" | "freejoint" | "inertial")) {
                        self.r.refused(j, "a joint or a mass within a `<frame>`", "put it into the body itself");
                    }
                    self.inside(c, Place { pose, class: c.get("childclass").or(place.class), ..place });
                }
                "geom" => {
                    let Some((solid, _)) = self.solid(c, place) else { continue };
                    match place.link {
                        Some(l) => self.bodies.links[l].solids.push(solid),
                        None => self.bodies.around.push(solid),
                    }
                }
                "site" => {
                    let whole = self.whole(c, place.class);
                    let pose = place.pose.carry(self.pose(&whole));
                    if let Some(name) = c.get("name") {
                        self.bodies.frames.push(Frame { name: name.into(), link: place.link, pose });
                    }
                }
                "replicate" | "composite" | "flexcomp" | "attach" | "plugin" => {
                    self.r.refused(c, format!("`<{}>`", c.name), "write out the bodies it stands for");
                }
                "joint" | "freejoint" | "inertial" if place.link.is_some() => {}
                "joint" | "freejoint" | "inertial" => self.r.wrong(c, "the world has neither joints nor a mass", "put it into a body"),
                "camera" | "light" => {}
                _ => self.r.wrong(c, "nobody knows this element", "see the reference of MJCF"),
            }
        }
    }

    fn body(&mut self, e: &Element, place: Place) {
        if e.get("gravcomp").is_some_and(|v| self.r.numbers(e, "gravcomp", v).iter().any(|&x| x != 0.0)) {
            self.r.refused(e, "`gravcomp`", "take it out: no motor of the robot does this work");
        }
        let class = e.get("childclass").or(place.class);
        let own = place.pose.carry(self.pose(e));
        let name = e.get("name").map_or_else(|| format!("body{}", self.bodies.links.len() + 1), String::from);
        let joints: Vec<&Element> = e.children.iter().filter(|c| c.name == "joint" || c.name == "freejoint").collect();
        let mut parent = place.link;
        // `next` is where the next link stands in the last one; `origin` where the body has its own origin in it.
        let (mut next, mut origin) = (own, [0.0; 3]);
        let count = joints.len();
        for (i, j) in joints.into_iter().enumerate() {
            let (joint, anchor) = self.joint(j, class);
            next = next.moved(next.turn.apply(anchor));
            next.at = if i == 0 { next.at } else { add(anchor, origin) };
            origin = scale(anchor, -1.0);
            if i + 1 < count {
                // Several joints in one body: links without mass between them.
                let link = Link { name: format!("{name}/{}", i + 1), parent, pose: next, joint, mass: Mass::default(), solids: Vec::new() };
                self.bodies.links.push(link);
                parent = Some(self.bodies.links.len() - 1);
                next = Pose::NONE;
            } else {
                self.finish(e, name.clone(), parent, next, joint, origin, class);
            }
        }
        if count == 0 {
            self.finish(e, name, parent, next, Joint::Fixed, origin, class);
        }
    }

    /// The link that carries what is in the body.
    #[allow(clippy::too_many_arguments)]
    fn finish(&mut self, e: &Element, name: String, parent: Option<usize>, pose: Pose, joint: Joint, origin: V3, class: Option<&str>) {
        let here = Pose::NONE.moved(origin);
        let link = self.bodies.links.len();
        self.bodies.links.push(Link { name: name.clone(), parent, pose, joint, mass: Mass::default(), solids: Vec::new() });
        let place = Place { link: Some(link), pose: here, class };
        let mass = match e.child("inertial").filter(|_| !self.from_shapes) {
            Some(i) => self.inertial(i),
            None => self.shapes(e, Place { pose: Pose::NONE, ..place }),
        };
        self.bodies.links[link].mass = mass.at(here);
        self.inside(e, place);
        // The link stands on its axis; where the file had it gets a name, unless it has one already.
        let there = format!("{name}/origin");
        if origin != [0.0; 3] && !self.bodies.frames.iter().any(|f| f.name == there) {
            self.bodies.frames.push(Frame { name: there, link: Some(link), pose: here });
        }
    }

    fn inertial(&mut self, e: &Element) -> Mass {
        let kg = self.one(e, "mass").unwrap_or_else(|| {
            self.r.wrong(e, "`mass` is missing", "give it in kg");
            0.0
        });
        let pose = self.pose(e);
        let inertia = match (e.get("fullinertia"), e.get("diaginertia")) {
            (Some(_), _) => self.list(e, "fullinertia").unwrap_or_default(),
            (_, Some(_)) => self.list(e, "diaginertia").map_or([0.0; 6], |[x, y, z]: V3| [x, y, z, 0.0, 0.0, 0.0]),
            _ => {
                self.r.wrong(e, "the moments of inertia are missing", "give `diaginertia` or `fullinertia`");
                [0.0; 6]
            }
        };
        Mass { kg, centre: [0.0; 3], inertia }.at(pose)
    }

    /// Mass of all shapes of a body, with those in frames.
    fn shapes(&mut self, e: &Element, place: Place) -> Mass {
        let mut sum = Mass::default();
        for c in &e.children {
            if c.name == "frame" {
                // What is wrong with it is said when its content is read.
                let before = self.r.said.clone();
                let pose = place.pose.carry(self.pose(c));
                self.r.said = before;
                sum = sum.plus(self.shapes(c, Place { pose, class: c.get("childclass").or(place.class), ..place }));
            } else if c.name == "geom" {
                let before = self.r.said.clone();
                let read = self.solid(c, place);
                self.r.said = before;
                if let Some((solid, mass)) = read {
                    sum = sum.plus(mass.at(solid.pose));
                } else {
                    let whole = self.whole(c, place.class);
                    let kind = whole.get("type").unwrap_or(if whole.get("mesh").is_some() { "mesh" } else { "sphere" });
                    let weightless = |name| whole.get(name).is_some_and(|v| v.trim().parse() == Ok(0.0));
                    if kind != "plane" && kind != "hfield" && !weightless("mass") && !weightless("density") {
                        let help = "add `<inertial>` to the body, or `mass=\"0\"` to the geom";
                        self.r.wrong(c, "the mass of this shape is not known, and the body has none of its own", help);
                    }
                }
            }
        }
        sum
    }

    /// A simple shape and its mass, in the frame of the link; `None` for a mesh, a plane, and what is wrong.
    fn solid(&mut self, e: &Element, place: Place) -> Option<(Solid, Mass)> {
        let e = &self.whole(e, place.class);
        let kind = e.get("type").unwrap_or(if e.get("mesh").is_some() { "mesh" } else { "sphere" });
        if e.get("shellinertia") == Some("true") {
            self.r.refused(e, "a hollow shape", "give the body an `<inertial>`");
        }
        let mut pose = self.pose(e);
        let mut size = e.get("size").map(|s| self.r.numbers(e, "size", s)).unwrap_or_default();
        let ends = self.list::<6>(e, "fromto");
        if let (Some([a, b, c, x, y, z]), "capsule" | "cylinder" | "box" | "ellipsoid") = (ends, kind) {
            let way = sub([x, y, z], [a, b, c]);
            let Some(along) = unit(way) else {
                self.r.wrong(e, "`fromto` has no length", "give two different points");
                return None;
            };
            pose = Pose { at: scale(add([a, b, c], [x, y, z]), 0.5), turn: Turn::z_to(along) };
            let width = size.first().copied().unwrap_or(0.0);
            size = if matches!(kind, "box" | "ellipsoid") { vec![width, width, norm(way) / 2.0] } else { vec![width, norm(way) / 2.0] };
        }
        let need = match kind {
            "sphere" => 1,
            "capsule" | "cylinder" => 2,
            "box" | "ellipsoid" => 3,
            "plane" | "mesh" | "hfield" | "sdf" => return None,
            _ => {
                self.r.wrong(e, format!("there is no shape `{kind}`"), "see the reference of MJCF");
                return None;
            }
        };
        // More numbers than a shape needs are allowed and mean nothing.
        if size.len() < need || size[..need].iter().any(|&x| x <= 0.0) {
            self.r.wrong(e, format!("a {kind} has {need} sizes above 0"), "give half of the edges or the radius in `size`");
            return None;
        }
        let shape = match kind {
            "sphere" => Shape::Ball { radius: size[0] },
            "capsule" => Shape::Capsule { radius: size[0], half: size[1] },
            "cylinder" => Shape::Cylinder { radius: size[0], half: size[1] },
            "box" => Shape::Box { half: [size[0], size[1], size[2]] },
            _ => Shape::Ellipsoid { half: [size[0], size[1], size[2]] },
        };
        let mass = match self.one(e, "mass") {
            Some(kg) => shape.weighing(kg),
            None => shape.mass(self.one(e, "density").unwrap_or(1000.0)),
        };
        let hard = e.get("contype") != Some("0") || e.get("conaffinity") != Some("0");
        Some((Solid { name: e.get("name").unwrap_or_default().into(), pose: place.pose.carry(pose), shape, hard, colour: None }, mass))
    }

    /// The joint, and a point of its axis in the frame of the body.
    fn joint(&mut self, e: &Element, class: Option<&str>) -> (Joint, V3) {
        if e.name == "freejoint" {
            return (Joint::Free, [0.0; 3]);
        }
        let e = &self.whole(e, class);
        let kind = e.get("type").unwrap_or("hinge");
        let hinge = match kind {
            "hinge" => true,
            "slide" => false,
            "free" => {
                // The usual friction of a joint would brake it in the air.
                for name in ["damping", "frictionloss", "armature", "stiffness"] {
                    if e.get(name).is_some_and(|v| self.r.numbers(e, name, v).iter().any(|&x| x != 0.0)) {
                        self.r.refused(e, format!("`{name}` of a free joint"), "use `<freejoint/>`, which has none");
                    }
                }
                return (Joint::Free, [0.0; 3]);
            }
            "ball" => {
                self.r.refused(e, "a ball joint", "use three hinges whose axes meet");
                return (Joint::Fixed, [0.0; 3]);
            }
            _ => {
                self.r.wrong(e, format!("there is no joint `{kind}`"), "use `hinge`, `slide` or `free`");
                return (Joint::Fixed, [0.0; 3]);
            }
        };
        let place = |m: &Self, x: f64| if hinge { m.angle(x) } else { x };
        let along = self.list(e, "axis").unwrap_or([0.0, 0.0, 1.0]);
        let name = e.get("name").map_or_else(|| format!("joint{}", self.bodies.links.len() + 1), String::from);
        // Without a direction `check` complains.
        let mut a = Axis::new(&name, unit(along).unwrap_or_default());
        a.zero = self.one(e, "ref").map_or(0.0, |x| place(self, x));
        a.rest = self.one(e, "springref").map_or(0.0, |x| place(self, x));
        a.damping = self.straight(e, "damping");
        a.spring = self.straight(e, "stiffness");
        a.friction = self.one(e, "frictionloss").unwrap_or(0.0);
        let range = self.list::<2>(e, "range").map(|r| r.map(|x| place(self, x)));
        let limited = match e.get("limited") {
            Some("true") => true,
            Some("false") => false,
            _ => self.auto_limits && range.is_some(),
        };
        if limited {
            match range {
                Some([low, high]) => a.range = Some((low, high)),
                None => self.r.wrong(e, "it is limited but has no `range`", "give both ends"),
            }
        }
        let armature = self.one(e, "armature").unwrap_or(0.0);
        if armature != 0.0 {
            a.motor = Some(Motor { rotor: armature, ..Default::default() });
        }
        let anchor = self.list(e, "pos").unwrap_or_default();
        (if hinge { Joint::Hinge(a) } else { Joint::Slide(a) }, anchor)
    }

    /// A value that newer versions of the format let grow with the angle or the speed.
    fn straight(&mut self, e: &Element, name: &str) -> f64 {
        let v = e.get(name).map(|v| self.r.numbers(e, name, v)).unwrap_or_default();
        if v.iter().skip(1).any(|&x| x != 0.0) {
            self.r.refused(e, format!("`{name}` that is no straight line"), "give one number");
        }
        v.first().copied().unwrap_or(0.0)
    }

    fn actuator(&mut self, e: &Element) {
        let e = &self.whole(e, None);
        let Some(name) = e.get("joint").or(e.get("jointinparent")) else {
            self.r.refused(e, "an actuator that does not drive a joint", "drive a hinge or a slide");
            return;
        };
        let Some(link) = self.bodies.joint(name) else {
            self.r.wrong(e, format!("there is no joint `{name}` that turns or slides"), "name one of the joints above");
            return;
        };
        let ratio = e.get("gear").map(|g| self.r.numbers(e, "gear", g)).and_then(|g| g.first().copied()).unwrap_or(1.0);
        let end = |r: Option<[f64; 2]>| r.map(|[a, b]| a.abs().max(b.abs()));
        let mut torque = end(self.list(e, "forcerange").filter(|_| e.get("forcelimited") != Some("false")));
        let delay = self.one(e, "delay").unwrap_or(0.0);
        let mut servo = None;
        match e.name.as_str() {
            "motor" => {
                let most = end(self.list(e, "ctrlrange").filter(|_| e.get("ctrllimited") != Some("false")));
                torque = torque.into_iter().chain(most).reduce(f64::min);
            }
            "position" => {
                let kp = self.one(e, "kp").unwrap_or(1.0);
                let mut kd = self.one(e, "kv").unwrap_or(0.0);
                if let Some(ratio) = self.one(e, "dampratio") {
                    let felt = self.bodies.felt(&self.bodies.at_start())[link];
                    kd = 2.0 * ratio * (kp * felt).sqrt();
                }
                servo = Some(Servo { kp, kd });
            }
            "general" => {
                let gain = e.get("gainprm").map(|v| self.r.numbers(e, "gainprm", v)).unwrap_or_default();
                let bias = e.get("biasprm").map(|v| self.r.numbers(e, "biasprm", v)).unwrap_or_default();
                let kp = gain.first().copied().unwrap_or(1.0);
                if e.get("biastype") == Some("affine") && bias.first() == Some(&0.0) && bias.get(1) == Some(&-kp) {
                    servo = Some(Servo { kp, kd: -bias.get(2).copied().unwrap_or(0.0) });
                } else {
                    self.r.left_out(
                        e,
                        format!("the law of the actuator of `{name}` was left out, it is taken as a motor"),
                        "a position servo has `biastype=\"affine\"` and `biasprm=\"0 -kp -kv\"`",
                    );
                }
            }
            "damper" | "cylinder" | "muscle" | "adhesion" | "plugin" => {
                self.r.refused(e, format!("the actuator `<{}>`", e.name), "use `<motor>` or `<position>`");
            }
            kind => {
                self.r.left_out(
                    e,
                    format!("the law of the `<{kind}>` of `{name}` was left out, it is taken as a motor"),
                    "give it a servo or a model of its own",
                );
            }
        }
        let Some(a) = self.bodies.links[link].joint.axis_mut() else { return };
        let m = a.motor.get_or_insert_default();
        if m.servo.is_some() || m.torque.is_some() || m.ratio != 1.0 {
            self.r.refused(e, format!("a second actuator of `{name}`"), "keep one");
            return;
        }
        // The file gives the rotor as the joint feels it, the servo as the shaft does.
        m.rotor /= ratio * ratio;
        m.ratio = ratio;
        m.torque = torque;
        m.delay = delay;
        m.servo = servo.map(|s| Servo { kp: s.kp * ratio * ratio, kd: s.kd * ratio * ratio });
    }
}
