//! Runs as a person follows them: what happened when, what the displays showed,
//! what was said on the serial line, and the signals behind it.

use super::Scene;
use super::pack::blob;
use super::shapes::light_colour;
use super::waves::{self, Edge, Eye, Levels, Packed, edges, edges_of};
use crate::picture;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
pub struct Run<'a> {
    pub name: &'a str,
    pub seconds: f64,
    pub passed: bool,
    pub fidelity: Fidelity,
    pub ambient_c: Option<f64>,
    pub events: Vec<Event<'a>>,
    pub promises: Vec<Promise<'a>>,
    pub devices: Vec<DeviceRun<'a>>,
}

/// Something the scenario does to the device.
#[derive(Serialize)]
pub struct Event<'a> {
    pub at: f64,
    pub device: Option<usize>,
    #[serde(flatten)]
    pub action: &'a Action,
    /// Of the value that is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// What the package says the value means, where it is set for the first time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brief: Option<&'a str>,
    /// What is sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Serialize)]
pub struct Promise<'a> {
    /// As written in the source.
    pub text: &'a str,
    pub device: usize,
    pub passed: bool,
    pub measured: &'a str,
    pub at: Option<f64>,
    /// The same as data, for a sentence in the reader's language.
    pub what: Option<&'a Expectation>,
}

/// What happened in one of the devices of a run.
#[derive(Serialize)]
pub struct DeviceRun<'a> {
    pub supply: SupplyUse,
    pub firmware: &'a [FirmwareUse],
    pub log: &'a [LogLine],
    pub consoles: Vec<Console<'a>>,
    pub films: Vec<Film>,
    pub lights: Vec<Glow>,
    pub waves: Vec<Packed>,
    /// Where long waves are complete, seconds. Empty when all are.
    pub windows: Vec<(f64, f64)>,
    pub looks: Vec<Look<'a>>,
}

#[derive(Serialize)]
pub struct Console<'a> {
    pub part: &'a str,
    pub text: &'a str,
    /// When the last character of each line was complete. None when nobody
    /// recorded it.
    pub at: Option<&'a [f64]>,
}

/// Pictures of one display.
#[derive(Serialize)]
pub struct Film {
    pub part: PartId,
    pub width: u32,
    pub height: u32,
    /// Bits a pixel takes: 1, 8 (grey) or 24.
    pub bits: u32,
    pub at: Vec<f64>,
    /// All pictures one after the other, each as difference to the one before.
    pub data: String,
    /// Only every so many pictures are here.
    pub every: usize,
}

/// Colours of one light.
#[derive(Serialize)]
pub struct Glow {
    pub part: PartId,
    pub at: Vec<f64>,
    pub colours: Vec<String>,
    /// Worked out from the voltage across it.
    pub derived: bool,
}

/// A stretch of time worth a close look.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Look<'a> {
    pub what: Why,
    pub name: &'a str,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Start,
    Bus,
    Serial,
    Step,
    Broken,
    Fault,
}

/// Bytes that pictures may take before compression, for each display of a run.
const FILM_BYTES: usize = 24_000_000;
/// Stretches of time to look at closely, per device and run.
const LOOKS: usize = 10;

pub fn runs<'a>(s: &Scene<'a>) -> Vec<Run<'a>> {
    let lengths: Vec<usize> = s.runs.iter().flat_map(|r| &r.nodes).flat_map(|n| &n.waves).map(|w| w.points.len()).collect();
    let most = waves::share(&lengths, waves::POINTS);
    s.runs.iter().map(|r| run(s.design, r, most)).collect()
}

fn run<'a>(d: &'a Design, r: &'a SimReport, most: usize) -> Run<'a> {
    let sc = d.scenarios.iter().find(|s| s.name == r.scenario);
    let mut told = BTreeSet::new();
    let event = |s: &'a Step| {
        let (set, new) = match &s.action {
            Action::Set { part, stimulus, .. } | Action::Pulse { part, stimulus, .. } => {
                (d.def(*part).stimuli.iter().find(|x| x.name == *stimulus), told.insert((*part, stimulus)))
            }
            _ => (None, false),
        };
        let text = match &s.action {
            Action::Send { part, bytes } if !d.def(*part).is_virtual() => Some(format!("{} bytes", bytes.len())),
            Action::Send { bytes, .. } => Some(String::from_utf8_lossy(bytes).into_owned()),
            _ => None,
        };
        Event {
            at: s.at,
            device: s.node,
            action: &s.action,
            unit: set.map(|x| x.default.unit),
            brief: set.filter(|x| new && !x.brief.is_empty()).map(|x| x.brief.as_str()),
            text,
        }
    };
    // The same promise may be made to several devices.
    let what = |text: &str| sc.and_then(|s| s.expects.iter().find(|e| e.text == text)).map(|e| &e.check);
    let promise = |c: &'a CheckResult| Promise {
        text: &c.text,
        device: c.node,
        passed: c.passed,
        measured: &c.measured,
        at: c.at,
        what: what(&c.text),
    };
    Run {
        name: &r.scenario,
        seconds: r.seconds,
        passed: r.passed,
        fidelity: r.fidelity,
        ambient_c: sc.map(|s| s.ambient_c),
        events: sc.map(|s| s.steps.iter().map(event).collect()).unwrap_or_default(),
        promises: r.checks.iter().map(promise).collect(),
        devices: r.nodes.iter().enumerate().map(|(i, n)| device(d, r, sc, i, n, most)).collect(),
    }
}

