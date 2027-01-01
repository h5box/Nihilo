//! Runs as a person follows them: what happened when, what the displays showed,
//! what was said on the serial line, and the signals behind it.

use super::Scene;
use super::pack::blob;
use super::waves::{self, Edge, Eye, Levels, Packed, edges, edges_of};
use crate::picture;
use crate::setup::Setup;
use crate::sim::Moved;
use crate::small::Tried;
use crate::things::{self, How, thing};
use nihilo_ir::machine::{JointId, JointKind, Machine, MachineAction, MachineStep};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_motion::film::{Curve, Film};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Runs of the full simulation as a page plays them, see page/recorded.js. Everything in it has the names that the things of the page have.
#[derive(Default, Serialize)]
pub struct Played<'a> {
    #[serde(skip_serializing_if = "By::is_full")]
    pub by: By,
    /// What a machine has besides its joints: whatever is on its boards. A page of a device knows it already.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub things: Vec<Value>,
    /// What can be drawn over time: every run has a part of it.
    pub curves: Vec<Value>,
    pub runs: Vec<Run<'a>>,
    pub eyes: Vec<Eye>,
}

/// Who has worked out what is played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    #[default]
    Full,
    /// Joints of a few numbers each, see src/quick.rs.
    Quick,
    /// Somebody else, and it is only shown.
    Path,
}

impl By {
    fn is_full(&self) -> bool {
        *self == By::Full
    }
}

/// What happened in one device, or in a machine.
#[derive(Serialize)]
pub struct Run<'a> {
    /// That of the scenario, and behind it the number of the device where there are several.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<usize>,
    pub seconds: f64,
    pub passed: bool,
    pub fidelity: Fidelity,
    pub ambient_c: Option<f64>,
    pub events: Vec<Event<'a>>,
    pub promises: Vec<Promise<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supply: Option<SupplyUse>,
    pub firmware: Vec<Core<'a>>,
    /// What went wrong while it ran.
    pub log: Vec<&'a LogLine>,
    pub consoles: Vec<Console<'a>>,
    pub shows: Vec<Shots>,
    pub lights: Vec<Glow>,
    pub waves: Vec<Packed>,
    /// Where long waves are complete, seconds. Empty when all are.
    pub windows: Vec<(f64, f64)>,
    pub looks: Vec<Look<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub film: Option<Value>,
}

/// What a controller had to do.
#[derive(Serialize)]
pub struct Core<'a> {
    pub of: String,
    #[serde(flatten)]
    pub does: &'a FirmwareUse,
}

/// Something the scenario does.
#[derive(Serialize)]
pub struct Event<'a> {
    pub at: f64,
    #[serde(flatten)]
    pub does: Does<'a>,
}

#[derive(Serialize)]
#[serde(tag = "does", rename_all = "snake_case")]
pub enum Does<'a> {
    /// `set` is the name of a control. It goes to `value` evenly within `over`, or is there for `hold`.
    Set {
        set: String,
        value: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        unit: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        over: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        hold: Option<f64>,
    },
    Send {
        who: &'a str,
        text: String,
    },
    Ambient {
        value: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        over: Option<f64>,
    },
    /// The firmware stops where it is.
    Hang {
        who: &'a str,
    },
    /// Something else, in the words of the source.
    Says {
        text: String,
    },
}

#[derive(Serialize)]
pub struct Promise<'a> {
    /// As written in the source.
    pub text: &'a str,
    /// None: nothing judges it.
    pub passed: Option<bool>,
    pub measured: &'a str,
    pub at: Option<f64>,
}

impl<'a> Promise<'a> {
    pub fn of(c: &'a CheckResult) -> Promise<'a> {
        Promise { text: &c.text, passed: Some(c.passed), measured: &c.measured, at: c.at }
    }
}

#[derive(Serialize)]
pub struct Console<'a> {
    pub id: String,
    pub text: &'a str,
    /// When the last character of each line was complete. None when nobody
    /// recorded it.
    pub at: Option<&'a [f64]>,
}

