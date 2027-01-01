//! The small form of a board: its firmware as it is flashed, its plugs, and what people see and hear of it.
//!
//! The program makes it out of any board by itself, and it is worth nothing before every scenario of the board has been
//! played with it and in full: [`Apart`] is what differs.

mod measure;

pub use measure::{Beyond, Measured, Quiet, measuring, numbers, quiet};

use crate::Within;
use crate::board::gates;
use crate::body::Driven;
use crate::build::{Form, Image, build_small};
use crate::circuit::{fastest_mean, has_cell, lone_bridges};
use crate::firmware::Firmware;
use nihilo_ir::{
    Action, Design, Diag, Diags, EventKind, LogLine, Net, NetId, NodeReport, PinKind, PinRef, Scenario, SimReport, Unit, format_si,
};
use nihilo_lang::Project;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Share by which the current of the supply may differ.
pub const AMPS: f64 = 0.05;
/// The same of what an instrument beside the device shows, such as the torque of a motor on its bench, of the most that it shows.
pub const SHOWN: f64 = 0.02;
/// Seconds by which something may come earlier or later: less than a person sees or hears, and less than a turn of a loop that
/// waits for a message.
pub const LATE: f64 = 1e-3;
/// Seconds more from the first line on that is a character longer or shorter, as `-10.0` is than `-9.8`: a program that waits for
/// the end of it goes on with another tick of its clock, of 1 ms.
pub const TICK: f64 = 1e-3;
/// Seconds between two looks at the displays. A picture may come one look earlier or later.
pub const LOOK: f64 = 0.02;
/// Seconds by which all that a scenario does comes later in its other runs. On the bench it is chance in which part of a turn of the
/// firmware a key is pressed or a wire is cut, and 1 ms is what [`LATE`] calls the same moment. With 0 these divide a period of 50 us and
/// one of 250 us by four, and lie in each part of one of 100 us and of 1 ms: a control turns with the first, and with the second a slower
/// one in every fifth of its turns. Times that all lie on the same phase of a period are one time, and four runs that show the same say
/// nothing of how far a fifth lies from them.
const LATER: [f64; 3] = [187.5e-6, 562.5e-6, 625e-6];
/// By so many edges a net may differ: the last pulse may lie at both sides of the end.
const EDGES: u64 = 2;
/// Amperes that nobody misses: what a board takes that sleeps.
const LEAST_AMPS: f64 = 1e-6;

/// Firmware and simulator, the circuit in its small form.
pub fn build(p: &Project, d: &Design, firmware: &[Firmware]) -> Result<Image, Diags> {
    build_driven(p, d, firmware, None)
}

/// The same for the boards of a machine.
pub(crate) fn build_driven(p: &Project, d: &Design, firmware: &[Firmware], bodies: Option<&Driven>) -> Result<Image, Diags> {
    let lacking: Diags = Diags(lacks(d));
    if lacking.has_errors() {
        return Err(lacking);
    }
    build_small(p, d, firmware, form_of(d), bodies)
}

/// Beside a bridge the firmware is what takes the time: its control turns some ten thousand times a second.
pub(crate) fn form_of(d: &Design) -> Form {
    if fastest_mean(d).is_some() { Form::Native } else { Form::Flashed }
}

/// Parts for which there is no rule. A bridge with a coil or a motor behind it stands for the mean of its pulses; without one its
/// pulses are what everybody else gets.
pub(crate) fn lacks(d: &Design) -> Vec<Diag> {
    let of = |i: usize| {
        let why = format!(
            "the small form knows bridges by the mean that a coil makes of their pulses, and `{}` has one without a coil",
            d.parts[i].path
        );
        Diag::error("S042", why).help("this device can only be played in full, with `nihilo sim`")
    };
    lone_bridges(d).into_iter().map(of).collect()
}

/// By how much more than it has been tried with a supply or a plug may have: as a share, and V. A small form may itself be off by
/// that much where it does not hurt.
const VOLTS_MORE: (f64, f64) = (0.02, 10e-3);
/// The same of what is taken from a supply, A.
const AMPS_MORE: (f64, f64) = (0.05, 1e-3);
/// °C around the ambients that have been tried.
const CELSIUS_MORE: f64 = 1.0;

/// With what a small form has been tried: what it did in the scenarios in which it was the same as the board in full.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Range {
    /// Supplies and what lies at a plug, by name.
    pub nets: BTreeMap<String, Span>,
    pub coldest: f64,
    pub warmest: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub low: f64,
    pub high: f64,
    /// Of a supply: the most that was taken from it on the average of a millisecond, without what goes on through a regulator or a
    /// switch to the next supply.
    pub amps: Option<f64>,
}

impl Range {
    /// Of runs of the small form. `None` without any.
    pub fn of(d: &Design, runs: &[SimReport]) -> Option<Range> {
        let of = |r: &SimReport| d.scenarios.iter().find(|sc| sc.name == r.scenario).map(|sc| Range::of_run(d, sc, r));
        runs.iter().filter_map(of).reduce(Range::and)
    }

