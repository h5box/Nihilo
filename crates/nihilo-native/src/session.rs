//! One process that runs an [`Image`](crate::Image).

mod answers;
mod line;
mod link;
mod report;
mod snapshot;
mod story;
mod talk;
pub(crate) mod wire;

use crate::board;
use crate::body::{Motion, Moves, Recorded};
use crate::build::Image;
use crate::number::{Numbers, all_values};
use crate::quiet::{Probe, listen};
use answers::Answers;
use link::Request;
use nihilo_ir::{
    Action, CheckResult, Design, Diag, Element, Expectation, Fidelity, LogLine, NetId, NodeReport, PartId, Scenario, Silence, SimReport,
    StimulusDef, Unit, format_si,
};
use report::Layout;
pub use report::Seen;
pub use snapshot::Snapshot;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use story::{Outcome, PARAM, Step, expected_faults};
use talk::{Talk, Way};
pub use talk::{Tally, give_up_with, tally};
use wire::{Reader, Writer};

/// What can be wrong with a part, see [`Session::break_part`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// Nothing any more. A program that hung goes on where it stood; what was off or stood still
    /// begins anew.
    Sound,
    /// As without a supply, whatever its supply does and whatever comes in at its pins. Its elements
    /// in the circuit stay as they are.
    Off,
    /// The program of a controller stands and no interrupt gets through. Its timers and its watchdogs
    /// go on, and any reset ends it.
    Hangs,
    /// Nothing goes on in a controller, no watchdog either, and each pin stays as it is, in the middle
    /// of a pulse and of a character of a UART too. It ends when its supply goes.
    StandsStill,
}

#[derive(Clone, Debug)]
pub struct SessionOptions {
    pub fidelity: Fidelity,
    /// Devices side by side.
    pub nodes: usize,
    /// The terminal through which each device talks to the next.
    pub chain: Option<PartId>,
}

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    /// Together they have at most four million points on each device. What a long run has
    /// more of is thinned out, see `Wave::pulses`.
    pub waves: Vec<NetId>,
    /// Seconds between two looks at each display; one at the end in any case. A
    /// picture that has not changed is not recorded again. When there are more than 32 MB
    /// of them, only every second look counts, again and again.
    pub frames_every: Option<f64>,
    /// Keeps what converters tell, at most four million numbers on each device.
    pub readings: bool,
    /// 1 or -1: every converter tells a number that is one step higher or lower than the right one.
    pub beside: i8,
    /// Of a small form: with what it has been tried. It tells when it leaves that, see [`crate::small::Range`].
    pub within: Vec<Within>,
}

/// What a net may do, V, and what may be taken from it, A.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Within {
    pub net: NetId,
    pub low: f64,
    pub high: f64,
    pub amps: f64,
}

/// Something that touches a net from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Injection {
    None,
    Source {
        volts: f64,
        ohms: f64,
    },
    Sine {
        offset: f64,
        amplitude: f64,
        hertz: f64,
        ohms: f64,
    },
    /// A charged capacitor behind a resistor: the usual ESD models.
    Discharge {
        volts: f64,
        farads: f64,
        ohms: f64,
    },
}

/// What one device has said since the last [`Session::hear`].
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    /// Times count from the start of the session.
    pub log: Vec<LogLine>,
    /// Bytes that terminals have received, those that have any.
    pub text: Vec<(PartId, Vec<u8>)>,
}

/// What only tests change.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tweaks {
    /// The last device goes first.
    pub backwards: bool,
    /// Records every event; see [`Session::seen`].
    pub witness: bool,
    /// Curves and pictures have only this part of the room they usually have.
    pub tight: usize,
    /// Seconds of computing after which something that does not come back is
    /// taken for an endless loop.
    pub patience: f64,
    /// Seconds after which a silent process is given up.
    pub silence: f64,
}

impl Default for Tweaks {
    fn default() -> Tweaks {
        Tweaks { backwards: false, witness: false, tight: 1, patience: 10.0, silence: 60.0 }
    }
}

/// The variable of the environment that says what becomes of answers: `off`, `keep`, or `check` for asking again in one of twenty talks and
/// comparing, or in one of so many as `check=7` says.
pub const ANSWERS: &str = "NIHILO_ANSWERS";
const ONE_OF: u64 = 20;

/// What a simulation answers is written down, and whoever asks the same again hears it from there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keeping {
    /// That of a simulator lies in a directory with its name.
    pub dir: PathBuf,
    /// In one of so many talks the simulation is asked nevertheless, and has to say the same.
    pub check: Option<u64>,
}

static WANTED: AtomicBool = AtomicBool::new(false);

/// From now on what simulations answer is kept, unless [`ANSWERS`] says something else.
pub fn keep_answers() {
    WANTED.store(true, Ordering::Relaxed);
}

/// What becomes of answers, or what is wrong with [`ANSWERS`].
pub fn keeping(dir: PathBuf) -> Result<Option<Keeping>, Diag> {
    let keep = |check| Some(Keeping { dir: dir.clone(), check });
    let Some(text) = std::env::var_os(ANSWERS) else { return Ok(keep(None).filter(|_| WANTED.load(Ordering::Relaxed))) };
    let read = |t: &str| match t.split_once('=') {
        None if t == "off" => Some(None),
        None if t == "keep" => Some(keep(None)),
        None if t == "check" => Some(keep(Some(ONE_OF))),
        Some(("check", n)) => n.parse().ok().filter(|n| *n > 0).map(|n| keep(Some(n))),
        _ => None,
    };
    text.to_str().and_then(read).ok_or_else(|| {
        let text = format!("{ANSWERS} is `{}`", text.to_string_lossy());
        Diag::error("T023", text).help("`keep`, `off`, `check` or a share such as `check=7`; or leave it out")
    })
}

