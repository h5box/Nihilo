//! Everything a jig could do to this board. What of it is worth its time comes
//! out later.

use super::bench::{Bench, Reading, Room, Stand};
use super::play::Player;
use super::spread::{self, Factor};
use super::story::Line;
use super::wires::connects;
use super::words::{self, Words};
use super::{station, text};
use crate::Watch;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_native::Firmware;
use std::collections::BTreeMap;

/// The stimulus of a button.
const PRESSED: &str = "pressed";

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
    /// Those that somebody presses for it.
    pub buttons: Vec<PartId>,
    /// What is done and asked, before it is one sentence.
    pub acts: Vec<Words>,
    pub signs: Vec<(PartId, words::Sign)>,
    /// The line a good board sends, for a step that waits for text.
    pub line: Option<Line>,
    /// The jig can do it. What it cannot tells which mistakes a contact more would find.
    pub reached: bool,
}

impl Candidate {
    pub fn new(name: String, action: TestAction, seconds: f64) -> Candidate {
        let step = TestStep { name, action };
        Candidate {
            step,
            seconds,
            needed: false,
            after: None,
            buttons: Vec::new(),
            acts: Vec::new(),
            signs: Vec::new(),
            line: None,
            reached: true,
        }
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
    /// Those that the jig touches in a socket.
    pub plugs: Vec<JigPlug>,
    /// Nets of more than one pin that it does not touch.
    pub others: Vec<NetId>,
    /// Those between which there is a part, or solder may get.
    pub pairs: Vec<(NetId, NetId)>,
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
    let mut all = at_rest(d, wires, &clamps(d, good)?);
    if wires.feeds.is_empty() {
        all.extend(fitted(d, wires).into_iter().filter(|_| !wires.nets.is_empty()));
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
    hungriest_counted(d, good, factors, wires, f, w).map(|(amps, _)| amps)
}

/// How much there is to compute for all that is measured on one board while it is off, see [`Bench::labour`].
pub fn rest_labour(d: &Design, good: &Stand, wires: &Wires) -> Result<f64, Diag> {
    let mut b = Bench::new(good, &good.design, Room::USUAL)?;
    let mut sum = 0.0;
    for c in at_rest(d, wires, &clamps(d, good)?) {
        b.step(&c.step.action);
        // Each reading begins from a board at rest, and the count with it.
        sum += b.labour()?;
    }
    Ok(sum)
}

/// [`hungriest`], and how much there was to compute for all these boards together, see [`Bench::labour`].
pub fn hungriest_counted(
    d: &Design,
    good: &Stand,
    factors: &[Factor],
    wires: &Wires,
    f: &[Firmware],
    w: &mut Watch,
) -> Result<(f64, f64), Diags> {
    let (states, boards) = states_tried(factors);
    if wires.feeds.is_empty() {
        return Ok((0.0, 0.0));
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
        Ok((b.most_amps, b.labour()?))
    };
    let all = w.each(&boards, one, |_, _| None)?.into_iter().collect::<Result<Vec<(f64, f64)>, Diag>>()?;
    Ok(all.into_iter().fold((0.0, 0.0), |(amps, labour), (a, l)| (amps.max(a), labour + l)))
}

/// The same current, or as much more as every good board needs to come up. A charger whose cell is full takes next to nothing
/// in the long run; but one that ends a little above the voltage of the cell first takes all that a small supply can give, which
/// then stays below its voltage. The few boards of [`hungriest`] need not have that combination.
pub fn comes_up(good: &Stand, factors: &[Factor], wires: &Wires, amps: f64, w: &mut Watch) -> Result<f64, Diags> {
    let mut amps = amps;
    let mut boards: Vec<usize> = (0..spread::runs(factors.len())).collect();
    while !wires.feeds.is_empty() && fitting(amps) < wires.limit {
        let rises = |run: &usize| {
            let edge = |f: usize| if spread::at_high_edge(*run, f) { 1.0 } else { 0.0 };
            let (board, room) = spread::board(&good.design, factors, false, edge);
            let mut b = Bench::new(good, &board, room)?;
            let power = |(net, volts): &(NetId, f64)| TestAction::Power { net: *net, volts: *volts, limit_amps: fitting(amps) };
            Ok::<_, Diag>(wires.feeds.iter().all(|feed| b.step(&power(feed)) == Reading::Done))
        };
        let rise = w
            .each_of_few("test plan: whether good boards come up", &boards, |run| format!("board {}", run + 1), rises)?
            .into_iter()
            .collect::<Result<Vec<bool>, Diag>>()?;
        let mut rise = rise.into_iter();
        boards.retain(|_| rise.next() == Some(false));
        if boards.is_empty() {
            break;
        }
        amps = fitting(amps);
    }
    Ok(amps)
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
            all.extend(fitted(d, wires));
            return Ok((all, b.most_amps));
        }
        _ => false,
    };
    let mut player = Player::new(d, b, all, wires.serial.is_some() || wires.usb.is_some(), notes);
    player.start()?;
    player.look()?;
    player.all.extend(fitted(d, wires));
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
fn fitted(d: &Design, wires: &Wires) -> Vec<Candidate> {
    let seen = |id: &PartId| matches!(d.def(*id).class, PartClass::Connector | PartClass::Switch | PartClass::Display | PartClass::Sounder);
    let one = |id: PartId| looked_for(d, id, words::Sign::Fitted, format!("look for {}", d.parts[id].refdes), station::time::GLANCE);
    let plugged = |id: &PartId| wires.plugs.iter().any(|plug| plug.part == *id);
    d.real_parts().map(|(id, _)| id).filter(|id| seen(id) && !plugged(id)).map(one).collect()
}

/// One question about a part that is there or not.
fn looked_for(d: &Design, id: PartId, sign: words::Sign, name: String, seconds: f64) -> Candidate {
    let signs = vec![(id, sign)];
    let prompt = words::prompt(d, &[], &signs);
    let action =
        TestAction::Operator { prompt: prompt.en, prompt_zh: prompt.zh, acts: Vec::new(), sees: Vec::new(), fitted: vec![id], seconds };
    Candidate { signs, ..Candidate::new(name, action, seconds) }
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
fn at_rest(d: &Design, wires: &Wires, clamps: &[bool]) -> Vec<Candidate> {
    let name = |n: NetId| &d.nets[n].name;
    let mut all: Vec<Candidate> = wires.plugs.iter().map(|plug| plugged(d, plug.part)).collect();
    let adapter: Vec<NetId> = wires.serial.iter().flat_map(|s| [Some(s.tx), s.rx]).flatten().collect();
    let own = wires.nets.iter().map(|n| (*n, true));
    let nets: Vec<(NetId, bool)> =
        own.chain(wires.others.iter().map(|n| (*n, false))).filter(|(n, _)| *n != d.ground && !adapter.contains(n)).collect();
    let mut add = |reached: bool, needed: bool, name: String, action: TestAction| {
        let c = Candidate::new(name, action, station::time::READING);
        all.push(Candidate { reached, needed, ..c });
    };
    for (net, reached) in &nets {
        let action = TestAction::MeasureOhms { from: *net, to: d.ground, min: 0.0, max: OPEN_OHMS, after_seconds: 0.0, held: None };
        let fed = wires.feeds.iter().any(|f| f.0 == *net);
        add(*reached, fed, format!("{} to {}", name(*net), name(d.ground)), action);
    }
    for (net, reached) in &nets {
        let action = TestAction::MeasureFarads { net: *net, min: 0.0, max: 1.0 };
        add(*reached, false, format!("capacitance of {}", name(*net)), action);
    }
    for (net, reached) in nets.iter().filter(|(net, _)| clamps[*net]) {
        let action = TestAction::MeasureDrop { net: *net, min: 0.0, max: station::DROP_VOLTS };
        add(*reached, false, format!("diodes at {}", name(*net)), action);
    }
    for (from, to) in &wires.pairs {
        let of = |net: &NetId| nets.iter().find(|n| n.0 == *net).map(|n| n.1);
        let Some((one, other)) = of(from).zip(of(to)) else { continue };
        let action = TestAction::MeasureOhms { from: *from, to: *to, min: 0.0, max: OPEN_OHMS, after_seconds: 0.0, held: None };
        add(one && other, false, format!("{} to {}", name(*from), name(*to)), action);
    }
    for (button, net) in buttons(d) {
        let Some((_, reached)) = nets.iter().find(|n| n.0 == net) else { continue };
        let action = TestAction::MeasureOhms { from: net, to: d.ground, min: 0.0, max: OPEN_OHMS, after_seconds: 0.0, held: Some(button) };
        let who = format!("{} to {} with {} held down", name(net), name(d.ground), d.parts[button].refdes);
        let c = Candidate::new(who, action, station::time::READING + station::time::PRESS);
        all.push(Candidate { reached: *reached, ..c });
    }
    for (contacts, to) in other_contacts(d, wires) {
        let who = |r: &PinRef| format!("{} {}", d.parts[r.part].refdes, d.def(r.part).pins[r.pin].name);
        let name = match to {
            Some(to) => format!("{} to {}", who(&contacts[0]), who(&to)),
            None if contacts.len() == 1 => format!("{} to {}", who(&contacts[0]), name(d.ground)),
            None => format!("free contacts of the plugs to {}", name(d.ground)),
        };
        let action = TestAction::MeasurePlugs { contacts, to, min: 0.0, max: OPEN_OHMS };
        all.push(Candidate::new(name, action, station::time::READING));
    }
    all
}

fn is_button(d: &Design, id: PartId) -> bool {
    d.def(id).class == PartClass::Switch && d.def(id).stimuli.iter().any(|s| s.name == PRESSED)
}

/// The buttons that somebody presses in this step.
pub fn pressed(d: &Design, action: &TestAction) -> Vec<PartId> {
    let mut all: Vec<PartId> = match action {
        TestAction::MeasureOhms { held, .. } => held.iter().copied().collect(),
        TestAction::Operator { acts, .. } => {
            let press = |a: &Action| match a {
                Action::Set { part, stimulus, value, .. } | Action::Pulse { part, stimulus, value, .. } => {
                    (stimulus == PRESSED && *value > 0.0).then_some(*part)
                }
                _ => None,
            };
            acts.iter().filter_map(|(_, a)| press(a)).collect()
        }
        _ => Vec::new(),
    };
    all.sort_unstable();
    all.dedup();
    all.retain(|id| is_button(d, *id));
    all
}

/// Every button with the nets at it.
pub fn buttons(d: &Design) -> Vec<(PartId, NetId)> {
    let nets = |id: PartId| {
        let mut nets: Vec<NetId> = d.parts[id].pins.iter().flatten().copied().filter(|net| *net != d.ground).collect();
        nets.sort_unstable();
        nets.dedup();
        nets.into_iter().map(move |net| (id, net))
    };
    d.real_parts().map(|(id, _)| id).filter(|id| is_button(d, *id)).flat_map(nets).collect()
}

/// Contacts of the plugs through which the jig touches no net. Those that belong to one net are measured against
/// each other, which shows an open joint at both; those at which the board has nothing, all together, for solder may
/// have joined one of them to a neighbour.
fn other_contacts(d: &Design, wires: &Wires) -> Vec<(Vec<PinRef>, Option<PinRef>)> {
    let mut free = Vec::new();
    let mut by_net: BTreeMap<NetId, Vec<PinRef>> = BTreeMap::new();
    for plug in &wires.plugs {
        for pin in 0..d.parts[plug.part].pins.len() {
            let r = PinRef { part: plug.part, pin };
            match d.parts[r.part].pins[r.pin] {
                _ if d.def(r.part).pins[pin].kind == PinKind::NoConnect => {}
                None => free.push(r),
                Some(net) if !connects(d, net) => free.push(r),
                // The data lines of USB hang on the computer.
                Some(net) if !wires.nets.contains(&net) || plug.wires.iter().any(|w| w.0 == pin) => {}
                Some(net) => by_net.entry(net).or_default().push(r),
            }
        }
    }
    let mut all = Vec::new();
    for (net, contacts) in by_net {
        let touched = |plug: &JigPlug| plug.wires.iter().find(|w| w.1 == net).map(|w| PinRef { part: plug.part, pin: w.0 });
        let first = wires.plugs.iter().find_map(touched);
        for pair in contacts.chunks(2) {
            // The last one has only the contact that the jig has there anyway.
            all.push((vec![pair[0]], pair.get(1).copied().or(first)));
        }
    }
    all.extend((!free.is_empty()).then_some((free, None)));
    all
}

/// Somebody puts a plug into the board: that shows whether there is a socket.
fn plugged(d: &Design, part: PartId) -> Candidate {
    looked_for(d, part, words::Sign::Plugged, format!("plug into {}", d.parts[part].refdes), station::time::PLUG).needed()
}

/// Nets at which something leads from ground: where a good board holds the voltage while the jig draws a current
/// out of it. What the supply pin of a chip does there no document says.
fn clamps(d: &Design, good: &Stand) -> Result<Vec<bool>, Diag> {
    let mut b = Bench::new(good, &good.design, Room::USUAL)?;
    let supplies =
        |net: NetId| d.pins_on(net).any(|(r, pin)| matches!(pin.kind, PinKind::PowerIn | PinKind::PowerOut) && d.def(r.part).on_board());
    let mut one = |net: NetId| {
        if net == d.ground || d.nets[net].pins.len() < 2 || supplies(net) {
            return false;
        }
        let r = b.step(&TestAction::MeasureDrop { net, min: 0.0, max: station::DROP_VOLTS });
        matches!(r, Reading::Number(v) if v > 0.0 && v <= station::CLAMPED)
    };
    Ok((0..d.nets.len()).map(&mut one).collect())
}

/// Volts of every contact and the current of the supply.
fn meters(d: &Design, wires: &Wires, when: &str) -> Vec<Candidate> {
    let mut all = Vec::new();
    // Where a bus rests depends on the resistors in the adapter, which nobody knows.
    let bus: Vec<NetId> = wires.serial.iter().filter(|s| s.pair).flat_map(|s| [Some(s.tx), s.rx]).flatten().collect();
    let nets = wires.nets.iter().chain(&wires.others);
    for net in nets.filter(|n| **n != d.ground && !bus.contains(n) && wires.feeds.iter().all(|f| f.0 != **n)) {
        let action = TestAction::MeasureVolts { net: *net, min: f64::MIN, max: f64::MAX };
        let c = Candidate::new(format!("{}{when}", d.nets[*net].name), action, station::time::READING);
        all.push(Candidate { reached: !wires.others.contains(net), ..c });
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

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};
    use std::sync::atomic::AtomicBool;

    /// A full cell is soldered to the board, and some chargers end above its voltage: 50 mA keep them busy.
    #[test]
    fn a_charger_with_a_full_cell_comes_up() {
        let board = "use passive\nuse connector/header\nuse battery/tp4056\nuse my/cell\ndevice Board {\n net VBUS 5V\n net VCHG 5V\n net VBAT 4.2V\n \
                     net GND ground\n plug: Header4\n plug.P1 -- VBUS\n plug.P2 -- GND\n plug.P3 -- VBAT\n plug.P4 -- GND\n \
                     VBUS -- rin: PowerRes(560mΩ) -- VCHG\n VCHG -- cin: Cap(22uF, volts: 25V) -- GND\n chg: Tp4056\n chg.VCC -- VCHG\n \
                     chg.CE -- VCHG\n chg.GND -- GND\n chg.EP -- GND\n chg.BAT -- VBAT\n VBAT -- cbat: Cap(10uF) -- GND\n \
                     chg.PROG -- rprog: Res(3.3k) -- GND\n chg.TEMP -- GND\n cell: Lp803448\n cell.PLUS -- VBAT\n cell.MINUS -- GND\n}\n";
        let mut p = Project::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blind/hand-warmer")).unwrap();
        p.overlay.insert(p.manifest.device.hardware.clone(), board.into());
        let compiled = compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        let good = Stand::new(&p, &d, None, &[]).unwrap();
        let vbus = d.net_by_name("VBUS").unwrap();
        let wires = Wires {
            nets: Vec::new(),
            plugs: Vec::new(),
            others: Vec::new(),
            pairs: Vec::new(),
            feeds: vec![(vbus, 5.0)],
            limit: 3.0,
            serial: None,
            usb: None,
            program: Vec::new(),
            first: Vec::new(),
            places: Default::default(),
        };
        let factors = spread::factors(&d);
        let stop = AtomicBool::new(false);
        let mut quiet = |_: &str| {};
        let mut w = Watch { progress: &mut quiet, cancel: &stop };
        let up = |amps: f64| {
            let runs = 0..spread::runs(factors.len());
            let rises = |run: usize| {
                let (board, room) = spread::board(&good.design, &factors, false, |f| f64::from(u8::from(spread::at_high_edge(run, f))));
                let mut b = Bench::new(&good, &board, room).unwrap();
                b.step(&TestAction::Power { net: vbus, volts: 5.0, limit_amps: fitting(amps) }) == Reading::Done
            };
            runs.clone().filter(|run| rises(*run)).count() == runs.len()
        };
        let long_run = hungriest(&d, &good, &factors, &wires, &[], &mut w).unwrap();
        assert!(!up(long_run), "{long_run} A are enough: this board shows nothing");
        let amps = comes_up(&good, &factors, &wires, long_run, &mut w).unwrap();
        assert!(up(amps) && fitting(amps) < 1.0, "{amps} A");
    }
}
