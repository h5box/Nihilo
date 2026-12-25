//! Everything a jig could do to this board. What of it is worth its time comes
//! out later.

use super::bench::{Bench, Reading, Room, Stand};
use super::play::Player;
use super::spread::{self, Factor};
use super::story::Line;
use super::words::{self, Words};
use super::{station, text};
use crate::Watch;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_native::Firmware;

/// A step that may become part of the plan. Its limits are still open.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub step: TestStep,
    /// Working time of the operator.
    pub seconds: f64,
    /// Always part of the plan: nothing behind it works without it, or nothing else finds
    /// what it finds.
    pub needed: bool,
    /// Another candidate without which it makes no sense.
    pub after: Option<usize>,
    /// What is done and asked, before it is one sentence.
    pub acts: Vec<Words>,
    pub signs: Vec<(PartId, words::Sign)>,
    /// The line a good board sends, for a step that waits for text.
    pub line: Option<Line>,
}

impl Candidate {
    pub fn new(name: String, action: TestAction, seconds: f64) -> Candidate {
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
    pub usb: Option<UsbPort>,
    /// Chips that get firmware, and through which contacts.
    pub program: Vec<(PartId, ToolLines)>,
    /// Nets that get a contact before others where there is no room for all, the most
    /// important one first.
    pub first: Vec<NetId>,
    /// Where the contacts may stand.
    pub places: super::probes::Places,
}

/// The nets over which a programming tool talks to the chip.
#[derive(Clone, Copy, Debug)]
pub struct ToolLines {
    /// SWIO, or SWDIO.
    pub data: NetId,
    /// SWCLK, if the chip has one.
    pub clock: Option<NetId>,
}

impl ToolLines {
    pub fn write(self, image: String, sha256: String) -> TestAction {
        TestAction::Flash { net: self.data, clock: self.clock, image, sha256 }
    }
}

/// Limit of the supply over what a nominal board takes when it takes most. Chips and
/// coils differ by a third, and what is left charges the capacitors.
const HEADROOM: f64 = 2.0;
/// Knobs of a bench supply cannot be set any finer, A.
const LEAST_LIMIT: f64 = 0.05;

/// Steps with open limits, in the order in which they happen. `good` is a board
/// with nominal values, `states` the largest supply current of [`hungriest`].
pub fn candidates(
    d: &Design,
    good: &Stand,
    wires: &Wires,
    f: &[Firmware],
    relay: Option<(String, String)>,
    states: f64,
    notes: &mut Vec<Diag>,
) -> Result<Vec<Candidate>, Diag> {
    let mut all = at_rest(d, wires);
    if wires.feeds.is_empty() {
        all.extend(fitted(d).into_iter().filter(|_| !wires.nets.is_empty()));
        return Ok(all);
    }
    let first = all.len();
    let b = Bench::new(good, &good.design, Room::USUAL)?;
    let (powered, amps) = powered(d, b, wires, f, relay, notes)?;
    let limit = rising(good, &wires.feeds, fitting(amps.max(states)), wires.limit)?;
    for mut c in powered {
        c.after = c.after.map(|step| step + first);
        if let TestAction::Power { limit_amps, .. } = &mut c.step.action {
            *limit_amps = limit;
        }
        all.push(c);
    }
    Ok(all)
}

/// What may be one way or another on a good board, and the runs that have each of it at both ends.
pub fn states_tried(factors: &[Factor]) -> (Vec<Factor>, Vec<usize>) {
    let states = spread::states(factors);
    let runs = spread::runs(states.len());
    (states, (0..runs).filter(|run| spread::one_of_few(*run, runs)).collect())
}

/// The largest supply current of a good board in any state that its packages allow on a bench: a cell
/// that is nearly empty takes what a full one does not. Each state is on some board at both
/// of its ends. Fails if one of them does not start with all that the jig can give, or cannot be written.
pub fn hungriest(d: &Design, good: &Stand, factors: &[Factor], wires: &Wires, f: &[Firmware], w: &mut Watch) -> Result<f64, Diags> {
    let (states, boards) = states_tried(factors);
    if wires.feeds.is_empty() {
        return Ok(0.0);
    }
    let writes = !f.is_empty() && wires.program.len() == f.len();
    let one = |run: &usize| {
        let edge = |f: usize| if spread::at_high_edge(*run, f) { 1.0 } else { 0.0 };
        let (board, room) = spread::board(&good.design, &states, false, edge);
        let mut b = Bench::new(good, &board, room)?;
        let is: Vec<String> = states.iter().enumerate().map(|(i, s)| s.at(d, edge(i) > 0.5)).collect();
        let who = if is.is_empty() { "a good board".into() } else { format!("a good board, with {},", is.join(" and ")) };
        for (net, volts) in &wires.feeds {
            let power = TestAction::Power { net: *net, volts: *volts, limit_amps: wires.limit };
            let r = b.step(&power);
            if r != Reading::Done {
                let text = format!("{who} does not start in the jig: {} {}", d.nets[*net].name, r.show(&power));
                return Err(Diag::error("Q007", text));
            }
        }
        b.idle(station::GAZE);
        for (_, lines) in wires.program.iter().filter(|_| writes) {
            let flash = lines.write(String::new(), String::new());
            let r = b.step(&flash);
            if r != Reading::Done {
                return Err(Diag::error("Q007", format!("the jig cannot write the firmware of {who}: {}", r.show(&flash))));
            }
        }
        if writes {
            b.idle(station::GAZE);
        }
        Ok(b.most_amps)
    };
    let amps = w.each(&boards, one, |_, _| None)?.into_iter().collect::<Result<Vec<f64>, Diag>>()?;
    Ok(amps.into_iter().fold(0.0, f64::max))
}

/// What happens once the board has power, and the largest supply current of it.
fn powered(
    d: &Design,
    mut b: Bench,
    wires: &Wires,
    f: &[Firmware],
    relay: Option<(String, String)>,
    notes: &mut Vec<Diag>,
) -> Result<(Vec<Candidate>, f64), Diag> {
    let mut all = Vec::new();
    for (net, volts) in &wires.feeds {
        let power = TestAction::Power { net: *net, volts: *volts, limit_amps: wires.limit };
        let r = b.step(&power);
        if r != Reading::Done {
            let text = format!("a good board does not start in the jig: {} {}", d.nets[*net].name, r.show(&power));
            return Err(Diag::error("Q007", text));
        }
        all.push(Candidate::new(format!("{} on", d.nets[*net].name), power, station::time::POWER).needed());
    }
    b.step(&TestAction::MeasureSupplyAmps { min: 0.0, max: f64::MAX });
    // The script leaves these out on a board that has been tested and has its firmware.
    let blank = if d.mcus().next().is_some() { ", chip still empty" } else { "" };
    all.extend(meters(d, wires, blank));
    // With one chip still empty the device does nothing that a scenario tells of.
    let written = match f {
        [_, ..] if wires.program.len() == f.len() => {
            for (f, (chip, lines)) in f.iter().zip(&wires.program) {
                let flash = lines.write(format!("firmware/{}.bin", d.name), f.sha256.clone());
                let r = b.step(&flash);
                if r != Reading::Done {
                    let text = format!("the jig cannot write the firmware of a good board: {}", r.show(&flash));
                    return Err(Diag::error("Q007", text));
                }
                let name = if wires.program.len() > 1 { format!("firmware {}", d.parts[*chip].path) } else { "firmware".into() };
                all.push(Candidate::new(name, flash, station::time::FLASH).needed());
            }
            true
        }
        // An empty chip does nothing that a scenario tells of.
        _ if d.mcus().next().is_some() => {
            all.extend(fitted(d));
            return Ok((all, b.most_amps));
        }
        _ => false,
    };
    let mut player = Player::new(d, b, all, wires.serial.is_some() || wires.usb.is_some(), notes);
    player.start()?;
    player.look()?;
    player.all.extend(fitted(d));
    if written {
        player.all.extend(meters(d, wires, ", running"));
    }
    if let Some((line, answer)) = relay {
        player.relay(line, answer);
    }
    player.play()?;
    Ok((player.all, player.b.most_amps))
}

/// Whether everything that a person sees from afar is there. Of a connector the jig
/// feels nothing.
fn fitted(d: &Design) -> Vec<Candidate> {
    let seen = |id: &PartId| matches!(d.def(*id).class, PartClass::Connector | PartClass::Switch | PartClass::Display | PartClass::Sounder);
    let one = |id: PartId| {
        let signs = vec![(id, words::Sign::Fitted)];
        let prompt = words::prompt(d, &[], &signs);
        let action = TestAction::Operator {
            prompt: prompt.en,
            prompt_zh: prompt.zh,
            acts: Vec::new(),
            sees: Vec::new(),
            fitted: vec![id],
            seconds: station::time::GLANCE,
        };
        let mut c = Candidate::new(format!("look for {}", d.parts[id].refdes), action, station::time::GLANCE);
        c.signs = signs;
        c
    };
    d.real_parts().map(|(id, _)| id).filter(seen).map(one).collect()
}

/// Lowers the current limit to what these steps take: a fault that shows only under
/// power gets no more than that, or than a good one in another state takes, `states`.
pub fn spare(good: &Stand, steps: &mut [TestStep], states: f64) -> Result<(), Diag> {
    let mut b = Bench::new(good, &good.design, Room::USUAL)?;
    for s in steps.iter() {
        b.step(&s.action);
        if let TestAction::Operator { .. } = s.action {
            b.idle(station::GAZE);
        }
    }
    let set =
        |s: &TestStep| if let TestAction::Power { net, volts, limit_amps } = s.action { Some(((net, volts), limit_amps)) } else { None };
    let (feeds, limits): (Vec<_>, Vec<_>) = steps.iter().filter_map(set).unzip();
    let limit = rising(good, &feeds, fitting(b.most_amps.max(states)), limits.into_iter().fold(0.0, f64::max))?;
    for s in steps {
        if let TestAction::Power { limit_amps, .. } = &mut s.action {
            *limit_amps = limit;
        }
    }
    Ok(())
}

/// From `limit` on the first setting of the supply of which [`HEADROOM`] is to spare while a good board gets its voltages, `most` at
/// most: what fills capacitors or a cell for a moment hardly shows in an average.
fn rising(good: &Stand, feeds: &[(NetId, f64)], mut limit: f64, most: f64) -> Result<f64, Diag> {
    // A board that takes more than that all the time gets it.
    let most = most.max(limit);
    while limit < most {
        let mut b = Bench::new(good, &good.design, Room::USUAL)?;
        let mut on =
            |&(net, volts): &(NetId, f64)| b.step(&TestAction::Power { net, volts, limit_amps: limit / HEADROOM }) == Reading::Done;
        if feeds.iter().all(&mut on) {
            return Ok(limit);
        }
        limit = fitting(limit * 1.01 / HEADROOM);
    }
    Ok(limit.min(most))
}

/// Setting of the supply for a board that takes `amps` at most, averaged over half a
/// second: enough for every good one, and no more than a short can bear.
fn fitting(amps: f64) -> f64 {
    let wanted = amps * HEADROOM;
    let steps = (-2..2).flat_map(|decade| [1.0, 2.0, 5.0].map(|s| s * 10f64.powi_(decade)));
    steps.filter(|a| *a >= LEAST_LIMIT).find(|a| *a >= wanted).unwrap_or(wanted)
}

/// Resistance and capacitance of every contact against ground. Between two other
/// nets a meter in the hand and one that shares its ground with the jig read
/// different things. What the jig feeds is looked at first, whatever that finds. The serial
/// lines have the adapter on them: it holds one low, and has a pull-up at the other.
fn at_rest(d: &Design, wires: &Wires) -> Vec<Candidate> {
    let name = |n: NetId| &d.nets[n].name;
    let mut all = Vec::new();
    let adapter: Vec<NetId> = wires.serial.iter().flat_map(|s| [Some(s.tx), s.rx]).flatten().collect();
    let nets = || wires.nets.iter().filter(|n| **n != d.ground && !adapter.contains(n));
    for net in nets() {
        let action = TestAction::MeasureOhms { from: *net, to: d.ground, min: 0.0, max: OPEN_OHMS, after_seconds: 0.0 };
        let c = Candidate::new(format!("{} to {}", name(*net), name(d.ground)), action, station::time::READING);
        all.push(Candidate { needed: wires.feeds.iter().any(|f| f.0 == *net), ..c });
    }
    for net in nets() {
        let action = TestAction::MeasureFarads { net: *net, min: 0.0, max: 1.0 };
        all.push(Candidate::new(format!("capacitance of {}", name(*net)), action, station::time::READING));
    }
    all
}

/// Volts of every contact and the current of the supply.
fn meters(d: &Design, wires: &Wires, when: &str) -> Vec<Candidate> {
    let mut all = Vec::new();
    // Where a bus rests depends on the resistors in the adapter, which nobody knows.
    let bus: Vec<NetId> = wires.serial.iter().filter(|s| s.pair).flat_map(|s| [Some(s.tx), s.rx]).flatten().collect();
    for net in wires.nets.iter().filter(|n| **n != d.ground && !bus.contains(n) && wires.feeds.iter().all(|f| f.0 != **n)) {
        let action = TestAction::MeasureVolts { net: *net, min: f64::MIN, max: f64::MAX };
        all.push(Candidate::new(format!("{}{when}", d.nets[*net].name), action, station::time::READING));
    }
    let amps = TestAction::MeasureSupplyAmps { min: 0.0, max: f64::MAX };
    all.push(Candidate::new(format!("supply current{when}"), amps, station::time::READING));
    all
}

/// The number at the start of what the simulator says it measured.
pub fn value(measured: &str) -> f64 {
    let first = measured.split_whitespace().next().unwrap_or("").split("..").next().unwrap_or("");
    let plain = || text::number_length(first).and_then(|n| first[..n].parse().ok());
    Quantity::parse(first).ok().map(|q| q.value).or_else(plain).unwrap_or(0.0)
}