/// Longest run, in seconds. The clock of the runtime ends after 213 days, and sums of
/// four such times must not reach its end.
const LONGEST: f64 = 4e6;
/// Hertz. The clock of the runtime ticks every picosecond.
const FASTEST: f64 = 1e10;
/// As many devices as a scenario may have.
const NODES: usize = 64;
const PROTOCOL: u32 = 22;
/// The sum of all lines on both sides that write and read a message, see `tests`. It stands here so that a merge of two changes of the format
/// is a conflict: once each of them had made the same next number, and nobody was told.
#[cfg(test)]
const FORMAT: &str = "17a8abdfd5d90b54";
/// Until a scenario says something else.
const AMBIENT: f64 = 25.0;

fn wrong(text: impl Into<String>) -> Diag {
    Diag::error("S022", text)
}

fn picoseconds(seconds: f64) -> Option<u64> {
    (0.0..=LONGEST).contains(&seconds).then(|| (seconds * 1e12).round() as u64)
}

fn finite(what: &str, value: f64) -> Result<f64, Diag> {
    if value.is_finite() { Ok(value) } else { Err(wrong(format!("{what} of {value}"))) }
}

/// The design a session runs, to find what a request names and to refuse what is
/// not there.
struct Known {
    design: Design,
    numbers: Numbers,
    nodes: usize,
    /// Parts that show text, parts that take text, and parts that show pictures.
    consoles: Vec<bool>,
    readers: Vec<bool>,
    displays: Vec<bool>,
}

impl Known {
    fn node(&self, node: Option<usize>) -> Result<Option<usize>, Diag> {
        match node {
            Some(n) if n >= self.nodes => Err(wrong(format!("there is no node {n}, only {} of them", self.nodes))),
            _ => Ok(node),
        }
    }

    fn part(&self, part: PartId) -> Result<PartId, Diag> {
        let count = self.design.parts.len();
        if part < count { Ok(part) } else { Err(wrong(format!("there is no part {part}, only {count} of them"))) }
    }

    fn net(&self, net: NetId) -> Result<NetId, Diag> {
        let count = self.design.nets.len();
        if net < count { Ok(net) } else { Err(wrong(format!("there is no net {net}, only {count} of them"))) }
    }

    /// Number of a stimulus that can take this value.
    fn stimulus(&self, part: PartId, name: &str, value: f64) -> Result<usize, Diag> {
        let path = &self.design.parts[self.part(part)?].path;
        let unknown = || wrong(format!("`{path}` has no stimulus `{name}`")).about(path);
        let (number, def) = board::knob(&self.design, part, name).ok_or_else(unknown)?;
        finite(&format!("`{path}.{name}`"), value)?;
        match def.range {
            Some(r) if !r.contains(value) => {
                let unit = def.default.unit;
                Err(wrong(format!("`{path}.{name}` goes from {}, not to {}", r.show(unit), format_si(value, unit))).about(path))
            }
            _ => Ok(number),
        }
    }

    fn celsius(&self, value: f64) -> Result<f64, Diag> {
        if value >= -273.15 { finite("an ambient", value) } else { Err(wrong(format!("an ambient of {value} °C"))) }
    }

    fn talks(&self, part: PartId, has: &[bool], what: &str) -> Result<PartId, Diag> {
        let path = &self.design.parts[self.part(part)?].path;
        if has[part] { Ok(part) } else { Err(wrong(format!("`{path}` is no {what}")).about(path)) }
    }

    fn console(&self, part: PartId) -> Result<PartId, Diag> {
        self.talks(part, &self.consoles, "terminal")
    }

    fn reader(&self, part: PartId) -> Result<PartId, Diag> {
        self.talks(part, &self.readers, "terminal that takes text")
    }

    fn display(&self, part: PartId) -> Result<PartId, Diag> {
        self.talks(part, &self.displays, "display")
    }

    /// Number of the voltage of a source.
    fn source(&self, part: PartId, element: &str, volts: f64) -> Result<usize, Diag> {
        let p = &self.design.parts[self.part(part)?];
        let name = format!("`{}.{element}`", p.path);
        let is_source = p.elements.iter().any(|e| e.name == element && e.kind == nihilo_ir::ElementKind::Supply);
        let number = self.numbers.param(&self.design, part, element, "volts").filter(|_| is_source);
        finite(&name, volts)?;
        number.ok_or_else(|| wrong(format!("there is no source {name}")).about(&p.path))
    }

    /// Number of an element's parameter that can take this value.
    fn param(&self, part: PartId, element: &str, param: &str, value: f64) -> Result<usize, Diag> {
        let p = &self.design.parts[self.part(part)?];
        let name = format!("`{}.{element}.{param}`", p.path);
        let number = self.numbers.param(&self.design, part, element, param);
        let element = p.elements.iter().find(|e| e.name == element);
        let (Some(number), Some(e)) = (number, element) else {
            return Err(wrong(format!("there is no {name}")).about(&p.path));
        };
        if let Some(stimulus) = e.bind.get(param) {
            return Err(wrong(format!("{name} follows the stimulus `{stimulus}`")).about(&p.path));
        }
        let unit = e.kind.param_unit(param);
        if value < 0.0 && matches!(unit, Unit::Ohm | Unit::Farad | Unit::Henry) {
            return Err(wrong(format!("{name} cannot be {}", format_si(value, unit))).about(&p.path));
        }
        finite(&name, value)?;
        Ok(number)
    }
}