    /// Where a run of the small form has been.
    pub fn of_run(d: &Design, sc: &Scenario, r: &SimReport) -> Range {
        let (coldest, warmest) = ambients(sc).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (_, c)| (a.min(c), b.max(c)));
        let is_outside = |n: &Net| n.pins.iter().any(|p| !d.def(p.part).on_board());
        let outside: BTreeSet<NetId> = (0..d.nets.len()).filter(|i| is_outside(&d.nets[*i])).collect();
        let mut nets: BTreeMap<String, Span> = BTreeMap::new();
        for n in &r.nodes {
            let taken: BTreeMap<NetId, f64> = n.tried.iter().flat_map(|t| t.amps.iter().copied()).collect();
            for net in outside.iter().copied().chain(taken.keys().copied()).collect::<BTreeSet<_>>() {
                let (seen, amps) = (&n.nets[net], taken.get(&net).copied());
                let span = nets.entry(d.nets[net].name.clone()).or_insert(Span { low: seen.min_volts, high: seen.max_volts, amps });
                span.low = span.low.min(seen.min_volts);
                span.high = span.high.max(seen.max_volts);
                span.amps = span.amps.zip(amps).map(|(a, b)| a.max(b));
            }
        }
        Range { nets, coldest, warmest }
    }

    /// Of where something has been what lies beyond this: the nets that left it, and the ambient where that did. `None` if nothing does.
    pub fn beyond(&self, seen: &Range) -> Option<Range> {
        let more = |v: f64, (share, least): (f64, f64)| v.abs() * share + least;
        let left = |name: &String, n: &Span| {
            self.nets.get(name).is_some_and(|s| {
                n.low < s.low - more(s.low, VOLTS_MORE)
                    || n.high > s.high + more(s.high, VOLTS_MORE)
                    || s.amps.zip(n.amps).is_some_and(|(s, n)| n > s + more(s, AMPS_MORE))
            })
        };
        let nets: BTreeMap<String, Span> = seen.nets.iter().filter(|(name, n)| left(name, n)).map(|(name, n)| (name.clone(), *n)).collect();
        let weather = seen.coldest < self.coldest - CELSIUS_MORE || seen.warmest > self.warmest + CELSIUS_MORE;
        (weather || !nets.is_empty()).then_some(Range { nets, coldest: seen.coldest, warmest: seen.warmest })
    }

    /// What was tried with either.
    pub fn and(mut self, other: Range) -> Range {
        for (name, b) in other.nets {
            let a = self.nets.entry(name).or_insert(b);
            *a = Span { low: a.low.min(b.low), high: a.high.max(b.high), amps: a.amps.zip(b.amps).map(|(a, b)| a.max(b)) };
        }
        Range { nets: self.nets, coldest: self.coldest.min(other.coldest), warmest: self.warmest.max(other.warmest) }
    }

    /// The supplies, for a person.
    pub fn words(&self) -> String {
        let mut out = format!("tried from {:.0} to {:.0} °C", self.coldest, self.warmest);
        for (name, s) in self.nets.iter().filter(|(_, s)| s.amps.is_some()) {
            let amps = format_si(s.amps.unwrap_or(0.0), Unit::Ampere);
            out += &format!(", {name} up to {} with {amps} taken from it", format_si(s.high, Unit::Volt));
        }
        out + "\n"
    }

    /// In words the first thing of `left`, which [`Range::beyond`] found; `place` stands before the name of a net.
    pub fn told(&self, left: &Range, place: &str) -> String {
        let (volts, amps) = (|v| format_si(v, Unit::Volt), |a| format_si(a, Unit::Ampere));
        let Some((name, n, was)) = left.nets.iter().find_map(|(name, n)| Some((name, n, self.nets.get(name)?))) else {
            let (here, tried) = ((left.coldest, left.warmest), (self.coldest, self.warmest));
            return format!(
                "it is {:.0} to {:.0} °C around {place}, which was tried from {:.0} to {:.0} °C",
                here.0, here.1, tried.0, tried.1
            );
        };
        match n.amps.zip(was.amps) {
            Some((n, was)) if n > was + was.abs() * AMPS_MORE.0 + AMPS_MORE.1 => {
                format!("{} are taken from {place}{name}, which was tried with {} at most", amps(n), amps(was))
            }
            _ => format!(
                "{place}{name} goes from {} to {}, and was tried from {} to {}",
                volts(n.low),
                volts(n.high),
                volts(was.low),
                volts(was.high)
            ),
        }
    }

    /// For [`crate::RunOptions::within`].
    pub fn within(&self, d: &Design) -> Vec<Within> {
        let more = |v: f64, (share, least): (f64, f64)| v.abs() * share + least;
        let of = |(net, n): (NetId, &Net)| {
            let s = self.nets.get(&n.name)?;
            let amps = s.amps.map_or(f64::MAX, |a| a + more(a, AMPS_MORE));
            Some(Within { net, low: s.low - more(s.low, VOLTS_MORE), high: s.high + more(s.high, VOLTS_MORE), amps })
        };
        d.nets.iter().enumerate().filter_map(of).collect()
    }

    /// Where a run leaves it first: when, s, and in words where and with what number.
    pub fn left(&self, d: &Design, sc: &Scenario, run: &SimReport) -> Option<(f64, String)> {
        let outside = |c: f64| c < self.coldest - CELSIUS_MORE || c > self.warmest + CELSIUS_MORE;
        let weather = ambients(sc)
            .find(|(_, c)| outside(*c))
            .map(|(at, c)| (at, format!("it is {c:.0} °C around it, and it was tried from {:.0} to {:.0} °C", self.coldest, self.warmest)));
        let circuit = run.nodes.iter().enumerate().filter_map(|(i, n)| {
            let left = n.tried.as_ref()?.left?;
            let name = &d.nets[left.net].name;
            let span = self.nets.get(name)?;
            let on = if run.nodes.len() > 1 { format!(" of device {i}") } else { String::new() };
            let (volts, amps) = (|v| format_si(v, Unit::Volt), |a| format_si(a, Unit::Ampere));
            let words = if left.taken {
                let tried = amps(span.amps.unwrap_or(0.0));
                format!("{} are taken from {name}{on}, and it was tried with {tried} at most", amps(left.number))
            } else {
                format!("{name}{on} is at {}, and it was tried from {} to {}", volts(left.number), volts(span.low), volts(span.high))
            };
            Some((left.at, words))
        });
        circuit.chain(weather).min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// What it is around the device, and since when, s.
fn ambients(sc: &Scenario) -> impl Iterator<Item = (f64, f64)> {
    let told = sc.steps.iter().filter_map(|s| if let Action::Ambient { celsius, .. } = s.action { Some((s.at, celsius)) } else { None });
    std::iter::once((0.0, sc.ambient_c)).chain(told)
}

/// Whether a controller may drive the net, and no other chip on its own: the last bits of what a converter of 24 bits sends are noise,
/// and with them how often its line turns.
fn firmware_turns(d: &Design, net: NetId) -> bool {
    let pins = &d.nets[net].pins;
    pins.iter().any(|p| d.is_mcu(p.part)) && !pins.iter().any(|p| !d.is_mcu(p.part) && d.def(p.part).pins[p.pin].kind == PinKind::Output)
}

/// Only what stands beside the device is on this net: an instrument says there what it measures, or it is told something.
fn beside(d: &Design, net: NetId) -> bool {
    let pins = &d.nets[net].pins;
    !d.is_zero(net) && !pins.is_empty() && pins.iter().all(|p| d.def(p.part).is_virtual())
}

/// How far numbers are apart that a converter or a text has told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Numbers {
    pub all: usize,
    pub different: usize,
    /// The largest difference: steps of a converter, or what the text counts in.
    pub most: f64,
}

