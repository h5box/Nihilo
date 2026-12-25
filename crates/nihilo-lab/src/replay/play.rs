//! The simulated device lives through what a record says.

use super::compare::Course;
use super::knob;
use super::record::{Kind, Record};
use crate::redteam::attack::Move;
use crate::redteam::device::Surface;
use nihilo_ir::*;
use nihilo_native::{Heard, Image, Session, SessionOptions};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// Seconds that a device gets to come to rest before the first thing that a record without its
/// beginning knows.
const LEAD: f64 = 1.0;
/// Seconds between two looks at what the device has said.
const LOOK: f64 = 0.05;
/// It has so long to print its box.
const PRINTS: f64 = 20.0;
/// How long a device may be off, seconds: the watchdogs of the chips here take up to some 30 s.
const OFF: [f64; 4] = [0.5, 2.0, 8.0, 32.0];
/// When nothing at all has come after so long, it is asked again.
const PATIENCE: f64 = 1.0;
/// A changed device may take so many times the work of the sound one, and as much more at once as that needs for
/// the whole script or for a second of it. One that swings faster is given up; the report has their number.
const PATIENT: f64 = 4.0;
/// Work for which nobody would be impatient: four times that is half a second of a processor.
const LITTLE: f64 = 1e7;
/// Moments that are closer than this are the same, seconds; and how often the inputs are moved
/// to get there.
const CLOSE: f64 = 0.5e-3;
const REHEARSALS: usize = 6;

/// Something that the world did, as one change of one channel of the record.
#[derive(Clone, Debug)]
struct Cue {
    channel: usize,
    /// When the device noticed, on the clock of the record, and when it has to happen for that.
    noticed: f64,
    at: f64,
    act: Move,
}

#[derive(Clone, Copy, Debug)]
struct Pace {
    work: f64,
    /// Seconds that it took to print its box.
    prints: f64,
}

/// All that a record says about the world.
#[derive(Clone, Debug)]
pub struct Script {
    /// The boot of the record with which it begins, and the moment in it that is its beginning.
    pub boot: usize,
    pub zero: f64,
    /// On the clock of the record, which stands still while the device is not running.
    pub end: f64,
    /// When the program starts, on the clock of the record and on that of the simulation.
    starts: Vec<(f64, f64)>,
    /// The knobs that it turns.
    pub played: Vec<(Option<PartId>, String)>,
    start: Vec<Move>,
    cues: Vec<Cue>,
    /// Asks for the box after the end.
    ask: Option<Move>,
    /// Asks for it anywhere before: where the box has to be put away first, with the command for that.
    ask_early: Option<Move>,
}