/// A scenario under way.
#[derive(Clone, Debug)]
struct Story {
    scenario: Scenario,
    /// Behind so many expectations of its own the scenario has those that `probes` want.
    own: usize,
    probes: Vec<Probe>,
    /// When it began and when it ends, in picoseconds.
    origin: u64,
    end: u64,
}

struct Verdicts {
    /// Each with its place in the source.
    all: Vec<(usize, CheckResult)>,
    /// The currents that were looked at, A, by device and place.
    amps: Vec<(usize, usize, f64)>,
}

pub struct Session {
    talk: Talk,
    known: Known,
    image: String,
    fidelity: Fidelity,
    chain: Option<PartId>,
    now: u64,
    story: Option<Arc<Story>>,
    /// Host time of the runs since the scenario began.
    spent: Duration,
}

impl Session {
    /// Takes all part values from `d`.
    pub fn start(image: &Image, d: &Design, o: &SessionOptions) -> Result<Session, Diag> {
        Session::start_with(image, d, o, &Tweaks::default())
    }

    #[doc(hidden)]
    pub fn start_with(image: &Image, d: &Design, o: &SessionOptions, tweaks: &Tweaks) -> Result<Session, Diag> {
        if !(1..=NODES).contains(&o.nodes) {
            return Err(wrong(format!("{} devices; there can be 1 to {NODES}", o.nodes)));
        }
        // What it is started with is part of its name, before the image has said what it was built from.
        let whole = |e: &Element| e.kind.params().iter().all(|(name, _)| e.params.contains_key(*name));
        if !d.parts.iter().all(|p| p.elements.iter().all(whole)) {
            return Err(wrong("the image was built from another design"));
        }
        let first = first_request(d, o, tweaks);
        let way = Way {
            image: image.hash.clone(),
            exe: image.exe.clone(),
            silence: Duration::from_secs_f64(tweaks.silence),
            start: first.0.as_slice().into(),
        };
        // Tests change what cannot be asked twice.
        let kept = image.answers.as_ref().filter(|_| *tweaks == Tweaks::default());
        let book = kept.map(|k| Answers::of(&k.dir, &image.hash));
        let doubts = kept.and_then(|k| k.check);
        let (mut talk, greeting) = Talk::open(way, book, doubts)?;
        let Some((protocol, identity, talents)) = read_greeting(&greeting) else { return Err(talk.distrust()) };
        if protocol != PROTOCOL {
            return Err(wrong(format!("the image speaks protocol {protocol}, not {PROTOCOL}: build it again")));
        }
        if identity != board::identity(d).as_bytes() || talents.len() != d.parts.len() {
            return Err(wrong("the image was built from another design"));
        }
        let talent = |bit: u8| talents.iter().map(|t| t & bit != 0).collect();
        let shows_text = |part| d.def(part).behavior.as_ref().is_some_and(|b| b.shows_text);
        let known = Known {
            numbers: Numbers::of(d),
            design: d.clone(),
            nodes: o.nodes,
            consoles: (0..d.parts.len()).map(shows_text).collect(),
            readers: talent(1),
            displays: talent(2),
        };
        if let Some(part) = o.chain {
            known.console(part).and_then(|part| known.reader(part))?;
        }
        let image = image.hash.clone();
        let mut s = Session { talk, known, image, fidelity: o.fidelity, chain: o.chain, now: 0, story: None, spent: Duration::ZERO };
        s.tell(Request::Start, &first)?;
        Ok(s)
    }

    /// Number of the process if there is one, for a debugger and for tests that kill it.
    #[doc(hidden)]
    pub fn process(&self) -> Option<u32> {
        self.talk.process()
    }

    pub fn now(&self) -> f64 {
        self.now as f64 / 1e12
    }

    /// What it answers from now on is not kept: for a run without an end, which nobody will ask for again.
    pub fn keep_nothing(&mut self) -> Result<(), Diag> {
        self.talk.close_the_book()
    }

    /// Gives up, with `S023`, after more work than `at_once`, and `per_second` more for each
    /// second since the start or the last `restore`. The unit is that of `nh_circuit_work` in
    /// `rt/nh_circuit.h`: a processor does about 80 million a second, but the count is the same
    /// on all of them. A broken device may swing faster than anybody can wait for.
    pub fn allow(&mut self, at_once: f64, per_second: f64) -> Result<(), Diag> {
        let mut w = Writer::default();
        w.f64(finite("a limit", at_once)?);
        w.f64(finite("a limit", per_second)?);
        self.tell(Request::Allow, &w)
    }

    /// Work per second since then, of all devices together.
    pub fn pace(&mut self) -> Result<f64, Diag> {
        let (work, seconds) = self.worked()?;
        Ok(if seconds > 0.0 { work / seconds } else { 0.0 })
    }

    /// The work since the beginning or the last snapshot that was restored, and how many simulated seconds that was.
    pub fn worked(&mut self) -> Result<(f64, f64), Diag> {
        let answer = self.ask(Request::Worked, &Writer::default())?;
        let mut r = Reader(&answer);
        match (r.u64(), r.u64()) {
            (Some(work), Some(since)) if since <= self.now => Ok((work as f64, (self.now - since) as f64 / 1e12)),
            _ => Err(self.talk.distrust()),
        }
    }