/// Pictures of one display.
#[derive(Serialize)]
pub struct Shots {
    pub id: String,
    pub width: u32,
    pub height: u32,
    /// Bits a pixel takes: 1, 8 (grey) or 24.
    pub bits: u32,
    pub at: Vec<f64>,
    /// All pictures one after the other, each as difference to the one before.
    pub data: String,
    /// Only every so many pictures are here.
    pub every: usize,
}

/// Shares of red, green and blue light that one lamp gave, 255 for all.
#[derive(Serialize)]
pub struct Glow {
    pub id: String,
    pub at: Vec<f64>,
    pub colours: Vec<[u8; 3]>,
    /// Worked out from the voltage across it.
    pub derived: bool,
}

/// A stretch of time worth a close look.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Look<'a> {
    pub what: Why,
    pub name: &'a str,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Start,
    Bus,
    Serial,
    Step,
    Broken,
    Fault,
}

/// Bytes that pictures may take before compression, for each display of a run.
const FILM_BYTES: usize = 24_000_000;
/// Stretches of time to look at closely, per device and run.
const LOOKS: usize = 10;

/// What a device did in all its scenarios.
pub fn played<'a>(s: &Scene<'a>) -> Played<'a> {
    let d = s.design;
    let lengths: Vec<usize> = s.runs.iter().flat_map(|r| &r.nodes).flat_map(|n| &n.waves).map(|w| w.points.len()).collect();
    let most = waves::share(&lengths, waves::POINTS);
    let setup = Setup::seen(d, &Tried::default());
    let runs: Vec<Run> = s.runs.iter().flat_map(|r| (0..r.nodes.len()).map(|i| run(d, &setup, r, i, most)).collect::<Vec<_>>()).collect();
    let there: BTreeSet<&str> = runs.iter().flat_map(|r| &r.waves).map(|w| w.id.as_str()).collect();
    let main = |n: &Net| n.kind == NetKind::Power && !n.name.contains('.');
    let curve = |w: &Wire| {
        let n = &d.nets[w.net];
        let id = volts(d, w.net);
        there
            .contains(id.as_str())
            .then(|| thing(json!({ "id": id, "kind": "curve", "unit": "V", "of": n.name, "main": main(n) || w.role != Role::Other })))
    };
    let curves = wires(d).iter().filter_map(curve).collect();
    Played { curves, eyes: eyes(s), runs, ..Played::default() }
}