impl Numbers {
    fn add(&mut self, a: f64, b: f64) {
        self.all += 1;
        self.different += usize::from(a != b);
        self.most = self.most.max((a - b).abs());
    }

    fn and(&mut self, other: Numbers) {
        self.all += other.all;
        self.different += other.different;
        self.most = self.most.max(other.most);
    }
}

/// What differs between a scenario in full and in the small form.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Apart {
    pub scenario: String,
    /// What has to be equal and is not, in words.
    pub wrong: Vec<String>,
    /// The most by which a line of text, a line of a part or a picture came earlier or later, s.
    pub late: f64,
    /// Of that what is more than allowed.
    too_late: f64,
    /// Average current of the supply, A.
    pub amps: f64,
    pub small_amps: f64,
    /// Promises about which the full run itself says now this and now that, by the moment at which all begins: neither kept nor broken.
    pub unsure: Vec<String>,
    /// What converters told, and the numbers in the texts.
    pub readings: Numbers,
    pub figures: Numbers,
    /// The same between the first full run and the others in full, if there were some.
    pub readings_in_full: Option<Numbers>,
    pub figures_in_full: Option<Numbers>,
    /// Of a board with a bridge, if there was more to compare than the first two runs without noise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measured>,
    /// Only [`Runs::beside`] shows that its numbers are those of the device.
    pub by_a_step: bool,
}

/// The same scenario as it may as well happen: whatever happens after its begin comes a little later, by each of [`LATER`]. Nothing if
/// nothing happens.
pub fn later(sc: &Scenario) -> Vec<Scenario> {
    LATER.into_iter().filter_map(|by| moved(sc, by)).collect()
}

fn moved(sc: &Scenario, seconds: f64) -> Option<Scenario> {
    let mut late = sc.clone();
    late.steps.iter_mut().filter(|s| s.at > 0.0).for_each(|s| s.at += seconds);
    late.steps.retain(|s| s.at < sc.duration);
    (late.steps != sc.steps).then_some(late)
}

/// All runs of one scenario. The full runs are the yardstick, and each that is missing is one the caller did without.
#[derive(Clone, Copy, Debug)]
pub struct Runs<'a> {
    pub full: &'a SimReport,
    pub small: &'a SimReport,
    /// In full with fine tolerances. This and `full` are both right, so it is enough to be the same as one.
    pub fine: Option<&'a SimReport>,
    /// Of [`later`], in full and in the small form.
    pub later: &'a [(SimReport, SimReport)],
    /// In full with fine tolerances at the same moments, each beside its pair, or none of them.
    pub later_fine: &'a [SimReport],
    /// In full, with every reading of a converter one step higher and one lower, see [`crate::RunOptions::beside`]: how far a number in a
    /// text may go with a step. They count for those numbers and for nothing else.
    pub beside: &'a [SimReport],
    /// Only of a board with a bridge, and there it has to be: what the numbers are compared by.
    pub quiet: Option<Quiet<'a>>,
}

/// Which numbers have to be the same, those of converters and what a text or a frame says of them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Which {
    All,
    /// Before the firmware lets a bridge pulse for the first time.
    BeforePulses,
    None,
}

/// What is compared.
#[derive(Clone, Copy, Debug)]
struct How<'a> {
    numbers: Which,
    /// Promises, moments, pictures, currents as well.
    rest: bool,
    beside: &'a [SimReport],
}
const EVERYTHING: How = How { numbers: Which::All, rest: true, beside: &[] };

/// Whether a controller of the device lets a bridge pulse. Noise that goes through the control of a motor makes other numbers of all that comes
/// after, and [`measure`] has another yardstick for them.
pub fn bridged(d: &Design) -> bool {
    !gates(d).is_empty()
}

/// Whether the small form does what the device does. If it is the same at the first moment, that is all. If not, the full runs show what
/// chance does: every number of each small run has to lie where those of the full runs lie, one step more at either end, and at each
/// moment everything else is the same as in full.
pub fn judged(d: &Design, runs: &Runs) -> Apart {
    if let Some(quiet) = &runs.quiet {
        let (words, numbers) = (words(d, runs), numbers(d, quiet));
        let wrong = numbers.wrong.into_iter().map(|w| "without noise, ".to_string() + &w);
        return Apart { wrong: words.wrong.into_iter().chain(wrong).collect(), measured: numbers.measured, ..words };
    }
    let without = judged_with(d, runs, EVERYTHING);
    if without.wrong.is_empty() || runs.beside.is_empty() {
        return without;
    }
    let with = judged_with(d, runs, How { beside: runs.beside, ..EVERYTHING });
    if with.wrong.is_empty() { Apart { by_a_step: true, ..with } } else { without }
}

/// The same but for the numbers, which [`Runs::quiet`] is there for.
pub fn words(d: &Design, runs: &Runs) -> Apart {
    judged_with(d, runs, How { numbers: Which::None, ..EVERYTHING })
}

fn judged_with(d: &Design, runs: &Runs, how: How) -> Apart {
    let first = against(d, runs.full, runs.small, &[], How { beside: &[], ..how });
    if first.wrong.is_empty() {
        return first;
    }
    let known: Vec<&SimReport> = runs.fine.into_iter().chain(runs.later.iter().map(|(full, _)| full)).chain(runs.later_fine).collect();
    let near = |full: &SimReport, small: &SimReport| {
        let others: Vec<&SimReport> = known.iter().copied().chain([runs.full]).filter(|r| !std::ptr::eq(*r, full)).collect();
        against(d, full, small, &others, how)
    };
    // Coarse and fine are both right, so it is enough to be the same as one.
    let either = |full: &SimReport, fine: Option<&SimReport>, small: &SimReport| {
        let coarse = near(full, small);
        let same = |a: &Apart| a.wrong.is_empty();
        if same(&coarse) { coarse } else { fine.map(|fine| near(fine, small)).filter(same).unwrap_or(coarse) }
    };
    let mut out = either(runs.full, runs.fine, runs.small);
    for (i, (full, small)) in runs.later.iter().enumerate() {
        let more = either(full, runs.later_fine.get(i), small);
        let when = LATER.get(i).map_or(String::new(), |t| format!("with all {} later, ", format_si(*t, Unit::Second)));
        out.wrong.extend(more.wrong.into_iter().map(|w| when.clone() + &w));
        out.late = out.late.max(more.late);
        out.readings.and(more.readings);
        out.figures.and(more.figures);
    }
    out
}