    pub fn run_until(&mut self, seconds: f64) -> Result<(), Diag> {
        let until = self.moment(seconds)?;
        let start = Instant::now();
        let mut w = Writer::default();
        w.u64(until);
        let done = self.move_to(until, Request::Run, &w.0);
        self.spent += start.elapsed();
        done
    }

    /// Whether that moment has come and `run_until` has nothing left to do. Who waits for one asks this and does not compare with
    /// `now()`: a sum of seconds may lie above every time that the clock can show.
    pub fn has_come(&self, seconds: f64) -> bool {
        seconds <= self.now() || self.moment(seconds).is_ok_and(|t| t == self.now)
    }

    /// Sums of seconds may miss a moment by the last bit of the number, so the
    /// present one and the end of the scenario are recognised.
    fn moment(&self, seconds: f64) -> Result<u64, Diag> {
        let t = picoseconds(seconds).ok_or_else(|| wrong(format!("{seconds} s is not a time to run to")))?;
        let slack = (seconds * 2e12 * f64::EPSILON).round() as u64;
        match &self.story {
            Some(s) if s.end >= self.now && t.abs_diff(s.end) <= slack => return Ok(s.end),
            _ if t >= self.now => return Ok(t),
            _ if self.now - t <= slack => return Ok(self.now),
            _ => {}
        }
        Err(wrong(format!("{seconds} s is over; it is {} s", self.now())))
    }

    /// Scenario time 0 is now. Sets the ambient, forgets statistics, consoles, log
    /// and waves, arms steps and expectations.
    pub fn begin(&mut self, d: &Design, sc: &Scenario, o: &RunOptions) -> Result<(), Diag> {
        self.begin_moving(d, sc, o, &Moves::default())
    }

    /// The same with bodies, which a session of a [`crate::Stand`] has.
    pub fn begin_moving(&mut self, d: &Design, sc: &Scenario, o: &RunOptions, moves: &Moves) -> Result<(), Diag> {
        let mine = &self.known.design;
        if d.parts.len() != mine.parts.len()
            || d.nets.len() != mine.nets.len()
            || d.parts.iter().zip(&mine.parts).any(|(a, b)| a.path != b.path)
        {
            return Err(wrong("the scenario belongs to another design than the session"));
        }
        if sc.nodes != self.known.nodes || (sc.nodes > 1 && sc.chain != self.chain) {
            let text = format!("`{}` wants {} devices and a chain of its own; the session has {}", sc.name, sc.nodes, self.known.nodes);
            return Err(wrong(text).at_opt(sc.origin.as_ref()));
        }
        let look_every = match o.frames_every {
            None => 0,
            Some(s) => picoseconds(s).filter(|t| *t > 0).ok_or_else(|| wrong(format!("a picture every {s} s")))?,
        };
        // What somebody asks too much is refused by what they wrote.
        self.known.scenario(sc, o, look_every, moves)?;
        let (scenario, probes) = listen(d, sc);
        let request = self.known.scenario(&scenario, o, look_every, moves)?;
        let origin = self.now;
        let end = origin + picoseconds(sc.duration).unwrap_or(0);
        // The scenario before is over, whatever becomes of this one.
        self.story = None;
        self.tell(Request::Begin, &request)?;
        self.story = Some(Arc::new(Story { scenario, own: sc.expects.len(), probes, origin, end }));
        self.spent = Duration::ZERO;
        Ok(())
    }

    /// Verdict on every expectation so far, and `report()`.
    pub fn finish(&mut self) -> Result<SimReport, Diag> {
        let story = self.story.clone().ok_or_else(|| wrong("no scenario has begun"))?;
        let answer = self.ask(Request::Finish, &Writer::default())?;
        let mut r = Reader(&answer);
        let Some((Verdicts { all: mut checks, amps }, mut nodes)) =
            self.read_checks(&mut r, &story).and_then(|c| Some((c, self.read_nodes(r)?)))
        else {
            return Err(self.talk.distrust());
        };
        let probed: Vec<_> = checks.extract_if(.., |(source, _)| *source >= story.own).collect();
        for (node, (n, _)) in nodes.iter_mut().enumerate() {
            let came_true = |source: usize| probed.iter().any(|(s, c)| *s == source && c.node == node && c.passed);
            for q in story.probes.iter().filter(|q| q.all.iter().all(|i| came_true(*i))) {
                let e = &story.scenario.expects[q.promise];
                match n.silent.iter_mut().find(|s| s.text == e.text) {
                    Some(s) => s.parts.push(q.part),
                    None => {
                        let amps = amps.iter().find(|a| (a.0, a.1) == (node, q.promise)).map_or(0.0, |a| a.2);
                        n.silent.push(Silence { text: e.text.clone(), amps, parts: vec![q.part] });
                    }
                }
            }
            checks.extend(expected_faults(&self.known.design, &story.scenario.expects, node, n));
        }
        checks.sort_by_key(|(source, _)| *source);
        let checks: Vec<_> = checks.into_iter().map(|(_, c)| c).collect();
        let faults = nodes.iter().flat_map(|(n, _)| &n.log).filter(|l| l.fault).count();
        Ok(SimReport {
            scenario: story.scenario.name.clone(),
            fidelity: self.fidelity,
            passed: checks.iter().all(|c| c.passed) && faults == 0,
            seconds: (self.now - story.origin) as f64 / 1e12,
            host_seconds: self.spent.as_secs_f64(),
            checks,
            nodes: nodes.into_iter().map(|(n, _)| n).collect(),
        })
    }