fn device<'a>(d: &'a Design, r: &'a SimReport, sc: Option<&'a Scenario>, index: usize, n: &'a NodeReport, most: usize) -> DeviceRun<'a> {
    let looks = looks(d, r, sc, index, n);
    let moments: Vec<f64> = looks.iter().map(|l| l.at).collect();
    let (packed, windows) = waves::pack(&n.waves, &moments, most);
    DeviceRun {
        supply: n.supply,
        firmware: &n.firmware,
        log: &n.log,
        consoles: n.consoles.iter().map(|(part, text)| console(part, text, n.lines.get(part))).collect(),
        films: films(&n.frames),
        lights: lights(d, n),
        waves: packed,
        windows,
        looks,
    }
}

fn looks<'a>(d: &'a Design, r: &'a SimReport, sc: Option<&'a Scenario>, index: usize, n: &'a NodeReport) -> Vec<Look<'a>> {
    let around = |what, name, at: f64| Look { what, name, at, from: (at - 0.05).max(0.0), to: (at + 0.05).min(r.seconds) };
    let settled = n.nets.iter().filter_map(|x| x.settled_at).fold(0.0, f64::max);
    let mut out = vec![Look { what: Why::Start, name: "", at: 0.0, from: 0.0, to: (2.0 * settled).max(0.02).min(r.seconds) }];
    for x in wires(d) {
        let (what, name) = match x.role {
            Role::BusData | Role::BusClock => (Why::Bus, x.name),
            Role::SerialOut | Role::SerialIn => (Why::Serial, x.name),
            _ => continue,
        };
        if out.iter().any(|l| l.what == what && l.name == name) {
            continue;
        }
        let Some((w, levels)) = n.waves.iter().find(|w| w.net == x.net).zip(levels(d, x.net)) else { continue };
        let seen = edges_of(w, levels);
        // As long as the first message, but no more than one can make out.
        let burst = seen.windows(2).take(60).take_while(|p| p[1].at - p[0].at < 1e-3).last().map(|p| p[1].at);
        if let (Some(first), Some(last)) = (seen.first(), burst) {
            let rim = 0.05 * (last - first.at);
            out.push(Look { what, name, at: first.at, from: (first.at - rim).max(0.0), to: last + rim });
        }
    }
    for c in r.checks.iter().filter(|c| !c.passed && c.node == index) {
        out.extend(c.at.map(|at| around(Why::Broken, &c.text, at)));
    }
    for l in n.log.iter().filter(|l| l.fault) {
        out.push(around(Why::Fault, &l.part, l.at));
    }
    for s in sc.iter().flat_map(|s| &s.steps).filter(|s| s.node.is_none_or(|n| n == index)) {
        let name = match &s.action {
            Action::Set { part, .. } | Action::Pulse { part, .. } | Action::Send { part, .. } | Action::Hang { part } => {
                &d.parts[*part].path
            }
            Action::Ambient { .. } => "",
        };
        out.push(around(Why::Step, name, s.at));
    }
    out.truncate(LOOKS);
    out
}

fn console<'a>(part: &'a str, text: &'a str, at: Option<&'a Vec<f64>>) -> Console<'a> {
    let lines = text.split_inclusive('\n').count();
    Console { part, text, at: at.filter(|at| at.len() == lines).map(Vec::as_slice) }
}

fn films(frames: &[Frame]) -> Vec<Film> {
    let mut by_part: BTreeMap<PartId, Vec<&Frame>> = BTreeMap::new();
    for f in frames.iter().filter(|f| picture::is_picture(f)) {
        by_part.entry(f.part).or_default().push(f);
    }
    by_part.into_values().filter_map(|all| film(&all)).collect()
}

