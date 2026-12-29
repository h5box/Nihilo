//! Plays the scenarios of the source on a good board in the jig, and makes steps
//! of what a person and a terminal can follow.

use super::bench::{Bench, Reading};
use super::draft::{Candidate, value};
use super::station::{self, GAZE, NOTICED};
use super::story::{self, Line, Stage};
use super::words::{self, Sign, Words};
use super::{text, wires};
use nihilo_ir::*;
use std::collections::BTreeMap;

const ANY: Range = Range::new(f64::NEG_INFINITY, f64::INFINITY);
/// Longer than a scenario allows, a text may take this many times: the jig meets
/// the firmware at another moment.
const LATE: f64 = 1.5;
/// What is shorter than this looks steady, s.
const MOMENT: f64 = 0.05;
/// A light flashes if it is darker by this much for a moment.
const FLASH: f64 = 3.0;
/// Seconds within which another device has its answer.
const ANSWER: f64 = 1.0;
/// Seconds after an act when an operator looks, and for which he listens.
const AFTER: f64 = 0.4;
const LISTEN: f64 = 1.0;
/// Who reads a question first looks this much later, s.
const READ: f64 = 3.0;
/// Shorter than this nobody keeps a button down, s.
const TOUCH: f64 = 0.05;
/// Who is to look while his finger is on the button leaves it there for this long, s.
const HELD: f64 = 1.5;
/// Nobody hears anything lower, Hz.
const AUDIBLE: f64 = 20.0;

pub struct Player<'a, 'n> {
    d: &'a Design,
    pub b: Bench<'a>,
    pub all: Vec<Candidate>,
    listens: bool,
    /// What is on the line are numbers, bytes or frames, and no text.
    hex: bool,
    /// The board has said nothing before somebody did something.
    silent: bool,
    never: Vec<String>,
    notes: &'n mut Vec<Diag>,
    /// What there is to see and hear at the moment.
    now: BTreeMap<PartId, Sign>,
}

/// A look at a part, with the times between which it is watched.
#[derive(Clone, Copy)]
struct Look {
    part: PartId,
    window: (f64, f64),
}

/// Something to look at or listen to, and the simulator's measure for it.
type Asked = (PartId, Sign, Expectation);

/// What a person does, and what he is asked then.
struct Question {
    acts: Vec<(f64, Action)>,
    words: Vec<Words>,
    asked: Vec<Asked>,
}

impl<'a, 'n> Player<'a, 'n> {
    pub fn new(d: &'a Design, b: Bench<'a>, all: Vec<Candidate>, listens: bool, notes: &'n mut Vec<Diag>) -> Player<'a, 'n> {
        let terminal = wires::terminal(d);
        let hex = terminal.is_some_and(|t| wires::is_hex(d, t) || wires::is_can(d, t));
        Player { d, b, all, listens, hex, silent: false, never: story::forbidden(d, terminal), notes, now: BTreeMap::new() }
    }

    fn stories(&self) -> Vec<Vec<Stage>> {
        let terminal = wires::terminal(self.d);
        self.d.scenarios.iter().filter(|s| s.nodes == 1).map(|s| story::stages(self.d, terminal, s)).collect()
    }

    /// Parts of these classes, in their order.
    fn parts(&self, classes: &[PartClass]) -> Vec<PartId> {
        self.d.real_parts().map(|(id, _)| id).filter(|id| classes.contains(&self.d.def(*id).class)).collect()
    }

    /// What the device says by itself once it has its firmware.
    pub fn start(&mut self) -> Result<(), Diag> {
        let mut texts: Vec<(String, f64)> = Vec::new();
        for (t, by) in self.stories().iter().flat_map(|stages| &stages[0].texts) {
            for pattern in self.new_lines(t, "") {
                match texts.iter_mut().find(|(known, _)| *known == pattern) {
                    Some(known) => known.1 = known.1.max(*by),
                    None => texts.push((pattern, *by)),
                }
            }
        }
        texts.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (pattern, by) in texts {
            self.expect(&pattern, by, None);
        }
        Ok(())
    }

