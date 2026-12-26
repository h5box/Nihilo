//! The small form of a board: its firmware as it is flashed, its plugs, and what people see and hear of it.
//!
//! The program makes it out of any board by itself, and it is worth nothing before every scenario of the board has been
//! played with it and in full: [`Apart`] is what differs.

use crate::Within;
use crate::build::{Image, build_small};
use crate::firmware::Firmware;
use nihilo_ir::{
    Action, Design, Diag, Diags, ElementKind, LogLine, Net, NetId, NodeReport, Part, PinKind, PinRef, Scenario, SimReport, Unit, format_si,
};
use nihilo_lang::Project;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Share by which the current of the supply may differ.
pub const AMPS: f64 = 0.05;
/// Seconds by which something may come earlier or later: less than a person sees or hears, and less than a turn of a loop that
/// waits for a message.
pub const LATE: f64 = 1e-3;
/// Seconds more from the first line on that is a character longer or shorter, as `-10.0` is than `-9.8`: a program that waits for
/// the end of it goes on with another tick of its clock, of 1 ms.
pub const TICK: f64 = 1e-3;
/// Seconds between two looks at the displays. A picture may come one look earlier or later.
pub const LOOK: f64 = 0.02;
/// By so many edges a net may differ: the last pulse may lie at both sides of the end.
const EDGES: u64 = 2;
/// Amperes that nobody misses: what a board takes that sleeps.
const LEAST_AMPS: f64 = 1e-6;

/// Firmware and simulator, the circuit in its small form.
pub fn build(p: &Project, d: &Design, firmware: &[Firmware]) -> Result<Image, Diags> {
    let lacking: Diags = Diags(lacks(d));
    if lacking.has_errors() { Err(lacking) } else { build_small(p, d, firmware) }
}

