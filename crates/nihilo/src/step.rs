//! `nihilo step`: a program outside moves the simulation on, step by step, as fast as it goes. For training and
//! for whatever wants to close a loop around the wires of a device or a machine.
//!
//! Requests and answers are lines of JSON, one answer for each request. docs/STEP.md has the list.

use crate::Context;
use crate::setup::Setup;
use crate::setup::tone_pins;
use crate::sight::{self, Camera};
use crate::small::Tried;
use crate::stages::{building, built, hex, sound};
use crate::things;
use crate::weighed::compile_machine;
use nihilo_ir::machine::{Joint, JointKind, Machine, MachineAction, Object, Stance};
use nihilo_ir::{Action, Design, Diag, Diags, Fidelity, Frame, LogLine, NetId, PartClass, PartId, Scenario};
use nihilo_lang::{Found, Project, machine_action};
use nihilo_motion::machine::{Act, Deed, Moving};
use nihilo_motion::space::{self, Pose, scale};
use nihilo_native::{Image, Moves, RunOptions, Session, SessionOptions, Snapshot, Stand, page, stance};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, Write};

#[derive(Clone, Debug, clap::Args)]
pub struct Step {
    /// Use finer tolerances, and compute every pulse of a converter or a motor's bridge
    #[arg(long)]
    exact: bool,
    /// Use the tolerances of `exact`, but the mean of such pulses: what `fab` and `redteam` do where there are any
    #[arg(long, conflicts_with = "exact")]
    fine: bool,
}

/// Version of the protocol.
pub(crate) const PROTOCOL: u32 = 1;
/// Snapshots that one program may keep: some hundred kilobytes each.
const KEPT: usize = 1000;

#[derive(Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Sends bytes into terminals and turns stimuli, then moves on and tells what came back.
    Step {
        seconds: f64,
        /// Bytes in hexadecimal by path of the terminal.
        #[serde(default)]
        send: BTreeMap<String, String>,
        /// `part.stimulus`
        #[serde(default)]
        set: BTreeMap<String, f64>,
        /// Nets to look at when it is over.
        #[serde(default)]
        volts: Vec<String>,
    },
    /// Orders joints to places, rad or m, in the words of the board that `commands` of the source names.
    Go { to: BTreeMap<String, f64> },
    /// What the world does to the bodies of a machine, from now on and until something else is said about the same joint
    /// or link.
    Touch {
        /// Puts joints and what is loose in the scene somewhere, at rest.
        #[serde(default)]
        place: BTreeMap<String, Place>,
        /// Twists joints, or pushes slides, along their axis: N m or N.
        #[serde(default)]
        load: BTreeMap<String, f64>,
        /// Holds joints, or lets go of them.
        #[serde(default)]
        block: BTreeMap<String, bool>,
        #[serde(default)]
        push: BTreeMap<String, Push>,
    },
    /// Everything as it is now, to come back to.
    Keep,
    /// `to`: the number that [`Request::Keep`] gave.
    Back { to: usize },
    /// Another value of a part than the one in the source: `part.element.param`.
    Vary { values: BTreeMap<String, f64> },
    /// Current, power and faults since the last time.
    Counts,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged, expecting = "a number for a joint, {\"at\":[x,y,z],\"turn\":[w,x,y,z]} for a thing")]
pub enum Place {
    /// rad or m
    Joint(f64),
    Thing(Stands),
}

/// Where something stands in the world, m, and its turn as a quaternion, w, x, y, z.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stands {
    at: [f64; 3],
    #[serde(default = "upright")]
    turn: [f64; 4],
}

fn upright() -> [f64; 4] {
    space::Turn::NONE.0
}

/// A force on a point of a link or of a thing, in the frame of the base and in its own.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Push {
    newtons: [f64; 3],
    at_mm: [f64; 3],
}

/// What is simulated, and what is asked of it: by `nihilo step` over standard input, and by `nihilo dev` over a wire.
pub struct Server {
    pub design: Design,
    pub session: Session,
    /// Of a machine.
    stand: Option<Stand>,
    image: Image,
    fidelity: Fidelity,
    /// Since when it counts what flows and what switches: how often that has begun anew, and the time.
    counted: (usize, f64),
    kept: Vec<(Snapshot, f64)>,
    /// Angle, speed and torque of the gear of each joint that moves, as they were last seen, and where the base is.
    joints: Vec<[Option<f64>; 3]>,
    base: Option<Pose>,
    /// Where each thing is that is loose in the scene.
    loose: Vec<Pose>,
    /// What touches what, and how hard it presses, N.
    touching: BTreeMap<[Object; 2], f64>,
}

/// What is known of the bodies of a machine.
struct Bodies<'a> {
    joints: &'a [[Option<f64>; 3]],
    base: Option<&'a Pose>,
    loose: &'a [Pose],
    touching: &'a BTreeMap<[Object; 2], f64>,
}

/// Something that changes with time and has a number, by the name that `expect` has for it.
pub enum Curve {
    Volts(NetId),
    /// As the model of the part tells it.
    Temperature(PartId),
    /// Of the joints that move, and whether it is the angle, the speed or the torque.
    Joint(usize, usize),
    /// Of the base, or of something loose.
    Stance(Stance, Option<usize>),
    /// How hard two press on each other, N.
    Touch([Object; 2]),
    /// A through the part, of a source what it gives: the mean since the last look, as an eye sees a lamp that flickers.
    Current {
        part: PartId,
        before: Option<Mark>,
    },
    /// Hz of a sounder, or 0: what the pins that drive it repeat, over the last half second or since the tone is another one.
    Sound {
        nets: Vec<NetId>,
        heard: VecDeque<Mark>,
    },
    /// Where the base is, x, y, z in m, and its turn as a quaternion, w, x, y, z.
    Base,
    /// The same of something loose.
    Place(usize),
}