    /// By device.
    fn read_checks(&self, r: &mut Reader, story: &Story) -> Option<Verdicts> {
        let expects = &story.scenario.expects;
        let (mut all, mut amps) = (Vec::new(), Vec::new());
        for node in 0..self.known.nodes {
            for _ in 0..r.u32()? {
                let seen = Outcome::read(r)?;
                if let Expectation::Amps { .. } = expects.get(seen.source)?.check {
                    amps.push((node, seen.source, seen.amps(self.now)));
                }
                all.push((seen.source, seen.verdict(expects.get(seen.source)?, node, story.origin, self.now)));
            }
        }
        Some(Verdicts { all, amps })
    }

    fn read_nodes(&self, mut r: Reader) -> Option<Vec<(NodeReport, Vec<Seen>)>> {
        let Known { design, numbers, nodes, consoles, .. } = &self.known;
        let layout = Layout { d: design, numbers, consoles, now: self.now };
        let all: Option<Vec<_>> = (0..*nodes).map(|_| layout.node(&mut r)).collect();
        all.filter(|_| r.0.is_empty())
    }

    // `node: None` addresses all devices. `over` moves in a straight line.

    pub fn stimulus(&mut self, node: Option<usize>, part: PartId, name: &str, value: f64, over: f64) -> Result<(), Diag> {
        self.act(node, &Action::Set { part, stimulus: name.into(), value, over })
    }
    pub fn pulse(&mut self, node: Option<usize>, part: PartId, name: &str, value: f64, hold: f64) -> Result<(), Diag> {
        self.act(node, &Action::Pulse { part, stimulus: name.into(), value, hold })
    }
    pub fn ambient(&mut self, node: Option<usize>, celsius: f64, over: f64) -> Result<(), Diag> {
        self.act(node, &Action::Ambient { celsius, over })
    }
    pub fn send(&mut self, node: Option<usize>, part: PartId, bytes: &[u8]) -> Result<(), Diag> {
        self.act(node, &Action::Send { part, bytes: bytes.into() })
    }
    pub fn param(&mut self, node: Option<usize>, part: PartId, element: &str, param: &str, value: f64) -> Result<(), Diag> {
        let index = self.known.param(part, element, param, value)?;
        self.step(node, &Step { act: PARAM, index, value, span: 0, bytes: &[] })
    }

    /// The voltage of a source whatever its stimulus says, until that is set again: below nothing it is one with its poles
    /// exchanged.
    pub fn source(&mut self, node: Option<usize>, part: PartId, element: &str, volts: f64) -> Result<(), Diag> {
        let index = self.known.source(part, element, volts)?;
        self.step(node, &Step { act: PARAM, index, value: volts, span: 0, bytes: &[] })
    }

    /// What a scenario can do, now.
    pub fn act(&mut self, node: Option<usize>, action: &Action) -> Result<(), Diag> {
        let step = self.known.step(action)?;
        self.step(node, &step)
    }

    fn step(&mut self, node: Option<usize>, step: &Step) -> Result<(), Diag> {
        let mut w = Writer::default();
        w.index(self.known.node(node)?);
        step.write(&mut w);
        self.tell(Request::Act, &w)
    }

    /// Touches a net with something from outside: a probe, a short, a spark. Not
    /// the ground net: against itself it cannot be touched.
    pub fn inject(&mut self, node: Option<usize>, net: NetId, what: Injection) -> Result<(), Diag> {
        if self.known.net(net)? == self.known.design.ground {
            return Err(wrong("the ground net cannot be touched against itself"));
        }
        let mut w = Writer::default();
        w.index(self.known.node(node)?);
        w.u32(net);
        let (kind, volts, amplitude, hertz, farads, ohms) = match what {
            Injection::None => (0, 0.0, 0.0, 0.0, 0.0, 0.0),
            Injection::Source { volts, ohms } => (1, volts, 0.0, 0.0, 0.0, ohms),
            Injection::Sine { offset, amplitude, hertz, ohms } => (2, offset, amplitude, hertz, 0.0, ohms),
            Injection::Discharge { volts, farads, ohms } => (3, volts, 0.0, 0.0, farads, ohms),
        };
        let impossible = match kind {
            2 => hertz <= 0.0 || hertz > FASTEST,
            3 => farads <= 0.0,
            _ => false,
        };
        if impossible || ohms < 0.0 {
            return Err(wrong(format!("{what:?} makes no sense")));
        }
        w.u8(kind);
        for v in [volts, amplitude, hertz, farads, ohms] {
            w.f64(finite("an injection", v)?);
        }
        self.tell(Request::Inject, &w)
    }

    pub fn volts(&mut self, node: usize, net: NetId) -> Result<f64, Diag> {
        let mut w = Writer::default();
        w.index(self.known.node(Some(node))?);
        w.u32(self.known.net(net)?);
        let answer = self.ask(Request::Volts, &w)?;
        let volts = <[u8; 8]>::try_from(answer).map_err(|_| self.talk.distrust())?;
        Ok(f64::from_ne_bytes(volts))
    }

    /// Every stimulus with what it is now, in the order of the parts.
    pub fn stimuli(&mut self, node: usize) -> Result<Vec<(PartId, StimulusDef, f64)>, Diag> {
        let mut w = Writer::default();
        w.index(self.known.node(Some(node))?);
        let answer = self.ask(Request::Knobs, &w)?;
        let d = &self.known.design;
        let all = (0..d.parts.len()).flat_map(|p| d.def(p).stimuli.iter().map(move |s| (p, s.clone())));
        let (values, rest) = answer.as_chunks::<8>();
        let all: Vec<_> = all.zip(values).map(|((p, s), v)| (p, s, f64::from_ne_bytes(*v))).collect();
        if rest.is_empty() && all.len() == values.len() { Ok(all) } else { Err(self.talk.distrust()) }
    }

