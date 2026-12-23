//! How a device shows that it works: by keeping the promises of a scenario that
//! begins while it is already at work.

use super::bench::Run;
use super::device::{Feed, at_start};
use nihilo_ir::*;
use nihilo_native::RunOptions;

/// Numbers in a text may differ by this from piece to piece.
pub const NUMBERS: f64 = 0.05;
/// The scenario begins so many seconds later in each reference run. A promise that
/// only holds when it begins at the right moment proves nothing.
pub const OFFSETS: [f64; 4] = [0.0, 0.137, 0.529, 0.863];

/// A scenario that can begin again and again.
#[derive(Clone, Debug)]
pub struct Proof {
    /// Without what it does to the supply: that would help a device that is stuck.
    pub scenario: Scenario,
    /// What the scenario needs to find, whatever came before.
    rest: Vec<(PartId, String, f64)>,
    /// Which checks hold on a device that nobody disturbs, in the order of the
    /// report; those of a device that has just started, and of one at work.
    pub first: Vec<bool>,
    pub again: Vec<bool>,
    /// Promises broken right after power-up without any attack, and what was seen.
    pub broken: Vec<(String, String)>,
}

/// How strictly a run is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eye {
    /// As the scenario says. Numbers in texts may differ by [`NUMBERS`].
    Strict,
    /// Only what does not depend on what the device measures or is told.
    Calm,
}

impl Proof {
    pub fn new(d: &Design, sc: &Scenario, feeds: &[Feed]) -> Proof {
        let feeds_it = |s: &Step| match &s.action {
            Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => {
                feeds.iter().any(|f| f.part == *part && f.knob.as_ref() == Some(stimulus))
            }
            _ => false,
        };
        let mut scenario = sc.clone();
        scenario.steps.retain(|s| !feeds_it(s));
        let mut rest = Vec::new();
        for s in &scenario.steps {
            if let Action::Set { part, stimulus, .. } = &s.action {
                rest.push((*part, stimulus.clone(), at_start(d, *part, stimulus)));
            }
        }
        // Set by hand so that attacks with heat reach the device, not the sensor.
        for (part, _) in d.parts.iter().enumerate() {
            if d.def(part).stimuli.iter().any(|s| s.name == FOLLOWS_AMBIENT) {
                let given = scenario.steps.iter().filter(|s| s.at == 0.0).find_map(|s| match &s.action {
                    Action::Set { part: p, stimulus, value, .. } if *p == part && stimulus == FOLLOWS_AMBIENT => Some(*value),
                    _ => None,
                });
                rest.retain(|(p, name, _)| (*p, name.as_str()) != (part, FOLLOWS_AMBIENT));
                rest.push((part, FOLLOWS_AMBIENT.into(), given.unwrap_or(scenario.ambient_c)));
            }
        }
        rest.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        rest.dedup();
        Proof { scenario, rest, first: Vec::new(), again: Vec::new(), broken: Vec::new() }
    }

    pub fn seconds(&self) -> f64 {
        self.scenario.duration
    }

    /// The same surroundings, and nothing happens.
    pub fn quiet(&self, seconds: f64) -> Scenario {
        Scenario { duration: seconds, steps: Vec::new(), expects: Vec::new(), ..self.scenario.clone() }
    }

    /// Begins the scenario now, in other air than it says if `celsius` is given.
    pub fn begin(&self, d: &Design, run: &mut Run, celsius: Option<f64>, o: &RunOptions) -> Result<(), Diag> {
        for (part, name, value) in &self.rest {
            run.s.stimulus(None, *part, name, *value, 0.0)?;
        }
        match celsius {
            Some(ambient_c) => run.s.begin(d, &Scenario { ambient_c, ..self.scenario.clone() }, o),
            None => run.s.begin(d, &self.scenario, o),
        }
    }

    /// The whole scenario, undisturbed.
    pub fn run(&self, d: &Design, run: &mut Run, celsius: Option<f64>) -> Result<SimReport, Diag> {
        self.begin(d, run, celsius, &RunOptions::default())?;
        run.wait(self.seconds())?;
        run.s.finish()
    }

    /// Whether anything it promises would be missed on a device that is dead.
    pub fn tells(&self, held: &[bool]) -> bool {
        let nodes = self.scenario.nodes;
        let mut checks = self.scenario.expects.iter().flat_map(|e| std::iter::repeat_n(e, if e.node.is_some() { 1 } else { nodes }));
        held.iter().any(|h| checks.next().is_some_and(|e| *h && needs_life(&e.check)))
    }

    /// The promises that were not kept although a healthy device keeps them.
    pub fn missed<'r>(&self, d: &Design, r: &'r SimReport, held: &[bool], eye: Eye) -> Vec<&'r CheckResult> {
        let mut index = 0;
        let mut out = Vec::new();
        for e in &self.scenario.expects {
            for _ in 0..if e.node.is_some() { 1 } else { self.scenario.nodes } {
                let Some(c) = r.checks.get(index) else { return out };
                if held[index] && !c.passed && !excused(d, &e.check, c, &r.nodes[c.node], eye) {
                    out.push(c);
                }
                index += 1;
            }
        }
        out
    }
}

/// The one stimulus that the runtime ties to the air until somebody sets it.
const FOLLOWS_AMBIENT: &str = "temperature";

/// A dead device keeps no promise of this kind.
fn needs_life(e: &Expectation) -> bool {
    match e {
        Expectation::Received { .. } => true,
        Expectation::NotReceived { .. } => false,
        Expectation::Volts { range, .. }
        | Expectation::Amps { range, .. }
        | Expectation::Frequency { range, .. }
        | Expectation::Pulses { range, .. }
        | Expectation::Lit { range, .. }
        | Expectation::LitThroughout { range, .. } => !range.contains(0.0),
    }
}