    /// What is still to come of a text. Bytes written as numbers are no lines, and stay as they are.
    fn new_lines(&self, text: &str, heard: &str) -> Vec<String> {
        if self.hex {
            return Some(text.trim().to_string()).filter(|t| !t.is_empty()).into_iter().collect();
        }
        story::new_lines(text, heard)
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
        if self.hex {
            // What else the bytes around these mean nobody has said, and they may differ from board to board.
            let mut c = Candidate::new(format!("answers `{pattern}`"), self.wait(pattern, within), within.min(by));
            (c.needed, c.after) = (after.is_none(), after);
            self.all.push(c);
            return;
        }
        let line = Line::of(line);
        let whole = line.pattern(|_| true);
        let mut c = Candidate::new(format!("says `{}`", readable(&whole)), self.wait(&whole, within), within.min(by));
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
        let looks: Vec<Look> = shown.into_iter().map(|part| Look { part, window: (0.0, GAZE) }).collect();
        if looks.is_empty() {
            return Ok(());
        }
        let signs = self.signs(&[], &looks)?;
        // Nobody is asked about a light that has no sign: it may flash by at any time.
        for (look, sign) in looks.into_iter().zip(signs).filter_map(|(l, s)| Some((l, s?))) {
            self.now.insert(look.part, sign);
            if matches!(sign, Sign::Dark | Sign::Silent) {
                continue;
            }
            let signs = vec![(look.part, sign)];
            let action = operator(d, &[], &[], &signs, vec![watch(d, look.part, look.window)], station::time::LOOK);
            let mut c = Candidate::new(format!("look at {}", d.parts[look.part].refdes), action, station::time::LOOK);
            c.signs = signs;
            // Nothing measures a picture, and no part on the bill stands for a broken glass.
            c.needed = d.def(look.part).class == PartClass::Display;
            self.all.push(c);
        }
        Ok(())
    }

    /// Another device talks to this one.
    pub fn relay(&mut self, line: String, answer: String) {
        let send = TestAction::Send { text: line, after_seconds: 0.0, then: Vec::new() };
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
        let mut c = Candidate::new(format!("answers `{}`", readable(&answer)), wait, 0.2);
        c.after = Some(first);
        self.all.push(c);
    }

    /// What people do to the device in the scenarios.
    pub fn play(&mut self) -> Result<(), Diag> {
        self.tell_what_stays_out();
        let start = self.b.told()?.0;
        self.silent = start.is_empty();
        for stages in story::each_once(self.stories()) {
            let begin = self.b.told()?.0.len();
            let own = self.all.len();
            let mut after = None;
            for stage in stages.into_iter().skip(1) {
                let first = self.all.len();
                let took_part = match &stage.sends {
                    Some(text) => self.tell(&stage, text, after)?,
                    None => self.act(&stage, after)?,
                };
                if !took_part {
                    break;
                }
                after = Some(first);
                for (t, by) in &stage.texts {
                    let (all, read) = self.b.told()?;
                    let heard = format!("{start}{}", all.get(begin..read).unwrap_or(""));
                    for line in self.new_lines(t, &heard) {
                        self.expect(&line, *by, after);
                    }
                }
            }
            self.trim(own);
        }
        Ok(())
    }

    /// Takes the end off a story, whose steps begin at `own`, that shows on the jig nothing which a story before it has
    /// not shown: every faulty board would go through it. The same once more within one story may be something new.
    fn trim(&mut self, own: usize) {
        let mut kept = 0;
        for i in own..self.all.len() {
            let same = |c: &&Candidate| c.step.action == self.all[i].step.action;
            let before = self.all[own..i].iter().filter(same).count();
            let new = self.all[..own].iter().filter(same).count() <= before;
            // Nothing comes of a text to which nobody hears or sees an answer.
            if new && !matches!(self.all[i].step.action, TestAction::Send { .. }) {
                kept = i + 1 - own;
            }
        }
        self.all.truncate(own + kept);
    }