    /// Parts that are a battery, what a full one holds, A s, and how full it is.
    pub fn batteries(&mut self, node: usize) -> Result<Vec<(PartId, f64, f64)>, Diag> {
        let d = &self.known.design;
        let first = |p: &nihilo_ir::Part| p.elements.first().filter(|e| e.kind == nihilo_ir::ElementKind::Battery).map(|e| e.name.clone());
        let named = d.parts.iter().enumerate().filter_map(|(id, p)| Some((id, first(p)?)));
        let found: Vec<_> = named.filter_map(|(id, e)| Some((id, self.known.numbers.param(d, id, &e, "coulombs")?))).collect();
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let mut w = Writer::default();
        w.index(self.known.node(Some(node))?);
        w.u32(2 * found.len());
        for &(_, param) in &found {
            w.index(Some(param));
            w.0.extend((-1 - param as i32).to_ne_bytes());
        }
        let answer = self.ask(Request::Params, &w)?;
        let mut r = Reader(&answer);
        let read = |(part, _): &(PartId, usize)| Some((*part, r.f64()?, r.f64()?));
        found.iter().map(read).collect::<Option<Vec<_>>>().ok_or_else(|| self.talk.distrust())
    }

    /// Keeps the core from starting, as on a chip nobody has programmed yet. When
    /// released it starts like after power-up.
    pub fn hold_core(&mut self, node: Option<usize>, hold: bool) -> Result<(), Diag> {
        let mut w = Writer::default();
        w.index(self.known.node(node)?);
        w.u8(hold as u8);
        self.tell(Request::Hold, &w)
    }

    /// From now on every pulse of a bridge is computed, as in `Exact`, until a snapshot from before is restored.
    pub fn every_pulse(&mut self) -> Result<(), Diag> {
        self.tell(Request::EveryPulse, &Writer::default())
    }

    /// Bytes in the RAM of a controller, read as a debugger does while the program runs.
    pub fn peek(&mut self, node: usize, chip: PartId, address: u32, bytes: usize) -> Result<Vec<u8>, Diag> {
        let there = self.memory(Some(node), chip, address, bytes, &[])?;
        if there.len() == bytes { Ok(there) } else { Err(self.talk.distrust()) }
    }

    /// Writes there, between two instructions of the program.
    pub fn poke(&mut self, node: Option<usize>, chip: PartId, address: u32, bytes: &[u8]) -> Result<(), Diag> {
        self.memory(node, chip, address, 0, bytes).map(|_| ())
    }

    fn memory(&mut self, node: Option<usize>, chip: PartId, address: u32, told: usize, bytes: &[u8]) -> Result<Vec<u8>, Diag> {
        let mut w = Writer::default();
        w.index(self.known.node(node)?);
        w.u32(self.known.part(chip)?);
        w.u32(address as usize);
        w.u32(told);
        w.text(bytes);
        self.ask(Request::Memory, &w)
    }

    /// From now on something is wrong with a part, or nothing any more. Refused if that cannot happen to it.
    pub fn break_part(&mut self, node: Option<usize>, part: PartId, how: Broken) -> Result<(), Diag> {
        let mut w = Writer::default();
        w.index(self.known.node(node)?);
        w.u32(self.known.part(part)?);
        w.u8(how as u8);
        self.tell(Request::Break, &w)
    }

    /// The temperature that the model of a part has told last, C. `None`: it has told none.
    pub fn told(&mut self, node: usize, part: PartId) -> Result<Option<f64>, Diag> {
        let (node, part) = (self.known.node(Some(node))?.unwrap_or(0), self.known.part(part)?);
        Ok(self.counts()?[node].warmth.iter().find(|w| w.part == part).map(|w| w.now_c))
    }

    /// Everything, including what `report` and `finish` return, parameters,
    /// stimuli, injections, steps to come and open windows.
    pub fn snapshot(&mut self) -> Result<Snapshot, Diag> {
        let shot = Arc::new(self.talk.shot()?);
        Ok(Snapshot {
            image: self.image.clone(),
            nodes: self.known.nodes,
            fidelity: self.fidelity,
            chain: self.chain,
            now: self.now,
            story: self.story.clone(),
            spent: self.spent,
            shot,
        })
    }

    pub fn restore(&mut self, s: &Snapshot) -> Result<(), Diag> {
        if s.image != self.image || s.nodes != self.known.nodes {
            return Err(wrong("the snapshot is from another image or number of devices"));
        }
        self.talk.go_back(&s.shot)?;
        self.now = s.now;
        (self.fidelity, self.chain, self.story, self.spent) = (s.fidelity, s.chain, s.story.clone(), s.spent);
        Ok(())
    }

    /// Statistics since the start or the last `reset_stats`.
    pub fn report(&mut self) -> Result<Vec<NodeReport>, Diag> {
        Ok(self.whole_report()?.into_iter().map(|(n, _)| n).collect())
    }

    /// The numbers of a report without what was said and recorded, so that asking for them
    /// again and again costs little.
    pub fn counts(&mut self) -> Result<Vec<NodeReport>, Diag> {
        let answer = self.ask(Request::Counts, &Writer::default())?;
        let nodes = self.read_nodes(Reader(&answer)).ok_or_else(|| self.talk.distrust())?;
        Ok(nodes.into_iter().map(|(n, _)| n).collect())
    }

