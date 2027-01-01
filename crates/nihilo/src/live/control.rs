//! `build/live/control`: a terminal at which a program or a person does to the running device what a
//! scenario does, asks what it can do, and reads what parts report that are no terminals.

use super::{End, LONGEST};
use nihilo_ir::machine::{Machine, MachineAction, MachineScenario, MachineStep};
use nihilo_ir::*;
use nihilo_native::{Session, Stand};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::PathBuf;

/// Bytes. Nobody writes a longer line; it would be a file that somebody has sent by mistake.
const LINE: usize = 4096;

const HELP: &str = "set PART.STIMULUS VALUE [over TIME]   as a scenario writes it, and so pulse, press, send, hang and ambient
list [PART]                           what can be set, what it is now, and from where to where it goes
time                                  seconds that have passed for the device
watch PART                            shows here what a part reports; unwatch PART ends that
quit                                  ends the simulation as if its time were over
";
const HELP_MACHINE: &str = "a part of a machine is UNIT/PART; cut CABLE [for TIME] and stop NAME go as well\n";

/// What runs.
pub enum Runs<'a> {
    Device(&'a Design),
    /// With the scenario that plays.
    Machine(&'a Stand, Option<&'a MachineScenario>),
}

impl Runs<'_> {
    fn design(&self) -> &Design {
        match self {
            Runs::Device(d) => d,
            Runs::Machine(stand, _) => &stand.whole.design,
        }
    }
}

pub struct Control<'a> {
    pub end: End,
    /// Where others find it.
    pub at: PathBuf,
    runs: Runs<'a>,
    /// Somebody has had enough.
    pub over: bool,
    /// What has come of a line that is not complete.
    begun: Vec<u8>,
    watched: BTreeSet<PartId>,
    /// Parts of whose reports somebody has been told that nobody reads them.
    unread: BTreeSet<PartId>,
    /// Cables that have been cut from here, and what follows from that later.
    cuts: Vec<MachineStep>,
    later: Vec<Step>,
}

