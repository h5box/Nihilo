//! What the scenarios of the source say about a test: which texts come, what a
//! person does, what there is to see afterwards.

use super::text;
use super::words::{self, Words};
use nihilo_ir::*;

/// Something happens, and then something is to be seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    pub acts: Vec<(f64, Action)>,
    pub words: Vec<Words>,
    /// Typed into the terminal.
    pub sends: Option<String>,
    /// How long the acts take a person.
    pub seconds: f64,
    /// Texts and the time each may take, as the source has them.
    pub texts: Vec<(String, f64)>,
    /// Pictures and tones; times count from the first act.
    pub sees: Vec<Expectation>,
    /// Lights and sounders whose current the source checks, and when.
    pub lights: Vec<(PartId, (f64, f64))>,
}

/// The part of a scenario that a person at a jig can repeat. The first stage is
/// the start of the device, in which nobody does anything.
pub fn stages(d: &Design, sc: &Scenario) -> Vec<Stage> {
    let mut stages = vec![Stage::default()];
    let mut starts = vec![0.0];
    let mut end = sc.duration;
    let mut steps: Vec<&Step> = sc.steps.iter().collect();
    steps.sort_by(|a, b| a.at.total_cmp(&b.at));
    for step in steps {
        // What the world is like from the start is up to the jig.
        if step.at == 0.0 && of_the_world(d, &step.action) {
            continue;
        }
        let Some(mut stage) = stage(d, &step.action) else {
            end = step.at;
            break;
        };
        if starts.last() == Some(&step.at) && stages.len() > 1 && stage.sends.is_none() {
            let last = stages.last_mut().expect("never empty");
            last.acts.append(&mut stage.acts);
            last.words.append(&mut stage.words);
            last.seconds += stage.seconds;
        } else {
            stages.push(stage);
            starts.push(step.at);
        }
    }
    for e in &sc.expects {
        let (from, to) = window(&e.check, sc.duration);
        let Some(i) = starts.iter().rposition(|s| *s < to) else { continue };
        let next = starts.get(i + 1).copied().unwrap_or(end);
        // What holds across two stages belongs to neither.
        if to > next + 1e-9 || (i > 0 && from < starts[i]) {
            continue;
        }
        match &e.check {
            Expectation::Received { text, .. } => stages[i].texts.push((text.clone(), to - starts[i])),
            Expectation::Frequency { .. } => stages[i].sees.push(moved(&e.check, starts[i])),
            // A person is asked whether a display shows anything, not whether it is dark.
            Expectation::Lit { range, .. } if !range.contains(0.0) => stages[i].sees.push(moved(&e.check, starts[i])),
            Expectation::LitThroughout { part, range, to, .. } if !range.contains(0.0) => {
                stages[i].sees.push(Expectation::Lit { part: *part, range: *range, by: Some(to - starts[i]) });
            }
            Expectation::Amps { part, .. } if matches!(d.def(*part).class, PartClass::Led | PartClass::Sounder) => {
                stages[i].lights.push((*part, (from - starts[i], to - starts[i])));
            }
            // Contacts measure volts, and nobody measures the current of a part.
            _ => {}
        }
    }
    for s in &mut stages {
        s.texts.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
    stages
}

/// The jig stands in for the parts of the harness.
fn of_the_world(d: &Design, action: &Action) -> bool {
    match action {
        Action::Set { part, .. } | Action::Pulse { part, .. } => d.def(*part).is_virtual(),
        Action::Ambient { .. } => true,
        Action::Send { .. } => false,
    }
}

fn stage(d: &Design, action: &Action) -> Option<Stage> {
    if let Action::Send { bytes, .. } = action {
        let sends = String::from_utf8(bytes.clone()).ok()?.trim_end().to_string();
        return Some(Stage { sends: Some(sends), ..Stage::default() });
    }
    let (words, seconds) = words::act(d, action)?;
    Some(Stage { acts: vec![(0.0, action.clone())], words: vec![words], seconds, ..Stage::default() })
}

fn window(e: &Expectation, end: f64) -> (f64, f64) {
    match e {
        Expectation::Received { by, .. } => (*by, *by),
        Expectation::Lit { by, .. } => (by.unwrap_or(end), by.unwrap_or(end)),
        _ => e.window().unwrap_or((0.0, end)),
    }
}

/// The same with times that count from `start`.
fn moved(e: &Expectation, start: f64) -> Expectation {
    let mut e = e.clone();
    if let Some((from, to)) = e.window_mut() {
        (*from, *to) = (*from - start, *to - start);
    }
    if let Expectation::Received { by, .. } | Expectation::Lit { by: Some(by), .. } = &mut e {
        *by -= start;
    }
    e
}

/// Texts that the source forbids in every scenario that mentions them.
pub fn forbidden(d: &Design) -> Vec<String> {
    let texts = |wanted: bool| {
        let all = d.scenarios.iter().flat_map(|s| &s.expects);
        all.filter_map(move |e| match &e.check {
            Expectation::Received { text, .. } if wanted => Some(text.clone()),
            Expectation::NotReceived { text, .. } if !wanted => Some(text.clone()),
            _ => None,
        })
    };
    let wanted: Vec<String> = texts(true).collect();
    let mut never: Vec<String> = texts(false).filter(|n| !wanted.iter().any(|w| w.contains(n.as_str()))).collect();
    never.sort();
    never.dedup();
    never
}

/// A line of text cut into numbers and what is between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Text and whether it is a number.
    pub pieces: Vec<(String, bool)>,
}

