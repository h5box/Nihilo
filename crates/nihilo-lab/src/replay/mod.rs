//! What happened to a real device happens to the simulated one. The firmware of both has the same
//! black box, `registry/firmware/black-box`: the record of the one is played to the other, whose own
//! record is then held against it.

mod compare;
mod piece;
mod play;
mod record;
mod stray;
mod suspect;

use crate::redteam::attack::Move;
use crate::redteam::cable::with_plugs;
use crate::redteam::device::Surface;
use crate::{News, Watch};
pub use compare::{Apart, Parting};
use compare::{Course, Rules};
use nihilo_ir::*;
use nihilo_lang::{Project, closest};
use nihilo_native::{Image, Session, SessionOptions, build_firmware, build_with};
use piece::{Pieces, Shares};
use play::{Script, Stage};
pub use record::{Channel, Kind, Record};
use serde::Serialize;
use stray::strays;
use suspect::Suspect;

#[derive(Clone, Debug)]
pub struct ReplayOptions {
    /// Seconds by which something may come earlier or later.
    pub slack: f64,
    /// The scenario that begins as it was around the device. What it sets at its beginning holds, unless the
    /// record knows better.
    pub like: Option<String>,
    /// The start of the program with which it begins, the first is 1: one that came from outside. It goes on to the
    /// next one that did. The last one if nothing is said.
    pub start: Option<usize>,
}

impl Default for ReplayOptions {
    fn default() -> Self {
        // The clocks of small chips are off by up to 2 %, and a loop looks every few milliseconds.
        ReplayOptions { slack: 0.025, like: None, start: None }
    }
}

/// Something in the design that would make the simulated device do what the real one did.
#[derive(Clone, Debug, Serialize)]
pub struct Explanation {
    pub name: String,
    #[serde(skip)]
    pub part: Option<PartId>,
    pub nominal: String,
    pub value: String,
    /// The share of the difference that is left with it.
    pub left: f64,
    /// With it the two agree until the end of the record.
    pub whole: bool,
}

pub struct ReplayReport {
    pub record: Record,
    /// The boot with which the replay begins, and the moment in it.
    pub from_boot: usize,
    /// The other starts from outside, counted from 1, with which one could begin.
    pub elsewhere: Vec<usize>,
    pub zero: f64,
    /// Simulated seconds of the replay itself.
    pub seconds: f64,
    /// How far the inputs of the replay are off at worst, seconds.
    pub off: f64,
    pub scenario: Vec<Step>,
    pub parting: Option<Parting>,
    /// The same for each channel that is compared.
    pub each: Vec<(usize, Option<Parting>)>,
    /// It is there from the first moment, in a state of the program of whose making the box knows nothing any more.
    pub forgotten: bool,
    /// A device within the tolerances of its parts does that as well.
    pub tolerated: bool,
    /// What such a device has, the most important first.
    pub deviations: Vec<String>,
    /// Those that explain it about equally well, the best first.
    pub explanations: Vec<Explanation>,
    pub tried: usize,
    /// So many of these broke down, or swung so fast that nobody could wait for them.
    pub given_up: usize,
    /// What the parts of the simulated device complained of.
    pub faults: Vec<LogLine>,
}

/// Two explanations are equally good if one leaves less than so many times the difference that the
/// other leaves.
const AS_GOOD: f64 = 2.0;
/// One that leaves more than this share of the difference explains nothing.
const LEAST: f64 = 0.3;
/// And one that changes it by less than this share has nothing to do with it.
const NOTHING: f64 = 1e-9;
/// Rounds in which the values of the best are narrowed down, and how many are.
const ROUNDS: usize = 5;
const FINALISTS: usize = 8;
/// Of the air, C, if nobody says anything else.
const AIR: f64 = 25.0;
/// Seconds after the parting that are looked at to find its cause.
const AFTER: f64 = 2.0;