/// What had been counted at a moment: coulombs, or edges.
pub struct Mark {
    /// Since when it is counted.
    since: usize,
    at: f64,
    count: f64,
}

/// The deepest tone that is one, Hz. Below it one hears single clicks.
const DEEPEST: f64 = 20.0;
/// Seconds over which a tone is counted.
const LISTENS: f64 = 0.5;

/// Hz, from the edges that have been counted until each of these moments. Forgets those before the tone was another one.
fn tone(heard: &mut VecDeque<Mark>) -> f64 {
    let rate = |a: &Mark, b: &Mark| (b.count - a.count) / 2.0 / (b.at - a.at);
    let count = heard.len();
    if count < 2 {
        return f64::NAN;
    }
    let last = [&heard[count - 2], &heard[count - 1]];
    // Counting is off by an edge at each end.
    let expected = 2.0 * rate(&heard[0], last[0]) * (last[1].at - last[0].at);
    if count > 2 && (last[1].count - last[0].count - expected).abs() > 2.0 {
        heard.drain(..count - 2);
    }
    while heard.len() > 2 && heard[heard.len() - 1].at - heard[1].at > LISTENS {
        heard.pop_front();
    }
    let hertz = rate(&heard[0], &heard[heard.len() - 1]);
    if hertz < DEEPEST { 0.0 } else { hertz }
}

impl Curve {
    /// What its numbers are called.
    pub fn columns(&self, id: &str) -> Vec<String> {
        match self {
            Curve::Base | Curve::Place(_) => {
                ["x", "y", "z", "turn w", "turn x", "turn y", "turn z"].map(|what| format!("{id} {what}")).to_vec()
            }
            _ => vec![id.into()],
        }
    }
}

/// What came out of the terminals, and what parts had to say.
#[derive(Clone, Default)]
pub struct Heard {
    pub text: BTreeMap<PartId, Vec<u8>>,
    pub log: Vec<LogLine>,
}

impl Heard {
    pub fn add(&mut self, later: &Heard) {
        for (part, bytes) in &later.text {
            self.text.entry(*part).or_default().extend(bytes);
        }
        self.log.extend(later.log.iter().cloned());
    }
}

/// A stimulus is turned by a scenario, or has got there.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub at: f64,
    pub name: String,
    pub value: f64,
}

/// What a [`Request::Step`] wants done and looked at, once every name in it has been found.
pub struct Ready {
    set: Vec<(PartId, String, f64)>,
    send: Vec<(PartId, Vec<u8>)>,
    pub volts: Vec<(String, NetId)>,
}

fn unknown(what: &str, name: &str) -> Diag {
    Diag::error("T013", format!("there is no {what} `{name}`")).help("the first line that `nihilo step` writes lists all names")
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    let (pairs, rest) = digits.as_chunks::<2>();
    rest.is_empty().then(|| pairs.iter().map(|[a, b]| a << 4 | b).collect())
}

impl Step {
    /// `false` if nothing could be built.
    pub fn serve(&self, ctx: &mut Context, input: impl BufRead, mut output: impl Write) -> bool {
        let fidelity = match (self.exact, self.fine) {
            (true, _) => Fidelity::Exact,
            (_, true) => Fidelity::Fine,
            _ => Fidelity::Fast,
        };
        let mut server = match Server::start(ctx, fidelity) {
            Ok(s) => s,
            Err(diags) => {
                let _ = writeln!(output, "{}", json!({ "error": diags.0 }));
                return false;
            }
        };
        // Whoever has gone does not want to be told more.
        let mut told = writeln!(output, "{}", server.hello()).and_then(|()| output.flush()).is_ok();
        for line in input.lines() {
            let Ok(line) = line else { break };
            if !told {
                break;
            }
            if line.trim().is_empty() {
                continue;
            }
            let answer = serde_json::from_str(&line)
                .map_err(|e| Diag::error("T013", format!("a request that cannot be read: {e}")).help("write one JSON object on each line"))
                .and_then(|r| server.answer(r))
                .unwrap_or_else(|d| json!({ "error": [d] }));
            told = writeln!(output, "{answer}").and_then(|()| output.flush()).is_ok();
        }
        true
    }
}

impl Server {
    pub fn start(ctx: &mut Context, fidelity: Fidelity) -> Result<Server, Diags> {
        match Found::load(&ctx.dir)? {
            Found::Device(_) => {
                let s = sound(ctx)?.map_err(|o| o.diags)?;
                let (_, image) = built(&s, &mut Diags::default(), &mut ctx.watch())?;
                Ok(Server::of_device(s.design, image, fidelity)?)
            }
            Found::Machine(p) => {
                let c = compile_machine(&p);
                let Some(machine) = c.machine else {
                    let of_devices = c.devices.into_iter().flat_map(|u| u.compiled.diags.0);
                    return Err(Diags(c.diags.0.into_iter().chain(of_devices).filter(|d| d.is_error()).collect()));
                };
                let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
                let stand = building("building the simulator", &mut ctx.watch(), || Stand::build(&machine, &p.root, &projects))?;
                Ok(Server::of_machine(stand, fidelity)?)
            }
        }
    }

    pub fn of_device(design: Design, image: Image, fidelity: Fidelity) -> Result<Server, Diag> {
        let session = Session::start(&image, &design, &SessionOptions { fidelity, nodes: 1, chain: None })?;
        Ok(Server {
            design,
            session,
            stand: None,
            image,
            fidelity,
            counted: (0, 0.0),
            kept: Vec::new(),
            joints: Vec::new(),
            base: None,
            loose: Vec::new(),
            touching: BTreeMap::new(),
        })
    }