/// What a machine did: `d` is all its boards as one device, `films` are the ways of its links.
pub fn played_by<'a>(m: &'a Machine, d: &'a Design, runs: &'a [SimReport], more: &'a [Moved], films: &[Film]) -> Played<'a> {
    let lengths: Vec<usize> = runs.iter().flat_map(|r| &r.nodes).flat_map(|n| &n.waves).map(|w| w.points.len()).collect();
    let (most, setup) = (waves::share(&lengths, waves::POINTS), Setup::seen(d, &Tried::default()));
    let cable = |path: &str| m.cables.iter().any(|c| c.name == path);
    let mut out = Played { things: things::of_device(d, &setup, &cable), ..Played::default() };
    for ((r, more), film) in runs.iter().zip(more).zip(films) {
        let mut one = run(d, &setup, r, 0, most);
        if let Some(sc) = m.scenarios.iter().find(|sc| sc.name == r.scenario) {
            let says = |s: &MachineStep| Some(Event { at: s.at, does: Does::Says { text: done(m, &s.action)? } });
            one.events.extend(sc.steps.iter().filter_map(says));
            one.events.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        one.promises.extend(more.cut.iter().map(|(good, text)| Promise { text, passed: Some(*good), measured: "", at: None }));
        one.promises.extend(more.open.iter().map(|text| Promise { text, passed: None, measured: "", at: None }));
        one.film = Some(way(m, film));
        if more.small {
            // It knows the mean, and no crests.
            one.supply = None;
        }
        out.runs.push(one);
    }
    let (of, meters) = (|r: &Run, id: &str| r.waves.iter().any(|w| w.id == id), things::meters(d));
    out.curves = (meters.iter().filter(|x| out.runs.iter().any(|r| of(r, &x.id)))).map(|x| x.thing(d)).collect();
    out.curves.extend(films.first().into_iter().flat_map(|film| ways(m, film)));
    out
}

/// The curves of the joints: where they are and, if that is known, what they gave.
fn ways(m: &Machine, film: &Film) -> Vec<Value> {
    let mut out = Vec::new();
    for j in m.joints.iter().filter(|j| j.kind != JointKind::Fixed) {
        let link = &m.links[j.child].name;
        let gave = film.curves.iter().find(|c| film.links[c.link].name == *link);
        let max_torque = gave.and_then(|c| c.limit).or(j.max_torque);
        let [mut place, _, push] = things::curves(j, &How { driven: j.drive.is_some(), start: None, max_speed: j.max_speed, max_torque });
        place["link"] = json!(link);
        out.push(place);
        out.extend(gave.map(|_| push));
    }
    out
}

/// A way of which nothing is known but the joints, and what was asked of it. `open`: what nothing has judged.
pub fn moved<'a>(m: &'a Machine, by: By, r: &'a SimReport, open: &'a [String], film: &Film) -> Played<'a> {
    let sc = m.scenarios.iter().find(|sc| sc.name == r.scenario);
    let says = |s: &MachineStep| Some(Event { at: s.at, does: Does::Says { text: done(m, &s.action)? } });
    let unjudged = open.iter().map(|text| Promise { text, passed: None, measured: "", at: None });
    let run = Run {
        name: r.scenario.clone(),
        of: None,
        device: None,
        seconds: r.seconds,
        passed: r.passed,
        fidelity: r.fidelity,
        ambient_c: None,
        events: sc.map(|sc| sc.steps.iter().filter_map(says).collect()).unwrap_or_default(),
        promises: r.checks.iter().map(Promise::of).chain(unjudged).collect(),
        supply: None,
        firmware: Vec::new(),
        log: Vec::new(),
        consoles: Vec::new(),
        shows: Vec::new(),
        lights: Vec::new(),
        waves: Vec::new(),
        windows: Vec::new(),
        looks: Vec::new(),
        film: Some(way(m, film)),
    };
    Played { by, curves: ways(m, film), runs: vec![run], ..Played::default() }
}

/// The ways of the links and what their joints gave, by the names of the links and of the curves.
fn way(m: &Machine, film: &Film) -> Value {
    let name = |link: usize| &film.links[link].name;
    let tracks: Vec<Value> =
        film.tracks.iter().map(|t| json!({ "link": name(t.link), "value": t.value, "after": t.after, "by": t.by })).collect();
    let curve = |c: &Curve| {
        let j = m.joints.iter().find(|j| m.links[j.child].name == *name(c.link))?;
        let what = if j.kind == JointKind::Slide { "force" } else { "torque" };
        Some(json!({ "id": format!("{what} {}", j.name), "step": c.step, "after": c.after, "by": c.by }))
    };
    json!({ "every": film.every, "tracks": tracks, "curves": film.curves.iter().filter_map(curve).collect::<Vec<_>>() })
}

/// What a scenario does to joints and links. The rest of its steps happens to a board, and stands there.
fn done(m: &Machine, action: &MachineAction) -> Option<String> {
    let joint = |j: JointId| &m.joints[j].name;
    let long = |hold: &Option<f64>| hold.map(|s| format!(" for {}", format_si(s, Unit::Second))).unwrap_or_default();
    let place = |j: JointId, at: f64| match m.joints[j].kind {
        JointKind::Slide => format!("{} {:.1} mm", joint(j), 1e3 * at),
        _ => format!("{} {:.1}\u{b0}", joint(j), at.to_degrees()),
    };
    Some(match action {
        MachineAction::Unit { .. } | MachineAction::Ambient { .. } | MachineAction::Cut { .. } | MachineAction::Stop { .. } => return None,
        MachineAction::Block { joint: j, hold } => format!("{} is blocked{}", joint(*j), long(hold)),
        MachineAction::Release { joint: j } => format!("{} is free again", joint(*j)),
        MachineAction::Load { joint: j, torque, hold } => {
            let unit = if m.joints[*j].kind == JointKind::Slide { "N" } else { "Nm" };
            format!("{torque} {unit} on {}{}", joint(*j), long(hold))
        }
        MachineAction::Push { link, newtons, hold, .. } => {
            let much = newtons.iter().map(|n| n * n).sum::<f64>().sqrt();
            format!("{much:.1} N on {}{}", m.links[*link].name, long(hold))
        }
        MachineAction::Pinch { joint: j, hold, .. } => format!("something is in the way of {}{}", joint(*j), long(hold)),
        MachineAction::Go { to } => format!("go {}", to.iter().map(|&(j, at)| place(j, at)).collect::<Vec<_>>().join(", ")),
        MachineAction::Follow { file } => format!("follow {file}"),
        MachineAction::LetGo => "all joints are let go".into(),
    })
}