fn film(all: &[&Frame]) -> Option<Film> {
    let first = all.first()?;
    let shape = (first.width, first.height, first.channels);
    let mut seen: Vec<(f64, Vec<u8>)> =
        all.iter().filter(|f| (f.width, f.height, f.channels) == shape).filter_map(|f| Some((f.at, f.bytes()?))).collect();
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    seen.dedup_by(|b, a| a.1 == b.1);
    let every = (seen.len() * seen.first()?.1.len()).div_ceil(FILM_BYTES);
    let last = seen.len() - 1;
    let seen: Vec<(f64, Vec<u8>)> = seen.into_iter().enumerate().filter(|(i, _)| i % every == 0 || *i == last).map(|(_, x)| x).collect();
    let bits = match first.channels {
        3 => 24,
        _ if seen.iter().all(|(_, p)| p.iter().all(|v| *v == 0 || *v == 255)) => 1,
        _ => 8,
    };
    let mut data: Vec<u8> = Vec::new();
    let mut before: Vec<u8> = Vec::new();
    for (_, pixels) in &seen {
        let now = if bits == 1 { packed(pixels) } else { pixels.clone() };
        data.extend(now.iter().enumerate().map(|(i, v)| v ^ before.get(i).copied().unwrap_or(0)));
        before = now;
    }
    let at = seen.iter().map(|x| x.0).collect();
    Some(Film { part: first.part, width: first.width, height: first.height, bits, at, data: blob(&data), every })
}

/// Eight pixels a byte, the first in the highest bit.
fn packed(pixels: &[u8]) -> Vec<u8> {
    pixels.chunks(8).map(|c| c.iter().enumerate().fold(0, |b, (i, v)| b | (v & 0x80) >> i)).collect()
}

/// Lights that said what they look like, and simple ones whose voltage was
/// recorded.
fn lights(d: &Design, n: &NodeReport) -> Vec<Glow> {
    let mut out: Vec<Glow> = Vec::new();
    for (part, _) in d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Led) {
        let mut seen: Vec<(f64, String)> = (n.frames.iter())
            .filter(|f| f.part == part && !picture::is_picture(f))
            .filter_map(|f| Some((f.at, on_screen(picture::light(f)?.0.map(|v| f64::from(v) / 255.0)))))
            .collect();
        seen.sort_by(|a, b| a.0.total_cmp(&b.0));
        let derived = seen.is_empty();
        if derived {
            seen = shine(d, part, &n.waves).unwrap_or_default();
        }
        seen.dedup_by(|b, a| a.1 == b.1);
        if !seen.is_empty() {
            let (at, colours) = seen.into_iter().unzip();
            out.push(Glow { part, at, colours, derived });
        }
    }
    out
}

/// What a screen has to show for shares of red, green and blue light: its numbers are steps
/// that look alike, not shares. A lamp with 14 of 255 is dim, a dot with 14 of 255 is black.
fn on_screen(light: [f64; 3]) -> String {
    let step = |v: f64| if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf_(1.0 / 2.4) - 0.055 };
    Rgb(light.map(|v| (255.0 * step(v)).round() as u8)).to_string()
}

/// The share of light that a number of a screen stands for.
fn light_of(number: u8) -> f64 {
    let v = f64::from(number) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf_(2.4) }
}

/// Across every diode that shines visibly while current flows.
const LIT: Levels = Levels { low: 1.2, high: 1.5 };
/// Faster changes than this blur.
const BLUR_SECONDS: f64 = 0.02;