    pub fn of_machine(stand: Stand, fidelity: Fidelity) -> Result<Server, Diag> {
        let (session, design, image) = (stand.start(fidelity)?, stand.whole.design.clone(), stand.image.clone());
        Ok(Server {
            design,
            session,
            stand: Some(stand),
            image,
            fidelity,
            counted: (0, 0.0),
            kept: Vec::new(),
            joints: Vec::new(),
            base: None,
            loose: Vec::new(),
            touching: BTreeMap::new(),
        })
    }

    /// The same device before anything has happened to it.
    pub fn begin_anew(&mut self) -> Result<(), Diag> {
        self.session = Session::start(&self.image, &self.design, &SessionOptions { fidelity: self.fidelity, nodes: 1, chain: None })?;
        self.forget();
        self.counted = (self.counted.0 + 1, 0.0);
        self.kept.clear();
        Ok(())
    }

    /// The request that sends joints there.
    pub fn goes(&self, to: &BTreeMap<String, f64>) -> Result<Request, Diag> {
        let none = || Diag::error("T013", "a single device has no joints").help("`go` is for projects with a `machine`");
        let (path, bytes) = ordered(&self.stand.as_ref().ok_or_else(none)?.whole.machine, to)?;
        let send = BTreeMap::from([(path, hex(&bytes))]);
        Ok(Request::Step { seconds: 0.0, send, set: BTreeMap::new(), volts: Vec::new() })
    }

    /// Whether the source says in which words, so [`Server::goes`] has some.
    pub fn is_ordered(&self) -> bool {
        self.stand.as_ref().is_some_and(|s| s.whole.machine.commands.is_some())
    }

    /// Begins anew, and plays this scenario from there on. What it expects is for `nihilo sim`. Tells what it does to stimuli.
    pub fn plays(&mut self, name: &str) -> Result<Vec<Turn>, Diag> {
        let none =
            || Diag::error("T013", format!("there is no scenario `{name}`")).help("`scenarios` of the first message has their names");
        let (sc, moves) = match &self.stand {
            Some(s) => {
                let sc = s.whole.machine.scenarios.iter().find(|x| x.name == name).ok_or_else(none)?;
                (s.whole.scenario(sc)?, s.moves(sc)?)
            }
            None => {
                let sc = self.design.scenarios.iter().find(|x| x.name == name && x.nodes == 1).ok_or_else(none)?;
                (sc.clone(), Moves::default())
            }
        };
        let sc = Scenario { expects: Vec::new(), ..sc };
        let turns = self.turns(&sc);
        self.begin_anew()?;
        self.session.begin_moving(&self.design, &sc, &RunOptions::default(), &moves)?;
        Ok(turns)
    }

    fn turns(&self, sc: &Scenario) -> Vec<Turn> {
        let d = &self.design;
        let name = |part: PartId, stimulus: &str| format!("{}.{stimulus}", d.parts[part].path);
        let mut base: BTreeMap<String, f64> = BTreeMap::new();
        let mut out = Vec::new();
        for s in &sc.steps {
            match &s.action {
                Action::Set { part, stimulus, value, over } => {
                    base.insert(name(*part, stimulus), *value);
                    out.push(Turn { at: s.at + over, name: name(*part, stimulus), value: *value });
                }
                Action::Pulse { part, stimulus, value, hold } => {
                    let name = name(*part, stimulus);
                    let known = || d.def(*part).stimuli.iter().find(|x| x.name == *stimulus).map(|x| x.default.value);
                    let after = base.get(&name).copied().or_else(known);
                    out.push(Turn { at: s.at, name: name.clone(), value: *value });
                    out.extend(after.map(|value| Turn { at: s.at + hold, name, value }));
                }
                _ => {}
            }
        }
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        out
    }

    /// Of a scenario, in seconds.
    pub fn lasts(&self, name: &str) -> Option<f64> {
        self.scenarios().iter().find(|s| s["name"] == name)?["seconds"].as_f64()
    }

    /// The bodies of another time.
    fn forget(&mut self) {
        self.joints.clear();
        self.base = None;
        self.loose.clear();
        self.touching.clear();
    }

    /// Whether the other one runs the same program from the same values. Then nothing that is computed can differ, whatever else the source
    /// says otherwise: a case, the outline of a board, limits, prices, sentences and comments. `plays`: a scenario that has to be the same, too.
    pub fn is_like(&self, other: &Server, plays: Option<&str>) -> bool {
        self.image.hash == other.image.hash
            && page::start(&self.design) == page::start(&other.design)
            && plays.is_none_or(|name| self.scenario(name) == other.scenario(name))
    }

    /// Whether the machine of the other one is the same to the last word, and so looks the same.
    pub fn looks_like(&self, other: &Server) -> bool {
        self.stand.as_ref().zip(other.stand.as_ref()).is_some_and(|(a, b)| a.whole.machine == b.whole.machine)
    }

    /// What the source says about what is running, from another reading of it for which [`Server::is_like`] holds. `true` if nets are called
    /// otherwise.
    pub fn takes_words_of(&mut self, other: Server) -> bool {
        let names = |d: &Design| d.nets.iter().map(|n| n.name.clone()).collect::<Vec<_>>();
        let renamed = names(&self.design) != names(&other.design);
        (self.design, self.stand) = (other.design, other.stand);
        renamed
    }

