//! The description of what there is, as docs/STEP.md has it: a flat list of whatever somebody can touch, see or measure. A page is
//! made of it, and whoever comes over the wire gets it, too. What `of` names is another thing, or stands in the tree of the page.

use crate::setup::{self, Knob, Setup};
use nihilo_ir::machine::{Joint, JointKind, Machine, Stop, Unit as Used};
use nihilo_ir::*;
use nihilo_native::page;
use serde_json::{Value, json};

/// Something that can be read while it runs.
pub(crate) struct Meter {
    pub id: String,
    /// Volts of this net, or the current through what this parameter belongs to.
    pub net: Option<NetId>,
    pub param: Option<usize>,
    /// A source counts what flows into it.
    pub minus: bool,
    main: bool,
    /// If it is of one.
    part: Option<PartId>,
}

/// The nets with a name, supplies first, then what sources give and what lamps take.
pub(crate) fn meters(d: &Design) -> Vec<Meter> {
    let supply = |n: &Net| (n.kind == NetKind::Power || n.volts.is_some()) && !n.name.contains('.');
    let mut nets: Vec<NetId> = (0..d.nets.len()).filter(|&n| d.nets[n].kind != NetKind::Ground && d.nets[n].pins.len() > 1).collect();
    nets.sort_by_key(|&n| (!supply(&d.nets[n]), n));
    let volts = |n: NetId| Meter {
        id: format!("volts {}", d.nets[n].name),
        net: Some(n),
        param: None,
        minus: false,
        main: supply(&d.nets[n]),
        part: None,
    };
    let mut out: Vec<Meter> = Vec::new();
    for (part, p) in d.parts.iter().enumerate() {
        for (i, e) in p.elements.iter().enumerate() {
            let source = matches!(e.kind, ElementKind::Supply | ElementKind::Battery);
            let lamp = e.kind == ElementKind::Diode && d.def(part).class == PartClass::Led;
            let Some(param) = page::param(d, part, i).filter(|_| source || lamp) else { continue };
            let id = if p.elements.len() == 1 { format!("current {}", p.path) } else { format!("current {}.{}", p.path, e.name) };
            // The first source of a part is the one that it is there for.
            let first = !p.elements[..i].iter().any(|o| o.kind == e.kind);
            out.push(Meter {
                id,
                net: None,
                param: Some(param),
                minus: source,
                main: source && first && !p.path.contains('.'),
                part: Some(part),
            });
        }
    }
    let mut all: Vec<Meter> = nets.into_iter().map(volts).collect();
    all.extend(out);
    all.sort_by_key(|m| !m.main);
    all
}

impl Meter {
    pub fn thing(&self, d: &Design) -> Value {
        let unit = if self.net.is_some() { "V" } else { "A" };
        let of = self.net.map(|n| d.nets[n].name.clone()).or(self.part.map(|p| d.parts[p].path.clone()));
        thing(json!({ "id": self.id, "kind": "curve", "unit": unit, "of": of, "main": self.main }))
    }
}

pub(crate) fn control(d: &Design, k: &Knob) -> String {
    format!("{}.{}", d.parts[k.part].path, k.name)
}

/// One name for each lamp of a part.
pub(crate) fn lamps(d: &Design, s: &Setup) -> Vec<String> {
    let of = |i: usize| s.lamps[..i].iter().filter(|l| l.part == s.lamps[i].part).count();
    let one = |i: usize| match of(i) {
        0 => d.parts[s.lamps[i].part].path.clone(),
        n => format!("{}#{}", d.parts[s.lamps[i].part].path, n + 1),
    };
    (0..s.lamps.len()).map(one).collect()
}

/// What one can do to the parts of a device, and what they show. `cable`: whether that part stands for one, whose wires can break.
pub(crate) fn of_device(d: &Design, s: &Setup, cable: &dyn Fn(&str) -> bool) -> Vec<Value> {
    let path = |p: PartId| d.parts[p].path.clone();
    let place = |part: PartId, at: (f64, f64, f64)| json!({ "board": 0, "part": part, "at": at });
    let controls = s.knobs.iter().map(|k| {
        let kind = match k.how {
            _ if cable(&d.parts[k.part].path) => "wire",
            setup::How::Press => "button",
            setup::How::Plug => "plug",
            setup::How::Switch => "switch",
            setup::How::Slide => "slider",
        };
        thing(json!({
            "id": control(d, k), "kind": kind, "unit": unit(&k.unit), "share": (k.unit == "%").then_some(true), "range": [k.low, k.high], "value": k.now, "of": path(k.part),
            "tried": s.tried.is_some().then_some([k.tried.0, k.tried.1]), "about": k.brief, "main": k.main,
            "place": k.place.as_ref().map(|p| place(p.part, p.at)),
        }))
    });
    let ids = lamps(d, s);
    let lamp = s.lamps.iter().zip(&ids).map(|(l, id)| {
        thing(json!({ "id": id, "kind": "lamp", "of": path(l.part), "main": true, "place": place(l.part, l.at), "size": l.size, "colour": l.colour }))
    });
    let screen = s.screens.iter().map(|x| {
        thing(json!({ "id": path(x.part), "kind": "display", "of": path(x.part), "main": true, "place": place(x.part, x.at), "size": x.size }))
    });
    let sound = s.sounders.iter().map(|x| thing(json!({ "id": path(x.part), "kind": "sound", "of": path(x.part), "main": true })));
    let terminals = s
        .terminals
        .iter()
        .map(|t| thing(json!({ "id": path(t.part), "kind": "terminal", "of": path(t.part), "main": true, "words": t.words })));
    controls.chain(lamp).chain(screen).chain(sound).chain(terminals).collect()
}