impl<'a> Control<'a> {
    pub fn new(end: End, at: PathBuf, runs: Runs<'a>) -> Control<'a> {
        let (begun, watched, unread) = Default::default();
        Control { end, at, runs, over: false, begun, watched, unread, cuts: Vec::new(), later: Vec::new() }
    }

    /// Lines that are complete.
    fn lines(&mut self) -> Result<Vec<String>, Diag> {
        let mut bytes = [0; 1024];
        loop {
            let count = self.end.read(&mut bytes)?;
            if count == 0 {
                break;
            }
            self.begun.extend(&bytes[..count]);
            if self.begun.len() > LINE {
                break;
            }
        }
        let mut out = Vec::new();
        while let Some(end) = self.begun.iter().position(|b| matches!(b, b'\n' | b'\r')) {
            let line = String::from_utf8_lossy(&self.begun[..end]).trim().to_string();
            self.begun.drain(..=end);
            out.extend(Some(line).filter(|l| !l.is_empty()));
        }
        if self.begun.len() > LINE {
            self.begun.clear();
            self.end.write(format!("error: a line has at most {LINE} bytes\n").as_bytes())?;
        }
        Ok(out)
    }

    /// Does what has been asked for and answers it. What was done, or why not, for whoever has started the simulation.
    pub fn serve(&mut self, s: &mut Session) -> Result<Vec<String>, Diag> {
        let mut told = Vec::new();
        for line in self.lines()? {
            let at = s.now();
            let answer = match self.obey(s, &line) {
                Ok(text) => format!("{text}ok\n"),
                Err(e) => {
                    let help = e.help.map_or(String::new(), |h| format!("; {h}"));
                    format!("error: {}{help}\n", e.message).replace("\n; ", "; ")
                }
            };
            let verdict = answer.lines().last().unwrap_or_default();
            told.push(format!("{at:.6} s  control: {line}: {verdict}"));
            self.end.write(answer.as_bytes())?;
        }
        Ok(told)
    }

    /// When it has to act by itself, simulated seconds.
    pub fn next(&self) -> f64 {
        self.later.first().map_or(f64::INFINITY, |s| s.at)
    }

    pub fn act(&mut self, s: &mut Session) -> Result<(), Diag> {
        while s.has_come(self.next()) {
            let step = self.later.remove(0);
            s.act(None, &step.action)?;
        }
        Ok(())
    }

    fn obey(&mut self, s: &mut Session, line: &str) -> Result<String, Diag> {
        let mut words = line.split_whitespace();
        let word = words.next().unwrap_or_default();
        match (word, words.next(), words.next()) {
            ("help", None, None) => {
                let more = if matches!(self.runs, Runs::Machine(..)) { HELP_MACHINE } else { "" };
                return Ok(format!("{HELP}{more}"));
            }
            ("quit", None, None) => {
                self.over = true;
                return Ok(String::new());
            }
            ("time", None, None) => return Ok(format!("{:.6} s\n", s.now())),
            ("list", part, None) => return self.list(s, part),
            ("watch" | "unwatch", Some(part), None) => {
                let part = self.part(part)?;
                match word {
                    "watch" => self.watched.insert(part),
                    _ => self.watched.remove(&part),
                };
                return Ok(String::new());
            }
            ("help" | "quit" | "time" | "list" | "watch" | "unwatch", ..) => {
                return Err(Diag::error("E020", format!("`{word}` is not written like this")).help("`help` shows how"));
            }
            _ => {}
        }
        let action = match self.runs {
            Runs::Device(d) => Some(nihilo_lang::action(line, d)?),
            Runs::Machine(stand, playing) => self.happens(stand, playing, nihilo_lang::machine_action(line, machine(stand))?, s.now())?,
        };
        action.map_or(Ok(()), |a| s.act(None, &a))?;
        self.act(s)?;
        Ok(String::new())
    }

    /// What it comes to in the one circuit of a machine; nothing if it stands in `later`.
    fn happens(
        &mut self,
        stand: &Stand,
        playing: Option<&MachineScenario>,
        action: MachineAction,
        now: f64,
    ) -> Result<Option<Action>, Diag> {
        let alone = |steps: Vec<MachineStep>| MachineScenario {
            name: "control".into(),
            duration: LONGEST,
            ambient_c: 25.0,
            pose: BTreeMap::new(),
            places: BTreeMap::new(),
            steps,
            expects: Vec::new(),
            origin: None,
        };
        let is_cut = |a: &MachineAction| matches!(a, MachineAction::Cut { .. });
        match action {
            MachineAction::Cut { .. } => {
                // Which wires are open follows from all that are cut, and the scenario knows nothing of ours.
                if playing.is_some_and(|sc| sc.steps.iter().any(|s| is_cut(&s.action))) {
                    let e = Diag::error("T002", "the scenario that plays cuts cables itself");
                    return Err(e.help("run live without it, or with one that cuts none"));
                }
                self.cuts.push(MachineStep { at: now, action });
                let all = stand.whole.scenario(&alone(self.cuts.clone()))?.steps;
                self.later = all.into_iter().filter(|s| s.at >= now).collect();
                Ok(None)
            }
            MachineAction::Block { .. }
            | MachineAction::Release { .. }
            | MachineAction::Load { .. }
            | MachineAction::Push { .. }
            | MachineAction::Pinch { .. } => {
                let e = Diag::error("T002", "forces on a machine that runs live come from its scenario alone");
                Err(e.help("write it there, and `nihilo sim NAME --live` plays it"))
            }
            action => Ok(stand.whole.scenario(&alone(vec![MachineStep { at: 0.0, action }]))?.steps.pop().map(|s| s.action)),
        }
    }

    fn part(&self, name: &str) -> Result<PartId, Diag> {
        let d = self.runs.design();
        d.part_by_path(name).ok_or_else(|| {
            let e = Diag::error("E040", format!("there is no part `{name}`"));
            match nihilo_lang::closest(name, d.parts.iter().map(|p| p.path.as_str())) {
                Some(c) => e.help(format!("did you mean `{c}`?")),
                None => e,
            }
        })
    }

    fn list(&self, s: &mut Session, part: Option<&str>) -> Result<String, Diag> {
        let part = part.map(|p| self.part(p)).transpose()?;
        let d = self.runs.design();
        let mut rows = Vec::new();
        for (p, def, now) in s.stimuli(0)? {
            let path = &d.parts[p].path;
            // The cables of a machine are parts as well, and `cut` is for them.
            let own = matches!(self.runs, Runs::Device(_)) || path.contains('/');
            if own && part.is_none_or(|one| one == p) {
                let unit = def.default.unit;
                rows.push((
                    format!("{path}.{}", def.name),
                    format_si(now, unit),
                    def.range.map_or(String::new(), |r| r.show(unit)),
                    def.brief,
                ));
            }
        }
        let wide = |of: fn(&(String, String, String, String)) -> &String| rows.iter().map(|r| of(r).chars().count()).max().unwrap_or(0);
        let (a, b, c) = (wide(|r| &r.0), wide(|r| &r.1), wide(|r| &r.2));
        let mut out = String::new();
        for (name, now, range, brief) in &rows {
            let _ = writeln!(out, "{}", format!("{name:a$}  {now:b$}  {range:c$}  {brief}").trim_end());
        }
        Ok(out)
    }

    /// A part that is no terminal has written something. A line about it if nobody has been told of that yet.
    pub fn hears(&mut self, part: PartId, bytes: &[u8]) -> Result<Option<String>, Diag> {
        if self.watched.contains(&part) {
            self.end.write(bytes)?;
            return Ok(None);
        }
        let path = &self.runs.design().parts[part].path;
        let text = || format!("`{path}` reports something; `watch {path}` into {} shows it", self.at.display());
        Ok(self.unread.insert(part).then(text))
    }
}

fn machine(stand: &Stand) -> &Machine {
    &stand.whole.machine
}