    /// Without where it stands in the source.
    fn scenario(&self, name: &str) -> Value {
        fn plain(v: &mut Value) {
            match v {
                Value::Object(all) => {
                    all.retain(|name, _| name != "origin");
                    all.values_mut().for_each(plain);
                }
                Value::Array(all) => all.iter_mut().for_each(plain),
                _ => {}
            }
        }
        let mut all = match &self.stand {
            Some(s) => json!(s.whole.machine.scenarios.iter().find(|x| x.name == name)),
            None => json!(self.design.scenarios.iter().find(|x| x.name == name)),
        };
        plain(&mut all);
        all
    }

    pub fn hello(&self) -> Value {
        let d = &self.design;
        let terminals: Vec<&str> = self.session.terminals().iter().map(|&p| d.parts[p].path.as_str()).collect();
        let (mut stimuli, mut values) = (Map::new(), Map::new());
        for (i, p) in d.parts.iter().enumerate() {
            for s in &d.def(i).stimuli {
                let range = s.range.map(|r| json!([r.min, r.max]));
                stimuli.insert(format!("{}.{}", p.path, s.name), json!({ "value": s.default.value, "range": range, "about": s.brief }));
            }
            // What follows a stimulus is set there.
            let own = p.elements.iter().flat_map(|e| e.params.iter().filter(|(name, _)| !e.bind.contains_key(*name)).map(move |v| (e, v)));
            values.extend(own.map(|(e, (name, value))| (format!("{}.{}.{name}", p.path, e.name), json!(value))));
        }
        let nets: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
        let mut all =
            json!({ "protocol": PROTOCOL, "name": d.name, "terminals": terminals, "stimuli": stimuli, "nets": nets, "values": values });
        if let Some(stand) = &self.stand {
            let m = &stand.whole.machine;
            let joint = |j: &Joint| {
                let range = [j.range.min, j.range.max]; // null: open at this end
                json!({ "slides": j.kind == JointKind::Slide, "range": range, "max_torque": j.max_torque, "driven": j.drive.is_some() })
            };
            let joints = m.joints.iter().filter(|j| j.kind != JointKind::Fixed);
            all["joints"] = Value::Object(joints.map(|j| (j.name.clone(), joint(j))).collect());
            all["links"] = json!(m.links.iter().map(|l| &l.name).collect::<Vec<_>>());
        }
        all["things"] = json!(self.things());
        all["scenarios"] = json!(self.scenarios());
        all
    }

    /// Everything that somebody can touch, see or measure here, as docs/STEP.md has it. Only curves that [`Server::curve`] knows.
    pub fn things(&self) -> Vec<Value> {
        let d = &self.design;
        let machine = self.stand.as_ref().map(|s| (&s.whole.machine, &s.moving));
        let cable = |path: &str| machine.is_some_and(|(m, _)| m.cables.iter().any(|c| c.name == path));
        let mut all = things::of_device(d, &Setup::seen(d, &Tried::default()), &cable);
        let mut curves: Vec<Value> = things::meters(d).iter().map(|m| m.thing(d)).collect();
        let curve = |what: &str, unit: &str, of: &str| json!({ "id": format!("{what} {of}"), "kind": "curve", "unit": unit, "of": of });
        for x in &all {
            let id = x["id"].as_str().unwrap_or_default();
            match x["kind"].as_str() {
                Some("lamp") => curves.push(curve("light", "A", id)),
                Some("sound") => curves.push(curve("sound", "Hz", id)),
                _ => {}
            }
        }
        let warm = d.parts.iter().enumerate().filter(|&(i, _)| d.def(i).tells_temperature);
        curves.extend(warm.map(|(_, p)| curve("temperature", "degC", &p.path)));
        if let Some((m, moving)) = machine {
            let start = moving.bodies.at_start();
            let (more, measured) = things::of_machine(m, &moving.joints.iter().map(|&l| start[l]).collect::<Vec<_>>());
            all.extend(more);
            curves.extend(measured);
            if moving.loose() {
                for (what, unit) in [("height", "m"), ("tilt", "rad"), ("ahead", "m"), ("aside", "m")] {
                    curves.push(json!({ "id": what, "kind": "curve", "unit": unit, "main": true }));
                }
            }
            curves.push(json!({ "id": "base", "kind": "curve" }));
            let (more, measured) = things::of_scene(m);
            all.extend(more);
            curves.extend(measured);
        }
        curves.retain(|x| x["id"].as_str().is_some_and(|id| self.curve(id).is_ok()));
        all.extend(curves);
        all
    }

    /// What one can play, and for how long.
    fn scenarios(&self) -> Vec<Value> {
        let one = |name: &str, seconds: f64| json!({ "name": name, "seconds": seconds });
        match &self.stand {
            Some(s) => s.whole.machine.scenarios.iter().map(|x| one(&x.name, x.duration)).collect(),
            None => self.design.scenarios.iter().filter(|x| x.nodes == 1).map(|x| one(&x.name, x.duration)).collect(),
        }
    }

    /// The sums that its programs say of themselves, with the unit of a machine that each is in: nothing for a device.
    pub fn programs(&self) -> impl Iterator<Item = (&str, u32)> {
        self.image.programs.iter().map(|(chip, sum)| (self.path(*chip).rsplit_once('/').map_or("", |(unit, _)| unit), *sum))
    }

    pub fn path(&self, part: PartId) -> &str {
        &self.design.parts[part].path
    }

    fn part(&self, what: &str, path: &str) -> Result<PartId, Diag> {
        self.design.parts.iter().position(|p| p.path == path).ok_or_else(|| unknown(what, path))
    }