/// The curve of a net.
fn volts(d: &Design, net: NetId) -> String {
    format!("volts {}", d.nets[net].name)
}

fn run<'a>(d: &'a Design, setup: &Setup, r: &'a SimReport, index: usize, most: usize) -> Run<'a> {
    let sc = d.stories().find(|s| s.name == r.scenario);
    let n = &r.nodes[index];
    let some = |v: f64| (v > 0.0).then_some(v);
    let path = |part: PartId| d.parts[part].path.as_str();
    let set = |part: PartId, stimulus: &str, value, over, hold| {
        let unit = d.def(part).stimuli.iter().find(|x| x.name == stimulus).and_then(|x| things::unit(x.default.unit.symbol()));
        Does::Set { set: format!("{}.{stimulus}", path(part)), value, unit, over, hold }
    };
    let event = |s: &'a Step| Event {
        at: s.at,
        does: match &s.action {
            Action::Set { part, stimulus, value, over } => set(*part, stimulus, *value, some(*over), None),
            Action::Pulse { part, stimulus, value, hold } => set(*part, stimulus, *value, None, Some(*hold)),
            Action::Send { part, bytes } if !d.def(*part).is_virtual() => {
                Does::Send { who: path(*part), text: format!("{} bytes", bytes.len()) }
            }
            Action::Send { part, bytes } => Does::Send { who: path(*part), text: String::from_utf8_lossy(bytes).into_owned() },
            Action::Ambient { celsius, over } => Does::Ambient { value: *celsius, over: some(*over) },
            Action::Hang { part } => Does::Hang { who: path(*part) },
        },
    };
    let mine = |s: &&Step| s.node.is_none_or(|n| n == index);
    let events = |sc: &'a Scenario| {
        let air = sc
            .air
            .iter()
            .map(|a| Event { at: a.at, does: Does::Says { text: format!("air {}", format_si(a.speed, Unit::MetrePerSecond)) } });
        let cuts = sc.cuts.iter().filter(|c| c.node.is_none_or(|n| n == index));
        let cuts = cuts.map(|c| Event { at: c.at, does: Does::Says { text: c.told(d) } });
        let mut all: Vec<Event> = air.chain(cuts).chain(sc.steps.iter().filter(mine).map(event)).collect();
        all.sort_by(|a, b| a.at.total_cmp(&b.at));
        all
    };
    let looks = looks(d, r, sc, index, n);
    let moments: Vec<f64> = looks.iter().map(|l| l.at).collect();
    let (waves, windows) = waves::pack(&n.waves, &moments, most, |net| volts(d, net));
    let several = r.nodes.len() > 1;
    Run {
        name: if several { format!("{}/{}", r.scenario, index + 1) } else { r.scenario.clone() },
        of: several.then_some(r.scenario.as_str()),
        device: several.then_some(index + 1),
        seconds: r.seconds,
        passed: r.passed,
        fidelity: r.fidelity,
        ambient_c: sc.map(|s| s.ambient_c),
        events: sc.map(events).unwrap_or_default(),
        promises: r.checks.iter().filter(|c| !several || c.node == index).map(Promise::of).collect(),
        supply: Some(n.supply),
        firmware: n.firmware.iter().map(|f| Core { of: path(f.chip).into(), does: f }).collect(),
        log: n.log.iter().filter(|l| l.fault).collect(),
        consoles: n.consoles.iter().map(|(part, text)| console(part, text, n.lines.get(part))).collect(),
        shows: shows(&n.frames, |part| path(part).into()),
        lights: lights(d, setup, n),
        waves,
        windows,
        looks,
        film: None,
    }
}