fn shine(d: &Design, part: PartId, waves: &[Wave]) -> Option<Vec<(f64, String)>> {
    let diode = d.parts[part].elements.iter().find(|e| e.kind == ElementKind::Diode)?;
    let net = |i: usize| if let Node::Pin(pin) = diode.nodes[i] { d.parts[part].pins[pin] } else { None };
    let volts = |i: usize| {
        let net = net(i)?;
        if net == d.ground { Some(Wave::new(net, vec![(0.0, 0.0)])) } else { waves.iter().find(|w| w.net == net).cloned() }
    };
    let (plus, minus) = (volts(0)?, volts(1)?);
    let across = difference(&plus.points, &minus.points);
    let end = across.last()?.0;
    // Pulses shine as long as the truth, but only whole ones.
    let step = [&plus, &minus].iter().filter_map(|w| w.pulses.as_ref()).map(|p| p.step).fold(0.0, f64::max);
    let blur = if step > 0.0 { (BLUR_SECONDS / step).ceil() * step } else { BLUR_SECONDS };
    let colour = |share: f64| on_screen(light_colour(&d.parts[part]).0.map(|v| light_of(v) * share));
    let seen = edges(&across, LIT);
    let starts_lit = seen.first().map_or(across[0].1 >= LIT.high, |e| !e.rising);
    let mut out = vec![(0.0, colour(f64::from(u8::from(starts_lit))))];
    if seen.windows(2).all(|p| p[1].at - p[0].at >= blur) {
        out.extend(seen.iter().map(|e| (e.at, colour(f64::from(u8::from(e.rising))))));
        return Some(out);
    }
    // How long it shone in every fiftieth of a second.
    let bins = (end / blur).ceil() as usize;
    let mut lit = vec![0.0; bins.max(1)];
    let mut since = starts_lit.then_some(0.0);
    let last = Edge::end(end);
    for e in seen.iter().chain([&last]) {
        if let Some(from) = since.take() {
            let mut t: f64 = from;
            while t < e.at {
                let bin = ((t / blur + 1e-9) as usize).min(lit.len() - 1);
                let to = e.at.min((bin + 1) as f64 * blur);
                lit[bin] += (to - t) / blur;
                if to <= t {
                    break;
                }
                t = to;
            }
        }
        since = e.rising.then_some(e.at);
    }
    // Eyes see steps of brightness, not of time.
    let steps = lit.iter().enumerate().map(|(i, share)| (i as f64 * blur, colour((share.min(1.0) * 20.0).round() / 20.0)));
    Some(steps.collect())
}

/// One voltage minus another, at every point of both.
fn difference(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let at = |points: &[(f64, f64)], i: &mut usize, t: f64| {
        while *i + 1 < points.len() && points[*i + 1].0 <= t {
            *i += 1;
        }
        waves::value(points, *i, t)
    };
    let mut times: Vec<f64> = a.iter().chain(b).map(|p| p.0).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let (mut i, mut j) = (0, 0);
    times.into_iter().map(|t| (t, at(a, &mut i, t) - at(b, &mut j, t))).collect()
}

// ---------------------------------------------------------------------------
// Signals

#[derive(Serialize)]
pub struct Signals {
    pub wires: Vec<WireText>,
    pub eyes: Vec<Eye>,
}

/// A net worth looking at, most telling ones first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire<'a> {
    pub net: NetId,
    pub role: Role,
    /// The name that the source gives the function.
    pub name: &'a str,
    pub baud: Option<f64>,
}

#[derive(Serialize)]
pub struct WireText {
    pub net: NetId,
    pub role: Role,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Supply,
    /// What the device sends.
    SerialOut,
    SerialIn,
    BusClock,
    BusData,
    Pulses,
    Output,
    Input,
    Analog,
    Other,
}

/// Every net with a role: supplies, functions of the controller, buses, whatever
/// the world outside touches, whatever a promise is about, and lights.
pub fn wires(d: &Design) -> Vec<Wire<'_>> {
    let mut out: Vec<Wire> = Vec::new();
    let mut add = |net: Option<NetId>, role, name, baud| {
        if let Some(net) = net.filter(|n| *n != d.ground && !out.iter().any(|w| w.net == *n)) {
            out.push(Wire { net, role, name, baud });
        }
    };
    let speed = |p: &Part| p.params.get("baud").map(|q| q.value);
    let any_speed = d.parts.iter().find_map(speed);
    for (net, n) in d.nets.iter().enumerate().filter(|(_, n)| n.kind == NetKind::Power) {
        add(Some(net), Role::Supply, &n.name, None);
    }
    for (id, p) in d.parts.iter().enumerate().filter(|(id, _)| d.def(*id).is_virtual()) {
        let Some(baud) = speed(p) else { continue };
        for (pin, def) in d.def(id).pins.iter().enumerate().filter(|(_, x)| x.kind.is_digital()) {
            let role = if def.kind.has_input() { Role::SerialOut } else { Role::SerialIn };
            add(p.pins[pin], role, &p.path, Some(baud));
        }
    }
    for f in &d.functions {
        for (role, pin) in &f.pins {
            let role = match (f.interface, role.as_str()) {
                (Interface::Uart, "tx") => Role::SerialOut,
                (Interface::Uart, _) => Role::SerialIn,
                (Interface::I2c, "scl") | (Interface::Spi, "sck") | (Interface::I2s, "bck") => Role::BusClock,
                (Interface::Spi, "cs") | (Interface::Step, "dir") => Role::Output,
                (Interface::Pwm | Interface::Bridge | Interface::Step, _) => Role::Pulses,
                (Interface::Output, _) => Role::Output,
                (Interface::Input | Interface::Encoder, _) => Role::Input,
                (Interface::Adc | Interface::Dac, _) => Role::Analog,
                (i, _) if i.is_serial() => Role::BusData,
                _ => Role::Other,
            };
            let baud = any_speed.filter(|_| f.interface == Interface::Uart);
            add(d.parts[f.part].pins[*pin], role, &f.label, baud);
        }
    }
    for b in &d.buses {
        for (role, net) in &b.nets {
            let role = match (b.interface, role.as_str()) {
                (Interface::I2c, "scl") | (Interface::Spi, "sck") | (Interface::I2s, "bck") => Role::BusClock,
                (i, _) if i.is_serial() => Role::BusData,
                _ => Role::Other,
            };
            add(Some(*net), role, &b.name, None);
        }
    }
    for (id, p) in d.parts.iter().enumerate() {
        if !d.def(id).on_board() || d.def(id).class == PartClass::Led {
            p.pins.iter().for_each(|net| add(*net, Role::Other, "", None));
        }
    }
    for e in d.scenarios.iter().flat_map(|s| &s.expects) {
        if let Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } = &e.check {
            add(Some(*net), Role::Other, "", None);
        }
    }
    out.sort_by_key(|w| w.role);
    out
}