/// `full` and `small` are the same scenario, `others` more runs of it in full, among which numbers may lie.
pub fn apart(d: &Design, full: &SimReport, small: &SimReport, others: &[&SimReport]) -> Apart {
    against(d, full, small, others, EVERYTHING)
}

fn against(d: &Design, full: &SimReport, small: &SimReport, others: &[&SimReport], how: How) -> Apart {
    let mut out = Apart { scenario: full.scenario.clone(), ..Apart::default() };
    for (i, (a, b)) in full.checks.iter().zip(&small.checks).enumerate().filter(|_| how.rest) {
        if others.iter().any(|o| o.checks.get(i).is_some_and(|c| c.passed != a.passed)) {
            out.unsure.push(a.text.clone());
        } else if a.passed != b.passed {
            out.wrong.push(format!("`{}`: {} in full, {} in the small form", a.text, a.measured, b.measured));
        }
    }
    for (n, (a, b)) in full.nodes.iter().zip(&small.nodes).enumerate() {
        let others: Vec<&NodeReport> = others.iter().filter_map(|f| f.nodes.get(n)).collect();
        let beside: Vec<&NodeReport> = how.beside.iter().filter_map(|f| f.nodes.get(n)).collect();
        one(d, a, b, &others, &beside, how, &mut out);
    }
    if !others.is_empty() {
        let (mut readings, mut figures) = (Numbers::default(), Numbers::default());
        for (a, b) in others.iter().flat_map(|other| full.nodes.iter().zip(&other.nodes)) {
            told(a, b).iter().flat_map(|(_, pairs)| pairs).for_each(|p| readings.add(p.full.into(), p.small.into()));
            for (part, text) in &a.consoles {
                let other = figures_of(b.consoles.get(part).map_or("", String::as_str));
                figures_of(text).iter().zip(other).for_each(|(a, b)| figures.add(a.value, b.value));
            }
        }
        (out.readings_in_full, out.figures_in_full) = (Some(readings), Some(figures));
    }
    if out.too_late > 0.0 {
        out.wrong.push(format!("something comes {} earlier or later than in full", format_si(out.late, Unit::Second)));
    }
    out
}

impl Apart {
    /// The same at two times. `longer`: when the first line came that is not as long in both.
    fn came(&mut self, full: f64, small: f64, longer: Option<f64>) {
        let late = (full - small).abs();
        self.late = self.late.max(late);
        self.too_late = self.too_late.max(late - LATE - if longer.is_some_and(|t| full >= t) { TICK } else { 0.0 });
    }
}

/// One reading that both runs have.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pair {
    /// When the first run told it, s.
    at: f64,
    full: u32,
    small: u32,
    /// So many events were before it, and so many readings since the last of them.
    place: (usize, usize),
}

/// The events from which readings are counted anew: what the scenario changes at once outside, and what the firmware does to a bridge. The
/// small form is some microseconds ahead, and what begins there may fall into another beat of a count from the reset.
fn events(n: &NodeReport) -> Vec<(f64, EventKind)> {
    n.events.iter().filter(|e| !matches!(e.what, EventKind::Asked(_))).map(|e| (e.at, e.what)).collect()
}

/// When a bridge pulses for the first time, s.
fn pulses(n: &NodeReport) -> f64 {
    events(n).iter().find(|(_, e)| *e == EventKind::Pulses).map_or(f64::INFINITY, |(at, _)| *at)
}

/// How many of these events are the same from the first one on.
fn events_agree(a: &NodeReport, b: &NodeReport) -> usize {
    events(a).iter().zip(&events(b)).take_while(|(a, b)| a.1 == b.1).count()
}

/// What was told of a pin behind each event, first what came before all.
fn pieces(n: &NodeReport, pin: PinRef) -> Vec<&[(f64, u32)]> {
    let codes = n.readings.iter().find(|r| r.pin == pin).map_or(&[][..], |r| &r.codes);
    let mut cuts = vec![0];
    cuts.extend(events(n).iter().map(|(at, _)| codes.partition_point(|(told, _)| told < at)));
    cuts.push(codes.len());
    cuts.windows(2).map(|w| &codes[w[0]..w[1]]).collect()
}

/// Of each pin that a converter looked at the readings with the same place behind the same event.
fn told(a: &NodeReport, b: &NodeReport) -> Vec<(PinRef, Vec<Pair>)> {
    let same = events_agree(a, b);
    let of = |pin: PinRef| {
        let both = pieces(a, pin).into_iter().zip(pieces(b, pin)).take(same + 1).enumerate();
        both.flat_map(|(event, (a, b))| {
            a.iter().zip(b).enumerate().map(move |(i, (a, b))| Pair { at: a.0, full: a.1, small: b.1, place: (event, i) })
        })
        .collect()
    };
    a.readings.iter().map(|r| (r.pin, of(r.pin))).collect()
}

/// What the firmware does to the bridge, when, and how many readings of each pin it took since the scenario last did something, or since
/// the begin.
fn answers(n: &NodeReport) -> Vec<(f64, EventKind, Vec<usize>)> {
    let mut asked = f64::NEG_INFINITY;
    let mut all = Vec::new();
    for e in &n.events {
        if matches!(e.what, EventKind::Asked(_) | EventKind::Jolted(_)) {
            asked = e.at;
            continue;
        }
        let beats = n.readings.iter().map(|r| r.codes.iter().filter(|(at, _)| (asked..e.at).contains(at)).count()).collect();
        all.push((e.at, e.what, beats));
    }
    all
}

