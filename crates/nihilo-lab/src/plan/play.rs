//! Plays the scenarios of the source on a good board in the jig, and makes steps
//! of what a person and a terminal can follow.

use super::bench::{Bench, Reading};
use super::draft::{Candidate, value};
use super::station::{self, FAINT, NOTICED};
use super::story::{self, Line, Stage};
use super::words::{self, Sign, Words};
use nihilo_ir::*;
use std::collections::BTreeMap;

const ANY: Range = Range::new(f64::NEG_INFINITY, f64::INFINITY);
/// Longer than a scenario allows, a text may take this many times: the jig meets
/// the firmware at another moment.
const LATE: f64 = 1.5;
/// Seconds in which an operator looks at lights that flash.
const GLANCE: f64 = 2.0;
/// Seconds within which another device has its answer.
const ANSWER: f64 = 1.0;
/// When an operator looks who has let go of a button, s.
const AFTER: (f64, f64) = (0.4, 1.4);
/// Shorter than this nobody keeps a button down, s.
const TOUCH: f64 = 0.05;

pub struct Player<'a, 'n> {
    d: &'a Design,
    pub b: Bench<'a>,
    pub all: Vec<Candidate>,
    listens: bool,
    never: Vec<String>,
    notes: &'n mut Vec<Diag>,
    /// What there is to see and hear while nobody does anything.
    idle: BTreeMap<PartId, Sign>,
}

/// A look at a part, with the times between which it is watched.
struct Look {
    part: PartId,
    /// While the finger is still on the button.
    during: bool,
    window: (f64, f64),
}

impl<'a, 'n> Player<'a, 'n> {
    pub fn new(d: &'a Design, b: Bench<'a>, all: Vec<Candidate>, listens: bool, notes: &'n mut Vec<Diag>) -> Player<'a, 'n> {
        Player { d, b, all, listens, never: story::forbidden(d), notes, idle: BTreeMap::new() }
    }

    fn stories(&self) -> Vec<Vec<Stage>> {
        self.d.scenarios.iter().filter(|s| s.nodes == 1).map(|s| story::stages(self.d, s)).collect()
    }

    /// Parts of these classes, in their order.
    fn parts(&self, classes: &[PartClass]) -> Vec<PartId> {
        self.d.real_parts().map(|(id, _)| id).filter(|id| classes.contains(&self.d.def(*id).class)).collect()
    }