impl Script {
    /// `around` is how the world stands before anything of the record happens, `away` the command that put the box away. If
    /// the record ends before that, the simulated device has to be told at the end.
    pub fn new(
        d: &Design,
        surface: &Surface,
        r: &Record,
        terminals: &[PartId],
        around: &[Move],
        away: Option<&[u8]>,
    ) -> Result<Script, Diag> {
        let boot = r.beginnings().pop().unwrap_or(0);
        let zero = r.boots[boot].from.map_or(0.0, |from| (from - LEAD).max(0.0));
        let course = Course::new(r, boot, zero);
        let starts = course.starts.iter().map(|(at, _)| (*at, *at)).collect();
        let mut s = Script {
            boot,
            zero,
            end: course.end,
            starts,
            played: Vec::new(),
            start: around.to_vec(),
            cues: Vec::new(),
            ask: None,
            ask_early: None,
        };
        let mut last_word: Option<(f64, Vec<u8>)> = None;
        let mut mouth = None;
        for (channel, c) in r.channels.iter().enumerate() {
            let track = &course.tracks[channel];
            match c.kind {
                Kind::Input => {
                    let (part, stimulus) = knob(d, surface, &c.name)?;
                    let act = |value: i64| {
                        let value = value as f64 / c.per_unit;
                        match part {
                            Some(part) => Move::Set { part, stimulus: stimulus.clone(), value, over: 0.0 },
                            None => Move::Ambient { celsius: value, over: 0.0 },
                        }
                    };
                    let range = surface.knobs.iter().find(|k| Some(k.part) == part && k.stimulus == stimulus).map(|k| k.range);
                    let beyond = track.values.iter().find(|(_, v)| range.is_some_and(|r| !r.contains(*v as f64 / c.per_unit)));
                    if let Some((at, v)) = beyond {
                        let text = format!("the record says that `{}` was {} at {at:.3} s, which it cannot be", c.name, c.show(*v));
                        return Err(Diag::error("H022", text).about(&c.name).help(
                            "note the input in the unit of the knob, and `per_unit` as what one unit is in the number that is noted",
                        ));
                    }
                    for (i, (at, v)) in track.values.iter().enumerate() {
                        // Nobody knows since when it had the first one.
                        if i == 0 {
                            s.start.push(act(*v));
                        } else {
                            s.cues.push(Cue { channel, noticed: *at, at: *at, act: act(*v) });
                        }
                    }
                    // The record has every bounce of the real contact.
                    let bounce =
                        surface.buttons.iter().filter(|b| Some(b.part) == part && b.press == stimulus).find_map(|b| b.bounce.clone());
                    if let (Some(part), Some((name, range))) = (part, bounce) {
                        s.start.push(Move::Set { part, stimulus: name.clone(), value: range.min, over: 0.0 });
                        s.played.push((Some(part), name));
                    }
                    s.played.push((part, stimulus));
                }
                Kind::Command => {
                    let Some(&part) = terminals.iter().find(|t| d.parts[**t].path == c.name) else {
                        let names: Vec<&str> = terminals.iter().map(|t| d.parts[*t].path.as_str()).collect();
                        let text = format!("`{}` has no terminal `{}`, from which the record has commands", d.name, c.name);
                        let help = format!("name the channel like the terminal: {}", names.join(", "));
                        return Err(Diag::error("H022", text).about(&c.name).help(help));
                    };
                    mouth.get_or_insert(part);
                    for (at, text) in &track.texts {
                        let line = [text.trim_ascii_end(), b"\n"].concat();
                        s.cues.push(Cue { channel, noticed: *at, at: *at, act: Move::Send(part, line) });
                        if last_word.as_ref().is_none_or(|(then, _)| then <= at) {
                            last_word = Some((*at, text.trim_ascii_end().to_vec()));
                        }
                    }
                }
                Kind::Measured | Kind::State | Kind::Count | Kind::Event => {}
            }
        }
        let ends_with_ask = last_word.is_some_and(|(at, text)| text == r.ask.as_bytes() && at + LOOK >= s.end);
        let cut = away.is_some() && !r.stopped;
        if !ends_with_ask || cut {
            let part = mouth.or(terminals.first().copied()).ok_or_else(|| {
                Diag::error("H024", "the simulated device cannot be asked for its black box: its harness has no terminal")
                    .help("put a `Terminal` from world/terminal into the harness, at the line on which the firmware prints the box")
            })?;
            let ask = |first: &[&[u8]]| Some(Move::Send(part, [first, &[r.ask.as_bytes(), b"\n"]].concat().concat()));
            s.ask_early = away.and_then(|word| ask(&[word, b"\n"]));
            s.ask = if cut { s.ask_early.clone() } else { ask(&[]) };
        }
        s.sort();
        Ok(s)
    }

    /// The same moment on the clock of the simulation.
    pub fn simulated(&self, at: f64) -> f64 {
        let boot = self.starts.partition_point(|(start, _)| *start <= at).max(1) - 1;
        at - self.starts[boot].0 + self.starts[boot].1
    }

    fn sort(&mut self) {
        self.cues.sort_by(|a, b| a.at.total_cmp(&b.at));
    }