/// What every receiver on the net is sure to take for low and for high.
fn levels(d: &Design, net: NetId) -> Option<Levels> {
    let mut out: Option<Levels> = None;
    for (r, p) in d.pins_on(net).filter(|(_, p)| p.kind.has_input()) {
        let supply = d.supply_net(r).and_then(|n| d.nets[n].volts);
        let level = |t: Option<Threshold>| t.filter(|t| t.ratio == 0.0 || supply.is_some()).map(|t| t.at(supply.unwrap_or(0.0)));
        if let (Some(low), Some(high)) = (level(p.vil), level(p.vih)) {
            out = Some(out.map_or(Levels { low, high }, |o| Levels { low: o.low.min(low), high: o.high.max(high) }));
        }
    }
    out.filter(|l| l.low < l.high)
}

/// Share of its voltage from which on a supply counts as there.
const SUPPLIED: f64 = 0.9;

/// The edges of a net, without those that only follow a supply as it comes or
/// goes: nobody listens then.
fn edges_at_work<'a>(d: &Design, n: &'a NodeReport, net: NetId, levels: Levels) -> Option<(&'a Wave, Vec<Edge>)> {
    let wave = |net| n.waves.iter().find(|w| w.net == net);
    let of = wave(net)?;
    let mut seen = edges_of(of, levels);
    for (volts, supply) in d.supplies_of(net).into_iter().filter_map(|s| d.nets[s].least_volts().zip(wave(s))) {
        seen.retain(|e| waves::at(&supply.points, e.at) >= SUPPLIED * volts);
    }
    Some((of, seen))
}

pub fn signals(s: &Scene) -> Signals {
    let d = s.design;
    let wires = wires(d);
    let nodes = || s.runs.iter().flat_map(|r| &r.nodes);
    let clock = |name: &str| {
        let scl = wires.iter().find(|w| w.role == Role::BusClock && w.name == name)?;
        let levels = levels(d, scl.net)?;
        nodes().flat_map(|n| &n.waves).filter(|w| w.net == scl.net).filter_map(|w| waves::period(w, levels)).reduce(f64::min)
    };
    let eye = |w: &Wire| {
        let levels = levels(d, w.net)?;
        let bit = match w.role {
            Role::SerialOut | Role::SerialIn => 1.0 / w.baud?,
            Role::BusClock => clock(w.name)? / 2.0,
            // A bit of data lasts one period of the clock.
            Role::BusData => clock(w.name)?,
            _ => return None,
        };
        let lines: Vec<_> = nodes().filter_map(|n| edges_at_work(d, n, w.net, levels)).collect();
        waves::eye(w.net, lines, bit, levels)
    };
    let eyes = wires.iter().filter_map(eye).collect();
    Signals { eyes, wires: wires.iter().map(|w| WireText { net: w.net, role: w.role, name: w.name.to_string() }).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dim_lamp_is_no_black_dot() {
        let of = |v: u8| on_screen([f64::from(v) / 255.0; 3]);
        assert_eq!([of(0), of(14), of(128), of(255)], ["#000000", "#424242", "#bcbcbc", "#ffffff"]);
        for number in 0..=255 {
            assert_eq!(on_screen([light_of(number); 3]), Rgb([number; 3]).to_string());
        }
    }
}