    /// What the device says by itself once it has its firmware.
    pub fn start(&mut self) -> Result<(), Diag> {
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
            self.expect(&pattern, by, None);
        }
        Ok(())
    }

    /// Waits for a text and keeps the whole line it came in.
    fn expect(&mut self, pattern: &str, by: f64, after: Option<usize>) {
        if !self.listens {
            return;
        }
        let within = ((by * LATE * 2.0).ceil() / 2.0).max(0.5);
        let r = self.b.step(&self.wait(pattern, within));
        let Reading::Text { line, .. } = &r else {
            let why = r.show(&self.wait(pattern, within));
            self.notes.push(Diag::note("Q005", format!("a good board in the jig does not say `{pattern}`: {why}")));
            return;
        };
        let line = Line::of(line);
        let whole = line.pattern(|_| true);
        let mut c = Candidate::new(format!("says `{whole}`"), self.wait(&whole, within), within.min(by));
        (c.needed, c.after, c.line) = (after.is_none(), after, Some(line));
        self.all.push(c);
    }

    fn wait(&self, text: &str, within_seconds: f64) -> TestAction {
        TestAction::Expect { text: text.into(), within_seconds, numbers: Vec::new(), never: self.never.clone() }
    }

    /// Lights, displays and sounders while nobody does anything.
    pub fn look(&mut self) -> Result<(), Diag> {
        let d = self.d;
        let shown = self.parts(&[PartClass::Led, PartClass::Display, PartClass::Sounder]);
        let sees: Vec<Expectation> = shown.iter().map(|id| watch(d, *id, (0.0, GLANCE))).collect();
        if sees.is_empty() {
            return Ok(());
        }
        let (readings, peaks) = self.watch(&[], &sees)?;
        for ((id, e), r) in shown.iter().zip(sees).zip(readings) {
            let Some(sign) = sign(d, *id, r, peaks[*id]) else { continue };
            self.idle.insert(*id, sign);
            if matches!(sign, Sign::Dark | Sign::Silent) {
                continue;
            }
            let words = words::sign(d, *id, sign);
            let action = operator(&[], &[], std::slice::from_ref(&words), vec![e], station::time::LOOK);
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
    pub fn relay(&mut self, line: String, answer: String) {
        let send = TestAction::Send { text: line };
        let wait = self.wait(&answer, ANSWER);
        if self.b.step(&send) != Reading::Done {
            return;
        }
        let r = self.b.step(&wait);
        if !matches!(r, Reading::Text { .. }) {
            let why = r.show(&wait);
            self.notes.push(Diag::note("Q005", format!("a good board in the jig does not answer `{answer}`: {why}")));
            return;
        }
        let first = self.all.len();
        self.all.push(Candidate::new("speaks like the device before it".into(), send, 0.0));
        let mut c = Candidate::new(format!("answers `{answer}`"), wait, 0.2);
        c.after = Some(first);
        self.all.push(c);
    }

    /// What people do to the device in the scenarios.
    pub fn play(&mut self) -> Result<(), Diag> {
        for stages in self.stories() {
            let mut after = None;
            for stage in stages.into_iter().skip(1) {
                let first = self.all.len();
                let took_part = match &stage.sends {
                    Some(text) => self.tell(text, after),
                    None => self.act(&stage, after)?,
                };
                if !took_part {
                    break;
                }
                after = Some(first);
                for (t, by) in &stage.texts {
                    self.expect(&Line::of(t).pattern(|_| true), *by, after);
                }
            }
        }
        Ok(())
    }

    /// Types a line into the terminal. False if there is none.
    fn tell(&mut self, text: &str, after: Option<usize>) -> bool {
        let send = TestAction::Send { text: text.into() };
        let done = self.b.step(&send) == Reading::Done;
        if done {
            let mut c = Candidate::new(format!("told `{text}`"), send, 0.0);
            c.after = after;
            self.all.push(c);
        }
        done
    }

    /// Does what people do in this stage, and keeps what changes by it as questions.
    fn act(&mut self, stage: &Stage, after: Option<usize>) -> Result<bool, Diag> {
        let d = self.d;
        let looks = self.looks(stage);
        let own = stage.sees.len();
        let sees: Vec<Expectation> = stage.sees.iter().cloned().chain(looks.iter().map(|l| watch(d, l.part, l.window))).collect();
        let (readings, peaks) = self.watch(&stage.acts, &sees)?;
        let signs: Vec<Option<Sign>> = looks.iter().zip(&readings[own..]).map(|(l, r)| sign(d, l.part, *r, peaks[l.part])).collect();
        let changed = |i: usize| signs[i].is_some_and(|s| self.idle.get(&looks[i].part) != Some(&s));
        // A light that goes out with the finger has to be watched before that.
        let later = |i: usize| (0..looks.len()).find(|j| looks[*j].part == looks[i].part && !looks[*j].during);
        let held = (0..looks.len()).any(|i| looks[i].during && changed(i) && later(i).is_none_or(|j| signs[j] != signs[i]));

        let mut asked = stage.sees.clone();
        let mut questions: Vec<Words> = Vec::new();
        for (i, look) in looks.iter().enumerate() {
            let sounds = d.def(look.part).class == PartClass::Sounder;
            if let Some(sign) = signs[i].filter(|_| look.during == held && (sounds || changed(i))) {
                questions.push(words::sign(d, look.part, sign));
                asked.push(sees[own + i].clone());
            }
        }
        for e in &stage.sees {
            if let Expectation::Lit { part, .. } = e {
                let shows = words::sign(d, *part, Sign::Shows);
                if !questions.contains(&shows) {
                    questions.push(shows);
                }
            }
        }
        let acts = if held { stage.acts.iter().map(|(_, a)| words::held(d, a)).collect() } else { stage.words.clone() };
        let seconds = stage.seconds + if questions.is_empty() { 0.0 } else { station::time::LOOK };
        let name = acts.iter().map(|w| w.en.as_str()).collect::<Vec<_>>().join(" ");
        let mut c = Candidate::new(name, operator(&stage.acts, &acts, &questions, asked, seconds), seconds);
        (c.after, c.acts, c.signs) = (after, acts, questions);
        self.all.push(c);
        Ok(true)
    }

    /// Lights and sounders to watch, at the times the source has for them.
    fn looks(&self, stage: &Stage) -> Vec<Look> {
        let hold = stage.acts.iter().filter_map(|(at, a)| if let Action::Pulse { hold, .. } = a { Some(at + hold) } else { None });
        let hold = hold.fold(0.0, f64::max);
        let tone = stage.sees.iter().find_map(|e| match e {
            Expectation::Frequency { from, to, .. } => Some((*from, *to)),
            _ => None,
        });
        let later = tone.unwrap_or((hold + AFTER.0, hold + AFTER.1));
        let mut looks = Vec::new();
        for part in self.parts(&[PartClass::Led, PartClass::Sounder]) {
            let told = stage.lights.iter().find(|l| l.0 == part).map(|l| l.1);
            if told.is_none() && hold > TOUCH {
                looks.push(Look { part, during: true, window: (hold / 4.0, hold) });
            }
            let during = told.is_some_and(|(_, to)| to <= hold);
            looks.push(Look { part, during, window: told.unwrap_or(later) });
        }
        looks
    }
}

fn operator(acts: &[(f64, Action)], done: &[Words], signs: &[Words], sees: Vec<Expectation>, seconds: f64) -> TestAction {
    let prompt = words::prompt(done, signs);
    TestAction::Operator { prompt: prompt.en, prompt_zh: prompt.zh, acts: acts.to_vec(), sees, fitted: Vec::new(), seconds }
}

/// The simulator's measure for what a person notices about a part.
fn watch(d: &Design, part: PartId, (from, to): (f64, f64)) -> Expectation {
    match d.def(part).class {
        PartClass::Display => Expectation::Lit { part, range: ANY, by: Some(to) },
        _ => Expectation::Amps { part, range: ANY, from, to },
    }
}

/// `average` and `peak` are in amperes, or for a display in pixels.
fn sign(d: &Design, part: PartId, average: f64, peak: f64) -> Option<Sign> {
    let average = average.abs();
    match d.def(part).class {
        PartClass::Display => (average > 0.0).then_some(Sign::Shows),
        PartClass::Sounder => Some(if average > NOTICED { Sign::Sounds } else { Sign::Silent }),
        _ if average < FAINT || peak < NOTICED => Some(Sign::Dark),
        _ if average > 0.5 * peak => Some(Sign::Lit),
        _ => Some(Sign::Flashes),
    }
}