    fn tell_what_stays_out(&mut self) {
        let d = self.d;
        let terminal = wires::terminal(d);
        for sc in d.scenarios.iter().filter(|s| s.nodes == 1) {
            let Some((step, more)) = story::blocked(d, terminal, sc) else { continue };
            let (at, does) = (format_si(step.at, Unit::Second), story::written(d, &step.action));
            let text = format!("the test follows scenario `{}` no further than {at}: nobody at the jig can do `{does}`", sc.name);
            let help = if more {
                "put the commands and touches that come after it into a scenario of its own, without this"
            } else {
                "what only comes of this is not tested on finished boards: try it by hand on some of them"
            };
            self.notes.push(Diag::note("Q011", text).help(help));
        }
    }

    /// Types a line into the terminal, and asks what comes of it if that lasts: who reads
    /// the question first would miss a short tone. False if there is no terminal.
    fn tell(&mut self, stage: &Stage, text: &str, after: Option<usize>) -> Result<bool, Diag> {
        let after_seconds = if after.is_none() && self.silent { stage.at } else { 0.0 };
        let send = TestAction::Send { text: text.into(), after_seconds, then: stage.then.clone() };
        if self.b.step(&send) != Reading::Done {
            return Ok(false);
        }
        let first = self.all.len();
        let mut c = Candidate::new(format!("told `{text}`"), send, after_seconds);
        c.after = after;
        self.all.push(c);
        let pictures = pictures(stage);
        let mut looks = self.afterwards(stage);
        looks.extend(pictures.iter().map(|p| Look { part: p.0, window: (0.0, GAZE) }));
        let later = looks.iter().map(|l| Look { window: (READ, READ + GAZE), ..*l });
        let both: Vec<Look> = looks.iter().copied().chain(later).collect();
        let mut soon = self.signs(&[], &both)?;
        let later = soon.split_off(looks.len());
        let lasts: Vec<Option<Sign>> = soon.iter().zip(&later).map(|(a, b)| a.filter(|_| a == b)).collect();
        let mut asked = self.changes(&looks, &lasts, tone(stage).is_some());
        asked.extend(pictures.into_iter().filter(|p| looks.iter().zip(&lasts).any(|(l, s)| l.part == p.0 && s.is_some())));
        self.remember(&looks, &later);
        if !asked.is_empty() {
            let parts: Vec<&str> = asked.iter().map(|a| self.d.parts[a.0].refdes.as_str()).collect();
            let name = format!("{} after `{text}`", parts.join(" and "));
            self.ask(name, Question { acts: Vec::new(), words: Vec::new(), asked }, 0.0, Some(first));
        }
        Ok(true)
    }

    /// What there is to see and hear from now on.
    fn remember(&mut self, looks: &[Look], signs: &[Option<Sign>]) {
        for (look, sign) in looks.iter().zip(signs) {
            match sign {
                Some(sign) => self.now.insert(look.part, *sign),
                None => self.now.remove(&look.part),
            };
        }
    }

    /// Does what people do in this stage, and keeps what changes by it as questions.
    fn act(&mut self, stage: &Stage, after: Option<usize>) -> Result<bool, Diag> {
        let (during, later) = (self.during(stage), self.afterwards(stage));
        let looks: Vec<Look> = during.iter().chain(&later).copied().collect();
        let signs = self.signs(&stage.acts, &looks)?;
        let (held, signs) = signs.split_at(during.len());
        let mut asked = self.changes(&later, signs, tone(stage).is_some());
        asked.extend(pictures(stage));
        // What goes away with the finger has to be watched while it is there.
        let question = if asked.is_empty() && !self.changes(&during, held, false).is_empty() {
            self.keep_down(stage)?
        } else {
            self.remember(&later, signs);
            Question { acts: stage.acts.clone(), words: stage.words.clone(), asked }
        };
        // Until somebody does something else it stays like this, for as long as he likes.
        self.b.idle(GAZE);
        let name = question.words.iter().map(|w| w.en.as_str()).collect::<Vec<_>>().join(" ");
        self.ask(name, question, stage.seconds, after);
        Ok(true)
    }