/// Parts for which there is no rule.
fn lacks(d: &Design) -> Vec<Diag> {
    let unknown = |k: ElementKind| matches!(k, ElementKind::Bridge | ElementKind::Pmsm | ElementKind::Dcmotor);
    let of = |part: &Part| {
        let e = part.elements.iter().find(|e| unknown(e.kind))?;
        let what = if e.kind == ElementKind::Bridge { "a bridge" } else { "a motor" };
        let why = format!("the small form does not know {what} yet, and `{}` has one", part.path);
        Some(Diag::error("S042", why).help("this device can only be played in full, with `nihilo sim`"))
    };
    d.parts.iter().filter_map(of).collect()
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
        let ambients = runs.iter().filter_map(|r| d.scenarios.iter().find(|sc| sc.name == r.scenario)).flat_map(ambients);
        let (coldest, warmest) = ambients.map(|(_, c)| (c, c)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let is_outside = |n: &Net| n.pins.iter().any(|p| !d.def(p.part).on_board());
        let outside: BTreeSet<NetId> = (0..d.nets.len()).filter(|i| is_outside(&d.nets[*i])).collect();
        let mut nets: BTreeMap<String, Span> = BTreeMap::new();
        for n in runs.iter().flat_map(|r| &r.nodes) {
            let taken: BTreeMap<NetId, f64> = n.tried.iter().flat_map(|t| t.amps.iter().copied()).collect();
            for net in outside.iter().copied().chain(taken.keys().copied()).collect::<BTreeSet<_>>() {
                let (seen, amps) = (&n.nets[net], taken.get(&net).copied());
                let span = nets.entry(d.nets[net].name.clone()).or_insert(Span { low: seen.min_volts, high: seen.max_volts, amps });
                span.low = span.low.min(seen.min_volts);
                span.high = span.high.max(seen.max_volts);
                span.amps = span.amps.zip(amps).map(|(a, b)| a.max(b));
            }
        }
        Some(Range { nets, coldest, warmest })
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
    /// What converters told, and the numbers in the texts.
    pub readings: Numbers,
    pub figures: Numbers,
    /// The same between the full run with coarse and the one with fine tolerances, if that was there.
    pub readings_in_full: Option<Numbers>,
    pub figures_in_full: Option<Numbers>,
}

/// `full` and `small` are the same scenario. `fine` is the full run with fine tolerances: where two voltages lie at both sides of the
/// edge between two steps of a converter it tells numbers that are one apart, however near they are, and where the full runs differ
/// among themselves by more, so may the small form. Without `fine` one step is all.
pub fn apart(d: &Design, full: &SimReport, small: &SimReport, fine: Option<&SimReport>) -> Apart {
    let mut out = Apart { scenario: full.scenario.clone(), ..Apart::default() };
    for (a, b) in full.checks.iter().zip(&small.checks).filter(|(a, b)| a.passed != b.passed) {
        out.wrong.push(format!("`{}`: {} in full, {} in the small form", a.text, a.measured, b.measured));
    }
    for (n, (a, b)) in full.nodes.iter().zip(&small.nodes).enumerate() {
        one(d, a, b, fine.and_then(|f| f.nodes.get(n)), &mut out);
    }
    if let Some(fine) = fine {
        let (mut readings, mut figures) = (Numbers::default(), Numbers::default());
        for (a, b) in full.nodes.iter().zip(&fine.nodes) {
            told(a, b).iter().flat_map(|(_, pairs)| pairs).for_each(|(_, a, b)| readings.add((*a).into(), (*b).into()));
            for (part, text) in &a.consoles {
                figures_of(text)
                    .iter()
                    .zip(figures_of(b.consoles.get(part).map_or("", String::as_str)))
                    .for_each(|(a, b)| figures.add(*a, b));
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

/// Of each pin that a converter looked at the numbers of both runs in their order, with the time of the first.
type Told = Vec<(PinRef, Vec<(f64, u32, u32)>)>;

fn told(a: &NodeReport, b: &NodeReport) -> Told {
    let other = |pin: PinRef| b.readings.iter().find(|r| r.pin == pin).map_or(&[][..], |r| &r.codes);
    a.readings.iter().map(|r| (r.pin, r.codes.iter().zip(other(r.pin)).map(|((at, a), (_, b))| (*at, *a, *b)).collect())).collect()
}

/// A text without its numbers, and those: `-9.8` is one, a hyphen between words is none.
fn split(text: &str) -> (String, Vec<f64>) {
    let (mut words, mut figures) = (String::new(), Vec::new());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let signed = matches!(c, '-' | '+') && !words.ends_with(|w: char| w.is_alphanumeric() || w == '#');
        let digits = &rest[usize::from(signed)..];
        let whole = digits.bytes().take_while(u8::is_ascii_digit).count();
        // The digits of a name such as `ch32v003` are part of it.
        if whole == 0 || words.ends_with(char::is_alphabetic) {
            let next = if whole > 0 { usize::from(signed) + whole } else { c.len_utf8() };
            words += &rest[..next];
            rest = &rest[next..];
            continue;
        }
        let behind = digits[whole..].strip_prefix('.').map_or(0, |s| s.bytes().take_while(u8::is_ascii_digit).count());
        let end = usize::from(signed) + whole + if behind > 0 { behind + 1 } else { 0 };
        // Digits and a point are always a number.
        figures.extend(rest[..end].parse::<f64>());
        words.push('#');
        rest = &rest[end..];
    }
    (words, figures)
}

fn figures_of(text: &str) -> Vec<f64> {
    split(text).1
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

fn one(d: &Design, full: &NodeReport, small: &NodeReport, fine: Option<&NodeReport>, out: &mut Apart) {
    let first = readings(d, full, small, fine, out);
    let longer = longer(full, small);
    for (part, text) in &full.consoles {
        let other = small.consoles.get(part).map_or("", String::as_str);
        let times = [full, small].map(|n| n.lines.get(part).cloned().unwrap_or_default());
        times[0].iter().zip(&times[1]).for_each(|(a, b)| out.came(*a, *b, longer));
        let (mut a, mut b) = (text.lines(), other.lines());
        let mut line = 0;
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                break;
            }
            let (one, two) = (split(x.unwrap_or("")), split(y.unwrap_or("")));
            // A number may be another one only behind a converter that has told another one.
            let after = first.is_some_and(|t| times[0].get(line).is_some_and(|at| *at >= t));
            if x.is_none() || y.is_none() || one.0 != two.0 || (one.1 != two.1 && !after) {
                out.wrong.push(format!("{part} reads {:?} in full and {:?} in the small form", x.unwrap_or(""), y.unwrap_or("")));
                break;
            }
            one.1.iter().zip(&two.1).for_each(|(a, b)| out.figures.add(*a, *b));
            line += 1;
        }
    }
    let said = |n: &NodeReport| n.log.iter().map(|l: &LogLine| (l.part.clone(), l.text.clone())).collect::<Vec<_>>();
    let (a, b) = (said(full), said(small));
    if let Some(i) = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)) {
        let line = |l: Option<&(String, String)>| l.map_or("nothing more".to_string(), |(part, text)| format!("{part}: {text}"));
        out.wrong.push(format!("`{}` in full, `{}` in the small form", line(a.get(i)), line(b.get(i))));
    }
    full.log.iter().zip(&small.log).for_each(|(a, b)| out.came(a.at, b.at, longer));
    pictures(d, full, small, fine, first, out);
    for (net, (a, b)) in full.nets.iter().zip(&small.nets).map(|(a, b)| (a.edges, b.edges)).enumerate() {
        if first.is_none() && a.abs_diff(b) > EDGES && firmware_turns(d, net) {
            out.wrong.push(format!("{} goes up and down {a} times in full and {b} times in the small form", d.nets[net].name));
        }
    }
    let (a, b) = (full.supply.avg_amps, small.supply.avg_amps);
    out.amps += a;
    out.small_amps += b;
    if (a - b).abs() > (AMPS * a.abs()).max(LEAST_AMPS) {
        out.wrong.push(format!("the supply gives {a:.4} A in full and {b:.4} A in the small form"));
    }
}

/// When the first converter told another number, s.
fn readings(d: &Design, full: &NodeReport, small: &NodeReport, fine: Option<&NodeReport>, out: &mut Apart) -> Option<f64> {
    if full.unread + small.unread > 0 {
        out.wrong.push("the converters told more numbers than are kept, so not all were compared".into());
    }
    let mut first: Option<f64> = None;
    let among = fine.map(|f| told(full, f)).unwrap_or_default();
    let name = |pin: PinRef| format!("{}.{}", d.parts[pin.part].path, d.def(pin.part).pins[pin.pin].name);
    for (pin, pairs) in told(full, small) {
        let own = among.iter().find(|(p, _)| *p == pin).map(|(_, own)| own.iter().map(|(_, a, b)| a.abs_diff(*b)).max().unwrap_or(0));
        let most = own.unwrap_or(0).max(1);
        for (_, a, b) in &pairs {
            out.readings.add((*a).into(), (*b).into());
        }
        if let Some((at, ..)) = pairs.iter().find(|(_, a, b)| a != b) {
            first = Some(first.map_or(*at, |t| t.min(*at)));
        }
        if let Some((at, a, b)) = pairs.iter().find(|(_, a, b)| a.abs_diff(*b) > most) {
            out.wrong.push(format!("the converter tells {a} of {} in full and {b} in the small form, at {at:.6} s", name(pin)));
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
fn pictures(d: &Design, full: &NodeReport, small: &NodeReport, fine: Option<&NodeReport>, since: Option<f64>, out: &mut Apart) {
    let mut parts: Vec<usize> = full.frames.iter().chain(&small.frames).map(|f| f.part).collect();
    parts.sort_unstable();
    parts.dedup();
    for part in parts {
        let (a, b, more) = (Shown::of(full, part), Shown::of(small, part), fine.map(|f| Shown::of(f, part)));
        let mut times: Vec<f64> = a.0.iter().chain(&b.0).map(|(at, _)| *at).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let known = |p: &[u8]| a.ever(p) || more.as_ref().is_some_and(|m| m.ever(p));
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
    use super::split;

    #[test]
    fn numbers_of_a_text() {
        assert_eq!(split("T=-9.8C G=0.5 a-3 ch32v003 5.1."), ("T=#C G=# a-# ch32v003 #.".into(), vec![-9.8, 0.5, 3.0, 5.1]));
        assert_eq!(split("- 10 in 3s, äh"), ("- # in #s, äh".into(), vec![10.0, 3.0]));
    }
}