/// What a promise is about; the more different ones, the more a scenario says.
pub fn subject(e: &Expectation) -> Option<String> {
    let about = match e {
        Expectation::Received { part, .. } => format!("text {part}"),
        Expectation::NotReceived { .. } => return None,
        Expectation::Volts { net, .. } => format!("volts {net}"),
        Expectation::Amps { part, .. } => format!("amps {part}"),
        Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => format!("edges {net}"),
        Expectation::Lit { part, .. } | Expectation::LitThroughout { part, .. } => format!("light {part}"),
    };
    needs_life(e).then_some(about)
}

/// The net whose edges a promise counts.
pub fn edges(e: &Expectation) -> Option<NetId> {
    match e {
        Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => Some(*net),
        _ => None,
    }
}

/// A promise that was broken in a way that does not matter here.
fn excused(d: &Design, e: &Expectation, c: &CheckResult, n: &NodeReport, eye: Eye) -> bool {
    let share = if eye == Eye::Calm { f64::INFINITY } else { NUMBERS };
    let heard = |part: &PartId| n.consoles.get(&d.parts[*part].path).map_or("", String::as_str);
    match e {
        // By the end of the scenario will do when the text differs in a number.
        Expectation::Received { part, text, .. } => c.measured == "not received" && says(heard(part), text, share),
        _ if eye == Eye::Strict => false,
        // Something that the device says when it has reason to.
        Expectation::NotReceived { text, .. } => wanted_somewhere(d, text),
        Expectation::Volts { net, .. } => d.nets[*net].kind != NetKind::Power,
        Expectation::Lit { range, .. } => range.max.is_finite() && !range.contains(0.0) && c.measured != "0 pixels",
        Expectation::Amps { .. } | Expectation::Frequency { .. } | Expectation::Pulses { .. } | Expectation::LitThroughout { .. } => true,
    }
}

fn wanted_somewhere(d: &Design, text: &str) -> bool {
    d.scenarios
        .iter()
        .flat_map(|s| &s.expects)
        .any(|e| matches!(&e.check, Expectation::Received { text: t, .. } if t.contains(text) || text.contains(t.as_str())))
}

enum Piece<'a> {
    Words(&'a str),
    /// Value, and one in its last digit.
    Number(f64, f64),
}

/// Whether `heard` contains `wanted` when numbers may differ by a share of their
/// value, and by one in the last digit in any case.
pub fn says(heard: &str, wanted: &str, share: f64) -> bool {
    let wanted = pieces(wanted);
    heard.char_indices().any(|(i, _)| fits(&heard[i..], &wanted, share))
}

fn pieces(mut text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    while !text.is_empty() {
        let digit = text.find(|c: char| c.is_ascii_digit()).unwrap_or(text.len());
        let words = text[..digit].strip_suffix('-').filter(|_| digit < text.len()).map_or(digit, str::len);
        if words > 0 {
            out.push(Piece::Words(&text[..words]));
        }
        text = &text[words..];
        if let Some((value, step, length)) = number(text) {
            out.push(Piece::Number(value, step));
            text = &text[length..];
        }
    }
    out
}

/// A number at the beginning of a text: value, one in the last digit, length.
fn number(text: &str) -> Option<(f64, f64, usize)> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let sign = usize::from(text.starts_with('-'));
    let whole = digits(&text[sign..]);
    if whole == 0 {
        return None;
    }
    let mut end = sign + whole;
    let fraction = text[end..].strip_prefix('.').map_or(0, digits);
    if fraction > 0 {
        end += 1 + fraction;
    }
    Some((text[..end].parse().ok()?, 0.1f64.powi(fraction as i32), end))
}

fn fits(mut heard: &str, wanted: &[Piece], share: f64) -> bool {
    wanted.iter().all(|p| match p {
        Piece::Words(w) => heard.strip_prefix(w).map(|rest| heard = rest).is_some(),
        Piece::Number(value, step) => match number(heard) {
            Some((seen, _, length)) if (seen - value).abs() <= share * value.abs() + step * 1.001 => {
                heard = &heard[length..];
                true
            }
            _ => false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_may_differ() {
        let heard = "2 T=22.9 RH=45\n";
        assert!(says(heard, "T=23.0", NUMBERS));
        assert!(says(heard, "RH=44", NUMBERS));
        assert!(!says(heard, "T=26.0", NUMBERS));
        assert!(says(heard, "T=26.0", f64::INFINITY));
        assert!(!says(heard, "T = 23.0", f64::INFINITY));
        assert!(!says("T=\n", "T=23.0", f64::INFINITY));
        assert!(says("T=-40.0", "T=23.0", f64::INFINITY));
        assert!(says("T=-9.8", "T=-10.0", NUMBERS));
        assert!(!says("T=9.8", "T=-10.0", NUMBERS));
        assert!(says("sentinel 0.1.0", "sentinel 0.1.0", NUMBERS));
        assert!(says("grüße 5", "e 5", 0.0));
        assert!(!says("", "x", 1.0));
    }

    #[test]
    fn a_minus_belongs_to_the_number() {
        assert!(says("node-7 ready", "node-7", 0.0));
        assert!(says("x -7", "x -8", 0.5));
        assert!(says("a--", "a--", 0.0));
        assert!(!says("x 7", "x -7", 0.5));
    }
}