impl Line {
    pub fn of(line: &str) -> Line {
        let mut pieces: Vec<(String, bool)> = Vec::new();
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            // A digit inside a word is part of its name.
            let after_letter = pieces.last().is_some_and(|(t, number)| !number && t.ends_with(|c: char| c.is_ascii_alphanumeric()));
            let number = if after_letter { None } else { text::number_length(rest) };
            let len = number.unwrap_or(c.len_utf8());
            match pieces.last_mut() {
                Some((t, false)) if number.is_none() => t.push(c),
                _ => pieces.push((rest[..len].to_string(), number.is_some())),
            }
            rest = &rest[len..];
        }
        Line { pieces }
    }

    /// The text with `{}` for every number that `varies` says does.
    pub fn pattern(&self, varies: impl Fn(usize) -> bool) -> String {
        let mut count = 0;
        let pieces = self.pieces.iter().map(|(t, number)| {
            count += usize::from(*number);
            if *number && varies(count - 1) { text::NUMBER } else { t.as_str() }
        });
        pieces.collect()
    }

    /// Worth of the last digit of every number.
    pub fn resolution(&self) -> Vec<f64> {
        let last = |t: &str| 10f64.powi(-(t.split_once('.').map_or(0, |(_, decimals)| decimals.len()) as i32));
        self.pieces.iter().filter(|p| p.1).map(|p| last(&p.0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_cut_at_numbers() {
        let line = Line::of("T=-3.5 H=45 CO2=410 at 0.1.0");
        assert_eq!(line.pattern(|_| true), "T={} H={} CO2={} at {}.{}");
        assert_eq!(line.pattern(|i| i == 1), "T=-3.5 H={} CO2=410 at 0.1.0");
        assert_eq!(line.resolution(), [0.1, 1.0, 1.0, 0.1, 1.0]);
        assert_eq!(Line::of("ALARM").pattern(|_| true), "ALARM");
    }

    #[test]
    fn a_dark_display_is_no_question() {
        let mut p = nihilo_lang::Project::detached();
        let source = "use display/oled-096\nuse switch/ts1187a\ndevice X {\n net V 3.3V\n net GND ground\n net SDA\n net SCL\n net K\n \
             oled: Oled096\n oled.VCC -- V\n oled.GND -- GND\n oled.SDA -- SDA\n oled.SCL -- SCL\n K -- key: Button -- GND\n}\n\
             scenario touch for 9s {\n at 1s press key for 100ms\n at 2s press key for 100ms\n \
             expect lit oled 0 by 1.5s\n expect lit oled 0 from 1.2s to 1.8s\n \
             expect lit oled 50.. by 3s\n expect lit oled 100..200 from 4s to 5s\n}\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
        let compiled = nihilo_lang::compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let part = d.part_by_path("oled").unwrap();
        let sees: Vec<Vec<Expectation>> = stages(&d, &d.scenarios[0]).into_iter().map(|s| s.sees).collect();
        let lit = |min: f64, max: f64, by: f64| Expectation::Lit { part, range: Range::new(min, max), by: Some(by) };
        assert_eq!(sees, [vec![], vec![], vec![lit(50.0, f64::INFINITY, 1.0), lit(100.0, 200.0, 3.0)]]);
    }
}