/// The events have to be the same ones in the same order, and the firmware answers the scenario after as many beats as in one full run.
fn events_apart(full: &NodeReport, small: &NodeReport, others: &[&NodeReport]) -> Option<String> {
    let name = |e: Option<&(f64, EventKind)>| match e {
        None => "nothing more happens".to_string(),
        Some((at, EventKind::Pulses)) => format!("the bridge begins to pulse at {at:.6} s"),
        Some((at, EventKind::Gates(high))) => format!("the gates of the bridge stay at {high:#b} from {at:.6} s on"),
        Some((at, EventKind::Asked(_) | EventKind::Jolted(_))) => format!("the scenario changes something at {at:.6} s"),
    };
    let (a, b, same) = (events(full), events(small), events_agree(full, small));
    if same < a.len().max(b.len()) {
        return Some(format!("{} in full, {} in the small form", name(a.get(same)), name(b.get(same))));
    }
    let (a, b, others) = (answers(full), answers(small), others.iter().map(|o| answers(o)).collect::<Vec<_>>());
    a.iter().zip(&b).enumerate().find_map(|(i, (a, b))| {
        let like =
            |o: &&Vec<(f64, EventKind, Vec<usize>)>| o.len() > i && o[..=i].iter().map(|e| e.1).eq(answers(full)[..=i].iter().map(|e| e.1));
        let all: Vec<&Vec<usize>> = others.iter().filter(like).map(|o| &o[i].2).chain([&a.2]).collect();
        let wrong = (0..b.2.len()).find(|pin| all.iter().all(|beats| beats.get(*pin) != Some(&b.2[*pin])))?;
        let range: BTreeSet<usize> = all.iter().filter_map(|beats| beats.get(wrong).copied()).collect();
        let range = range.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" or ");
        Some(format!("{} after {range} readings in full and after {} in the small form", name(Some(&(a.0, a.1))), b.2[wrong]))
    })
}

/// A number in a text, and what its last digit counts.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Figure {
    value: f64,
    step: f64,
}

/// A text without its numbers, and those: `-9.8` is one, a hyphen between words is none.
fn split(text: &str) -> (String, Vec<Figure>) {
    let (mut words, mut figures) = (String::new(), Vec::new());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let signed = matches!(c, '-' | '+') && !words.ends_with(|w: char| w.is_alphanumeric() || w == '#');
        let digits = &rest[usize::from(signed)..];
        let whole = digits.bytes().take_while(u8::is_ascii_digit).count();
        // The digits of a name such as `ch32v003` are part of it. A number that an `f64` does not hold to its last digit would be equal to its neighbours.
        if whole == 0 || whole > f64::DIGITS as usize || words.ends_with(char::is_alphabetic) {
            let next = if whole > 0 { usize::from(signed) + whole } else { c.len_utf8() };
            words += &rest[..next];
            rest = &rest[next..];
            continue;
        }
        let behind = digits[whole..].strip_prefix('.').map_or(0, |s| s.bytes().take_while(u8::is_ascii_digit).count());
        let end = usize::from(signed) + whole + if behind > 0 { behind + 1 } else { 0 };
        // Digits and a point are always a number.
        figures.extend(rest[..end].parse::<f64>().map(|value| Figure { value, step: (0..behind).fold(1.0, |s, _| s / 10.0) }));
        words.push('#');
        rest = &rest[end..];
    }
    (words, figures)
}

fn figures_of(text: &str) -> Vec<Figure> {
    split(text).1
}

/// Whether the numbers of a line lie where those of the full runs lie that say the same words there, and one last digit more.
fn figures_agree(full: &[Figure], small: &[Figure], others: &[Vec<Figure>]) -> bool {
    full.len() == small.len()
        && full.iter().zip(small).enumerate().all(|(i, (a, b))| {
            let all = others.iter().filter_map(|o| o.get(i)).chain([a]).map(|f| f.value);
            let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)));
            // A tenth of a tenth is none in binary.
            let step = a.step.max(b.step) * (1.0 + 1e-6);
            (low - step..=high + step).contains(&b.value)
        })
}

/// A frame of a bus as text, `181##1000F`: what comes before its data, and those. `None` for any other line.
fn frame(text: &str) -> Option<(&str, Vec<u8>)> {
    let (id, rest) = text.split_once('#')?;
    let hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    // With two marks there are flags before the data.
    let from = id.len() + 1 + if rest.starts_with('#') { 2 } else { 0 };
    let (head, data) = (text.get(..from)?, text.get(from..)?);
    if !hex(id) || !hex(data) || data.len() % 2 != 0 {
        return None;
    }
    Some((head, (0..data.len()).step_by(2).filter_map(|i| u8::from_str_radix(&data[i..i + 2], 16).ok()).collect()))
}

/// Whether two frames say the same but for numbers that hang on what a converter has read. A program sends them as bytes, and which are
/// numbers nobody says: what differs without a gap is taken for one, its lowest byte first, however many bits its sign has. It has to
/// lie where it lies in the full runs, and one step more. Of more than four bytes it is several, and their words are held one by one: as
/// one number the last of them would hide the others, or its sign would be all that counts.
fn frames_agree(full: &str, small: &str, others: &[&str]) -> bool {
    let (Some((head, a)), Some((other, b))) = (frame(full), frame(small)) else { return false };
    if head != other || a.len() != b.len() {
        return false;
    }
    let like = |text: &&str| frame(text).filter(|(h, o)| *h == head && o.len() == a.len()).map(|(_, o)| o);
    let others: Vec<Vec<u8>> = others.iter().filter_map(like).collect();
    let differs = |i: usize| a[i] != b[i] || others.iter().any(|o| o[i] != a[i]);
    let lies = |field: std::ops::Range<usize>| {
        let of = |x: &[u8]| x[field.clone()].iter().rev().fold(0u64, |n, b| n << 8 | u64::from(*b));
        // How far it is above that of `full`, over the end and round.
        let spare = 64 - 8 * field.len() as u32;
        let above = |x: &[u8]| (of(x).wrapping_sub(of(&a)) << spare) as i64 >> spare;
        let (low, high) = others.iter().map(|o| above(o)).fold((0, 0), |(low, high), v| (low.min(v), high.max(v)));
        (low.saturating_sub(1)..=high.saturating_add(1)).contains(&above(&b))
    };
    let mut i = 0;
    while i < a.len() {
        let long = (i..a.len()).take_while(|&j| differs(j)).count();
        let end = i + long;
        let alike = match long {
            0 => true,
            1..=4 => lies(i..end),
            _ => (i..end).step_by(2).all(|from| lies(from..end.min(from + 2))),
        };
        if !alike {
            return false;
        }
        i = end.max(i + 1);
    }
    true
}