fn looks<'a>(d: &'a Design, r: &'a SimReport, sc: Option<&'a Scenario>, index: usize, n: &'a NodeReport) -> Vec<Look<'a>> {
    let around = |what, name, at: f64| Look { what, name, at, from: (at - 0.05).max(0.0), to: (at + 0.05).min(r.seconds) };
    let settled = n.nets.iter().filter_map(|x| x.settled_at).fold(0.0, f64::max);
    let mut out = vec![Look { what: Why::Start, name: "", at: 0.0, from: 0.0, to: (2.0 * settled).max(0.02).min(r.seconds) }];
    for x in wires(d) {
        let (what, name) = match x.role {
            Role::BusData | Role::BusClock => (Why::Bus, x.name),
            Role::SerialOut | Role::SerialIn => (Why::Serial, x.name),
            _ => continue,
        };
        if out.iter().any(|l| l.what == what && l.name == name) {
            continue;
        }
        let Some((w, levels)) = n.waves.iter().find(|w| w.net == x.net).zip(levels(d, x.net)) else { continue };
        let seen = edges_of(w, levels);
        // As long as the first message, but no more than one can make out.
        let burst = seen.windows(2).take(60).take_while(|p| p[1].at - p[0].at < 1e-3).last().map(|p| p[1].at);
        if let (Some(first), Some(last)) = (seen.first(), burst) {
            let rim = 0.05 * (last - first.at);
            out.push(Look { what, name, at: first.at, from: (first.at - rim).max(0.0), to: last + rim });
        }
    }
    for c in r.checks.iter().filter(|c| !c.passed && c.node == index) {
        out.extend(c.at.map(|at| around(Why::Broken, &c.text, at)));
    }
    for l in n.log.iter().filter(|l| l.fault) {
        out.push(around(Why::Fault, &l.part, l.at));
    }
    for s in sc.iter().flat_map(|s| &s.steps).filter(|s| s.node.is_none_or(|n| n == index)) {
        let name = match &s.action {
            Action::Set { part, .. } | Action::Pulse { part, .. } | Action::Send { part, .. } | Action::Hang { part } => {
                &d.parts[*part].path
            }
            Action::Ambient { .. } => "",
        };
        out.push(around(Why::Step, name, s.at));
    }
    out.truncate(LOOKS);
    out
}

fn console<'a>(part: &'a str, text: &'a str, at: Option<&'a Vec<f64>>) -> Console<'a> {
    let lines = text.split_inclusive('\n').count();
    Console { id: part.into(), text, at: at.filter(|at| at.len() == lines).map(Vec::as_slice) }
}

pub fn shows(frames: &[Frame], id: impl Fn(PartId) -> String) -> Vec<Shots> {
    let mut by_part: BTreeMap<PartId, Vec<&Frame>> = BTreeMap::new();
    for f in frames.iter().filter(|f| picture::is_picture(f)) {
        by_part.entry(f.part).or_default().push(f);
    }
    by_part.into_iter().filter_map(|(part, all)| shots(id(part), &all)).collect()
}

fn shots(id: String, all: &[&Frame]) -> Option<Shots> {
    let first = all.first()?;
    let shape = (first.width, first.height, first.channels);
    let mut seen: Vec<(f64, Vec<u8>)> =
        all.iter().filter(|f| (f.width, f.height, f.channels) == shape).filter_map(|f| Some((f.at, f.bytes()?))).collect();
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    seen.dedup_by(|b, a| a.1 == b.1);
    let every = (seen.len() * seen.first()?.1.len()).div_ceil(FILM_BYTES);
    let last = seen.len() - 1;
    let seen: Vec<(f64, Vec<u8>)> = seen.into_iter().enumerate().filter(|(i, _)| i % every == 0 || *i == last).map(|(_, x)| x).collect();
    let bits = match first.channels {
        3 => 24,
        _ if seen.iter().all(|(_, p)| p.iter().all(|v| *v == 0 || *v == 255)) => 1,
        _ => 8,
    };
    let mut data: Vec<u8> = Vec::new();
    let mut before: Vec<u8> = Vec::new();
    for (_, pixels) in &seen {
        let now = if bits == 1 { packed(pixels) } else { pixels.clone() };
        data.extend(now.iter().enumerate().map(|(i, v)| v ^ before.get(i).copied().unwrap_or(0)));
        before = now;
    }
    let at = seen.iter().map(|x| x.0).collect();
    Some(Shots { id, width: first.width, height: first.height, bits, at, data: blob(&data), every })
}