    pub fn answer(&mut self, r: Request) -> Result<Value, Diag> {
        match r {
            Request::Step { seconds, send, set, volts } => self.step(seconds, &send, &set, &volts),
            Request::Go { to } => {
                let sent = self.goes(&to)?;
                self.answer(sent)
            }
            Request::Touch { place, load, block, push } => {
                self.touch(&place, &load, &block, &push)?;
                Ok(self.with_joints(json!({ "seconds": self.session.now() }))?)
            }
            Request::Keep => {
                if self.kept.len() == KEPT {
                    return Err(Diag::error("T013", format!("{KEPT} states are kept already")).help("go back to one of them"));
                }
                let snapshot = self.session.snapshot()?;
                self.kept.push((snapshot, self.counted.1));
                Ok(json!({ "kept": self.kept.len() - 1, "seconds": self.session.now() }))
            }
            Request::Back { to } => {
                let (there, from) = self.kept.get(to).ok_or_else(|| unknown("state", &to.to_string()))?;
                self.session.restore(there)?;
                self.counted = (self.counted.0 + 1, *from);
                self.forget();
                Ok(json!({ "seconds": self.session.now() }))
            }
            Request::Vary { values } => {
                // All names first, so that a wrong one changes nothing.
                let mut found = Vec::new();
                for (name, value) in &values {
                    let mut words = name.rsplitn(3, '.');
                    let (Some(param), Some(element), Some(path)) = (words.next(), words.next(), words.next()) else {
                        return Err(unknown("value", name));
                    };
                    found.push((self.part("value", path).map_err(|_| unknown("value", name))?, element, param, *value));
                }
                for (part, element, param, value) in found {
                    self.session.param(None, part, element, param, value)?;
                }
                Ok(json!({ "seconds": self.session.now() }))
            }
            Request::Counts => {
                let nodes = self.session.counts()?;
                self.session.reset_stats()?;
                self.counted = (self.counted.0 + 1, self.session.now());
                let n = &nodes[0];
                let parts = self.design.parts.iter().zip(&n.parts).filter(|(_, s)| s.peak_amps > 0.0);
                let parts: Map<String, Value> = parts
                    .map(|(p, s)| (p.path.clone(), json!({ "amps": s.avg_amps, "peak_amps": s.peak_amps, "watts": s.avg_watts })))
                    .collect();
                Ok(json!({ "seconds": self.session.now(), "amps": n.supply.avg_amps, "peak_amps": n.supply.peak_amps, "parts": parts }))
            }
        }
    }

    fn step(
        &mut self,
        seconds: f64,
        send: &BTreeMap<String, String>,
        set: &BTreeMap<String, f64>,
        volts: &[String],
    ) -> Result<Value, Diag> {
        let ready = self.ready(seconds, send, set, volts)?;
        self.does(&ready)?;
        self.session.run_until(self.session.now() + seconds)?;
        let heard = self.hears()?;
        self.tells(&heard, &ready.volts)
    }

    /// All names first, so that a wrong one changes nothing.
    pub fn ready(
        &self,
        seconds: f64,
        send: &BTreeMap<String, String>,
        set: &BTreeMap<String, f64>,
        volts: &[String],
    ) -> Result<Ready, Diag> {
        if !(seconds >= 0.0 && seconds.is_finite()) {
            return Err(
                Diag::error("T013", format!("a step of {seconds} s")).help("time goes forward; `keep` and `back` return to a moment")
            );
        }
        let mut out = Ready { set: Vec::new(), send: Vec::new(), volts: Vec::new() };
        for name in volts {
            out.volts.push((name.clone(), self.net(name)?));
        }
        for (path, text) in send {
            let help = "two hexadecimal digits for each byte";
            let read = unhex(text).ok_or_else(|| Diag::error("T013", format!("`{text}` for `{path}` is no row of bytes")).help(help))?;
            out.send.push((self.part("terminal", path)?, read));
        }
        for (name, value) in set {
            let (path, stimulus) = name.rsplit_once('.').ok_or_else(|| unknown("stimulus", name))?;
            let part = self.part("stimulus", path).map_err(|_| unknown("stimulus", name))?;
            if !self.design.def(part).stimuli.iter().any(|s| s.name == stimulus) {
                return Err(unknown("stimulus", name));
            }
            out.set.push((part, stimulus.into(), *value));
        }
        Ok(out)
    }

    pub fn does(&mut self, r: &Ready) -> Result<(), Diag> {
        for (part, stimulus, value) in &r.set {
            self.session.stimulus(None, *part, stimulus, *value, 0.0)?;
        }
        for (part, bytes) in &r.send {
            self.session.send(None, *part, bytes)?;
        }
        Ok(())
    }

    /// Since the last time.
    pub fn hears(&mut self) -> Result<Heard, Diag> {
        let heard = self.session.hear()?.remove(0);
        Ok(Heard { text: heard.text.into_iter().collect(), log: heard.log })
    }

    pub fn said(&self, text: &BTreeMap<PartId, Vec<u8>>) -> Value {
        text.iter().map(|(p, b)| (self.design.parts[*p].path.clone(), json!(hex(b)))).collect::<Map<_, _>>().into()
    }

    /// The answer to a step that is over.
    pub fn tells(&mut self, heard: &Heard, volts: &[(String, NetId)]) -> Result<Value, Diag> {
        let mut out = json!({ "seconds": self.session.now(), "heard": self.said(&heard.text) });
        if !heard.log.is_empty() {
            out["log"] = json!(heard.log);
        }
        if !volts.is_empty() {
            let mut seen = Map::new();
            for (name, net) in volts {
                seen.insert(name.clone(), json!(self.session.volts(0, *net)?));
            }
            out["volts"] = Value::Object(seen);
        }
        self.with_joints(out)
    }