    pub fn plays(&self, part: PartId, stimulus: &str) -> bool {
        self.played.iter().any(|(p, n)| *p == Some(part) && n == stimulus)
    }

    /// The same as steps of a scenario.
    pub fn steps(&self) -> Vec<Step> {
        let step = |at: f64, m: &Move| {
            let action = match m.clone() {
                Move::Set { part, stimulus, value, over } => Action::Set { part, stimulus, value, over },
                Move::Send(part, bytes) => Action::Send { part, bytes },
                Move::Ambient { celsius, over } => Action::Ambient { celsius, over },
                // No script has any of these.
                Move::Inject(..) | Move::Param { .. } | Move::Source { .. } => return None,
            };
            Some(Step { at, node: None, action })
        };
        let start = self.start.iter().filter_map(|m| step(0.0, m));
        let cues = self.cues.iter().filter_map(|c| step(c.at, &c.act));
        start.chain(cues).chain(self.ask.iter().filter_map(|m| step(self.simulated(self.end) + LOOK, m))).collect()
    }

    /// Moves every input so that a device which noticed it as in `heard` notices it when the
    /// real one did. Returns how far they were off at worst.
    fn correct(&mut self, record: &Record, heard: &Course) -> f64 {
        let mut worst: f64 = 0.0;
        for channel in 0..record.channels.len() {
            let track = &heard.tracks[channel];
            let is_text = record.channels[channel].kind.is_text();
            let mut then: Vec<f64> =
                if is_text { track.texts.iter().map(|t| t.0).collect() } else { track.values.iter().skip(1).map(|v| v.0).collect() };
            let cues: Vec<usize> = (0..self.cues.len()).filter(|i| self.cues[*i].channel == channel).collect();
            // What came after the end, or was not noticed one by one, says nothing.
            then.truncate(cues.len());
            if then.len() < cues.len() {
                continue;
            }
            for (i, heard) in cues.into_iter().zip(then) {
                let cue = &mut self.cues[i];
                let late = heard - cue.noticed;
                worst = worst.max(late.abs());
                if late.abs() > CLOSE / 4.0 {
                    cue.at = (cue.at - late).max(0.0);
                }
            }
        }
        self.sort();
        // A supply and a cable take their time, so an input tells better when the start was.
        for i in 0..self.starts.len() {
            let (from, to) = (self.starts[i].0, self.starts.get(i + 1).map_or(f64::INFINITY, |s| s.0));
            if let Some(cue) = self.cues.iter().find(|c| c.noticed >= from && c.noticed < to) {
                self.starts[i].1 = cue.at - (cue.noticed - from);
            }
        }
        worst
    }
}

/// What a run has left.
pub struct Found {
    record: Record,
    /// When it was asked for it, on the clock of the simulation.
    asked: f64,
    /// When the first of its answer had come.
    heard: f64,
    pub faults: Vec<LogLine>,
}

impl Found {
    /// The clock of a replay is that of the simulated program.
    pub fn course(&self) -> Course {
        Course::new(&self.record, 0, 0.0)
    }
}

pub struct Stage<'a> {
    d: &'a Design,
    image: &'a Image,
    record: &'a Record,
    cancel: &'a AtomicBool,
    /// Of the undisturbed device, once it is known; see [`Session::pace`].
    pace: OnceLock<Pace>,
}

