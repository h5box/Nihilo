//! `nihilo step`: a program outside moves the simulation on, step by step, as fast as it goes. For training and
//! for whatever wants to close a loop around the wires of a device or a machine.
//!
//! Requests and answers are lines of JSON, one answer for each request. docs/ARCHITECTURE.md, "Steps from outside",
//! has the list.

use crate::Context;
use crate::stages::{built, hex, sound};
use nihilo_ir::{Design, Diag, Diags, Fidelity, NetId, PartId};
use nihilo_lang::{Found, Project, compile_machine};
use nihilo_native::{Session, SessionOptions, Snapshot, Stand};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

#[derive(Clone, Debug, clap::Args)]
pub struct Step {
    /// Use the finer tolerances `fab` and `redteam` insist on
    #[arg(long)]
    exact: bool,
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
    /// Everything as it is now, to come back to.
    Keep,
    /// `to`: the number that [`Request::Keep`] gave.
    Back { to: usize },
    /// Another value of a part than the one in the source: `part.element.param`.
    Vary { values: BTreeMap<String, f64> },
    /// Current, power and faults since the last time.
    Counts,
}

struct Server {
    design: Design,
    session: Session,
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
        let fidelity = if self.exact { Fidelity::Exact } else { Fidelity::Fast };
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
        let (design, session) = match Found::load(&ctx.dir)? {
            Found::Device(_) => {
                let s = sound(ctx)?.map_err(|o| o.diags)?;
                ctx.watch().say("building the simulator");
                let (_, image) = built(&s, &mut Diags::default())?;
                let options = SessionOptions { fidelity, nodes: 1, chain: None };
                let session = Session::start(&image, &s.design, &options)?;
                (s.design, session)
            }
            Found::Machine(p) => {
                let c = compile_machine(&p);
                let Some(machine) = c.machine else {
                    let of_devices = c.devices.into_iter().flat_map(|u| u.compiled.diags.0);
                    return Err(Diags(c.diags.0.into_iter().chain(of_devices).filter(|d| d.is_error()).collect()));
                };
                ctx.watch().say("building the simulator");
                let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
                let stand = Stand::build(&machine, &p.root, &projects)?;
                let session = stand.start(fidelity)?;
                (stand.whole.design, session)
            }
        };
        Ok(Server { design, session, kept: Vec::new() })
    }

    fn hello(&self) -> Value {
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
        json!({ "protocol": PROTOCOL, "name": d.name, "terminals": terminals, "stimuli": stimuli, "nets": nets, "values": values })
    }

    fn part(&self, what: &str, path: &str) -> Result<PartId, Diag> {
        self.design.parts.iter().position(|p| p.path == path).ok_or_else(|| unknown(what, path))
    }

    fn answer(&mut self, r: Request) -> Result<Value, Diag> {
        match r {
            Request::Step { seconds, send, set, volts } => self.step(seconds, &send, &set, &volts),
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
        Ok(out)
    }
}
