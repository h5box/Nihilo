//! Everything a jig could do to this board. What of it is worth its time comes
//! out later.

use super::bench::{Bench, Reading, Room, Stand};
use super::story::{self, Line, Stage};
use super::words::{self, Sign, Words};
use super::{station, text};
use nihilo_ir::*;
use nihilo_native::Firmware;

/// A step that may become part of the plan. Its limits are still open.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub step: TestStep,
    /// Working time of the operator.
    pub seconds: f64,
    /// Nothing behind it works without it.
    pub needed: bool,
    /// Another candidate without which it makes no sense.
    pub after: Option<usize>,
    /// What is done and asked, before it is one sentence.
    pub acts: Vec<Words>,
    pub signs: Vec<Words>,
    /// The line a good board sends, for a step that waits for text.
    pub line: Option<Line>,
}

impl Candidate {
    /// Somebody does something to the board: with the texts and looks that follow,
    /// this takes the simulator longest and tells least.
    pub fn is_act(&self) -> bool {
        !self.acts.is_empty()
    }

    fn new(name: String, action: TestAction, seconds: f64) -> Candidate {
        Candidate { step: TestStep { name, action }, seconds, needed: false, after: None, acts: Vec::new(), signs: Vec::new(), line: None }
    }
    fn needed(self) -> Candidate {
        Candidate { needed: true, ..self }
    }
}

/// What feeds the board: net and voltage.
pub type Feed = (NetId, f64);

/// What the jig is connected to.
pub struct Wires {
    /// Nets with a contact; ground first.
    pub nets: Vec<NetId>,
    pub feeds: Vec<Feed>,
    /// A supply may give this much, in amperes.
    pub limit: f64,
    pub serial: Option<SerialPort>,
    pub program: Option<NetId>,
}

const ANY: Range = Range::new(f64::NEG_INFINITY, f64::INFINITY);
/// Longer than a scenario allows, a text may take this many times: the jig meets
/// the firmware at another moment.
const LATE: f64 = 1.5;
/// Seconds in which an operator looks at lights that flash.
const GLANCE: f64 = 2.0;
/// A light that takes less is dark, a sounder silent, A.
const NOTICED: f64 = 20e-6;

/// Steps with open limits, in the order in which they happen. `good` is a board
/// with nominal values.
pub fn candidates(
    d: &Design,
    good: &Stand,
    wires: &Wires,
    f: Option<&Firmware>,
    relay: Option<(String, String)>,
    notes: &mut Vec<Diag>,
) -> Result<Vec<Candidate>, Diag> {
    let mut all = at_rest(d, wires);
    let mut b = Bench::new(good, &good.design, Room::USUAL)?;
    for (net, volts) in &wires.feeds {
        let power = TestAction::Power { net: *net, volts: *volts, limit_amps: wires.limit };
        let r = b.step(&power);
        if r != Reading::Done {
            let text = format!("a good board does not start in the jig: {} {}", d.nets[*net].name, r.show(&power));
            return Err(Diag::error("Q003", text));
        }
        all.push(Candidate::new(format!("{} on", d.nets[*net].name), power, station::time::POWER).needed());
    }
    if wires.feeds.is_empty() {
        return Ok(all);
    }
    let blank = if d.mcu().is_some() { ", chip still empty" } else { "" };
    all.extend(meters(d, wires, blank));
    let (Some(net), Some(f)) = (wires.program, f) else { return Ok(all) };
    let flash = TestAction::Flash { net, image: format!("firmware/{}.bin", d.name), sha256: f.sha256.clone() };
    let r = b.step(&flash);
    if r != Reading::Done {
        let text = format!("the jig cannot write the firmware of a good board: {}", r.show(&flash));
        return Err(Diag::error("Q004", text));
    }
    all.push(Candidate::new("firmware".into(), flash, station::time::FLASH).needed());
    let mut maker = Maker { d, b, all, never: story::forbidden(d), notes, listens: wires.serial.is_some() };
    maker.start()?;
    let running = maker.all.len();
    maker.look(running)?;
    maker.all.extend(meters(d, wires, ", running"));
    if let Some((line, answer)) = relay {
        maker.relay(line, answer)?;
    }
    maker.play()?;
    Ok(maker.all)
}

/// Resistance and capacitance of every contact against ground. Between two other
/// nets a meter in the hand and one that shares its ground with the jig read
/// different things. What the jig feeds is looked at first, whatever that finds.
fn at_rest(d: &Design, wires: &Wires) -> Vec<Candidate> {
    let name = |n: NetId| &d.nets[n].name;
    let mut all = Vec::new();
    for net in wires.nets.iter().filter(|n| **n != d.ground) {
        let action = TestAction::MeasureOhms { from: *net, to: d.ground, min: 0.0, max: OPEN_OHMS };
        let c = Candidate::new(format!("{} to {}", name(*net), name(d.ground)), action, station::time::READING);
        all.push(Candidate { needed: wires.feeds.iter().any(|f| f.0 == *net), ..c });
    }
    for net in wires.nets.iter().filter(|n| **n != d.ground) {
        let action = TestAction::MeasureFarads { net: *net, min: 0.0, max: 1.0 };
        all.push(Candidate::new(format!("capacitance of {}", name(*net)), action, station::time::READING));
    }
    all
}