impl<'a> Stage<'a> {
    pub fn new(d: &'a Design, image: &'a Image, record: &'a Record, cancel: &'a AtomicBool) -> Stage<'a> {
        Stage { d, image, record, cancel, pace: OnceLock::new() }
    }

    /// How much work the sound device is, is known from there.
    pub fn paced_like(&self, sound: &Stage) {
        if let Some(pace) = sound.pace.get() {
            self.pace.get_or_init(|| *pace);
        }
    }

    /// Plays the script again and again until the device notices the inputs when the real one
    /// did. Returns by how much they still are off.
    pub fn rehearse(&self, mut script: Script) -> Result<(Script, Found, f64), Diag> {
        self.find_starts(&mut script)?;
        let mut best: Option<(Script, Found, f64)> = None;
        for _ in 0..REHEARSALS {
            let found = self.play(&script, &[], script.end)?;
            let mut next = script.clone();
            let off = next.correct(self.record, &found.course());
            if best.as_ref().is_none_or(|b| off < b.2) {
                best = Some((script, found, off));
            }
            if off <= CLOSE {
                break;
            }
            script = next;
        }
        best.ok_or_else(|| Diag::error("H024", "the record cannot be played"))
    }

    /// The device was off for a while before it started again, and nobody has noted how long. So the
    /// simulated one is asked after that, start by start, when it did. If it does not start at
    /// all, that is where the two part, and what comes later does not count.
    fn find_starts(&self, script: &mut Script) -> Result<(), Diag> {
        for boot in 1..script.starts.len() {
            let (start, _) = script.starts[boot];
            for wait in OFF {
                let found = self.play_and_ask(script, &[], start, wait)?;
                if found.record.boots.len() > boot {
                    let ran = found.record.boots[boot].end;
                    // A question may wait in the cable while the device hangs, and one that starts only then answers
                    // it. Its clock says nothing about the moment of the question.
                    if found.heard - found.asked > ran && wait < OFF[OFF.len() - 1] {
                        continue;
                    }
                    let began = found.asked - ran;
                    let off = began - script.starts[boot].1;
                    script.starts[boot..].iter_mut().for_each(|s| s.1 += off);
                    script.cues.iter_mut().filter(|c| c.noticed >= start).for_each(|c| c.at += off);
                    break;
                }
            }
        }
        Ok(())
    }

    /// A device that is different by `changes` lives through the script until then, and tells what
    /// is in its box.
    pub fn play(&self, script: &Script, changes: &[Move], until: f64) -> Result<Found, Diag> {
        self.play_and_ask(script, changes, until, LOOK)
    }

    /// Asks so long after the last thing that is played.
    fn play_and_ask(&self, script: &Script, changes: &[Move], until: f64, wait: f64) -> Result<Found, Diag> {
        let options = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };
        let mut s = Session::start(self.image, self.d, &options)?;
        let mut prints = PRINTS;
        if let (Some(pace), false) = (self.pace.get(), changes.is_empty()) {
            let at_once = PATIENT * (pace.work * script.end.min(1.0)).max(LITTLE);
            s.allow(at_once, PATIENT * pace.work.max(LITTLE))?;
            // Long enough to be asked twice.
            prints = PATIENT * pace.prints + PATIENCE;
        }
        for m in script.start.iter().chain(changes) {
            act(&mut s, m)?;
        }
        let whole = until >= script.end;
        let mut faults: Vec<LogLine> = Vec::new();
        for c in script.cues.iter().filter(|c| whole || c.noticed < until) {
            self.go(&mut s, c.at)?;
            // Of several boxes the last one counts.
            faults.extend(complaints(&s.hear()?));
            act(&mut s, &c.act)?;
        }
        let last_words = script.cues.iter().rev().map(|c| &c.act).find(|m| matches!(m, Move::Send(..)));
        let early = script.ask_early.as_ref().filter(|_| !whole);
        let ask = early.or(script.ask.as_ref()).or(last_words).ok_or_else(|| self.silent(&[], PRINTS))?;
        if !whole || script.ask.is_some() {
            // Where it starts again, the moment before still belongs to the last start.
            let last = script.starts.iter().rev().find(|s| s.0 < until).unwrap_or(&script.starts[0]);
            self.go(&mut s, last.1 + until - last.0 + wait)?;
            faults.extend(complaints(&s.hear()?));
            act(&mut s, ask)?;
        }
        let (first, mut asked, mut heard_at) = (s.now(), s.now(), None);
        let mut texts: Vec<(PartId, Vec<u8>)> = Vec::new();
        while s.now() < first + prints {
            // It may have been off, and then nobody has heard the question.
            if texts.is_empty() && s.now() > asked + PATIENCE {
                act(&mut s, ask)?;
                asked = s.now();
            }
            let to = s.now() + LOOK;
            self.go(&mut s, to)?;
            let heard = s.hear()?;
            faults.extend(complaints(&heard));
            for heard in heard {
                for (part, bytes) in heard.text {
                    match texts.iter_mut().find(|(p, _)| *p == part) {
                        Some((_, all)) => all.extend(bytes),
                        None => texts.push((part, bytes)),
                    }
                }
            }
            if !texts.is_empty() {
                heard_at.get_or_insert(s.now());
            }
            for (_, text) in &texts {
                let text = String::from_utf8_lossy(text);
                if Record::is_whole(&text) {
                    if changes.is_empty() {
                        let pace = Pace { work: s.pace()?, prints: s.now() - first };
                        self.pace.get_or_init(|| pace);
                    }
                    let record = Record::read(&text)?;
                    self.same_box(&record)?;
                    return Ok(Found { record, asked, heard: heard_at.unwrap_or(asked), faults });
                }
            }
        }
        Err(self.silent(texts.first().map_or(&[], |t| &t.1), prints))
    }

    fn go(&self, s: &mut Session, to: f64) -> Result<(), Diag> {
        while s.now() + 1e-12 < to {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(Diag::error("T011", "interrupted"));
            }
            s.run_until(to.min(s.now() + LOOK))?;
        }
        Ok(())
    }

    fn silent(&self, said: &[u8], waited: f64) -> Diag {
        let said = String::from_utf8_lossy(said);
        let last: String = said.trim_end().chars().rev().take(80).collect::<Vec<_>>().into_iter().rev().collect();
        let said = if last.is_empty() { "nothing".to_string() } else { format!("\u{2026}{last:?}") };
        Diag::error(
            "H024",
            format!(
                "the simulated device does not print its black box within {} s of `{}`; it says {said}",
                (waited * 1e3).round() / 1e3,
                self.record.ask
            ),
        )
        .help(
            "the third argument of box_print() is the line at which this firmware prints the box; let a scenario send it and expect `@end`",
        )
    }

    /// Numbers of channels mean the same in both.
    fn same_box(&self, other: &Record) -> Result<(), Diag> {
        let (a, b) = (&self.record.channels, &other.channels);
        if a == b {
            return Ok(());
        }
        let differs = (0..a.len().max(b.len())).find(|i| a.get(*i) != b.get(*i)).unwrap_or(0);
        let name = |c: Option<&super::Channel>| c.map_or("nothing".to_string(), |c| format!("`{}`", c.name));
        let text = format!(
            "the record is from another firmware: channel {differs} of its box is {}, and {} here",
            name(a.get(differs)),
            name(b.get(differs))
        );
        Err(Diag::error("H023", text).help("go back to the state of the project that is in the device, and replay the record there"))
    }
}

fn complaints(heard: &[Heard]) -> Vec<LogLine> {
    heard.iter().flat_map(|h| &h.log).filter(|l| l.fault).cloned().collect()
}

fn act(s: &mut Session, m: &Move) -> Result<(), Diag> {
    match m {
        Move::Inject(net, what) => s.inject(None, *net, *what),
        Move::Set { part, stimulus, value, over } => s.stimulus(None, *part, stimulus, *value, *over),
        Move::Param { part, element, param, value } => s.param(None, *part, element, param, *value),
        Move::Source { part, element, volts } => s.source(None, *part, element, *volts),
        Move::Send(part, bytes) => s.send(None, *part, bytes),
        Move::Ambient { celsius, over } => s.ambient(None, *celsius, *over),
    }
}