    /// The same stage for somebody who does not let go of the button.
    fn keep_down(&mut self, stage: &Stage) -> Result<Question, Diag> {
        let longer = |(at, action): &(f64, Action)| {
            let mut action = action.clone();
            if let Action::Pulse { hold, .. } = &mut action {
                *hold = hold.max(HELD);
            }
            (*at, action)
        };
        let acts: Vec<(f64, Action)> = stage.acts.iter().map(longer).collect();
        let looks: Vec<Look> = self.watched().into_iter().map(|part| Look { part, window: (AFTER, HELD) }).collect();
        let signs = self.signs(&acts, &looks)?;
        let words = acts.iter().map(|(_, a)| words::held(self.d, a)).collect();
        Ok(Question { asked: self.changes(&looks, &signs, false), acts, words })
    }

    fn ask(&mut self, name: String, q: Question, seconds: f64, after: Option<usize>) {
        let signs: Vec<(PartId, Sign)> = q.asked.iter().map(|a| (a.0, a.1)).collect();
        let sees = q.asked.into_iter().map(|a| a.2).collect();
        let seconds = seconds + if signs.is_empty() { 0.0 } else { station::time::LOOK };
        let mut c = Candidate::new(name, operator(self.d, &q.acts, &q.words, &signs, sees, seconds), seconds);
        (c.after, c.acts, c.signs) = (after, q.words, signs);
        self.all.push(c);
    }

    /// Lights and sounders.
    fn watched(&self) -> Vec<PartId> {
        self.parts(&[PartClass::Led, PartClass::Sounder])
    }

    fn sounds(&self, part: PartId) -> bool {
        self.d.def(part).class == PartClass::Sounder
    }

    /// Looks while the finger is on the button.
    fn during(&self, stage: &Stage) -> Vec<Look> {
        let pulses = stage.acts.iter().filter_map(|(at, a)| if let Action::Pulse { hold, .. } = a { Some((*at, *hold)) } else { None });
        let Some((at, hold)) = pulses.filter(|p| p.1 > TOUCH).max_by(|a, b| a.1.total_cmp(&b.1)) else { return Vec::new() };
        self.watched().into_iter().map(|part| Look { part, window: (at + hold / 4.0, at + hold) }).collect()
    }

    /// Looks once all is done, at the time when the source sees something.
    fn afterwards(&self, stage: &Stage) -> Vec<Look> {
        let (done, tone) = (end_of(&stage.acts), tone(stage));
        let start = tone.map_or(done + AFTER, |t| t.0);
        let look = |part: PartId| {
            let told = stage.lights.iter().find(|l| l.0 == part && l.1.1 > done).map(|l| l.1);
            // A moment tells whether it sounds, but not whether a light flashes.
            let window = if self.sounds(part) {
                told.or(tone).unwrap_or((start, start + LISTEN))
            } else {
                let from = told.map_or(start, |t| t.0);
                (from, from + GAZE)
            };
            Look { part, window }
        };
        self.watched().into_iter().map(look).collect()
    }

    /// What a good board shows at these looks while somebody does `acts`.
    fn signs(&mut self, acts: &[(f64, Action)], looks: &[Look]) -> Result<Vec<Option<Sign>>, Diag> {
        let d = self.d;
        let moments: Vec<Vec<Expectation>> =
            looks.iter().map(|l| moments(d, l).into_iter().map(|window| watch(d, l.part, window)).collect()).collect();
        let action = operator(d, acts, &[], &[], moments.concat(), 0.0);
        let Reading::Seen(seen) = self.b.step(&action) else { return Ok(vec![None; looks.len()]) };
        let mut readings = seen.iter().map(|(_, text)| value(text).abs());
        Ok(looks.iter().zip(&moments).map(|(l, m)| sign(d, l.part, &readings.by_ref().take(m.len()).collect::<Vec<_>>())).collect())
    }