/// Whether two lines that are not the same differ only by what a converter may have read otherwise. What is a frame is held byte by byte and never as
/// a text: one whose digits happen to be those of a decimal number is none.
fn lines_agree(full: &str, small: &str, others: &[String], steps: &[String]) -> bool {
    if frame(full).is_some() {
        return frames_agree(full, small, &others.iter().map(String::as_str).collect::<Vec<_>>());
    }
    let ((words, one), (other, two)) = (split(full), split(small));
    let alike: Vec<_> = others.iter().chain(steps).map(|m| split(m)).filter(|m| m.0 == words).map(|m| m.1).collect();
    words == other && figures_agree(&one, &two, &alike)
}

/// What the model of a part says is about the circuit, and no firmware reads it. The words are the same, and the numbers in it are held to
/// what holds for the current of a supply.
fn said_alike(a: &str, b: &str) -> bool {
    let ((words, a), (others, b)) = (split(a), split(b));
    let near = |a: f64, b: f64| (a - b).abs() <= AMPS * a.abs();
    words == others && a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a == b || near(a.value, b.value))
}

/// When the first line came that has not as many characters in both.
fn longer(full: &NodeReport, small: &NodeReport) -> Option<f64> {
    let of = |(part, text): (&String, &String)| {
        let other = small.consoles.get(part).map_or("", String::as_str);
        let i = text.lines().zip(other.lines()).position(|(a, b)| a.len() != b.len())?;
        full.lines.get(part)?.get(i).copied()
    };
    full.consoles.iter().filter_map(of).reduce(f64::min)
}

/// Whether the words of this part are its own: an instrument beside the device that feels volts and amperes and has no pin that hears
/// or reads anything, as a terminal has, whose words are those of the firmware.
fn speaks_for_itself(d: &Design, part: &str) -> bool {
    let def = d.part_by_path(part).map(|p| d.def(p));
    def.is_some_and(|def| def.is_virtual() && !def.pins.is_empty() && !def.pins.iter().any(has_cell))
}

fn one(d: &Design, full: &NodeReport, small: &NodeReport, others: &[&NodeReport], steps: &[&NodeReport], how: How, out: &mut Apart) {
    let first = readings(d, full, small, others, how.numbers, out);
    let pulses = pulses(full);
    let longer = longer(full, small);
    for (part, text) in &full.consoles {
        let own = speaks_for_itself(d, part);
        let other = small.consoles.get(part).map_or("", String::as_str);
        let times = [full, small].map(|n| n.lines.get(part).cloned().unwrap_or_default());
        times[0].iter().zip(&times[1]).filter(|_| how.rest).for_each(|(a, b)| out.came(*a, *b, longer));
        let (mut a, mut b) = (text.lines(), other.lines());
        let lines = |of: &[&NodeReport]| -> Vec<Vec<String>> {
            of.iter().map(|o| o.consoles.get(part).map_or("", String::as_str).lines().map(String::from).collect()).collect()
        };
        let (more, steps) = (lines(others), lines(steps));
        let mut line = 0;
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                break;
            }
            let (one, two) = (split(x.unwrap_or("")), split(y.unwrap_or("")));
            // A number may be another one only behind a converter that has told another one.
            let after = first.is_some_and(|t| times[0].get(line).is_some_and(|at| *at >= t));
            let here = |all: &'_ [Vec<String>]| all.iter().filter_map(|m| m.get(line).cloned()).collect::<Vec<String>>();
            let (more, steps) = (here(&more), here(&steps));
            let counts = match how.numbers {
                Which::All => true,
                Which::BeforePulses => times[0].get(line).is_some_and(|at| *at < pulses),
                Which::None => false,
            };
            line += 1;
            let alike = || x.and_then(frame).zip(y.and_then(frame)).is_some_and(|(a, b)| a.0 == b.0 && a.1.len() == b.1.len());
            if !counts && after && (one.0 == two.0 || alike()) {
                continue;
            }
            // An instrument that says words of its own sends no frames.
            let said = |x: &str| own && frame(x).is_none() && one.0 == two.0 && figures_agree(&one.1, &two.1, &[]);
            if !x.zip(y).is_some_and(|(x, y)| x == y || (after && lines_agree(x, y, &more, &steps)) || said(x)) {
                out.wrong.push(format!("{part} reads {:?} in full and {:?} in the small form", x.unwrap_or(""), y.unwrap_or("")));
                break;
            }
            one.1.iter().zip(&two.1).for_each(|(a, b)| out.figures.add(a.value, b.value));
        }
    }
    if !how.rest {
        return;
    }
    let line = |l: Option<&LogLine>| l.map_or("nothing more".to_string(), |l| format!("{}: {}", l.part, l.text));
    let most = full.log.len().max(small.log.len());
    if let Some(i) =
        (0..most).find(|&i| !full.log.get(i).zip(small.log.get(i)).is_some_and(|(a, b)| a.part == b.part && said_alike(&a.text, &b.text)))
    {
        out.wrong.push(format!("`{}` in full, `{}` in the small form", line(full.log.get(i)), line(small.log.get(i))));
    }
    full.log.iter().zip(&small.log).for_each(|(a, b)| out.came(a.at, b.at, longer));
    pictures(d, full, small, others, first, out);
    for (net, (a, b)) in full.nets.iter().zip(&small.nets).map(|(a, b)| (a.edges, b.edges)).enumerate() {
        if first.is_none() && a.abs_diff(b) > EDGES && firmware_turns(d, net) {
            out.wrong.push(format!("{} goes up and down {a} times in full and {b} times in the small form", d.nets[net].name));
        }
    }
    let (a, b) = (full.supply.avg_amps, small.supply.avg_amps);
    out.amps += a;
    out.small_amps += b;
    let amps = |a| format_si(a, Unit::Ampere);
    let other = |a: f64, b: f64| (a - b).abs() > (AMPS * a.abs()).max(LEAST_AMPS);
    if other(a, b) {
        out.wrong.push(format!("the supply gives {} in full and {} in the small form", amps(a), amps(b)));
    }
    for (net, (a, b)) in full.nets.iter().zip(&small.nets).enumerate().filter(|(net, _)| beside(d, *net)) {
        let most = a.held_min_volts.abs().max(a.held_max_volts.abs());
        if (a.avg_volts - b.avg_volts).abs() > SHOWN * most {
            let (name, a, b) = (&d.nets[net].name, a.avg_volts, b.avg_volts);
            out.wrong.push(format!("{name} is at {a:.4} V on the average in full and at {b:.4} V in the small form"));
        }
    }
    // Of a device that runs on its cells the supply gives nothing, and that would always be equal.
    for (a, b) in full.batteries.iter().zip(&small.batteries).filter(|(a, b)| other(a.amps, b.amps)) {
        out.wrong.push(format!("{} gives {} in full and {} in the small form", d.parts[a.part].path, amps(a.amps), amps(b.amps)));
    }
}