pub fn replay(p: &Project, d: &Design, text: &str, o: &ReplayOptions, w: &mut Watch) -> Result<ReplayReport, Diags> {
    let mut record = Record::read(text)?;
    let mut elsewhere: Vec<usize> = record.beginnings().iter().map(|i| i + 1).collect();
    let start = o.start.or(elsewhere.last().copied()).unwrap_or(1);
    let Some(i) = elsewhere.iter().position(|e| *e == start) else {
        let known = elsewhere.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
        let text = format!("the record cannot be played from start {start} of the program: it has {}", record.boots.len());
        let help =
            format!("what a program leaves behind for its next start is not in the box, so begin where it came from outside: {known}");
        return Err(Diag::error("H022", text).help(help).into());
    };
    elsewhere.remove(i);
    let away = record.put_away().map(<[u8]>::to_vec);
    if let Some(next) = elsewhere.get(i) {
        record.boots.truncate(next - 1);
        record.stopped = false;
    }
    w.say("building the device");
    let firmware = build_firmware(p, d)?;
    let mut surface = Surface::of(d);
    // Nobody can turn those, and what they give is known only once the device runs.
    surface.feeds.retain(|f| !f.inside);
    let (around, air) = around(d, &mut surface, o.like.as_deref())?;
    let wired = with_plugs(d, surface.feeds.iter().map(|f| f.pin));
    let image = build_with(p, &wired, &firmware)?;
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };
    let terminals = Session::start(&image, &wired, &options)?.terminals();
    let script = Script::new(&wired, &surface, &record, &terminals, &around, away.as_deref())?;
    let stage = Stage::new(&wired, &image, &record, w.cancel);
    let device = Course::new(&record, script.boot, script.zero);
    let rules = Rules { record: &record, slack: o.slack };

    w.say(format!("playing {:.1} s of `{}` to the simulated device", script.end, record.device));
    let (script, found, off) = stage.rehearse(script)?;
    let end = script.end;
    let simulated = found.course();
    let mut report = ReplayReport {
        from_boot: script.boot,
        elsewhere,
        zero: script.zero,
        seconds: script.simulated(end),
        off,
        scenario: script.steps(),
        parting: rules.part(&device, &simulated, end),
        each: rules.each(&device, &simulated, end),
        forgotten: false,
        tolerated: false,
        deviations: Vec::new(),
        explanations: Vec::new(),
        tried: 0,
        given_up: 0,
        faults: found.faults,
        record: record.clone(),
    };
    let Some(parting) = report.parting.clone() else { return Ok(report) };
    if let (Some(from), Apart::Value { channel, .. }) = (record.boots[script.boot].from, &parting.what) {
        report.forgotten = record.channels[*channel].kind == Kind::State && parting.at + script.zero <= from + o.slack;
        if report.forgotten {
            return Ok(report);
        }
    }

    w.say(format!("they part at {:.3} s; asking whether another piece of the same design does that", parting.at));
    let mut pieces = Pieces::new(d, &surface, &script);
    pieces.learn(&stage, &script, &rules, &simulated, w)?;
    let (shares, _) = pieces.fit(&rules.left(&device, &simulated, end));
    // One that does not run says nothing about the device.
    if let Ok(piece) = stage.play(&script, &pieces.moves(&shares), end) {
        report.tolerated = rules.part(&device, &piece.course(), end).is_none();
    }
    if report.tolerated {
        report.deviations = pieces.told(d, &shares);
    } else {
        let until = end.min(parting.at + AFTER);
        pieces.look(&rules, &simulated, until);
        let mut suspects = suspect::all(d, &surface, &script.played, air);
        let numbers = suspects.len();
        let before = Blame::before(&pieces, &rules, &device, &simulated, until);
        let mut blame =
            Blame { stage: &stage, strays: &[], script: &script, rules: &rules, device: &device, pieces: &pieces, until, end, before };
        let mut tried = vec![Vec::new(); numbers];
        w.say(format!("looking for what explains it: {numbers} numbers of the design"));
        blame.search(&suspects, &mut tried, 0, w)?;
        let mut found = blame.best(&suspects, &tried);
        // Joints and bridges only then: a circuit with all of them takes longer.
        if !found.iter().any(|e| e.whole) {
            let (circuits, more): (Vec<Design>, Vec<Vec<Suspect>>) = strays(&wired, &surface).into_iter().unzip();
            suspects.extend(more.into_iter().flatten());
            w.say(format!("looking for what explains it: {} joints and bridges", suspects.len() - numbers));
            let build = |d: &Design| build_with(p, d, &firmware);
            let images = w.each(&circuits, build, |_, _| None)?.into_iter().collect::<Result<Vec<Image>, Diags>>()?;
            let stages = circuits.iter().zip(&images).map(|(d, image)| Stage::new(d, image, &record, w.cancel)).collect::<Vec<_>>();
            stages.iter().for_each(|s| s.paced_like(&stage));
            tried.resize(suspects.len(), Vec::new());
            blame.strays = &stages;
            blame.search(&suspects, &mut tried, numbers, w)?;
            found = blame.best(&suspects, &tried);
        }
        report.explanations = found;
        report.tried = tried.iter().map(Vec::len).sum();
        report.given_up = tried.iter().flatten().filter(|t| t.left == f64::INFINITY).count();
    }
    Ok(report)
}