/// Volts of every contact and the current of the supply.
fn meters(d: &Design, wires: &Wires, when: &str) -> Vec<Candidate> {
    let mut all = Vec::new();
    for net in wires.nets.iter().filter(|n| **n != d.ground && wires.feeds.iter().all(|f| f.0 != **n)) {
        let action = TestAction::MeasureVolts { net: *net, min: f64::MIN, max: f64::MAX };
        all.push(Candidate::new(format!("{}{when}", d.nets[*net].name), action, station::time::READING));
    }
    let amps = TestAction::MeasureSupplyAmps { min: 0.0, max: f64::MAX };
    all.push(Candidate::new(format!("supply current{when}"), amps, station::time::READING));
    all
}

/// Tells the scenarios to a good board and writes down what of them a jig can
/// follow.
struct Maker<'a, 'n> {
    d: &'a Design,
    b: Bench<'a>,
    all: Vec<Candidate>,
    never: Vec<String>,
    notes: &'n mut Vec<Diag>,
    listens: bool,
}

impl Maker<'_, '_> {
    fn stories(&self) -> Vec<Vec<Stage>> {
        self.d.scenarios.iter().filter(|s| s.nodes == 1).map(|s| story::stages(self.d, s)).collect()
    }

    /// What the device says by itself once it has its firmware.
    fn start(&mut self) -> Result<(), Diag> {
        let mut texts: Vec<(String, f64)> = Vec::new();
        for (t, by) in self.stories().iter().flat_map(|stages| &stages[0].texts) {
            let pattern = Line::of(t).pattern(|_| true);
            match texts.iter_mut().find(|(known, _)| *known == pattern) {
                Some(known) => known.1 = known.1.max(*by),
                None => texts.push((pattern, *by)),
            }
        }
        texts.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (pattern, by) in texts {
            self.expect(&pattern, by, None)?;
        }
        Ok(())
    }

    /// Waits for a text and keeps the whole line it came in. False if a good board
    /// does not send it.
    fn expect(&mut self, pattern: &str, by: f64, after: Option<usize>) -> Result<bool, Diag> {
        if !self.listens {
            return Ok(false);
        }
        let within = ((by * LATE * 2.0).ceil() / 2.0).max(0.5);
        let step =
            |text: &str| TestAction::Expect { text: text.into(), within_seconds: within, numbers: Vec::new(), never: self.never.clone() };
        let r = self.b.step(&step(pattern));
        let Reading::Text { line, .. } = &r else {
            self.notes.push(Diag::note("Q005", format!("a good board in the jig does not say `{pattern}`: {}", r.show(&step(pattern)))));
            return Ok(false);
        };
        let line = Line::of(line);
        let mut c = Candidate::new(format!("says `{}`", line.pattern(|_| true)), step(&line.pattern(|_| true)), within.min(by));
        c.needed = after.is_none();
        c.after = after;
        c.line = Some(line);
        self.all.push(c);
        Ok(true)
    }

    /// Lights, displays and sounders while nobody does anything.
    fn look(&mut self, _from: usize) -> Result<(), Diag> {
        let d = self.d;
        let shown: Vec<PartId> = d.real_parts().map(|(id, _)| id).filter(|id| visible(d, *id)).collect();
        let sees: Vec<Expectation> = shown.iter().map(|id| watch(d, *id, 0.0, GLANCE)).collect();
        if sees.is_empty() {
            return Ok(());
        }
        let (readings, peaks) = self.watch(&[], &sees)?;
        for ((id, e), r) in shown.iter().zip(sees).zip(readings) {
            let Some(sign) = sign(d, *id, r, peaks[*id]).filter(|s| !matches!(s, Sign::Dark | Sign::Silent)) else { continue };
            let words = words::sign(d, *id, sign);
            let action = operator(&[], &[], &[words.clone()], vec![e], station::time::LOOK);
            let mut c = Candidate::new(format!("look at {}", d.parts[*id].refdes), action, station::time::LOOK);
            c.signs = vec![words];
            self.all.push(c);
        }
        Ok(())
    }

    /// Lets a good board do what the operator will do, with nothing demanded. The
    /// readings of `sees`, and the largest current of each part.
    fn watch(&mut self, acts: &[(f64, Action)], sees: &[Expectation]) -> Result<(Vec<f64>, Vec<f64>), Diag> {
        let action = operator(acts, &[], &[], sees.to_vec(), 0.0);
        let Reading::Seen(seen) = self.b.step(&action) else { return Ok((vec![0.0; sees.len()], vec![0.0; self.d.parts.len()])) };
        let peaks = self.b.peaks()?;
        Ok((seen.iter().map(|(_, text)| value(text)).collect(), peaks))
    }