    /// The heat of these parts since the start or the last `reset_stats`, J, by device: for looks a hundred times a second, where
    /// [`Session::counts`] is a book each time.
    pub fn heat(&mut self, parts: &[PartId]) -> Result<Vec<Vec<f64>>, Diag> {
        let mut w = Writer::default();
        w.u32(parts.len());
        for &part in parts {
            w.u32(self.known.part(part)?);
        }
        let answer = self.ask(Request::Heat, &w)?;
        if answer.len() != 8 * parts.len() * self.known.nodes {
            return Err(self.talk.distrust());
        }
        let joules: Vec<f64> = answer.as_chunks().0.iter().map(|b| f64::from_ne_bytes(*b)).collect();
        Ok((0..self.known.nodes).map(|n| joules[n * parts.len()..][..parts.len()].to_vec()).collect())
    }

    /// Runs to each of these moments, in their order, and tells at each what [`Session::heat`] tells there.
    pub fn glow(&mut self, parts: &[PartId], moments: &[f64]) -> Result<Vec<Vec<Vec<f64>>>, Diag> {
        let mut w = Writer::default();
        w.u32(parts.len());
        for &part in parts {
            w.u32(self.known.part(part)?);
        }
        let mut until = self.now;
        for &at in moments {
            until = self.moment(at)?.max(until);
            w.u64(until);
        }
        let start = Instant::now();
        let answer = self.talk.ask(Request::Glow, &w.0);
        self.spent += start.elapsed();
        let answer = answer?;
        let (each, nodes) = (parts.len(), self.known.nodes);
        if answer.now != until || answer.body.len() != 8 * each * nodes * moments.len() {
            return Err(self.talk.distrust());
        }
        self.now = until;
        let joules: Vec<f64> = answer.body.as_chunks().0.iter().map(|b| f64::from_ne_bytes(*b)).collect();
        let node = |at: usize, n: usize| joules[(at * nodes + n) * each..][..each].to_vec();
        Ok((0..moments.len()).map(|at| (0..nodes).map(|n| node(at, n)).collect()).collect())
    }

    /// Everything that happened since the scenario began, if [`Tweaks::witness`] was
    /// set; by device.
    #[doc(hidden)]
    pub fn seen(&mut self) -> Result<Vec<Vec<Seen>>, Diag> {
        Ok(self.whole_report()?.into_iter().map(|(_, seen)| seen).collect())
    }

    fn whole_report(&mut self) -> Result<Vec<(NodeReport, Vec<Seen>)>, Diag> {
        let answer = self.ask(Request::Report, &Writer::default())?;
        self.read_nodes(Reader(&answer)).ok_or_else(|| self.talk.distrust())
    }

    /// Notes and texts since the last time, by device, and forgets them. For a run without an end,
    /// which would otherwise keep all of it. A window that waits for a text sees only what has come
    /// since.
    pub fn hear(&mut self) -> Result<Vec<Heard>, Diag> {
        let answer = self.ask(Request::Hear, &Writer::default())?;
        let mut r = Reader(&answer);
        let Known { design, numbers, nodes, consoles, .. } = &self.known;
        let layout = Layout { d: design, numbers, consoles, now: self.now };
        let all: Option<Vec<_>> = (0..*nodes).map(|_| layout.heard(&mut r)).collect();
        all.filter(|_| r.0.is_empty()).ok_or_else(|| self.talk.distrust())
    }

    /// Puts joints somewhere, at rest, and pushes, twists, holds and lets go from now on. An act replaces what acts in the same way
    /// on the same link; its `from` is 0 and its `until` counts from now.
    pub fn move_bodies(&mut self, moves: &Moves) -> Result<(), Diag> {
        let mut w = Writer::default();
        moves.write(&mut w);
        self.tell(Request::Move, &w)
    }

    /// How bodies moved since the scenario began, or since they were asked with `forget`. `links`: how many there are;
    /// `loose`: nothing holds the first.
    pub(crate) fn motion(&mut self, what: Recorded, forget: bool) -> Result<Motion, Diag> {
        let mut w = Writer::default();
        w.u8(forget as u8);
        let answer = self.ask(Request::Motion, &w)?;
        Motion::read(&mut Reader(&answer), what).ok_or_else(|| self.talk.distrust())
    }

    /// Parts at which a person or a program outside can type and read: the far ends of serial
    /// cables.
    pub fn terminals(&self) -> Vec<PartId> {
        (0..self.known.design.parts.len()).filter(|&p| self.known.consoles[p] && self.known.readers[p]).collect()
    }

    /// Parts that show a picture: displays, and lamps with a chip of their own.
    pub fn displays(&self) -> Vec<PartId> {
        (0..self.known.design.parts.len()).filter(|&p| self.known.displays[p]).collect()
    }

    pub fn reset_stats(&mut self) -> Result<(), Diag> {
        self.tell(Request::Forget, &Writer::default())
    }

    /// Time stands still while the runtime answers.
    fn ask(&mut self, what: Request, payload: &Writer) -> Result<Vec<u8>, Diag> {
        let answer = self.talk.ask(what, &payload.0)?;
        if answer.now == self.now { Ok(answer.body) } else { Err(self.talk.distrust()) }
    }

    /// A request that has nothing to answer.
    fn tell(&mut self, what: Request, payload: &Writer) -> Result<(), Diag> {
        self.move_to(self.now, what, &payload.0)
    }