/// Eight pixels a byte, the first in the highest bit.
fn packed(pixels: &[u8]) -> Vec<u8> {
    pixels.chunks(8).map(|c| c.iter().enumerate().fold(0, |b, (i, v)| b | (v & 0x80) >> i)).collect()
}

/// Lights that said what they look like, and simple ones whose voltage was
/// recorded.
fn lights(d: &Design, setup: &Setup, n: &NodeReport) -> Vec<Glow> {
    let mut out: Vec<Glow> = Vec::new();
    for (lamp, id) in setup.lamps.iter().zip(things::lamps(d, setup)) {
        // The first of its part, and so on.
        let nth = out.iter().filter(|g: &&Glow| g.id.split('#').next() == id.split('#').next()).count();
        let part = lamp.part;
        let mut seen: Vec<(f64, [u8; 3])> = (n.frames.iter())
            .filter(|f| f.part == part && !picture::is_picture(f))
            .filter_map(|f| Some((f.at, picture::light(f)?.0)))
            .collect();
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        let derived = seen.is_empty();
        if derived {
            let colour = Rgb::parse(&lamp.colour).unwrap_or(Rgb([255; 3]));
            seen = shine(d, part, nth, colour, &n.waves).unwrap_or_default();
        }
        seen.dedup_by(|b, a| a.1 == b.1);
        if !seen.is_empty() {
            let (at, colours) = seen.into_iter().unzip();
            out.push(Glow { id, at, colours, derived });
        }
    }
    out
}

/// The share of light that a number of a screen stands for.
fn light_of(number: u8) -> f64 {
    let v = f64::from(number) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf_(2.4) }
}

/// Across every diode that shines visibly while current flows.
const LIT: Levels = Levels { low: 1.2, high: 1.5 };
/// Faster changes than this blur.
const BLUR_SECONDS: f64 = 0.02;

/// What the diode of this number in a part gives, with a colour that is the light of it at its best.
fn shine(d: &Design, part: PartId, nth: usize, colour: Rgb, waves: &[Wave]) -> Option<Vec<(f64, [u8; 3])>> {
    let diode = d.parts[part].elements.iter().filter(|e| e.kind == ElementKind::Diode).nth(nth)?;
    let net = |i: usize| if let Node::Pin(pin) = diode.nodes[i] { d.parts[part].pins[pin] } else { None };
    let volts = |i: usize| {
        let net = net(i)?;
        if net == d.ground { Some(Wave::new(net, vec![(0.0, 0.0)])) } else { waves.iter().find(|w| w.net == net).cloned() }
    };
    let (plus, minus) = (volts(0)?, volts(1)?);
    let across = difference(&plus.points, &minus.points);
    let end = across.last()?.0;
    // Pulses shine as long as the truth, but only whole ones.
    let step = [&plus, &minus].iter().filter_map(|w| w.pulses.as_ref()).map(|p| p.step).fold(0.0, f64::max);
    let blur = if step > 0.0 { (BLUR_SECONDS / step).ceil() * step } else { BLUR_SECONDS };
    let light = colour.0.map(light_of);
    let most = light.into_iter().fold(1e-6, f64::max);
    let colour = |share: f64| light.map(|v| (255.0 * v / most * share).round() as u8);
    let seen = edges(&across, LIT);
    let starts_lit = seen.first().map_or(across[0].1 >= LIT.high, |e| !e.rising);
    let mut out = vec![(0.0, colour(f64::from(u8::from(starts_lit))))];
    if seen.windows(2).all(|p| p[1].at - p[0].at >= blur) {
        out.extend(seen.iter().map(|e| (e.at, colour(f64::from(u8::from(e.rising))))));
        return Some(out);
    }
    // How long it shone in every fiftieth of a second.
    let bins = (end / blur).ceil() as usize;
    let mut lit = vec![0.0; bins.max(1)];
    let mut since = starts_lit.then_some(0.0);
    let last = Edge::end(end);
    for e in seen.iter().chain([&last]) {
        if let Some(from) = since.take() {
            let mut t: f64 = from;
            while t < e.at {
                let bin = ((t / blur + 1e-9) as usize).min(lit.len() - 1);
                let to = e.at.min((bin + 1) as f64 * blur);
                lit[bin] += (to - t) / blur;
                if to <= t {
                    break;
                }
                t = to;
            }
        }
        since = e.rising.then_some(e.at);
    }
    // Eyes see steps of brightness, not of time.
    let steps = lit.iter().enumerate().map(|(i, share)| (i as f64 * blur, colour((share.min(1.0) * 20.0).round() / 20.0)));
    Some(steps.collect())
}