    pub fn net(&self, name: &str) -> Result<NetId, Diag> {
        self.design.net_called(name).ok_or_else(|| unknown("net", name))
    }

    pub fn curve(&self, id: &str) -> Result<Curve, Diag> {
        let unknown = || {
            let help = "`volts NET`, `temperature PART`, and in a machine `angle`, `speed` or `torque` of a joint, `position`, `speed` or `force` \
                        of a slide, `height`, `tilt`, `ahead`, `aside` and `base`; of something loose in its scene `height THING` and so on, `place THING` and \
                        `touch LINK THING`; the first message lists all names";
            Diag::error("T013", format!("there is no curve `{id}`")).help(help)
        };
        let (what, name) = id.split_once(' ').unwrap_or((id, ""));
        let joint = |column, slides: Option<bool>| {
            let all = self.stand.iter().flat_map(|s| &s.whole.machine.joints).filter(|j| j.kind != JointKind::Fixed);
            let found = all.enumerate().find(|(_, j)| j.name == name && slides.is_none_or(|s| s == (j.kind == JointKind::Slide)));
            Some(Curve::Joint(found?.0, column))
        };
        let machine = self.stand.as_ref().map(|s| &s.whole.machine);
        let thing = |name: &str| machine?.loose_things().iter().position(|l| l.name == name);
        let stance = |what| match name {
            "" => machine.map(|_| Curve::Stance(what, None)),
            _ => thing(name).map(|i| Curve::Stance(what, Some(i))),
        };
        let found = match what {
            "volts" => self.design.net_called(name).map(Curve::Volts),
            "temperature" => {
                let part = self.design.parts.iter().position(|p| p.path == name);
                part.filter(|p| self.design.def(*p).tells_temperature).map(Curve::Temperature)
            }
            "current" | "light" => {
                let part = self.design.parts.iter().position(|p| p.path == name && !p.elements.is_empty());
                let lamp = |p: &PartId| what == "current" || self.design.def(*p).class == PartClass::Led;
                part.filter(lamp).map(|part| Curve::Current { part, before: None })
            }
            "sound" => self.design.parts.iter().position(|p| p.path == name).and_then(|part| {
                let nets: Vec<NetId> = tone_pins(&self.design, part).iter().filter_map(|p| self.design.parts[p.part].pins[p.pin]).collect();
                (!nets.is_empty()).then(|| Curve::Sound { nets, heard: VecDeque::new() })
            }),
            "angle" => joint(0, Some(false)),
            "position" => joint(0, Some(true)),
            "speed" => joint(1, None),
            "torque" => joint(2, Some(false)),
            "force" => joint(2, Some(true)),
            "height" => stance(Stance::Height),
            "tilt" => stance(Stance::Tilt),
            "ahead" => stance(Stance::Ahead),
            "aside" => stance(Stance::Aside),
            "base" => (self.is_machine() && name.is_empty()).then_some(Curve::Base),
            "place" => thing(name).map(Curve::Place),
            "touch" => name.split_once(' ').and_then(|(a, b)| {
                let link = machine?.links.iter().position(|l| l.name == a && !l.pads.is_empty())?;
                Some(Curve::Touch([Object::Link(link), Object::Loose(thing(b)?)]))
            }),
            _ => None,
        };
        found.ok_or_else(unknown)
    }

    /// The numbers of these curves now, one after the other. What is not known is no number.
    pub fn numbers(&mut self, curves: &mut [Curve]) -> Result<Vec<f64>, Diag> {
        let mut out = Vec::new();
        let counts = curves.iter().any(|c| matches!(c, Curve::Current { .. } | Curve::Sound { .. } | Curve::Temperature(_)));
        let counts = if counts { self.session.counts()?.pop() } else { None };
        let (at, (since, from)) = (self.session.now(), self.counted);
        let mark = |count| Mark { since, at, count };
        if curves.iter().any(|c| matches!(c, Curve::Joint(..) | Curve::Stance(..) | Curve::Base | Curve::Place(_) | Curve::Touch(_))) {
            self.looks()?;
        }
        for c in curves {
            match c {
                Curve::Volts(net) => out.push(self.session.volts(0, *net)?),
                Curve::Temperature(part) => {
                    let told = counts.iter().flat_map(|n| &n.warmth).find(|w| w.part == *part);
                    out.push(told.map_or(f64::NAN, |w| w.now_c));
                }
                Curve::Current { part, before } => {
                    let coulombs = counts.as_ref().map_or(f64::NAN, |n| n.parts[*part].avg_amps * (at - from));
                    let last = before.replace(mark(coulombs)).filter(|b| b.since == since && at > b.at);
                    out.push(last.map_or(f64::NAN, |b| (coulombs - b.count) / (at - b.at)));
                }
                Curve::Sound { nets, heard } => {
                    let most = counts.iter().flat_map(|n| nets.iter().map(|net| n.nets[*net].edges)).max();
                    if heard.back().is_some_and(|b| b.since != since || b.at >= at) {
                        heard.clear();
                    }
                    heard.push_back(mark(most.unwrap_or(0) as f64));
                    out.push(tone(heard));
                }
                Curve::Joint(joint, column) => out.push(self.joints[*joint][*column].unwrap_or(f64::NAN)),
                Curve::Stance(what, of) => {
                    let pose = of.map_or(self.base, |i| self.loose.get(i).copied());
                    out.push(pose.map_or(f64::NAN, |p| stance(*what, p)));
                }
                Curve::Touch(of) => out.push(self.touching.get(of).copied().unwrap_or(0.0)),
                Curve::Base => out.extend(seven(self.base)),
                Curve::Place(i) => out.extend(seven(self.loose.get(*i).copied())),
            }
        }
        Ok(out)
    }

