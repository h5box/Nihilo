//! `nihilo step`: a program outside moves the simulation on, step by step, as fast as it goes. For training and
//! for whatever wants to close a loop around the wires of a device or a machine.
//!
//! Requests and answers are lines of JSON, one answer for each request. docs/STEP.md has the list.

use crate::Context;
use crate::stages::{building, built, hex, sound};
use nihilo_ir::machine::{Joint, JointKind, Machine};
use nihilo_ir::{Design, Diag, Diags, Fidelity, NetId, PartId};
use nihilo_lang::{Found, Project, compile_machine};
use nihilo_motion::machine::{Act, Deed, Moving};
use nihilo_motion::space::scale;
use nihilo_native::{Moves, Session, SessionOptions, Snapshot, Stand};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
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
const PROTOCOL: u32 = 1;
/// Snapshots that one program may keep: some hundred kilobytes each.
const KEPT: usize = 1000;

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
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
    /// What the world does to the bodies of a machine, from now on and until something else is said about the same joint
    /// or link.
    Touch {
        /// Puts joints somewhere, at rest: rad or m.
        #[serde(default)]
        place: BTreeMap<String, f64>,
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

/// A force on a point of a link, in the frame of the base and in that of the link.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Push {
    newtons: [f64; 3],
    at_mm: [f64; 3],
}

struct Server {
    design: Design,
    session: Session,
    /// Of a machine.
    stand: Option<Stand>,
    kept: Vec<Snapshot>,
}

fn unknown(what: &str, name: &str) -> Diag {
    Diag::error("T013", format!("there is no {what} `{name}`")).help("the first line that `nihilo step` writes lists all names")
}