    /// One after which it is another time.
    fn move_to(&mut self, now: u64, what: Request, payload: &[u8]) -> Result<(), Diag> {
        let answer = self.talk.ask(what, payload)?;
        if answer.now != now || !answer.body.is_empty() {
            return Err(self.talk.distrust());
        }
        self.now = now;
        Ok(())
    }
}

/// Protocol, identity of the design, and what each part can do.
fn read_greeting(bytes: &[u8]) -> Option<(u32, &[u8], &[u8])> {
    let mut r = Reader(bytes);
    if r.take(6)? != b"nihilo" {
        return None;
    }
    let (protocol, identity) = (r.u32()?, r.text()?);
    let counts = r.take(5 * 4)?;
    let parts = r.u32()? as usize;
    (counts.len() == 20 && r.0.len() == parts).then_some((protocol, identity, r.0))
}

/// Everything that is a value.
pub(crate) fn first_request(d: &Design, o: &SessionOptions, tweaks: &Tweaks) -> Writer {
    let mut w = Writer::default();
    // As `nh_fidelity` counts.
    w.u8(match o.fidelity {
        Fidelity::Fast => 0,
        Fidelity::Exact => 1,
        Fidelity::Fine => 2,
    });
    w.u32(o.nodes);
    w.index(o.chain);
    w.u8(tweaks.backwards as u8);
    w.u8(tweaks.witness as u8);
    w.u32(tweaks.tight);
    w.u32((tweaks.patience * 4.0).ceil() as usize);
    w.f64(AMBIENT);
    all_values(d).into_iter().for_each(|v| w.f64(v));
    let stimuli = d.parts.iter().flat_map(|p| &d.defs[p.def].stimuli);
    stimuli.for_each(|s| w.f64(s.default.value));
    d.parts.iter().flat_map(|p| p.params.values()).for_each(|q| w.f64(q.value));
    w
}

/// One device of this design, whose parts all take what they are given.
fn taking_all(d: &Design) -> Known {
    let every = vec![true; d.parts.len()];
    Known { design: d.clone(), numbers: Numbers::of(d), nodes: 1, consoles: every.clone(), readers: every.clone(), displays: every }
}

/// The request that does this to every device.
pub(crate) fn request_of(d: &Design, action: &Action) -> Result<Vec<u8>, Diag> {
    let mut w = Writer::default();
    w.index(None);
    taking_all(d).step(action)?.write(&mut w);
    Ok(w.0)
}

/// The request that begins this scenario.
pub(crate) fn beginning_of(d: &Design, sc: &Scenario, o: &RunOptions) -> Result<Vec<u8>, Diag> {
    Ok(taking_all(d).scenario(sc, o, 0, &Moves::default())?.0)
}

#[cfg(test)]
mod tests {
    use super::{FORMAT, PROTOCOL};
    use sha2::{Digest, Sha256};

    /// From the line that begins so to the one that closes it.
    fn block<'a>(source: &'a str, begins: &str) -> Vec<&'a str> {
        let mut lines = source.lines().skip_while(|l| !l.starts_with(begins)).peekable();
        assert!(lines.peek().is_some(), "there is no `{begins}` any more: say here where it went");
        lines.take_while(|l| !l.starts_with('}')).collect()
    }

    /// Each line with one of these in it.
    fn with<'a>(source: &'a str, marks: &[&str]) -> Vec<&'a str> {
        source.lines().filter(|l| marks.iter().any(|m| l.contains(m))).collect()
    }

    #[test]
    fn who_changes_what_is_said_counts_the_protocol_on() {
        const OURS: [&str; 9] = [".u8(", ".u16(", ".u32(", ".u64(", ".f64(", ".index(", ".text(", ".take(", "extend("];
        let serve = include_str!("../rt/serve.c");
        let circuit = include_str!("../rt/nh_circuit.h");
        let (core, bodies) = (include_str!("../rt/core.h"), include_str!("../rt/body.c"));
        let all = [
            with(serve, &["put(", "put_", "get(", "get_", "enum { DONE"]),
            block(serve, "enum {"),
            block(circuit, "typedef struct nh_net_stats"),
            block(circuit, "typedef struct nh_pin_stats"),
            block(circuit, "typedef struct nh_part_stats"),
            block(circuit, "typedef struct nh_supply_stats"),
            block(core, "typedef struct nh_shot"),
            with(bodies, &["nh_add(", "seen["]),
            block(include_str!("session/link.rs"), "pub enum Request"),
            with(include_str!("session.rs"), &OURS),
            with(include_str!("session/link.rs"), &OURS),
            with(include_str!("session/report.rs"), &OURS),
            with(include_str!("session/snapshot.rs"), &OURS),
            with(include_str!("session/story.rs"), &OURS),
            with(include_str!("body.rs"), &OURS),
        ];
        // How a formatter breaks a line, and what is said about it, is no change.
        let words = |l: &str| l.split("//").next().unwrap_or("").split("/*").next().unwrap_or("").split_whitespace().collect::<String>();
        let text: Vec<String> = all.iter().flatten().map(|l| words(l)).collect();
        assert!(text.len() > 300, "{} lines", text.len());
        let sum: String = Sha256::digest(text.join("\n")).iter().take(8).map(|b| format!("{b:02x}")).collect();
        assert!(
            sum == FORMAT,
            "a line has changed that writes or reads a message of the simulator. If a message is another one now, raise PROTOCOL from {PROTOCOL}, here \
             and in rt/serve.c, above what every other branch has. In any case write FORMAT = \"{sum}\""
        );
    }
}
