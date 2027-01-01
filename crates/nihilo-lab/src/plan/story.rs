//! What the scenarios of the source say about a test: which texts come, what a
//! person does, what there is to see afterwards.

use super::text;
use super::wires;
use super::words::{self, Words};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;

/// Something happens, and then something is to be seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    /// When it begins in the scenario, s.
    pub at: f64,
    pub acts: Vec<(f64, Action)>,
    pub words: Vec<Words>,
    /// Typed into the terminal.
    pub sends: Option<String>,
    /// Further frames for a CAN bus, each so many seconds after the first one.
    pub then: Vec<(f64, String)>,
    /// How long the acts take a person.
    pub seconds: f64,
    /// Texts and the time each may take, as the source has them.
    pub texts: Vec<(String, f64)>,
    /// Pictures and tones; times count from the first act.
    pub sees: Vec<Expectation>,
    /// Lights and sounders whose current the source checks, and when.
    pub lights: Vec<(PartId, (f64, f64))>,
}

/// Commands on a bus that come within this time of one another belong together, s: a machine sends them in its beat.
const BEAT: f64 = 0.2;

/// The part of a scenario that a person at a jig can repeat, where the station stands in
/// for this terminal. The first stage is the start of the device, in which nobody does
/// anything.
pub fn stages(d: &Design, terminal: Option<PartId>, sc: &Scenario) -> Vec<Stage> {
    let mut stages = vec![Stage::default()];
    let mut starts = vec![0.0];
    let mut end = sc.duration;
    let on_can = terminal.is_some_and(|t| wires::is_can(d, t));
    let mut steps: Vec<&Step> = sc.steps.iter().collect();
    steps.sort_by(|a, b| a.at.total_cmp(&b.at));
    for step in steps {
        // What the world is like from the start is up to the jig.
        if step.at == 0.0 && of_the_world(d, &step.action) {
            continue;
        }
        let Some(mut stage) = stage(d, terminal, &step.action) else {
            end = step.at;
            break;
        };
        let last = stages.last_mut().expect("never empty");
        let before = last.at + last.then.last().map_or(0.0, |t| t.0);
        if let (true, Some(_), Some(frame)) = (on_can && step.at - before <= BEAT, &last.sends, &stage.sends) {
            // Whole microseconds, as nobody writes others.
            last.then.push((((step.at - last.at) * 1e6).round() / 1e6, frame.clone()));
        } else if starts.last() == Some(&step.at) && stages.len() > 1 && stage.sends.is_none() {
            let last = stages.last_mut().expect("never empty");
            last.acts.append(&mut stage.acts);
            last.words.append(&mut stage.words);
            last.seconds += stage.seconds;
        } else {
            stage.at = step.at;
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
            Expectation::Received { part, text, .. } if Some(*part) == terminal && !(on_can && of_the_node(text)) => {
                stages[i].texts.push((text.clone(), to - starts[i]));
            }
            // Whoever is to read it is asked whether anything stands there.
            Expectation::Received { part, .. }
            | Expectation::Stays { part, .. }
            | Expectation::Shows { part, .. }
            | Expectation::ShowsThroughout { part, .. }
                if d.def(*part).class == PartClass::Display && !e.check.suits_the_dead() =>
            {
                stages[i].sees.push(Expectation::Lit {
                    part: *part,
                    range: Range::new(1.0, f64::INFINITY),
                    from: 0.0,
                    by: Some(to - starts[i]),
                });
            }
            Expectation::Frequency { .. } => stages[i].sees.push(moved(&e.check, starts[i])),
            Expectation::Amps { part, .. }
            | Expectation::Blinks { part, .. }
            | Expectation::Lit { part, .. }
            | Expectation::LitThroughout { part, .. }
            | Expectation::Color { part, .. }
            | Expectation::ColorThroughout { part, .. }
                if matches!(d.def(*part).class, PartClass::Led | PartClass::Sounder) =>
            {
                stages[i].lights.push((*part, (from - starts[i], to - starts[i])));
            }
            // A person is asked whether a display shows anything, not whether it is dark.
            Expectation::Lit { .. } if !e.check.suits_the_dead() => stages[i].sees.push(moved(&e.check, starts[i])),
            Expectation::LitThroughout { part, range, to, .. } if !e.check.suits_the_dead() => {
                stages[i].sees.push(Expectation::Lit { part: *part, range: *range, from: 0.0, by: Some(to - starts[i]) });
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

/// Stories without what a story before them has shown already: each ends with its last stage that is new. The same
/// is done and expected for the second time in one story where a button switches on and off, so that counts as new.
/// Many scenarios differ only in what happens around the device, of which a jig knows nothing.
pub fn each_once(stories: Vec<Vec<Stage>>) -> Vec<Vec<Stage>> {
    let mut known: Vec<(Stage, usize)> = Vec::new();
    let mut all = Vec::new();
    for mut stages in stories {
        // The first one is the start, which belongs to all.
        let alike: Vec<Stage> = stages.iter().skip(1).map(|s| Stage { at: 0.0, ..s.clone() }).collect();
        let times = |i: usize| (alike[i].clone(), alike[..i].iter().filter(|s| **s == alike[i]).count());
        let mine: Vec<(Stage, usize)> = (0..alike.len()).map(times).collect();
        let Some(last) = mine.iter().rposition(|s| !known.contains(s)) else { continue };
        stages.truncate(last + 2);
        known.extend(mine.into_iter().take(last + 1));
        all.push(stages);
    }
    all
}

/// The first step of a scenario that nobody at a jig can do, and whether something comes
/// after it that somebody could.
pub fn blocked<'d>(d: &Design, terminal: Option<PartId>, sc: &'d Scenario) -> Option<(&'d Step, bool)> {
    let mut steps: Vec<&Step> = sc.steps.iter().filter(|s| !(s.at == 0.0 && of_the_world(d, &s.action))).collect();
    steps.sort_by(|a, b| a.at.total_cmp(&b.at));
    let can = |s: &Step| stage(d, terminal, &s.action).is_some();
    let at = steps.iter().position(|s| !can(s))?;
    Some((steps[at], steps[at + 1..].iter().any(|s| can(s))))
}

/// As it stands in the source, more or less.
pub fn written(d: &Design, action: &Action) -> String {
    let value = |part: PartId, stimulus: &str, value: f64| {
        let unit = d.def(part).stimuli.iter().find(|s| s.name == stimulus).map_or(Unit::One, |s| s.default.unit);
        format!("{}.{stimulus} {}", d.parts[part].path, format_si(value, unit))
    };
    match action {
        Action::Set { part, stimulus, value: v, .. } => format!("set {}", value(*part, stimulus, *v)),
        Action::Pulse { part, stimulus, value: v, hold } => {
            format!("set {} for {}", value(*part, stimulus, *v), format_si(*hold, Unit::Second))
        }
        Action::Send { part, bytes } if !d.def(*part).is_virtual() => format!("fill {} with {} bytes", d.parts[*part].path, bytes.len()),
        Action::Send { part, bytes } => format!("send {} {:?}", d.parts[*part].path, String::from_utf8_lossy(bytes)),
        Action::Hang { part } => format!("hang {}", d.parts[*part].path),
        Action::Ambient { celsius, .. } => format!("ambient {}", format_si(*celsius, Unit::Celsius)),
    }
}

/// What the node of the simulator says about a frame that came to grief. An adapter says nothing then.
pub fn of_the_node(text: &str) -> bool {
    ["error", "alone"].contains(&text.trim())
}

/// The jig stands in for the parts of the harness.
fn of_the_world(d: &Design, action: &Action) -> bool {
    match action {
        Action::Set { part, .. } | Action::Pulse { part, .. } => !d.def(*part).on_board(),
        Action::Ambient { .. } => true,
        Action::Send { .. } | Action::Hang { .. } => false,
    }
}

fn stage(d: &Design, terminal: Option<PartId>, action: &Action) -> Option<Stage> {
    if let Action::Send { part, bytes } = action {
        if Some(*part) != terminal {
            return None;
        }
        let sends = String::from_utf8(bytes.clone()).ok()?.trim_end().to_string();
        return Some(Stage { sends: Some(sends), ..Stage::default() });
    }
    let (words, seconds) = words::act(d, action)?;
    Some(Stage { acts: vec![(0.0, action.clone())], words: vec![words], seconds, ..Stage::default() })
}

fn window(e: &Expectation, end: f64) -> (f64, f64) {
    match e {
        Expectation::Received { from, by, .. } => (if *from > 0.0 { *from } else { *by }, *by),
        Expectation::Lit { from, by: Some(by), .. } | Expectation::Color { from, by: Some(by), .. } if *from > 0.0 => (*from, *by),
        Expectation::Shows { from, by: Some(by), .. } if *from > 0.0 => (*from, *by),
        Expectation::Lit { by, .. } | Expectation::Color { by, .. } | Expectation::Shows { by, .. } => {
            (by.unwrap_or(end), by.unwrap_or(end))
        }
        _ => e.window().unwrap_or((0.0, end)),
    }
}

/// The same with times that count from `start`.
fn moved(e: &Expectation, start: f64) -> Expectation {
    let mut e = e.clone();
    if let Some((from, to)) = e.window_mut() {
        (*from, *to) = (*from - start, *to - start);
    }
    if let Expectation::Lit { from, by: Some(by), .. } = &mut e {
        (*from, *by) = ((*from - start).max(0.0), *by - start);
    }
    e
}

/// Texts that must not come from this terminal in any scenario that mentions them.
pub fn forbidden(d: &Design, terminal: Option<PartId>) -> Vec<String> {
    let texts = |wanted: bool| {
        let all = d.scenarios.iter().flat_map(|s| s.expects.iter().map(|e| (e, s.duration)));
        all.filter_map(move |(e, end)| match &e.check {
            Expectation::Received { part, text, .. } if wanted && Some(*part) == terminal => Some(text.clone()),
            // At some other time it may be right.
            Expectation::NotReceived { part, text, from, to } => {
                let whole = *from == 0.0 && *to >= end;
                (wanted != whole && Some(*part) == terminal).then(|| text.clone())
            }
            _ => None,
        })
    };
    let on_can = terminal.is_some_and(|t| wires::is_can(d, t));
    let wanted: Vec<String> = texts(true).collect();
    let mut never: Vec<String> =
        texts(false).filter(|n| !(on_can && of_the_node(n)) && !wanted.iter().any(|w| w.contains(n.as_str()))).collect();
    never.sort();
    never.dedup();
    never
}

/// The lines of a text that are still to come after somebody has heard this. A scenario waits
/// for the end of all that was ever said, a jig for one new line after the other.
pub fn new_lines(text: &str, heard: &str) -> Vec<String> {
    let alike = |s: &str| {
        let lines = s.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty());
        lines.map(|l| Line::of(l).pattern(|_| true)).collect::<Vec<_>>()
    };
    let (lines, heard) = (alike(text), alike(heard));
    let known = |n: &usize| {
        let last = heard.len().checked_sub(*n).map(|from| &heard[from..]);
        // The text may begin in the middle of a line.
        last.is_some_and(|last| last.iter().zip(&lines).enumerate().all(|(i, (h, l))| if i == 0 { h.ends_with(l) } else { h == l }))
    };
    let known = if lines.len() > 1 { (0..=lines.len()).rev().find(known).unwrap_or(0) } else { 0 };
    lines[known..].to_vec()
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
        let last = |t: &str| 10f64.powi_(-(t.split_once('.').map_or(0, |(_, decimals)| decimals.len()) as i32));
        self.pieces.iter().filter(|p| p.1).map(|p| last(&p.0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_told_twice() {
        let told = |text: &str, at: f64| Stage { at, sends: Some(text.into()), ..Stage::default() };
        let story = |texts: &[&str]| -> Vec<Stage> {
            let stages = texts.iter().enumerate().map(|(i, t)| told(t, 1.0 + i as f64 + texts.len() as f64 / 10.0));
            std::iter::once(Stage::default()).chain(stages).collect()
        };
        let left = |stories: &[&[&str]]| -> Vec<Vec<String>> {
            let all = each_once(stories.iter().map(|s| story(s)).collect());
            all.into_iter().map(|s| s.into_iter().filter_map(|s| s.sends).collect()).collect()
        };
        assert_eq!(left(&[&["on", "off"], &["on"], &["off", "on"], &[]]), [["on", "off"]]);
        // What comes before the new one is done again, for it may depend on that.
        assert_eq!(left(&[&["on"], &["on", "faster", "on"]]), [vec!["on"], vec!["on", "faster", "on"]]);
        assert_eq!(left(&[&["on"], &["on", "faster", "off", "faster"], &["off", "on"]])[1..], [["on", "faster", "off", "faster"]]);
        // Another answer is something new.
        let mut other = story(&["on"]);
        other[1].texts.push(("too hot".into(), 1.0));
        assert_eq!(each_once(vec![story(&["on"]), other.clone()])[1..], [other]);
    }

    #[test]
    fn lines_that_are_still_to_come() {
        let all = "work running\r\nwork ready\r\nwork running";
        assert_eq!(new_lines(all, "hello\r\nwork running\r\n"), ["work ready", "work running"]);
        assert_eq!(new_lines(all, "hello\r\n"), ["work running", "work ready", "work running"]);
        assert_eq!(new_lines("ready\nT=20.5", "all ready\nT=21.0\n"), Vec::<String>::new());
        // One line may come again and again.
        assert_eq!(new_lines("T=20.5\r\n", "T=20.5\r\n"), ["T={}"]);
    }

    #[test]
    fn lines_are_cut_at_numbers() {
        let line = Line::of("T=-3.5 H=45 CO2=410 at 0.1.0");
        assert_eq!(line.pattern(|_| true), "T={} H={} CO2={} at {}.{}");
        assert_eq!(line.pattern(|i| i == 1), "T=-3.5 H={} CO2=410 at 0.1.0");
        assert_eq!(line.resolution(), [0.1, 1.0, 1.0, 0.1, 1.0]);
        assert_eq!(Line::of("ALARM").pattern(|_| true), "ALARM");
    }

    /// The station hears one terminal and knows nothing of what others are told.
    #[test]
    fn only_the_texts_of_the_station() {
        let mut p = nihilo_lang::Project::detached();
        let source = "use world/terminal\nuse passive\ndevice X {\n net V 3.3V\n net GND ground\n net A\n net B\n A -- r: Res(1k) -- GND\n \
             B -- s: Res(1k) -- V\n harness { log: Terminal; term: Terminal; log.GND -- GND; term.GND -- GND; B -- log.RX; A -- term.RX }\n}\n\
             scenario one for 9s {\n at 1s send term \"go\"\n at 5s send log \"stop\"\n at 6s send term \"more\"\n \
             expect term \"ready\" by 0.5s\n expect log \"boot\" by 0.5s\n expect term \"going\" from 1.5s to 3s\n \
             expect term \"done\" from 0.5s to 3s\n expect term \"more\" by 7s\n \
             expect term never \"ERR\"\n expect term never \"early\" from 0s to 2s\n expect log never \"lost\"\n}\n\
             scenario two for 1s {\n expect term never \"early\"\n expect term never \"ready!\"\n}\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
        let compiled = nihilo_lang::compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{}", compiled.diags.render(&compiled.sources)));
        let [log, term] = ["log", "term"].map(|path| d.part_by_path(path));
        let texts = |terminal| stages(&d, terminal, &d.scenarios[0]).into_iter().map(|s| (s.sends, s.texts)).collect::<Vec<_>>();
        // What spans two stages belongs to none, and after a word to the other nobody
        // can go on.
        let go = (Some("go".to_string()), vec![("going".to_string(), 2.0)]);
        assert_eq!(texts(term), [(None, vec![("ready".to_string(), 0.5)]), go]);
        assert_eq!(texts(log), [(None, vec![("boot".to_string(), 0.5)])]);
        // `early` is right after two seconds.
        assert_eq!((forbidden(&d, term), forbidden(&d, log)), (vec!["ERR".to_string(), "ready!".to_string()], vec!["lost".to_string()]));
    }

    /// What a hub says in its beat is one stage, and a pause begins the next. What the node of the simulator says of itself
    /// no adapter says.
    #[test]
    fn frames_in_a_beat() {
        let mut p = nihilo_lang::Project::detached();
        let source = "use world/can-node\nuse passive\ndevice X {\n net V 3.3V\n net GND ground\n net H\n net L\n H -- r: Res(120) -- L\n \
             H -- s: Res(1k) -- V\n harness { hub: CanNode; hub.H -- H; hub.L -- L; hub.GND -- GND }\n}\n\
             scenario one for 3s {\n at 1s send hub \"101#01\\n\"\n at 1.05s send hub \"101#02\\n\"\n at 1.2s send hub \"101#03\\n\"\n \
             at 2s send hub \"101#04\\n\"\n expect hub \"181#03\" from 1.2s to 1.4s\n expect hub \"181#04\" by 2.5s\n \
             expect hub \"alone\" by 2.5s\n expect hub never \"error\"\n expect hub never \"181#FF\"\n}\n";
        p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
        let compiled = nihilo_lang::compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{}", compiled.diags.render(&compiled.sources)));
        let hub = wires::terminal(&d);
        assert_eq!(hub, d.part_by_path("hub"));
        let told: Vec<_> = stages(&d, hub, &d.scenarios[0]).into_iter().map(|s| (s.sends, s.then, s.texts.len())).collect();
        let more = vec![(0.05, "101#02".to_string()), (0.2, "101#03".to_string())];
        assert_eq!(told, [(None, vec![], 0), (Some("101#01".into()), more, 1), (Some("101#04".into()), vec![], 1)]);
        assert_eq!(forbidden(&d, hub), ["181#FF"]);
    }

    /// What a scenario of 9 s expects of such a part, with two touches of a button.
    fn touched(package: &str, part: &str, expects: &[&str]) -> (PartId, Vec<Stage>) {
        let mut p = nihilo_lang::Project::detached();
        let expects: String = expects.iter().map(|e| format!(" expect {e}\n")).collect();
        let source = format!(
            "use {package}\nuse switch/ts1187a\ndevice X {{\n net V 5V\n net V3 3.3V\n net GND ground\n net A\n net B\n net K\n \
             {part}\n K -- key: Button -- GND\n}}\n\
             scenario touch for 9s {{\n at 1s press key for 100ms\n at 2s press key for 100ms\n{expects}}}\n"
        );
        p.overlay.insert(p.manifest.device.hardware.clone(), source);
        let compiled = nihilo_lang::compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        (d.part_by_path("it").unwrap(), stages(&d, None, &d.scenarios[0]))
    }

    #[test]
    fn a_dark_display_is_no_question() {
        let (part, stages) = touched(
            "display/oled-096",
            "it: Oled096\n it.VCC -- V3\n it.GND -- GND\n it.SDA -- A\n it.SCL -- B",
            &["lit it 0 from 1.2s to 1.8s", "lit it 50.. by 3s", "lit it 100..200 from 4s to 5s", "it \"500 g\" by 6s", "it never \"ERR\""],
        );
        let sees: Vec<Vec<Expectation>> = stages.into_iter().map(|s| s.sees).collect();
        let lit = |min: f64, max: f64, by: f64| Expectation::Lit { part, range: Range::new(min, max), from: 0.0, by: Some(by) };
        assert_eq!(sees, [vec![], vec![], vec![lit(50.0, f64::INFINITY, 1.0), lit(100.0, 200.0, 3.0), lit(1.0, f64::INFINITY, 4.0)]]);
    }

    /// When to look at a light, whatever is expected of it.
    #[test]
    fn a_coloured_light_is_a_light() {
        let (part, stages) = touched(
            "led/ws2812b",
            "it: Ws2812b\n it.VDD -- V\n it.VSS -- GND\n it.DIN -- A\n it.DOUT -- B",
            &["color it \"#ff0000\" by 1.5s", "lit it 1 from 3s to 4s", "color it \"#000000\" from 5s to 6s", "current it 1mA.. from 7s"],
        );
        let lights: Vec<_> = stages.iter().map(|s| s.lights.clone()).collect();
        let after = [(1.0, 2.0), (3.0, 4.0), (5.0, 7.0)].map(|window| (part, window));
        assert_eq!(lights, [vec![], vec![(part, (0.5, 0.5))], after.to_vec()]);
        assert!(stages.iter().all(|s| s.sees.is_empty()));
    }
}