/// One voltage minus another, at every point of both.
fn difference(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let at = |points: &[(f64, f64)], i: &mut usize, t: f64| {
        while *i + 1 < points.len() && points[*i + 1].0 <= t {
            *i += 1;
        }
        waves::value(points, *i, t)
    };
    let mut times: Vec<f64> = a.iter().chain(b).map(|p| p.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let (mut i, mut j) = (0, 0);
    times.into_iter().map(|t| (t, at(a, &mut i, t) - at(b, &mut j, t))).collect()
}

// ---------------------------------------------------------------------------
// Signals

/// A net worth looking at, most telling ones first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire<'a> {
    pub net: NetId,
    pub role: Role,
    /// The name that the source gives the function.
    pub name: &'a str,
    pub baud: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Supply,
    /// What the device sends.
    SerialOut,
    SerialIn,
    BusClock,
    BusData,
    Pulses,
    Output,
    Input,
    Analog,
    Other,
}

/// Every net with a role: supplies, functions of the controller, buses, whatever
/// the world outside touches, whatever a promise is about, and lights.
pub fn wires(d: &Design) -> Vec<Wire<'_>> {
    let mut out: Vec<Wire> = Vec::new();
    let mut add = |net: Option<NetId>, role, name, baud| {
        if let Some(net) = net.filter(|n| *n != d.ground && !out.iter().any(|w| w.net == *n)) {
            out.push(Wire { net, role, name, baud });
        }
    };
    let speed = |p: &Part| p.params.get("baud").map(|q| q.value);
    let any_speed = d.parts.iter().find_map(speed);
    for (net, n) in d.nets.iter().enumerate().filter(|(_, n)| n.kind == NetKind::Power) {
        add(Some(net), Role::Supply, &n.name, None);
    }
    for (id, p) in d.parts.iter().enumerate().filter(|(id, _)| d.def(*id).is_virtual()) {
        let Some(baud) = speed(p) else { continue };
        for (pin, def) in d.def(id).pins.iter().enumerate().filter(|(_, x)| x.kind.is_digital()) {
            let role = if def.kind.has_input() { Role::SerialOut } else { Role::SerialIn };
            add(p.pins[pin], role, &p.path, Some(baud));
        }
    }
    for f in &d.functions {
        for (role, pin) in &f.pins {
            let role = match (f.interface, role.as_str()) {
                (Interface::Uart, "tx") => Role::SerialOut,
                (Interface::Uart, _) => Role::SerialIn,
                (Interface::I2c, "scl") | (Interface::Spi, "sck") | (Interface::I2s, "bck") => Role::BusClock,
                (Interface::Spi, "cs") | (Interface::Step, "dir") => Role::Output,
                (Interface::Pwm | Interface::Bridge | Interface::Step, _) => Role::Pulses,
                (Interface::Output, _) => Role::Output,
                (Interface::Input | Interface::Encoder, _) => Role::Input,
                (Interface::Adc | Interface::Dac, _) => Role::Analog,
                (i, _) if i.is_serial() => Role::BusData,
                _ => Role::Other,
            };
            let baud = any_speed.filter(|_| f.interface == Interface::Uart);
            add(d.parts[f.part].pins[*pin], role, &f.label, baud);
        }
    }
    for b in &d.buses {
        for (role, net) in &b.nets {
            let role = match (b.interface, role.as_str()) {
                (Interface::I2c, "scl") | (Interface::Spi, "sck") | (Interface::I2s, "bck") => Role::BusClock,
                (i, _) if i.is_serial() => Role::BusData,
                _ => Role::Other,
            };
            add(Some(*net), role, &b.name, None);
        }
    }
    for (id, p) in d.parts.iter().enumerate() {
        if !d.def(id).on_board() || d.def(id).class == PartClass::Led {
            p.pins.iter().for_each(|net| add(*net, Role::Other, "", None));
        }
    }
    for e in d.stories().flat_map(|s| &s.expects) {
        if let Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } = &e.check {
            add(Some(*net), Role::Other, "", None);
        }
    }
    out.sort_by_key(|w| w.role);
    out
}