    /// Another device talks to this one.
    fn relay(&mut self, line: String, answer: String) -> Result<(), Diag> {
        let send = TestAction::Send { text: line };
        if self.b.step(&send) != Reading::Done {
            return Ok(());
        }
        let first = self.all.len();
        self.all.push(Candidate::new("speaks as the device before it would".into(), send, 0.0));
        let within = 1.0;
        let wait = TestAction::Expect { text: answer.clone(), within_seconds: within, numbers: Vec::new(), never: self.never.clone() };
        if let Reading::Text { .. } = self.b.step(&wait) {
            let mut c = Candidate::new(format!("answers `{answer}`"), wait, 0.2);
            c.after = Some(first);
            self.all.push(c);
        } else {
            self.all.pop();
            self.notes.push(Diag::note("Q005", format!("a good board in the jig does not answer `{answer}`")));
        }
        Ok(())
    }

    /// What people do to the device in the scenarios.
    fn play(&mut self) -> Result<(), Diag> {
        for stages in self.stories() {
            let mut after = None;
            for stage in stages.into_iter().skip(1) {
                match self.stage(stage, after)? {
                    Some(step) => after = Some(step),
                    None => break,
                }
            }
        }
        Ok(())
    }

    /// The number of its first step, if a good board plays along.
    fn stage(&mut self, stage: Stage, after: Option<usize>) -> Result<Option<usize>, Diag> {
        let d = self.d;
        let first = self.all.len();
        if let Some(text) = &stage.sends {
            let send = TestAction::Send { text: text.clone() };
            if self.b.step(&send) != Reading::Done {
                return Ok(None);
            }
            let mut c = Candidate::new(format!("told `{text}`"), send, 0.0);
            c.after = after;
            self.all.push(c);
        } else {
            let mut sees = stage.sees.clone();
            let (from, to) = sees.iter().find_map(when).unwrap_or((0.5, 1.5));
            let shown: Vec<PartId> = d.real_parts().map(|(id, _)| id).filter(|id| heard(d, *id)).collect();
            sees.extend(shown.iter().map(|id| watch(d, *id, from, to)));
            let (readings, peaks) = self.watch(&stage.acts, &sees)?;
            let mut signs = Vec::new();
            for (id, r) in shown.iter().zip(&readings[stage.sees.len()..]) {
                signs.extend(sign(d, *id, *r, peaks[*id]).map(|s| words::sign(d, *id, s)));
            }
            for e in &stage.sees {
                if let Expectation::Lit { part, .. } = e {
                    signs.push(words::sign(d, *part, Sign::Shows));
                }
            }
            let seconds = stage.seconds + station::time::LOOK;
            let action = operator(&stage.acts, &stage.words, &signs, sees, seconds);
            let mut c = Candidate::new(stage.words.iter().map(|w| w.en.as_str()).collect::<Vec<_>>().join(" "), action, seconds);
            (c.after, c.acts, c.signs) = (after, stage.words, signs);
            self.all.push(c);
        }
        for (t, by) in &stage.texts {
            self.expect(&Line::of(t).pattern(|_| true), *by, Some(first))?;
        }
        Ok(Some(first))
    }
}

pub fn operator(acts: &[(f64, Action)], done: &[Words], signs: &[Words], sees: Vec<Expectation>, seconds: f64) -> TestAction {
    let prompt = words::prompt(done, signs);
    TestAction::Operator { prompt: prompt.en, prompt_zh: prompt.zh, acts: acts.to_vec(), sees, seconds }
}

fn visible(d: &Design, id: PartId) -> bool {
    matches!(d.def(id).class, PartClass::Led | PartClass::Display | PartClass::Sounder)
}
fn heard(d: &Design, id: PartId) -> bool {
    d.def(id).class == PartClass::Sounder
}

/// The simulator's measure for what a person notices about a part.
fn watch(d: &Design, part: PartId, from: f64, to: f64) -> Expectation {
    match d.def(part).class {
        PartClass::Display => Expectation::Lit { part, range: ANY, by: Some(to) },
        _ => Expectation::Amps { part, range: ANY, from, to },
    }
}

fn when(e: &Expectation) -> Option<(f64, f64)> {
    match e {
        Expectation::Frequency { from, to, .. } => Some((*from, *to)),
        _ => None,
    }
}

fn sign(d: &Design, part: PartId, reading: f64, peak: f64) -> Option<Sign> {
    let on = reading.abs() > NOTICED;
    match d.def(part).class {
        PartClass::Display => (reading > 0.0).then_some(Sign::Shows),
        PartClass::Sounder => Some(if on { Sign::Sounds } else { Sign::Silent }),
        _ if peak < NOTICED => Some(Sign::Dark),
        _ if reading.abs() > 0.5 * peak => Some(Sign::Lit),
        _ => Some(Sign::Flashes),
    }
}

/// The number at the start of what the simulator says it measured.
pub fn value(measured: &str) -> f64 {
    let first = measured.split_whitespace().next().unwrap_or("").split("..").next().unwrap_or("");
    let plain = || text::number_length(first).and_then(|n| first[..n].parse().ok());
    Quantity::parse(first).ok().map(|q| q.value).or_else(plain).unwrap_or(0.0)
}