/// When the first converter told another number, s.
fn readings(d: &Design, full: &NodeReport, small: &NodeReport, others: &[&NodeReport], which: Which, out: &mut Apart) -> Option<f64> {
    if full.unread + small.unread > 0 {
        out.wrong.push("the converters told more numbers than are kept, so not all were compared".into());
    }
    out.wrong.extend(events_apart(full, small, others));
    let mut first: Option<f64> = None;
    let name = |pin: PinRef| format!("{}.{}", d.parts[pin.part].path, d.def(pin.part).pins[pin.pin].name);
    let before = events(full).iter().position(|(_, e)| *e == EventKind::Pulses).unwrap_or(usize::MAX);
    let others: Vec<(&NodeReport, usize)> = others.iter().map(|o| (*o, events_agree(full, o))).collect();
    for (pin, pairs) in told(full, small) {
        let others: Vec<_> = others.iter().map(|(o, same)| (pieces(o, pin), *same)).collect();
        pairs.iter().for_each(|p| out.readings.add(p.full.into(), p.small.into()));
        if let Some(p) = pairs.iter().find(|p| p.full != p.small) {
            first = Some(first.map_or(p.at, |t| t.min(p.at)));
        }
        let counts = |p: &&Pair| which == Which::All || (which == Which::BeforePulses && p.place.0 <= before);
        let wrong = pairs.iter().filter(counts).find(|p| {
            let (event, i) = p.place;
            let theirs = others.iter().filter(|(_, same)| event <= *same).filter_map(|(o, _)| Some(o.get(event)?.get(i)?.1));
            let all: Vec<u32> = theirs.chain([p.full]).collect();
            p.full.abs_diff(p.small) > 1 && (all.iter().all(|code| *code > p.small + 1) || all.iter().all(|code| code + 1 < p.small))
        });
        if let Some(Pair { at, full, small, .. }) = wrong {
            out.wrong.push(format!("the converter tells {full} of {} in full and {small} in the small form, at {at:.6} s", name(pin)));
        }
    }
    let counts = |n: &NodeReport| n.readings.iter().map(|r| (r.pin, r.codes.len())).collect::<Vec<_>>();
    let (a, b) = (counts(full), counts(small));
    if a.iter().map(|(pin, _)| pin).ne(b.iter().map(|(pin, _)| pin)) || a.iter().zip(&b).any(|(a, b)| a.1.abs_diff(b.1) > 1) {
        let all = |of: &[(PinRef, usize)]| of.iter().map(|(_, n)| n).sum::<usize>();
        out.wrong.push(format!("the converters told {} numbers in full and {} in the small form", all(&a), all(&b)));
    }
    first
}

/// What a display shows, as bytes, from each look on at which it was another picture.
struct Shown(Vec<(f64, Vec<u8>)>);

impl Shown {
    fn of(n: &NodeReport, part: usize) -> Shown {
        let mut all: Vec<_> = n.frames.iter().filter(|f| f.part == part).map(|f| (f.at, f.bytes().unwrap_or_default())).collect();
        all.dedup_by(|b, a| a.1 == b.1);
        Shown(all)
    }

    fn at(&self, t: f64) -> &[u8] {
        self.0.iter().rfind(|(at, _)| *at <= t + LOOK / 2.0).map_or(&[], |(_, p)| p)
    }

    /// Whether a picture may be what is shown here, seen up to one look earlier or later. In the middle of drawing it is made of the
    /// picture before and of the one behind, and how far the drawing is hangs on microseconds.
    fn agrees(&self, picture: &[u8], t: f64) -> bool {
        let near = [t - LOOK, t, t + LOOK].map(|t| self.at(t));
        near.contains(&picture) || (!picture.is_empty() && (0..picture.len()).all(|i| near.iter().any(|p| p.get(i) == Some(&picture[i]))))
    }

    fn ever(&self, picture: &[u8]) -> bool {
        self.0.iter().any(|(_, p)| p == picture)
    }
}