    /// Those that are not as they were before; sounders also if the source has a check
    /// for them, `heard`. A person hears that there is a tone, but not which one.
    fn changes(&self, looks: &[Look], signs: &[Option<Sign>], heard: bool) -> Vec<Asked> {
        let seen = looks.iter().zip(signs).filter_map(|(l, s)| s.map(|s| (l, s)));
        let other = |part: PartId, sign: &Sign| self.now.get(&part).is_some_and(|before| before != sign);
        let new = seen.filter(|(l, s)| other(l.part, s) || (heard && self.sounds(l.part)));
        new.map(|(l, s)| (l.part, s, self.check(l, s))).collect()
    }

    /// What tells whether a person finds this sign. Direct current through a sounder
    /// makes no sound: it is silent once nothing drives it any more.
    fn check(&self, look: &Look, sign: Sign) -> Expectation {
        let (from, to) = look.window;
        match tone_net(self.d, look.part).filter(|_| sign == Sign::Silent) {
            Some(net) => Expectation::Frequency { net, range: Range::new(f64::NEG_INFINITY, AUDIBLE), from, to },
            None => watch(self.d, look.part, look.window),
        }
    }
}

/// The net on which the chip makes the tone of a sounder: the closest one with a pin of
/// the chip, through resistors and transistors.
fn tone_net(d: &Design, sounder: PartId) -> Option<NetId> {
    let (mut parts, mut nets) = (vec![sounder], Vec::new());
    let mut next = 0;
    while next < parts.len() {
        for net in d.parts[parts[next]].pins.iter().flatten().copied() {
            if d.nets[net].kind != NetKind::Signal || nets.contains(&net) {
                continue;
            }
            let near = || d.nets[net].pins.iter().map(|r| r.part);
            if near().any(|part| d.is_mcu(part)) {
                return Some(net);
            }
            nets.push(net);
            let new: Vec<PartId> = near().filter(|part| !parts.contains(part)).collect();
            parts.extend(new);
        }
        next += 1;
    }
    None
}

/// `T=..` for `T={}`: people see this name of a step in the list of results.
fn readable(pattern: &str) -> String {
    pattern.replace(text::NUMBER, "..")
}

/// What the source wants to see on displays.
fn pictures(stage: &Stage) -> Vec<Asked> {
    let shown = |e: &Expectation| if let Expectation::Lit { part, .. } = e { Some((*part, Sign::Shows, e.clone())) } else { None };
    stage.sees.iter().filter_map(shown).collect()
}

/// When the source listens for a tone, or for silence, after what is done.
fn tone(stage: &Stage) -> Option<(f64, f64)> {
    let done = end_of(&stage.acts);
    stage.sees.iter().find_map(|e| match e {
        Expectation::Frequency { from, to, .. } if *to > done => Some((*from, *to)),
        _ => None,
    })
}

/// When the last of these acts is over.
fn end_of(acts: &[(f64, Action)]) -> f64 {
    let end = |(at, action): &(f64, Action)| match action {
        Action::Set { over, .. } | Action::Ambient { over, .. } => at + over,
        Action::Pulse { hold, .. } => at + hold,
        Action::Send { .. } | Action::Hang { .. } => *at,
    };
    acts.iter().map(end).fold(0.0, f64::max)
}

fn operator(
    d: &Design,
    acts: &[(f64, Action)],
    done: &[Words],
    signs: &[(PartId, Sign)],
    sees: Vec<Expectation>,
    seconds: f64,
) -> TestAction {
    let prompt = words::prompt(d, done, signs);
    TestAction::Operator { prompt: prompt.en, prompt_zh: prompt.zh, acts: acts.to_vec(), sees, fitted: Vec::new(), seconds }
}

/// The simulator's measure for what a person notices about a part.
fn watch(d: &Design, part: PartId, (from, to): (f64, f64)) -> Expectation {
    match d.def(part).class {
        // It counts what is there in the end; before, it may be drawing.
        PartClass::Display => Expectation::Lit { part, range: ANY, from: 0.0, by: None },
        _ => Expectation::Amps { part, range: ANY, from, to },
    }
}