/// What every receiver on the net is sure to take for low and for high.
fn levels(d: &Design, net: NetId) -> Option<Levels> {
    let mut out: Option<Levels> = None;
    for (r, p) in d.pins_on(net).filter(|(_, p)| p.kind.has_input()) {
        let supply = d.supply_net(r).and_then(|n| d.nets[n].volts);
        let level = |t: Option<Threshold>| t.filter(|t| t.ratio == 0.0 || supply.is_some()).map(|t| t.at(supply.unwrap_or(0.0)));
        if let (Some(low), Some(high)) = (level(p.vil), level(p.vih)) {
            out = Some(out.map_or(Levels { low, high }, |o| Levels { low: o.low.min(low), high: o.high.max(high) }));
        }
    }
    out.filter(|l| l.low < l.high)
}

/// Share of its voltage from which on a supply counts as there.
const SUPPLIED: f64 = 0.9;

/// The edges of a net, without those that only follow a supply as it comes or
/// goes: nobody listens then.
fn edges_at_work<'a>(d: &Design, n: &'a NodeReport, net: NetId, levels: Levels) -> Option<(&'a Wave, Vec<Edge>)> {
    let wave = |net| n.waves.iter().find(|w| w.net == net);
    let of = wave(net)?;
    let mut seen = edges_of(of, levels);
    for (volts, supply) in d.supplies_of(net).into_iter().filter_map(|s| d.nets[s].volts.zip(wave(s))) {
        seen.retain(|e| waves::at(&supply.points, e.at) >= SUPPLIED * volts);
    }
    Some((of, seen))
}

/// Of every line of a bus or a serial connection that was at work.
fn eyes(s: &Scene) -> Vec<Eye> {
    let d = s.design;
    let wires = wires(d);
    let nodes = || s.runs.iter().flat_map(|r| &r.nodes);
    let clock = |name: &str| {
        let scl = wires.iter().find(|w| w.role == Role::BusClock && w.name == name)?;
        let levels = levels(d, scl.net)?;
        nodes().flat_map(|n| &n.waves).filter(|w| w.net == scl.net).filter_map(|w| waves::period(w, levels)).reduce(f64::min)
    };
    let eye = |w: &Wire| {
        let levels = levels(d, w.net)?;
        let bit = match w.role {
            Role::SerialOut | Role::SerialIn => 1.0 / w.baud?,
            Role::BusClock => clock(w.name)? / 2.0,
            // A bit of data lasts one period of the clock.
            Role::BusData => clock(w.name)?,
            _ => return None,
        };
        let lines: Vec<_> = nodes().filter_map(|n| edges_at_work(d, n, w.net, levels)).collect();
        waves::eye(w.net, lines, bit, levels)
    };
    wires.iter().filter_map(eye).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers of a screen are steps that look alike, not shares of light.
    #[test]
    fn half_a_number_is_a_fifth_of_the_light() {
        assert_eq!((light_of(0), light_of(255)), (0.0, 1.0));
        assert!((light_of(128) - 0.2159).abs() < 1e-3);
    }
}