struct Blame<'a> {
    stage: &'a Stage<'a>,
    /// Of the circuits with a bad joint or a bridge, once they are needed.
    strays: &'a [Stage<'a>],
    script: &'a Script,
    rules: &'a Rules<'a>,
    device: &'a Course,
    pieces: &'a Pieces<'a>,
    until: f64,
    end: f64,
    /// What a piece within the tolerances leaves unexplained.
    before: f64,
}

/// What was tried for a number, how the piece differs besides, and what is left then.
#[derive(Clone)]
struct Try {
    value: f64,
    shares: Shares,
    left: f64,
}

/// The one that leaves least.
fn best(t: &[Try]) -> Try {
    let nothing = Try { value: 0.0, shares: Vec::new(), left: f64::INFINITY };
    t.iter().min_by(|a, b| a.left.total_cmp(&b.left)).unwrap_or(&nothing).clone()
}

impl Blame<'_> {
    fn before(pieces: &Pieces, rules: &Rules, device: &Course, simulated: &Course, until: f64) -> f64 {
        pieces.fit(&rules.left(device, simulated, until)).1 + rules.otherwise(device, simulated, until)
    }

    fn stage(&self, s: &Suspect) -> &Stage<'_> {
        s.stray.and_then(|i| self.strays.get(i)).unwrap_or(self.stage)
    }

    /// What a device with this one difference leaves unexplained.
    fn attempt(&self, s: &Suspect, value: f64) -> Try {
        match self.stage(s).play(self.script, &s.moves(value), self.until) {
            Ok(f) => {
                let simulated = f.course();
                let (shares, left) = self.pieces.fit(&self.rules.left(self.device, &simulated, self.until));
                Try { value, shares, left: left + self.rules.otherwise(self.device, &simulated, self.until) }
            }
            // Such a device would not have written the record.
            Err(_) => Try { value, shares: Vec::new(), left: f64::INFINITY },
        }
    }

    /// The suspects from `first` on, the best of them more closely.
    fn search(&self, suspects: &[Suspect], tried: &mut [Vec<Try>], first: usize, w: &mut Watch) -> Result<(), Diags> {
        let ends = |s: &Suspect| [s.tries.first().copied(), s.tries.last().copied()].into_iter().flatten().collect::<Vec<_>>();
        let of = |i: usize, values: Vec<f64>| values.into_iter().map(move |v| (i, v));
        self.run(suspects, tried, (first..suspects.len()).flat_map(|i| of(i, ends(&suspects[i]))).collect(), w)?;
        // What changes nothing at its very ends does not in between.
        let counts = |i: &usize| tried[*i].iter().any(|t| (t.left - self.before).abs() > NOTHING * self.before);
        let more: Vec<usize> = (first..suspects.len()).filter(counts).collect();
        let between = |s: &Suspect| s.tries.iter().copied().filter(|v| !ends(s).contains(v)).collect::<Vec<_>>();
        self.run(suspects, tried, more.into_iter().flat_map(|i| of(i, between(&suspects[i]))).collect(), w)?;
        let order: Vec<usize> = ranked(tried).into_iter().filter(|i| *i >= first).take(FINALISTS).collect();
        for _ in 0..ROUNDS {
            let more = |&i: &usize| {
                let values: Vec<f64> = tried[i].iter().map(|t| t.value).collect();
                suspects[i].between(best(&tried[i]).value, &values).into_iter().map(move |v| (i, v))
            };
            self.run(suspects, tried, order.iter().flat_map(more).collect(), w)?;
        }
        Ok(())
    }

    fn run(&self, suspects: &[Suspect], tried: &mut [Vec<Try>], jobs: Vec<(usize, f64)>, w: &mut Watch) -> Result<(), Diags> {
        let total = jobs.len();
        let found = w.each(
            &jobs,
            |(i, v)| self.attempt(&suspects[*i], *v),
            |done, _| done.is_multiple_of(50).then(|| News::Far(format!("{done}/{total} devices"))),
        )?;
        for ((i, _), t) in jobs.iter().zip(found) {
            tried[*i].push(t);
        }
        Ok(())
    }

    /// Those that explain it about equally well, the best first.
    fn best(&self, suspects: &[Suspect], tried: &[Vec<Try>]) -> Vec<Explanation> {
        let mut order = ranked(tried);
        order.truncate(FINALISTS);
        let least = order.first().map_or(f64::INFINITY, |i| best(&tried[*i]).left);
        // A difference that the record cannot tell from none is as good as none.
        let limit = (AS_GOOD * least + 0.01).min(LEAST * self.before);
        let mut out = Vec::new();
        for (s, t) in order.iter().map(|i| (&suspects[*i], best(&tried[*i]))).filter(|(_, t)| t.left <= limit) {
            let changes = [self.pieces.moves(&t.shares), s.moves(t.value)].concat();
            let whole = self
                .stage(s)
                .play(self.script, &changes, self.end)
                .is_ok_and(|f| self.rules.part(self.device, &f.course(), self.end).is_none());
            let (nominal, value, left) = (s.show(s.nominal), s.show(t.value), t.left / self.before);
            out.push(Explanation { name: s.name.clone(), part: s.part, nominal, value, left, whole });
        }
        // One that explains all of it is better than any that does not.
        if out.iter().any(|e| e.whole) {
            out.retain(|e| e.whole);
        }
        out
    }
}