/// Both were looked at at the same times. A picture may be quite another one only behind the first number `since` that a converter has
/// told otherwise, and only if one of the full runs has shown it.
fn pictures(d: &Design, full: &NodeReport, small: &NodeReport, others: &[&NodeReport], since: Option<f64>, out: &mut Apart) {
    let mut parts: Vec<usize> = full.frames.iter().chain(&small.frames).map(|f| f.part).collect();
    parts.sort_unstable();
    parts.dedup();
    for part in parts {
        let (a, b, more) = (Shown::of(full, part), Shown::of(small, part), others.iter().map(|o| Shown::of(o, part)).collect::<Vec<_>>());
        let mut times: Vec<f64> = a.0.iter().chain(&b.0).map(|(at, _)| *at).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let known = |p: &[u8]| a.ever(p) || more.iter().any(|m| m.ever(p));
        let wrong = |t: f64| {
            let alike = a.agrees(b.at(t), t) && b.agrees(a.at(t), t);
            !alike && !(since.is_some_and(|first| t >= first) && known(b.at(t)))
        };
        if let Some(i) = times.iter().position(|t| wrong(*t)) {
            out.wrong.push(format!("picture {} of {}, at {:.3} s, is another one", i + 1, d.parts[part].path, times[i]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Figure, events_apart, figures_agree, frames_agree, lines_agree, said_alike, split, told};
    use nihilo_ir::{Event, EventKind, NodeReport, PinRef, Readings};

    #[test]
    fn numbers_of_a_text() {
        let all = |of: &[(f64, f64)]| of.iter().map(|&(value, step)| Figure { value, step }).collect::<Vec<_>>();
        assert_eq!(
            split("T=-9.8C G=0.5 a-3 ch32v003 5.1."),
            ("T=#C G=# a-# ch32v003 #.".into(), all(&[(-9.8, 0.1), (0.5, 0.1), (3.0, 1.0), (5.1, 0.1)]))
        );
        assert_eq!(split("- 10 in 3s, äh"), ("- # in #s, äh".into(), all(&[(10.0, 1.0), (3.0, 1.0)])));
    }

    #[test]
    fn numbers_lie_among_those_of_the_full_runs() {
        let of = |text| split(text).1;
        assert!(figures_agree(&of("T=0.3"), &of("T=0.2"), &[]));
        assert!(!figures_agree(&of("T=0.3"), &of("T=0.5"), &[]));
        assert!(figures_agree(&of("T=0.3"), &of("T=0.5"), &[of("T=0.4")]));
        assert!(!figures_agree(&of("T=0.3"), &of("T=0.1"), &[of("T=0.4")]));
    }

    /// 5 % is what the current of a supply may be off.
    #[test]
    fn what_a_model_says_of_the_circuit() {
        assert!(said_alike("the supply comes at 230 V/ms", "the supply comes at 234 V/ms"));
        assert!(!said_alike("the supply comes at 230 V/ms", "the supply comes at 245 V/ms"));
        assert!(!said_alike("the supply comes at 230 V/ms", "the supply goes at 230 V/ms"));
        assert!(!said_alike("5 of 24 pulses", "6 of 24 pulses"));
    }

    #[test]
    fn numbers_in_a_frame() {
        // Up and down over a byte, and around nothing; two are too many.
        assert!(frames_agree("181##1FF00", "181##10001", &[]));
        assert!(frames_agree("181##1FFFF12", "181##1000012", &[]));
        assert!(!frames_agree("181##11F00", "181##12100", &[]));
        assert!(!frames_agree("181##11F", "182##11F", &[]));
        assert!(!frames_agree("181##11F", "181##11F00", &[]));
        assert!(!frames_agree("ready", "ready ", &[]));
        // Among two full runs, but not at the other side of the first.
        assert!(frames_agree("181##11F00", "181##12200", &["181##12100"]));
        assert!(!frames_agree("181##11F00", "181##11D00", &["181##12100"]));
        assert!(!frames_agree("181##11F00", "181##12200", &["182##12100"]));
    }

    /// 24.00 V and 24.02 V in the first frame of a joint, as its bus showed it. The first thirty digits behind the marks are those of a decimal number, of
    /// which an `f64` holds sixteen: both were equal, whatever the voltage was.
    #[test]
    fn a_frame_without_letters_is_no_number() {
        let frame = |volts: &str| format!("181##100000000000000000000{volts}0900190A01");
        assert_eq!(split(&frame("60")).1, split("181").1, "the rest is words");
        let others = [frame("60"), frame("5F")];
        assert!(lines_agree(&frame("60"), &frame("61"), &others, &[]));
        assert!(!lines_agree(&frame("60"), &frame("62"), &others, &[]));
        // As a number with four digits 1599 lies between 1001 and 2001, as two bytes, the lowest first, it does not.
        assert!(!lines_agree("181##11001", "181##11599", &["181##12001".into()], &[]));
        // The same for a text.
        assert!(!lines_agree("id 12345678901234567890", "id 12345678901234567891", &[], &[]));
        assert!(lines_agree("at 123456789012345", "at 123456789012346", &[], &[]));
    }

    /// Four bytes of a position and two of a speed that go through zero together. The sign of the speed is no part of the position, and does
    /// not hide how far off that is, nor how far off it is itself.
    #[test]
    fn numbers_beside_each_other_in_a_frame() {
        let (full, others) = ("181##1E9FFFFFFFDFF", ["181##10B0000000000", "181##10D0000000100", "181##1170000000100"]);
        assert!(frames_agree(full, "181##1E9FFFFFF0000", &others));
        assert!(frames_agree(full, "181##10B000000FDFF", &others));
        assert!(!frames_agree(full, "181##1E6FFFFFFFDFF", &others), "26 below, where the lowest is 23 below");
        assert!(!frames_agree(full, "181##1E9FFFFFFFBFF", &others));
        assert!(!frames_agree(full, "181##1590000000000", &others));
        assert!(!frames_agree(full, "181##1170000000300", &others));
    }

    const PIN: PinRef = PinRef { part: 0, pin: 0 };

    /// A reading every 50 us from `from` on, 100 and from `begins` on 10 more each time; a key at 1 ms.
    fn control(from: f64, begins: usize) -> NodeReport {
        let at = |i: usize| from + i as f64 * 50e-6;
        let code = |i: usize| 100 + 10 * (i + 1).saturating_sub(begins) as u32;
        let asked = Event { at: 1e-3, what: EventKind::Asked(7) };
        NodeReport {
            readings: vec![Readings { pin: PIN, codes: (0..100).map(|i| (at(i), code(i))).collect() }],
            events: vec![asked, Event { at: at(begins) - 1e-6, what: EventKind::Pulses }],
            ..NodeReport::default()
        }
    }

    #[test]
    fn readings_are_counted_from_the_last_event() {
        let (full, ahead) = (control(20e-6, 40), control(-3e-6 + 50e-6, 39));
        let pairs = |b: &NodeReport| told(&full, b).remove(0).1;
        assert!(pairs(&ahead).iter().all(|p| p.full == p.small), "the same turn, one beat earlier since the reset");
        assert_eq!(pairs(&ahead).len(), 39 + 60);
        // Nothing is excused by its neighbour.
        let mut skewed = ahead.clone();
        skewed.events[1].at += 50e-6;
        assert!(pairs(&skewed).iter().any(|p| p.full.abs_diff(p.small) == 10));
    }

    #[test]
    fn the_firmware_answers_after_as_many_beats() {
        let full = control(20e-6, 40);
        // 20 readings lie between the key and the turn, 21 if the count began 23 us later.
        let (same, late) = (control(-3e-6, 40), control(20e-6, 42));
        assert_eq!(events_apart(&full, &control(20e-6, 40), &[]), None);
        assert!(events_apart(&full, &late, &[]).is_some_and(|w| w.contains("after 20 readings in full and after 22")), "two beats late");
        assert!(events_apart(&full, &same, &[]).is_some());
        assert_eq!(events_apart(&full, &same, &[&control(47e-6, 39), &same.clone()]), None);
        let mut other = full.clone();
        other.events[1].what = EventKind::Gates(0);
        assert!(events_apart(&full, &other, &[]).is_some_and(|w| w.contains("begins to pulse")));
        other.events.pop();
        assert!(events_apart(&full, &other, &[]).is_some_and(|w| w.contains("nothing more")));
    }
}