    /// The cameras of a machine.
    pub fn cameras(&self) -> Vec<Camera<'_>> {
        self.stand.as_ref().map(|s| sight::cameras(&s.whole.machine)).unwrap_or_default()
    }

    /// The names of the links of a machine, in the order of the source.
    pub fn links(&self) -> Vec<&str> {
        self.stand.iter().flat_map(|s| &s.whole.machine.links).map(|l| l.name.as_str()).collect()
    }

    /// Where each link stands now, in the order of the scene of the page, and which of them carries the links of the source.
    pub fn poses(&mut self) -> Result<(Vec<Pose>, &[usize]), Diag> {
        self.looks()?;
        let Some(stand) = &self.stand else { return Ok((Vec::new(), &[])) };
        let moving = &stand.moving;
        let mut angles = moving.bodies.at_start();
        let moves = stand.whole.machine.joints.iter().zip(&moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed);
        for ((_, link), seen) in moves.zip(&self.joints) {
            angles[*link] = seen[0].unwrap_or(angles[*link]);
        }
        Ok((moving.poses(&angles, self.base, |i| self.loose.get(i).copied()), &moving.links))
    }

    /// The joints that move, in the order of [`Server::looks`].
    /// The parts that show a picture, by their names.
    pub fn display(&self, name: &str) -> Result<PartId, Diag> {
        let found = self.session.displays().into_iter().find(|p| self.design.parts[*p].path == name);
        found.ok_or_else(|| Diag::error("T013", format!("`{name}` is no display")).help("`explain dev` says what can be looked at"))
    }

    /// What stands on every display now.
    pub fn pictures(&mut self) -> Result<Vec<Frame>, Diag> {
        Ok(self.session.report()?.pop().map(|n| n.frames).unwrap_or_default())
    }

    fn joints(&self) -> impl Iterator<Item = &str> {
        let all = self.stand.iter().flat_map(|s| &s.whole.machine.joints);
        all.filter(|j| j.kind != JointKind::Fixed).map(|j| j.name.as_str())
    }

    fn is_machine(&self) -> bool {
        self.stand.is_some()
    }

    /// Looks at the bodies, joints in the order of [`Server::joints`]. They take steps of half a millisecond, so it is that old
    /// at most.
    fn looks(&mut self) -> Result<Bodies<'_>, Diag> {
        if let Some(stand) = &self.stand {
            let motion = stand.moved(&mut self.session)?;
            let moving = stand.whole.machine.joints.iter().zip(&stand.moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed);
            let links: Vec<usize> = moving.map(|(_, link)| *link).collect();
            self.joints.resize(links.len(), [None; 3]);
            for (seen, link) in self.joints.iter_mut().zip(links) {
                let t = &motion.links[link];
                for (seen, now) in seen.iter_mut().zip([&t.angle, &t.speed, &t.torque]) {
                    *seen = now.last().copied().or(*seen);
                }
            }
            self.base = motion.base.last().cloned().or(self.base.take());
            let seen: Vec<Pose> = motion.things.iter().filter_map(|t| t.last().copied()).collect();
            if seen.len() == stand.moving.things.len() {
                self.loose = seen;
            }
            if let Some(all) = motion.touch.last() {
                self.touching.clear();
                for p in all {
                    let (a, b) = (stand.moving.pads[p.pad], stand.moving.blocks[p.block]);
                    *self.touching.entry([a.min(b), a.max(b)]).or_default() += p.newtons;
                }
            }
        }
        Ok(Bodies { joints: &self.joints, base: self.base.as_ref(), loose: &self.loose, touching: &self.touching })
    }

    /// Angle, speed and torque of the gear of every joint that moves.
    fn with_joints(&mut self, mut answer: Value) -> Result<Value, Diag> {
        let Some(stand) = &self.stand else { return Ok(answer) };
        let m = &stand.whole.machine;
        let names: Vec<String> = self.joints().map(String::from).collect();
        let loose: Vec<String> = m.loose_things().iter().map(|l| l.name.clone()).collect();
        let touches = !stand.moving.pads.is_empty() && !stand.moving.blocks.is_empty();
        let called: BTreeMap<Object, String> =
            stand.moving.pads.iter().chain(&stand.moving.blocks).map(|o| (*o, m.called(*o).to_string())).collect();
        let Bodies { joints, base, loose: places, touching } = self.looks()?;
        let all = names
            .into_iter()
            .zip(joints)
            .map(|(name, [angle, speed, torque])| (name, json!({ "angle": angle, "speed": speed, "torque": torque })));
        answer["joints"] = Value::Object(all.collect());
        if let Some(p) = base {
            answer["base"] = json!({ "at": p.at, "turn": p.turn.0 });
        }
        if !loose.is_empty() {
            let all = loose.into_iter().zip(places).map(|(name, p)| (name, json!({ "at": p.at, "turn": p.turn.0 })));
            answer["things"] = Value::Object(all.collect());
        }
        if touches {
            let one = |(of, newtons): (&[Object; 2], &f64)| json!({ "of": of.map(|o| &called[&o]), "newtons": newtons });
            answer["touching"] = touching.iter().map(one).collect();
        }
        Ok(answer)
    }

    fn touch(
        &mut self,
        place: &BTreeMap<String, Place>,
        load: &BTreeMap<String, f64>,
        block: &BTreeMap<String, bool>,
        push: &BTreeMap<String, Push>,
    ) -> Result<(), Diag> {
        let Some(stand) = &self.stand else {
            return Err(Diag::error("T013", "a single device has no joints").help("`touch` is for projects with a `machine`"));
        };
        let (m, moving) = (&stand.whole.machine, &stand.moving);
        let number = |name: &str, x: f64| {
            let what = || Diag::error("T013", format!("{x} for `{name}` is no number")).help("write a finite number in SI units");
            x.is_finite().then_some(x).ok_or_else(what)
        };
        let act = |link, deed| Act { from: 0.0, until: None, link, deed };
        let mut moves = Moves::default();
        for (name, x) in place {
            match x {
                Place::Joint(x) => moves.pose.push((joint_called(m, moving, name)?, number(name, *x)?)),
                Place::Thing(to) => {
                    let i = m.loose_things().iter().position(|l| l.name == *name).ok_or_else(|| unknown("thing", name))?;
                    for x in to.at.iter().chain(&to.turn) {
                        number(name, *x)?;
                    }
                    let turn = space::Turn::new(to.turn).ok_or_else(|| {
                        let e = Diag::error("T013", format!("`{name}` is turned by nothing"));
                        e.help("a quaternion w, x, y, z that is not 0: [1,0,0,0] stands upright")
                    })?;
                    moves.places.push((moving.things[i], Pose { at: to.at, turn }));
                }
            }
        }
        for (name, x) in load {
            moves.acts.push(act(joint_called(m, moving, name)?, Deed::Twist(number(name, *x)?)));
        }
        for (name, held) in block {
            moves.acts.push(act(joint_called(m, moving, name)?, if *held { Deed::Hold } else { Deed::LetGo }));
        }
        for (name, p) in push {
            let link = (m.links.iter().zip(&moving.links).map(|(l, at)| (&l.name, at)))
                .chain(m.loose_things().iter().zip(&moving.things).map(|(l, at)| (&l.name, at)))
                .find(|(called, _)| *called == name)
                .map(|(_, at)| *at)
                .ok_or_else(|| unknown("link", name))?;
            for x in p.newtons.iter().chain(&p.at_mm) {
                number(name, *x)?;
            }
            moves.acts.push(act(link, Deed::Push { force: p.newtons, point: scale(p.at_mm, 1e-3) }));
        }
        self.session.move_bodies(&moves)
    }
}