/// The suspects by what the best of their values leaves.
fn ranked(tried: &[Vec<Try>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..tried.len()).collect();
    order.sort_by(|a, b| best(&tried[*a]).left.total_cmp(&best(&tried[*b]).left));
    order
}

/// What a scenario sets at its beginning. The knobs and supplies then have these values and not their own.
fn around(d: &Design, surface: &mut Surface, like: Option<&str>) -> Result<(Vec<Move>, f64), Diag> {
    let Some(name) = like else { return Ok((Vec::new(), AIR)) };
    let Some(scenario) = d.scenarios.iter().find(|s| s.name == name) else {
        let all: Vec<&str> = d.scenarios.iter().map(|s| s.name.as_str()).collect();
        let help = match closest(name, all.iter().copied()) {
            Some(c) => format!("did you mean `{c}`?"),
            None => format!("there are {}", all.join(", ")),
        };
        return Err(Diag::error("E040", format!("there is no scenario `{name}`")).help(help));
    };
    let mut out = vec![Move::Ambient { celsius: scenario.ambient_c, over: 0.0 }];
    for step in scenario.steps.iter().filter(|s| s.at == 0.0) {
        let Action::Set { part, stimulus, value, over } = &step.action else { continue };
        out.push(Move::Set { part: *part, stimulus: stimulus.clone(), value: *value, over: *over });
        surface.knobs.iter_mut().filter(|k| k.part == *part && k.stimulus == *stimulus).for_each(|k| k.default = *value);
        surface.feeds.iter_mut().filter(|f| f.part == *part && f.knob.as_ref() == Some(stimulus)).for_each(|f| f.volts = *value);
    }
    Ok((out, scenario.ambient_c))
}

/// The part and the stimulus of a name such as `sw.pressed`, or the air around the device.
fn knob(d: &Design, surface: &Surface, name: &str) -> Result<(Option<PartId>, String), Diag> {
    if name == "ambient" {
        return Ok((None, name.into()));
    }
    let found = surface.knobs.iter().find(|k| k.name == name);
    found.map(|k| (Some(k.part), k.stimulus.clone())).ok_or_else(|| {
        let names = surface.knobs.iter().map(|k| k.name.as_str()).chain(["ambient"]);
        let help = closest(name, names).map_or_else(
            || "name an input of the black box like the knob of the part that it comes from, `sw.pressed`, or `ambient`".to_string(),
            |c| format!("did you mean `{c}`? An input of the black box is called like the knob of the part that it comes from"),
        );
        Diag::error("H022", format!("`{}` has nothing called `{name}`, which the record has as an input", d.name)).about(name).help(help)
    })
}