/// Times to look at to find out what a good board shows. For a light that means
/// moments between which an eye sees a difference; those of a long look begin once it
/// has settled and go on until the second flash of one that is seen at every glance.
fn moments(d: &Design, look: &Look) -> Vec<(f64, f64)> {
    let (mut from, mut to) = look.window;
    if d.def(look.part).class != PartClass::Led {
        return vec![look.window];
    }
    if to - from >= GAZE {
        (from, to) = (from + GAZE, from + 3.0 * GAZE);
    }
    let count = (((to - from) / MOMENT + 1e-9) as usize).max(1);
    let at = |i: usize| from + (to - from) * i as f64 / count as f64;
    (0..count).map(|i| (at(i), at(i + 1))).collect()
}

/// What a person sees or hears: amperes at each moment, or for a display pixels. None
/// if it depends on when he looks.
fn sign(d: &Design, part: PartId, moments: &[f64]) -> Option<Sign> {
    let most = moments.iter().copied().fold(0.0, f64::max);
    match d.def(part).class {
        PartClass::Display => return (most > 0.0).then_some(Sign::Shows),
        PartClass::Sounder => return Some(if most > NOTICED { Sign::Sounds } else { Sign::Silent }),
        _ if most < NOTICED => return Some(Sign::Dark),
        _ => {}
    }
    let longest_break = moments.split(|amps| amps * FLASH > most).map(<[f64]>::len).max().unwrap_or(0);
    match longest_break as f64 * MOMENT {
        0.0 => Some(Sign::Lit),
        dark if dark < GAZE => Some(Sign::Flashes),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::bench::{Room, Stand};
    use super::super::draft::{Wires, candidates};
    use super::*;
    use nihilo_lang::{Project, compile};

    /// What a person sees of a light that takes `amps` at a time, over a long look.
    fn seen(amps: impl Fn(f64) -> f64) -> Option<Sign> {
        let mut p = Project::detached();
        let light = "use led/indicator\ndevice L {\n net V 5V\n net GND ground\n V -- d: Led(red) -- GND\n board { size 9mm x 9mm }\n}\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), light.into());
        let compiled = compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let part = d.part_by_path("d").unwrap();
        let moments = moments(&d, &Look { part, window: (0.4, 2.4) });
        assert!(moments[0].0 >= 2.0 && moments.last().unwrap().1 <= 6.5, "{moments:?}");
        // The average of a moment, from so many looks that they keep step with nothing.
        let average = |(from, to): &(f64, f64)| (0..997).map(|i| amps(from + (to - from) * i as f64 / 997.0)).sum::<f64>() / 997.0;
        sign(&d, part, &moments.iter().map(average).collect::<Vec<_>>())
    }

    #[test]
    fn lights_as_an_eye_sees_them() {
        let every = |period: f64, share: f64| move |t: f64| if (t / period).fract() < share { 5e-3 } else { 0.0 };
        assert_eq!(seen(|_| 5e-3), Some(Sign::Lit));
        assert_eq!(seen(|_| 1e-6), Some(Sign::Dark));
        // Dimmed by switching it a thousand times a second.
        assert_eq!(seen(every(1e-3, 0.2)), Some(Sign::Lit));
        // Half a second on, half a second off; 30 ms once a second.
        assert_eq!(seen(every(1.0, 0.5)), Some(Sign::Flashes));
        assert_eq!(seen(every(1.0, 0.03)), Some(Sign::Flashes));
        // Somebody who looks for two seconds may miss these.
        assert_eq!(seen(every(3.0, 0.03)), None);
        assert_eq!(seen(every(5.0, 0.03)), None);
        // It takes a while to come on.
        assert_eq!(seen(|t| if t > 1.5 { 5e-3 } else { 0.0 }), Some(Sign::Lit));
    }

    /// A transistor that stays on gives a buzzer the largest current and no sound.
    #[test]
    fn direct_current_is_silent() {
        let p = Project::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel")).unwrap();
        let d = compile(&p).design.unwrap();
        let sounder = d.real_parts().map(|(id, _)| id).find(|id| d.def(*id).class == PartClass::Sounder).unwrap();
        let mut checks = d.scenarios.iter().flat_map(|s| &s.expects).map(|e| &e.check);
        let told = checks.find_map(|e| if let Expectation::Frequency { net, .. } = e { Some(*net) } else { None });
        assert!(told.is_some(), "the source listens to the tone");
        assert_eq!(tone_net(&d, sounder), told);
    }

    /// The candidates for the sample if it has only this scenario and beeps for so long.
    fn of_the_sample(scenario: &str, beep_ms: &str) -> Vec<Candidate> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
        let mut p = Project::load(&dir).unwrap();
        let firmware = std::fs::read_to_string(dir.join("fw/main.c")).unwrap();
        assert!(firmware.contains("#define BEEP_MS 60000"));
        p.overlay.insert("fw/main.c".into(), firmware.replace("#define BEEP_MS 60000", &format!("#define BEEP_MS {beep_ms}")));
        let mut d = compile(&p).design.unwrap();
        d.scenarios.retain(|s| s.name == scenario);
        let f = nihilo_native::build_firmware(&p, &d).unwrap();
        let net = |name: &str| d.net_by_name(name).unwrap();
        let serial =
            Some(SerialPort { tx: net("SERIAL_TX"), rx: d.net_by_name("SERIAL_RX"), baud: 115200, pair: false, hex: false, can: None });
        let good = Stand::new(&p, &d, serial, &f).unwrap();
        let lines = super::super::draft::ToolLines { data: d.net_called("mcu.PD1").unwrap(), clock: None };
        let program = vec![(d.part_by_path("mcu").unwrap(), lines)];
        let wires = Wires {
            nets: Vec::new(),
            plugs: Vec::new(),
            others: Vec::new(),
            pairs: Vec::new(),
            feeds: vec![(net("VBUS"), 5.0)],
            limit: 1.0,
            serial,
            usb: None,
            program,
            first: Vec::new(),
            places: Default::default(),
        };
        candidates(&d, &good, &wires, &f, None, 0.0, &mut Vec::new()).unwrap()
    }

    /// No instrument tells whether a display shows anything, and a device rarely knows it. Its
    /// glass or its cable may be broken while everything that is tried works.
    #[test]
    fn every_plan_looks_at_the_display() {
        let all = of_the_sample("boot", "60000");
        let looks: Vec<(&str, bool)> =
            all.iter().filter(|c| c.signs.iter().any(|s| s.1 == Sign::Shows)).map(|c| (c.step.name.as_str(), c.needed)).collect();
        assert_eq!(looks, [("look at U3", true)]);
    }

    /// The buzzer of the sample can be tried by a command. Nobody is asked about it if it
    /// stops before he has read the question.
    #[test]
    fn a_command_is_worth_a_question() {
        let asked = |longest: &str| {
            let all = of_the_sample("beep", longest);
            let from = all
                .iter()
                .position(|c| c.step.action == TestAction::Send { text: "beep".into(), after_seconds: 0.0, then: Vec::new() })
                .expect("it is sent");
            let asked = all[from + 1..].iter().map(|c| {
                let TestAction::Operator { prompt, .. } = &c.step.action else { panic!("{c:?}") };
                assert_eq!(c.after, Some(from));
                (c.step.name.clone(), prompt.clone())
            });
            asked.collect::<Vec<_>>()
        };
        let press = "Press button SW1 once, briefly.";
        let silent = (press.to_string(), format!("{press} Is buzzer BZ1 silent?"));
        assert_eq!(asked("60000"), [("BZ1 after `beep`".to_string(), "Do you hear buzzer BZ1?".to_string()), silent.clone()]);
        assert_eq!(asked("1500"), [silent]);
    }

    /// Whoever switches the supply on sees it come up before he starts the tool. Here a fuse with a slow start
    /// stands before the chip, which has its voltage 25 ms later.
    #[test]
    fn the_tool_waits_for_the_supply_of_the_chip() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blocks/scale");
        let p = Project::load(&dir).unwrap();
        let d = compile(&p).design.unwrap();
        let f = nihilo_native::build_firmware(&p, &d).unwrap();
        let good = Stand::new(&p, &d, None, &f).unwrap();
        let mut b = Bench::new(&good, &good.design, Room::USUAL).unwrap();
        let on = TestAction::Power { net: d.net_called("power.vbus").unwrap(), volts: 5.0, limit_amps: 1.0 };
        assert_eq!(b.step(&on), Reading::Done);
        let net = d.net_called("mcu.PD1").unwrap();
        assert_eq!(b.step(&TestAction::Flash { net, clock: None, image: String::new(), sha256: String::new() }), Reading::Done);
    }

    /// A supervisor keeps the supply from the chip until long after the board has its voltage, 0.12 s to 0.3 s by its datasheet. Nobody
    /// who sees the chip come up sooner waits for that.
    #[test]
    fn the_tool_waits_for_a_supervisor() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blind/busbar-thermometer");
        let p = Project::load(&dir).unwrap();
        let d = compile(&p).design.unwrap();
        let f = nihilo_native::build_firmware(&p, &d).unwrap();
        let good = Stand::new(&p, &d, None, &f).unwrap();
        let mut b = Bench::new(&good, &good.design, Room::USUAL).unwrap();
        let on = TestAction::Power { net: d.net_by_name("P24").unwrap(), volts: 24.0, limit_amps: 1.0 };
        assert_eq!(b.step(&on), Reading::Done);
        let began = b.now();
        let net = d.net_called("mcu.PD1").unwrap();
        assert_eq!(b.step(&TestAction::Flash { net, clock: None, image: String::new(), sha256: String::new() }), Reading::Done);
        assert!((0.12..0.35).contains(&(b.now() - began)), "{}", b.now() - began);
    }

    /// The button switches the light on and off again. Every question is about what is
    /// not as it was before the act, whatever it was like at the start.
    #[test]
    fn questions_follow_the_state() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plan/blink");
        let mut p = Project::load(&dir).unwrap();
        let once = std::fs::read_to_string(dir.join("hw/main.nhl")).unwrap();
        let twice = once.replace("    expect volts light 2.5V.. from 900ms\n", "    at 1s press sw for 100ms\n");
        assert_ne!(once, twice);
        p.overlay.insert(p.manifest.device.hardware.clone(), twice);
        let d = compile(&p).design.unwrap();
        let f = nihilo_native::build_firmware(&p, &d).unwrap();
        let good = Stand::new(&p, &d, None, &f).unwrap();
        let lines = super::super::draft::ToolLines { data: d.net_called("mcu.PD1").unwrap(), clock: None };
        let program = vec![(d.part_by_path("mcu").unwrap(), lines)];
        let feeds = vec![(d.net_by_name("VBUS").unwrap(), 5.0)];
        let wires = Wires {
            nets: Vec::new(),
            plugs: Vec::new(),
            others: Vec::new(),
            pairs: Vec::new(),
            feeds,
            limit: 1.0,
            serial: None,
            usb: None,
            program,
            first: Vec::new(),
            places: Default::default(),
        };
        let all = candidates(&d, &good, &wires, &f, None, 0.0, &mut Vec::new()).unwrap();
        let asked = all.iter().filter(|c| !c.acts.is_empty()).map(|c| match &c.step.action {
            TestAction::Operator { prompt, .. } => prompt.as_str(),
            other => panic!("{other:?}"),
        });
        let press = "Press button SW1 once, briefly. Is green light D1";
        assert_eq!(asked.collect::<Vec<_>>(), [format!("{press} lit?"), format!("{press} dark?")]);
    }
}