fn unhex(text: &str) -> Option<Vec<u8>> {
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
    fn start(ctx: &mut Context, fidelity: Fidelity) -> Result<Server, Diags> {
        let (design, session, stand) = match Found::load(&ctx.dir)? {
            Found::Device(_) => {
                let s = sound(ctx)?.map_err(|o| o.diags)?;
                let (_, image) = built(&s, &mut Diags::default(), &mut ctx.watch())?;
                let options = SessionOptions { fidelity, nodes: 1, chain: None };
                let session = Session::start(&image, &s.design, &options)?;
                (s.design, session, None)
            }
            Found::Machine(p) => {
                let c = compile_machine(&p);
                let Some(machine) = c.machine else {
                    let of_devices = c.devices.into_iter().flat_map(|u| u.compiled.diags.0);
                    return Err(Diags(c.diags.0.into_iter().chain(of_devices).filter(|d| d.is_error()).collect()));
                };
                let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
                let stand = building("building the simulator", &mut ctx.watch(), || Stand::build(&machine, &p.root, &projects))?;
                let session = stand.start(fidelity)?;
                (stand.whole.design.clone(), session, Some(stand))
            }
        };
        Ok(Server { design, session, stand, kept: Vec::new() })
    }

    fn hello(&self) -> Value {
        let d = &self.design;
        let terminals: Vec<&str> = self.session.terminals().iter().map(|&p| d.parts[p].path.as_str()).collect();
        let (mut stimuli, mut values) = (Map::new(), Map::new());
        for (i, p) in d.parts.iter().enumerate() {
            for s in d.def(i).stimuli.iter().filter(|s| d.followed(i, &s.name).is_none()) {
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
        all
    }

    fn part(&self, what: &str, path: &str) -> Result<PartId, Diag> {
        self.design.parts.iter().position(|p| p.path == path).ok_or_else(|| unknown(what, path))
    }

    fn answer(&mut self, r: Request) -> Result<Value, Diag> {
        match r {
            Request::Step { seconds, send, set, volts } => self.step(seconds, &send, &set, &volts),
            Request::Touch { place, load, block, push } => {
                self.touch(&place, &load, &block, &push)?;
                Ok(self.with_joints(json!({ "seconds": self.session.now() }))?)
            }
            Request::Keep => {
                if self.kept.len() == KEPT {
                    return Err(Diag::error("T013", format!("{KEPT} states are kept already")).help("go back to one of them"));
                }
                self.kept.push(self.session.snapshot()?);
                Ok(json!({ "kept": self.kept.len() - 1, "seconds": self.session.now() }))
            }
            Request::Back { to } => {
                let there = self.kept.get(to).ok_or_else(|| unknown("state", &to.to_string()))?;
                self.session.restore(there)?;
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
        if !(seconds >= 0.0 && seconds.is_finite()) {
            return Err(
                Diag::error("T013", format!("a step of {seconds} s")).help("time goes forward; `keep` and `back` return to a moment")
            );
        }
        let nets: Vec<NetId> =
            volts.iter().map(|n| self.design.net_called(n).ok_or_else(|| unknown("net", n))).collect::<Result<_, _>>()?;
        let mut bytes = Vec::new();
        for (path, text) in send {
            let help = "two hexadecimal digits for each byte";
            let read = unhex(text).ok_or_else(|| Diag::error("T013", format!("`{text}` for `{path}` is no row of bytes")).help(help))?;
            bytes.push((self.part("terminal", path)?, read));
        }
        for (name, value) in set {
            let (path, stimulus) = name.rsplit_once('.').ok_or_else(|| unknown("stimulus", name))?;
            let part = self.part("stimulus", path).map_err(|_| unknown("stimulus", name))?;
            if !self.design.def(part).stimuli.iter().any(|s| s.name == stimulus) {
                return Err(unknown("stimulus", name));
            }
            if let Some(from) = self.design.followed(part, stimulus) {
                return Err(Diag::error("J029", format!("{name} follows {from} and cannot be set")));
            }
            self.session.stimulus(None, part, stimulus, *value, 0.0)?;
        }
        for (part, bytes) in bytes {
            self.session.send(None, part, &bytes)?;
        }
        self.session.run_until(self.session.now() + seconds)?;
        let heard = self.session.hear()?.remove(0);
        let text: Map<String, Value> = heard.text.iter().map(|(p, b)| (self.design.parts[*p].path.clone(), json!(hex(b)))).collect();
        let mut out = json!({ "seconds": self.session.now(), "heard": text });
        if !heard.log.is_empty() {
            out["log"] = json!(heard.log);
        }
        if !nets.is_empty() {
            let mut seen = Map::new();
            for (name, net) in volts.iter().zip(nets) {
                seen.insert(name.clone(), json!(self.session.volts(0, net)?));
            }
            out["volts"] = Value::Object(seen);
        }
        self.with_joints(out)
    }

    /// Angle, speed and torque of the gear of every joint that moves. Bodies take steps of half a millisecond, so it is that
    /// old at most.
    fn with_joints(&mut self, mut answer: Value) -> Result<Value, Diag> {
        let Some(stand) = &self.stand else { return Ok(answer) };
        let motion = stand.moved(&mut self.session)?;
        let mut joints = Map::new();
        for (j, &link) in stand.whole.machine.joints.iter().zip(&stand.moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed) {
            let t = &motion.links[link];
            let last = |x: &[f64]| x.last().copied();
            joints.insert(j.name.clone(), json!({ "angle": last(&t.angle), "speed": last(&t.speed), "torque": last(&t.torque) }));
        }
        answer["joints"] = Value::Object(joints);
        Ok(answer)
    }

    fn touch(
        &mut self,
        place: &BTreeMap<String, f64>,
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
            moves.pose.push((joint_called(m, moving, name)?, number(name, *x)?));
        }
        for (name, x) in load {
            moves.acts.push(act(joint_called(m, moving, name)?, Deed::Twist(number(name, *x)?)));
        }
        for (name, held) in block {
            moves.acts.push(act(joint_called(m, moving, name)?, if *held { Deed::Hold } else { Deed::LetGo }));
        }
        for (name, p) in push {
            let link = m.links.iter().position(|l| l.name == *name).ok_or_else(|| unknown("link", name))?;
            for x in p.newtons.iter().chain(&p.at_mm) {
                number(name, *x)?;
            }
            moves.acts.push(act(moving.links[link], Deed::Push { force: p.newtons, point: scale(p.at_mm, 1e-3) }));
        }
        self.session.move_bodies(&moves)
    }
}

/// The link that a joint moves.
fn joint_called(m: &Machine, moving: &Moving, name: &str) -> Result<usize, Diag> {
    let mut all = m.joints.iter().zip(&moving.joints).filter(|(j, _)| j.kind != JointKind::Fixed);
    all.find(|(j, _)| j.name == name).map(|(_, link)| *link).ok_or_else(|| unknown("joint", name))
}