/// What nobody knows is left out.
pub(crate) fn thing(mut all: Value) -> Value {
    all.as_object_mut().into_iter().for_each(|o| o.retain(|key, v| !(v.is_null() || (key == "main" && *v == json!(false)))));
    all
}

/// As a description says it; a share, which is marked as one, and a bare number have none.
pub(crate) fn unit(symbol: &str) -> Option<&str> {
    match symbol {
        "" | "%" => None,
        "C" => Some("degC"),
        other => Some(other),
    }
}

/// What somebody knows about how a joint moves.
pub(crate) struct How {
    pub driven: bool,
    /// Where it is at first.
    pub start: Option<f64>,
    pub max_speed: Option<f64>,
    pub max_torque: Option<f64>,
}

/// `of`: the link that it moves.
pub(crate) fn joint(j: &Joint, of: &str, how: &How) -> Value {
    let slides = j.kind == JointKind::Slide;
    thing(json!({
        "id": j.name, "kind": "joint", "unit": if slides { "m" } else { "rad" }, "range": [j.range.min, j.range.max], "value": how.start,
        "of": of, "main": true, "slides": slides, "driven": how.driven, "max_speed": how.max_speed, "max_torque": how.max_torque,
    }))
}

/// Where the joint is, how fast it goes, and what acts on it.
pub(crate) fn curves(j: &Joint, how: &How) -> [Value; 3] {
    let slides = j.kind == JointKind::Slide;
    let both = |x: Option<f64>| x.map(|x| json!([-x, x]));
    let one = |quantity: &str, unit: &str, main: bool, limits: Option<Value>| {
        thing(
            json!({ "id": format!("{quantity} {}", j.name), "kind": "curve", "unit": unit, "limits": limits, "of": j.name, "main": main }),
        )
    };
    let range = Some(json!([j.range.min, j.range.max]));
    match slides {
        true => [
            one("position", "m", true, range),
            one("speed", "m/s", false, both(how.max_speed)),
            one("force", "N", true, both(how.max_torque)),
        ],
        false => [
            one("angle", "rad", true, range),
            one("speed", "rad/s", false, both(how.max_speed)),
            one("torque", "Nm", true, both(how.max_torque)),
        ],
    }
}

/// `of`: the link that it sits on.
pub(crate) fn unit_of(m: &Machine, u: &Used, of: Option<String>) -> Value {
    thing(json!({ "id": format!("unit {}", u.name), "kind": "unit", "of": of, "about": m.designs[u.design].brief }))
}

pub(crate) fn stop(m: &Machine, s: &Stop) -> Value {
    let u = &m.units[s.unit];
    let presses = format!("{}/{}.pressed", u.name, m.designs[u.design].parts[s.part].path);
    json!({ "id": format!("stop {}", s.name), "kind": "stop", "main": true, "presses": presses, "within": s.within })
}

/// What is loose in the scene, and what is known of it. A finger that can touch it is one with a pad.
pub(crate) fn of_scene(m: &Machine) -> (Vec<Value>, Vec<Value>) {
    let (mut all, mut measured) = (Vec::new(), Vec::new());
    for name in m.loose_things().iter().map(|l| &l.name) {
        let of = format!("thing {name}");
        let curve =
            |id: String, unit: Option<&str>| thing(json!({ "id": id, "kind": "curve", "unit": unit, "of": of, "main": unit.is_some() }));
        let stands = [("height", "m"), ("tilt", "rad"), ("ahead", "m"), ("aside", "m")];
        measured.extend(stands.map(|(what, unit)| curve(format!("{what} {name}"), Some(unit))));
        let touch = m.links.iter().filter(|l| !l.pads.is_empty());
        measured.extend(touch.map(|l| curve(format!("touch {} {name}", l.name), Some("N"))));
        measured.push(curve(format!("place {name}"), None));
        all.push(json!({ "id": of, "kind": "thing", "main": true }));
    }
    (all, measured)
}

/// The list that comes over the wire, without the curves of the bodies' base. `start`: where each joint is at first.
pub(crate) fn of_machine(m: &Machine, start: &[f64]) -> (Vec<Value>, Vec<Value>) {
    let of = |link: usize| format!("link {}", m.links[link].name);
    let (mut all, mut measured) = (Vec::new(), Vec::new());
    for (j, start) in m.joints.iter().zip(start).filter(|(j, _)| j.kind != JointKind::Fixed) {
        let how = How { driven: j.drive.is_some(), start: Some(*start), max_speed: j.max_speed, max_torque: j.max_torque };
        all.push(joint(j, &of(j.child), &how));
        measured.extend(curves(j, &how));
    }
    let holds = |link: usize| m.joints.iter().find(|j| j.child == link).map(|j| of(j.parent));
    all.extend((0..m.links.len()).map(|i| thing(json!({ "id": of(i), "kind": "link", "of": holds(i) }))));
    all.extend(m.units.iter().map(|u| unit_of(m, u, u.mount.map(|(l, _)| of(l)))));
    all.extend(m.stops.iter().map(|s| stop(m, s)));
    (all, measured)
}