fn seven(p: Option<Pose>) -> [f64; 7] {
    p.map_or([f64::NAN; 7], |Pose { at: [x, y, z], turn: space::Turn([w, i, j, k]) }| [x, y, z, w, i, j, k])
}

/// Which terminal hears it when joints are ordered to these places, and what.
fn ordered(m: &Machine, to: &BTreeMap<String, f64>) -> Result<(String, Vec<u8>), Diag> {
    if m.commands.is_none() {
        let e = Diag::error("T013", "the source does not say in which words its joints are ordered about");
        return Err(e.help("write it into the machine, such as `commands hub/pc \"go {shoulder} {elbow}\\n\"`, or use `send`"));
    }
    let mut text = String::from("go");
    for (name, x) in to {
        let joint = m.joints.iter().find(|j| j.kind != JointKind::Fixed && j.name == *name).ok_or_else(|| unknown("joint", name))?;
        let unit = if joint.kind == JointKind::Slide { "mm" } else { "deg" };
        let x = if joint.kind == JointKind::Slide { x * 1e3 } else { x.to_degrees() };
        if !x.is_finite() {
            return Err(Diag::error("T013", format!("`{name}` is to go to no number")).help("write a finite number in SI units"));
        }
        // More digits than a board listens to, and none that the turn into degrees has made.
        text += &format!(" {name} {}{unit}", (x * 1e6).round() / 1e6);
    }
    match machine_action(&text, m)? {
        MachineAction::Unit { unit, action: Action::Send { part, bytes } } => {
            let u = &m.units[unit];
            Ok((format!("{}/{}", u.name, m.designs[u.design].parts[part].path), bytes))
        }
        _ => Err(Diag::error("T013", "nobody hears where the joints are to go").help("`commands` of the machine names who does")),
    }
}

/// The link that a joint moves.
fn joint_called(m: &Machine, moving: &Moving, name: &str) -> Result<usize, Diag> {
    let mut all = m.joints.iter().zip(&moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed);
    all.find(|(j, _)| j.name == name).map(|(_, link)| *link).ok_or_else(|| unknown("joint", name))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `examples/arm6/bench` sends the second joint to 30 degrees in the same words.
    #[test]
    fn joints_are_ordered_in_the_words_of_the_board() {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm6");
        let Ok(Found::Machine(p)) = Found::load(&at) else { panic!("examples/arm6 is a machine") };
        let m = compile_machine(&p).machine.unwrap();
        let mut to: BTreeMap<String, f64> = ["turn", "shoulder", "elbow", "nod", "aside", "roll"].map(|j| (j.to_string(), 0.0)).into();
        to.insert("shoulder".into(), 30f64.to_radians());
        let bench = std::fs::read_to_string(at.join("bench/hw/main.nhl")).unwrap();
        let (path, bytes) = ordered(&m, &to).unwrap();
        assert!(bench.contains(&format!("send {path} {:?}", String::from_utf8(bytes).unwrap())), "{path}");
        to.remove("nod");
        assert_eq!(ordered(&m, &to).unwrap_err().code, "E022", "the board hears of all in one line");
        assert_eq!(ordered(&m, &BTreeMap::from([("knee".into(), 0.0)])).unwrap_err().code, "T013");
        assert_eq!(ordered(&Machine { commands: None, ..m }, &to).unwrap_err().code, "T013");
    }
}
