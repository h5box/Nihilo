//! The simulated jig: does what a plan says to a simulated board and writes down
//! what the instruments show.

use super::faults::{self, add_part, unwire, wire};
use super::{station, text};
use crate::crew::mistrust;
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::{Firmware, Image, Injection, RunOptions, Session, SessionOptions, Snapshot, build_with, text_of_models};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Seconds between two looks at what the terminal has received.
const POLL: f64 = 0.02;
/// What `world/computer` says of the port of a board, at the beginning of a line.
const PORT_FOUND: &str = "a serial port: ";
const PORT_GONE: &str = "the serial port is gone";
/// So many seconds after a computer usually finds it, a port that is not there will not come: it asks three times, for half a
/// second each. The script waits longer, for computers that are slow.
const APPEARS: f64 = 2.0;
/// So long the script waits for the rest of a line, which may tell of a problem.
const REST: f64 = 0.3;
/// A programming tool answers bits of 1 us and more, so its pin has to follow
/// this fast, s.
const EDGE: f64 = 2e-6;
/// Pull-up and driver of a programming tool.
const TOOL_PULL: f64 = 1000.0;
const TOOL_DRIVE: f64 = 50.0;

/// What a step showed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reading {
    /// Ohms, farads, volts or amperes.
    Number(f64),
    /// There was nothing to read, and it went well.
    Done,
    /// The supply does not come up, the chip does not answer.
    Refused(String),
    /// The text came, with these numbers in it.
    Text { numbers: Vec<f64>, line: String, after: f64 },
    /// It did not come, or one came that must not.
    Wrong(String),
    /// What the operator saw, in the order of `sees`.
    Seen(Vec<(bool, String)>),
    /// The board takes more current than the supply may give, in amperes.
    Overload(f64),
    /// The simulator cannot say what this board does.
    Lost(String),
}

/// A board between the contacts, before anything is touched.
pub struct Stand {
    pub design: Design,
    image: Image,
    terminal: Option<PartId>,
    /// Whether a contact reaches the line on which the board listens.
    talks: bool,
    /// The terminal is an adapter at a CAN bus.
    on_can: bool,
    /// The line on which the board listens. The script holds it low until there is power.
    held: Option<NetId>,
    /// Nets that a plug touches, and what its wire is on: on a board where that joint is open, nothing.
    through: BTreeMap<NetId, NetId>,
    /// It talks through a cable in the USB socket of the board.
    pub usb: bool,
    /// Chips that get firmware in the jig.
    written: Vec<PartId>,
}

/// The surroundings of one test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub celsius: f64,
    /// Voltage of the supplies over what they are set to.
    pub supply: f64,
    /// Seconds until the station has the port open that the board has over USB.
    pub opens: f64,
}

impl Room {
    pub const USUAL: Room = Room { celsius: 25.0, supply: 1.0, opens: station::OPENS };
}

/// What of the registry a test plan reads that is not in the device.
pub fn text_of_jig(p: &Project) -> String {
    let there = |d: Design| format!("{} {}", crate::kept::without_places(&d), text_of_models(p, &d));
    jig(p, 0).map_or_else(|why| format!("{why:?}"), there)
}

/// The terminal of the jig as the registry describes it.
pub fn terminal(p: &Project, baud: u32) -> Result<(PartDef, Part), Diags> {
    let d = jig(p, baud)?;
    let id = d.part_by_path("t").ok_or_else(|| Diag::error("S020", "a jig without a terminal"))?;
    Ok((d.def(id).clone(), d.parts[id].clone()))
}

fn jig(p: &Project, baud: u32) -> Result<Design, Diags> {
    let mut jig = Project::detached();
    jig.registry = p.registry.clone();
    let source =
        format!("use world/terminal\ndevice Jig {{\n net GND ground\n harness {{\n t: Terminal({baud}baud)\n t.GND -- GND\n }}\n}}\n");
    jig.overlay.insert(jig.manifest.device.hardware.clone(), source);
    let compiled = nihilo_lang::compile(&jig);
    compiled.design.ok_or(compiled.diags)
}

/// What the station talks to the firmware through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    None,
    /// An adapter at two contacts of the jig.
    Adapter(SerialPort),
    /// A cable in the USB socket of the board, for this computer of the harness.
    Usb(PartId),
}

impl From<Option<SerialPort>> for Line {
    fn from(port: Option<SerialPort>) -> Line {
        port.map_or(Line::None, Line::Adapter)
    }
}

/// All that the jig is connected to a board through, but its contacts.
#[derive(Clone, Debug, PartialEq)]
pub struct Leads {
    pub line: Line,
    pub plugs: Vec<JigPlug>,
}

impl<L: Into<Line>> From<L> for Leads {
    fn from(line: L) -> Leads {
        Leads { line: line.into(), plugs: Vec::new() }
    }
}

impl From<&TestPlan> for Leads {
    fn from(plan: &TestPlan) -> Leads {
        let line = plan.usb.as_ref().map_or(plan.serial.into(), |usb| Line::Usb(usb.computer));
        Leads { line, plugs: plan.plugs.clone() }
    }
}

/// The simulator protects every input with a diode from ground, but a transistor has none at its gate. With one a net
/// would seem to clamp where a meter shows nothing. An input that stands volts below ground gets none.
fn bare_gate(def: &mut PartDef) {
    const BELOW: f64 = -8.0;
    for pin in def.pins.iter_mut().filter(|pin| pin.kind == PinKind::Input) {
        let max = pin.absolute.map_or(-BELOW, |a| a.max);
        pin.absolute = Some(Range::new(BELOW, max));
    }
}

impl Stand {
    /// Takes the outside world off the board and puts it into the jig.
    pub fn new(p: &Project, d: &Design, leads: impl Into<Leads>, f: &[Firmware]) -> Result<Stand, Diags> {
        let Leads { line, plugs } = leads.into();
        let mut design = d.clone();
        design.defs.iter_mut().flat_map(|def| &mut def.stimuli).for_each(on_the_bench);
        design.defs.iter_mut().filter(|def| def.class == PartClass::Transistor).for_each(bare_gate);
        // A network that no wire goes to is not that of the station.
        let airy: Vec<usize> =
            (0..d.parts.len()).filter(|id| d.def(*id).pins.is_empty() && is_world(d, *id)).map(|id| d.parts[id].def).collect();
        for def in airy {
            design.defs[def].stimuli.iter_mut().filter(|s| s.name == "connected").for_each(|s| s.default.value = 0.0);
        }
        let stays = |id: PartId| line == Line::Usb(id);
        let world: Vec<PartId> = (0..d.parts.len()).filter(|id| !d.def(*id).pins.is_empty() && is_world(d, *id) && !stays(*id)).collect();
        for part in world {
            for pin in 0..design.parts[part].pins.len() {
                unwire(&mut design, PinRef { part, pin });
            }
            // It is not there. A converter that goes on for itself would take most of the time.
            design.parts[part].elements.clear();
            let def = PartDef { behavior: None, ..design.def(part).clone() };
            design.defs.push(def);
            design.parts[part].def = design.defs.len() - 1;
        }
        let mut through = BTreeMap::new();
        for plug in &plugs {
            for pin in 0..design.parts[plug.part].pins.len() {
                let r = PinRef { part: plug.part, pin };
                let own = design.parts[r.part].pins[r.pin].unwrap_or_else(|| {
                    let net = faults::add_net(&mut design, format!("~{}", d.pin_path(r)));
                    wire(&mut design, r, net);
                    net
                });
                if let Some((_, net)) = plug.wires.iter().find(|w| w.0 == pin) {
                    through.insert(*net, own);
                }
            }
        }
        let touched = |net: NetId| through.get(&net).copied().unwrap_or(net);
        // Unplugged until the board has power, and nobody has opened a port that is not there yet.
        let idle = |def: &mut PartDef| {
            def.stimuli.iter_mut().filter(|s| ["connected", "open"].contains(&s.name.as_str())).for_each(|s| s.default.value = 0.0);
        };
        let terminal = match line {
            Line::None => None,
            Line::Usb(id) => {
                let mut def = design.def(id).clone();
                idle(&mut def);
                design.defs.push(def);
                design.parts[id].def = design.defs.len() - 1;
                // The cable ends in the socket, wherever that leads on this board.
                for (pin, real) in d.plugs.iter().filter(|(pin, _)| pin.part == id) {
                    unwire(&mut design, *pin);
                    if let Some(net) = design.parts[real.part].pins[real.pin] {
                        wire(&mut design, *pin, net);
                    }
                }
                Some(id)
            }
            Line::Adapter(port) => {
                // A node of the harness understands whole characters, which a terminal does not.
                let own = super::wires::terminal(d).filter(|t| d.def(*t).package == super::wires::NODES || super::wires::is_can(d, *t));
                let (mut def, part) = match own {
                    Some(own) => (d.def(own).clone(), d.parts[own].clone()),
                    None => terminal(p, port.baud)?,
                };
                idle(&mut def);
                // What the jig hears, and where it talks. A bus is one line for both.
                let (rx, tx) = if port.can.is_some() {
                    (def.pin("H"), def.pin("L"))
                } else if port.pair {
                    (def.pin("A"), def.pin("B"))
                } else {
                    (def.pin("RX"), def.pin("TX"))
                };
                let gnd = def.pin("GND");
                let id = add_part(&mut design, "~terminal", def, part.elements);
                design.parts[id].params = part.params;
                design.parts[id].options = part.options;
                for (pin, net) in [(tx, port.rx), (rx, Some(port.tx)), (gnd, Some(d.ground))] {
                    if let (Some(pin), Some(net)) = (pin, net) {
                        wire(&mut design, PinRef { part: id, pin }, touched(net));
                    }
                }
                if let (Some(CanLine { resistor: true, .. }), Some(low)) = (port.can, port.rx) {
                    faults::resistor(&mut design, "~end", touched(port.tx), touched(low), super::wires::END_OHMS);
                }
                Some(id)
            }
        };
        let image = build_with(p, &design, f)?;
        let written = f.iter().map(|f| f.chip).collect();
        // Nobody holds a bus: an adapter for one listens until it has something to say.
        let held = if let Line::Adapter(port) = line { port.rx.filter(|_| !port.pair).map(touched) } else { None };
        let usb = matches!(line, Line::Usb(_));
        let talks = usb || matches!(line, Line::Adapter(port) if port.rx.is_some());
        let on_can = matches!(line, Line::Adapter(port) if port.can.is_some());
        Ok(Stand { design, image, terminal, talks, on_can, held, through, usb, written })
    }

    /// Where the jig touches this net.
    fn at(&self, net: NetId) -> NetId {
        self.through.get(&net).copied().unwrap_or(net)
    }
}

/// Lets a stimulus begin with something that there is where boards are tested.
fn on_the_bench(s: &mut StimulusDef) {
    if let Some(there) = s.bench.filter(|b| !b.contains(s.default.value)) {
        s.default.value = there.mid();
    }
}

fn is_world(d: &Design, part: PartId) -> bool {
    !d.def(part).on_board() && d.def(part).name != faults::BRIDGE
}

/// What a usual processor does in a second: work on circuits in the unit of [`Session::allow`], and instructions of controllers.
const WORK_PER_SECOND: f64 = 8e7;
const INSTRUCTIONS_PER_SECOND: f64 = 2e8;

/// A test under way.
pub struct Bench<'a> {
    stand: &'a Stand,
    /// Carries the values of this one board; the wiring is that of `stand`.
    board: &'a Design,
    room: Room,
    s: Session,
    rest: Snapshot,
    /// Chips without firmware, while any is: the cores stand still until the last has it.
    blank: Vec<PartId>,
    powered: bool,
    limit: Option<f64>,
    /// What the terminal received before the present part of the story.
    heard: String,
    /// See [`Bench::complaints`].
    complained: BTreeMap<String, String>,
    /// How much of the text earlier steps have read. What the board said before somebody
    /// did something is no answer to that.
    read: usize,
    /// Averages of the last look, until something happens to the board.
    look: Option<(NodeReport, f64)>,
    lost: Option<String>,
    /// The station has the port of the board open, where it has one over USB.
    opened: bool,
    /// The computer has said that it found that port, and not that it is gone.
    found: bool,
    /// Largest supply current of a step so far, averaged over the step.
    pub most_amps: f64,
}

impl<'a> Bench<'a> {
    pub fn new(stand: &'a Stand, board: &'a Design, room: Room) -> Result<Bench<'a>, Diag> {
        let mut s = Session::start(&stand.image, board, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None })?;
        s.ambient(None, room.celsius, 0.0)?;
        if board.mcus().next().is_some() {
            s.hold_core(None, true)?;
        }
        let rest = s.snapshot()?;
        Ok(Bench {
            stand,
            board,
            room,
            s,
            rest,
            blank: stand.written.clone(),
            powered: false,
            limit: None,
            heard: String::new(),
            complained: BTreeMap::new(),
            read: 0,
            look: None,
            lost: None,
            opened: false,
            found: false,
            most_amps: 0.0,
        })
    }

    /// This board has a fault, and a good one the pace `good`.
    pub fn mistrust(&mut self, good: f64) -> Result<(), Diag> {
        mistrust(&mut self.s, good, false)
    }

    /// Work per second since the board got power, for [`Bench::mistrust`].
    pub fn pace(&mut self) -> Result<f64, Diag> {
        self.s.pace()
    }

    /// How much there was to compute for this board since it got power: seconds of a usual processor, counted and not
    /// timed, so that they are the same on every computer.
    pub fn labour(&mut self) -> Result<f64, Diag> {
        if self.lost.is_some() {
            return Ok(0.0);
        }
        let instructions: u64 = self.report()?.firmware.iter().map(|f| f.instructions).sum();
        Ok(self.s.worked()?.0 / WORK_PER_SECOND + instructions as f64 / INSTRUCTIONS_PER_SECOND)
    }

    /// What parts say that they would not forgive, by their paths, the first of each. On a
    /// [lost](Reading::Lost) board that is as far as it got.
    pub fn complaints(&mut self) -> Result<BTreeMap<String, String>, Diag> {
        for line in self.report()?.log.into_iter().filter(|l| l.fault) {
            self.complained.entry(line.part).or_insert(line.text);
        }
        Ok(self.complained.clone())
    }

    /// Statistics begin anew, and with them goes what parts have said.
    fn forget(&mut self) -> Result<(), Diag> {
        self.complaints()?;
        self.look_for_port()?;
        self.s.reset_stats()
    }

    /// Never fails: what the simulator cannot do is a reading, too.
    pub fn step(&mut self, action: &TestAction) -> Reading {
        if let Some(why) = &self.lost {
            return Reading::Lost(why.clone());
        }
        self.try_step(action).unwrap_or_else(|e| {
            let why = e.message.clone();
            self.lost = Some(why.clone());
            Reading::Lost(why)
        })
    }

    fn try_step(&mut self, action: &TestAction) -> Result<Reading, Diag> {
        if let TestAction::MeasureVolts { .. } | TestAction::MeasureSupplyAmps { .. } = action {
            return self.measure(action);
        }
        self.look = None;
        if self.powered {
            self.forget()?;
        }
        let start = self.s.now();
        let reading = match action {
            TestAction::MeasureOhms { from, to, after_seconds, held, .. } => {
                Reading::Number(self.charge(*from, *to, *after_seconds, *held)?.ohms)
            }
            TestAction::MeasureFarads { net, .. } => Reading::Number(self.charge(*net, self.board.ground, 0.0, None)?.farads()),
            TestAction::MeasurePlugs { contacts, to, .. } => Reading::Number(self.between(contacts, *to)?),
            TestAction::MeasureDrop { net, .. } => Reading::Number(self.drop(*net)?),
            TestAction::Power { net, volts, limit_amps } => self.power(*net, *volts, *limit_amps)?,
            TestAction::Flash { net, clock, .. } => self.flash(*net, *clock)?,
            TestAction::Expect { text, within_seconds, never, .. } => self.expect(text, *within_seconds, never)?,
            TestAction::Send { text, after_seconds, then } => {
                self.go(*after_seconds)?;
                self.send(text, then)?
            }
            TestAction::Operator { acts, sees, .. } => self.operate(acts, sees)?,
            TestAction::MeasureVolts { .. } | TestAction::MeasureSupplyAmps { .. } => unreachable!("handled above"),
        };
        match self.limit {
            // Shorter peaks come out of the capacitor in the supply.
            Some(limit) if self.s.now() - start >= POLL => {
                let amps = self.report()?.supply.avg_amps;
                self.most_amps = self.most_amps.max(amps);
                Ok(if amps > limit { Reading::Overload(amps) } else { reading })
            }
            _ => Ok(reading),
        }
    }

    /// Leaves the board alone for so many seconds; `most_amps` knows what it took.
    pub fn idle(&mut self, seconds: f64) {
        let end = self.s.now() + seconds;
        while self.lost.is_none() && self.s.now() < end {
            self.look = None;
            self.step(&TestAction::MeasureSupplyAmps { min: 0.0, max: f64::MAX });
        }
    }

    /// What each of these instruments shows at every moment of so many seconds, while nobody
    /// does anything. After that the board is as before.
    pub fn watch(&mut self, meters: &[&TestAction], seconds: f64) -> Result<Vec<Vec<Reading>>, Diag> {
        let mut shown = vec![Vec::new(); meters.len()];
        if meters.is_empty() || self.lost.is_some() {
            return Ok(shown);
        }
        let before = self.s.snapshot()?;
        let end = self.s.now() + seconds;
        while self.lost.is_none() && self.s.now() < end {
            self.look = None;
            for (shown, meter) in shown.iter_mut().zip(meters) {
                shown.push(self.step(meter));
            }
        }
        self.look = None;
        if self.lost.is_none() {
            self.s.restore(&before)?;
        }
        Ok(shown)
    }

    /// Seconds that this board has seen.
    pub fn now(&self) -> f64 {
        self.s.now()
    }

    /// Voltage of a net at this moment.
    pub fn volts(&mut self, net: NetId) -> Result<f64, Diag> {
        self.s.volts(0, self.stand.at(net))
    }

    fn report(&mut self) -> Result<NodeReport, Diag> {
        self.s.report()?.pop().ok_or_else(|| Diag::error("S021", "the simulator reports no device"))
    }

    /// Lets time pass.
    pub fn go(&mut self, seconds: f64) -> Result<(), Diag> {
        self.s.run_until(self.s.now() + seconds)
    }

    fn measure(&mut self, action: &TestAction) -> Result<Reading, Diag> {
        if self.look.is_none() {
            self.forget()?;
            self.go(station::LOOK)?;
            let r = self.report()?;
            let amps = r.supply.avg_amps;
            self.look = Some((r, amps));
        }
        let Some((r, amps)) = &self.look else { unreachable!("just looked") };
        self.most_amps = self.most_amps.max(*amps);
        if self.limit.is_some_and(|limit| *amps > limit) {
            return Ok(Reading::Overload(*amps));
        }
        Ok(Reading::Number(match action {
            TestAction::MeasureVolts { net, .. } => r.nets.get(self.stand.at(*net)).map_or(0.0, |n| n.avg_volts),
            _ => *amps,
        }))
    }

    /// Holds the leads of the source for resistances to the board at rest.
    fn touch(&mut self, from: NetId, to: NetId, held: Option<PartId>) -> Result<NetId, Diag> {
        let (from, to) = if from == self.board.ground { (to, from) } else { (from, to) };
        let (from, to) = (self.stand.at(from), self.stand.at(to));
        self.at_rest(from, to)?;
        if let Some(button) = held {
            self.s.stimulus(None, button, "pressed", 1.0, 0.0)?;
        }
        self.s.inject(None, from, Injection::Source { volts: station::OHMS_VOLTS, ohms: station::OHMS_SOURCE })?;
        Ok(from)
    }

    /// Resistance to another one, or to ground, of these contacts of the plugs, tied together.
    fn between(&mut self, contacts: &[PinRef], to: Option<PinRef>) -> Result<f64, Diag> {
        let at = |r: &PinRef| self.board.parts[r.part].pins[r.pin];
        let to = to.map_or(Some(self.board.ground), |r| at(&r)).unwrap_or(self.board.ground);
        let mut nets: Vec<NetId> = contacts.iter().filter_map(at).collect();
        nets.sort_unstable();
        nets.dedup();
        let mut siemens = 0.0;
        for net in nets {
            if net == to {
                return Ok(0.0);
            }
            // Nothing else hangs there.
            if [net, to].iter().all(|net| self.board.nets[*net].pins.len() > 1) {
                siemens += 1.0 / self.charge(net, to, 0.0, None)?.ohms.max(1e-3);
            }
        }
        let ohms = 1.0 / siemens;
        Ok(if ohms >= station::OPEN { OPEN_OHMS } else { ohms })
    }

    /// By how much a net lies below ground while the jig draws a current out of it.
    fn drop(&mut self, net: NetId) -> Result<f64, Diag> {
        let net = self.stand.at(net);
        self.at_rest(net, self.board.ground)?;
        self.s.inject(None, net, Injection::Source { volts: -station::DROP_VOLTS, ohms: station::DROP_SOURCE })?;
        let start = self.s.now();
        let mut last = 0.0;
        for look in 1.. {
            self.s.run_until(start + look as f64 * station::SETTLED)?;
            let v = -self.s.volts(0, net)?;
            if (v - last).abs() < station::STEADY * v.abs() || look as f64 * station::SETTLED >= station::PATIENCE {
                return Ok(v);
            }
            last = v;
        }
        Ok(last)
    }

    /// A board without power between the leads of a meter.
    fn at_rest(&mut self, from: NetId, to: NetId) -> Result<(), Diag> {
        let rest = self.rest.clone();
        self.s.restore(&rest)?;
        self.powered = false;
        if let Some(net) = self.stand.held.filter(|net| *net != from && *net != to) {
            self.s.inject(None, net, Injection::Source { volts: 0.0, ohms: station::ADAPTER_OHMS })?;
        }
        if to != self.board.ground {
            self.s.inject(None, to, Injection::Source { volts: 0.0, ohms: 0.0 })?;
        }
        Ok(())
    }

    /// What a meter shows that nobody takes off: at each of [`station::WAITS`] and later, and in the
    /// end, which comes at infinity. [`OPEN_OHMS`] or nothing if there is no end in sight.
    pub fn lasting(&mut self, from: NetId, to: NetId, held: Option<PartId>) -> Result<Vec<(f64, f64)>, Diag> {
        let from = self.touch(from, to, held)?;
        let start = self.s.now();
        let mut volts = Vec::new();
        for t in station::WAITS.into_iter().chain([0.5, 1.0, 2.0, 3.0].map(|n| n * station::CLIMB)) {
            self.s.run_until(start + t)?;
            let v = self.s.volts(0, from)?;
            // A look later tells nothing new, and every one of them takes as long to simulate as all before.
            let rests = volts.last().is_some_and(|(before, last): &(f64, f64)| t - before >= RESTS && (v - last).abs() < STILL);
            volts.push((t, v));
            if rests {
                volts.push((f64::INFINITY, v));
                return Ok(volts.into_iter().map(|(t, v)| (t, shown(v))).collect());
            }
        }
        let [.., (_, one), (_, two), (_, three)] = volts[..] else { unreachable!("three looks") };
        // What fills up comes nearer to its end by the same share in the same time.
        let (first, second) = (two - one, three - two);
        let share = second / first;
        let end = match share {
            _ if second.abs() < STILL => three,
            0.0..0.9 => three + second * share / (1.0 - share),
            _ if second > 0.0 => station::OHMS_VOLTS,
            _ => 0.0,
        };
        volts.push((f64::INFINITY, end));
        Ok(volts.into_iter().map(|(t, v)| (t, shown(v))).collect())
    }

    /// Charges a net of the board at rest from the source for resistances. A meter is read as soon as
    /// it stands still, or `after` so many seconds.
    fn charge(&mut self, from: NetId, to: NetId, after: f64, held: Option<PartId>) -> Result<Charging, Diag> {
        let from = self.touch(from, to, held)?;
        let start = self.s.now();
        let mut curve = Vec::new();
        let mut t = 1e-6;
        let mut last = 0.0;
        loop {
            self.s.run_until(start + t)?;
            let v = self.s.volts(0, from)?;
            curve.push((t, v));
            if after > 0.0 {
                if t >= after {
                    return Ok(Charging { curve, ohms: shown(v) });
                }
                t = (t * 1.3).min(after);
                continue;
            }
            if t >= station::SETTLED {
                let ohms = ohms(v);
                if ohms >= station::OPEN || (ohms - last).abs() < station::STEADY * ohms.abs().max(1.0) || t >= station::PATIENCE {
                    return Ok(Charging { curve, ohms: if ohms >= station::OPEN { OPEN_OHMS } else { ohms.max(0.0) } });
                }
                last = ohms;
                t += station::SETTLED;
            } else {
                t = (t * 1.3).min(station::SETTLED);
            }
        }
    }

    /// Feeds the board from a supply that gives no more than `limit`.
    fn power(&mut self, net: NetId, volts: f64, limit: f64) -> Result<Reading, Diag> {
        let net = self.stand.at(net);
        let volts = volts * self.room.supply;
        if !self.powered {
            let rest = self.rest.clone();
            self.s.restore(&rest)?;
            self.powered = true;
            let plug = self.stand.terminal.filter(|t| self.stand.design.def(*t).stimuli.iter().any(|s| s.name == "connected"));
            if let Some(t) = plug {
                self.s.stimulus(None, t, "connected", 1.0, 0.0)?;
            }
        }
        // Of a board that does not come up nobody has to look longer to know who takes the current.
        self.forget()?;
        let start = self.s.now();
        let mut dt = 10e-6;
        let mut ohms = f64::INFINITY;
        while self.s.now() - start < station::RISE {
            let missing = volts - self.s.volts(0, net)?;
            let next = (missing / limit).max(station::SUPPLY_OHMS);
            if next != ohms {
                ohms = next;
                self.s.inject(None, net, Injection::Source { volts, ohms })?;
            }
            if ohms == station::SUPPLY_OHMS {
                self.limit = Some(self.limit.unwrap_or(0.0) + limit);
                return Ok(Reading::Done);
            }
            self.go(dt)?;
            dt = (dt * 1.1).min(1e-3);
        }
        let reached = volts_text(self.s.volts(0, net)?);
        let taker = self.taker(net)?.map_or(String::new(), |who| format!(", most of which `{who}` takes"));
        let given = format_si(limit, Unit::Ampere);
        Ok(Reading::Refused(format!("only {reached} after {}: the supply gives {given} at most{taker}", seconds_text(station::RISE))))
    }

    /// The part on this net through which most of the current of this step went, if it is one of the design.
    fn taker(&mut self, net: NetId) -> Result<Option<String>, Diag> {
        let amps = self.report()?.parts;
        let on_it = (0..self.board.parts.len()).filter(|p| self.board.parts[*p].pins.contains(&Some(net)));
        let most = on_it.max_by(|a, b| amps[*a].avg_amps.abs().total_cmp(&amps[*b].avg_amps.abs()));
        Ok(most.filter(|p| self.board.def(*p).on_board() && amps[*p].avg_amps != 0.0).map(|p| self.board.parts[p].path.clone()))
    }

    /// The tool can talk to the chip if the chip has power, as soon as the operator has seen the supply come up, and if
    /// its pin, or each of the two whatever the other one does, follows the tool both ways.
    fn flash(&mut self, net: NetId, clock: Option<NetId>) -> Result<Reading, Diag> {
        let data = |chip: &PartId| super::wires::tool_pins(self.board, *chip).0;
        let on = |chip: &PartId| data(chip) == Some(net);
        let cut_off = |chip: &PartId| self.blank.contains(chip) && data(chip).is_none();
        let chip = self.board.mcus().find(on).or_else(|| self.board.mcus().find(cut_off)).or(self.board.mcus().next());
        let Some(mcu) = chip else { return Ok(Reading::Refused("there is no chip to write".into())) };
        let refused = |why: String| Ok(Reading::Refused(why));
        let def = self.board.def(mcu);
        let Some(supply) = def.pins.iter().position(|p| p.kind == PinKind::PowerIn) else {
            return refused("the chip has no supply".into());
        };
        let least = def.pins[supply].operating.map_or(0.0, |r| r.min);
        let fed = self.board.parts[mcu].pins[supply];
        let start = self.s.now();
        let vdd = loop {
            self.go(1e-3)?;
            let vdd = fed.map_or(Ok(0.0), |net| self.s.volts(0, net))?;
            if vdd >= least || self.s.now() - start >= station::CHIP {
                break vdd;
            }
        };
        if faults::starved(self.board, mcu) {
            return refused("the chip has no supply or no ground".into());
        }
        if vdd < least {
            return refused(format!("the chip has {}", volts_text(vdd)));
        }
        let (net, clock) = (self.stand.at(net), clock.map(|c| self.stand.at(c)));
        for (line, other) in std::iter::once((net, clock)).chain(clock.map(|c| (c, Some(net)))) {
            let level = |b: &mut Self, volts: f64, ohms: f64| -> Result<f64, Diag> {
                if let Some(other) = other {
                    b.s.inject(None, other, Injection::Source { volts: vdd - volts, ohms: TOOL_DRIVE })?;
                }
                b.s.inject(None, line, Injection::Source { volts, ohms })?;
                b.go(EDGE)?;
                b.s.volts(0, line)
            };
            level(self, 0.0, TOOL_DRIVE)?;
            let high = level(self, vdd, TOOL_PULL)?;
            let low = level(self, 0.0, TOOL_DRIVE)?;
            for net in std::iter::once(line).chain(other) {
                self.s.inject(None, net, Injection::None)?;
            }
            if high < 0.7 * vdd || low > 0.3 * vdd {
                let which = if clock.is_some() { format!(" at {}", self.board.nets[line].name) } else { String::new() };
                return refused(format!("the line to the chip{which} only gets to {} and {}", volts_text(high), volts_text(low)));
            }
            if !self.board.nets[line].pins.iter().any(|r| r.part == mcu) {
                return refused("the contact does not reach the chip".into());
            }
        }
        // The jig resets the board when the last chip has been written: all of them start as after power-up.
        self.blank.retain(|chip| *chip != mcu);
        if let Some(t) = self.stand.terminal.filter(|_| self.stand.usb) {
            self.s.stimulus(None, t, "open", 0.0, 0.0)?;
            self.opened = false;
        }
        if self.blank.is_empty() {
            self.s.hold_core(None, false)?;
        }
        Ok(Reading::Done)
    }

    /// Everything the terminal has received so far, and how much of it no step waits for any more.
    pub fn told(&mut self) -> Result<(String, usize), Diag> {
        Ok((self.listen()?, self.read))
    }

    fn listen(&mut self) -> Result<String, Diag> {
        let Some(t) = self.stand.terminal else { return Ok(String::new()) };
        let path = &self.stand.design.parts[t].path;
        let now = self.s.report()?.pop().and_then(|mut n| n.consoles.remove(path)).unwrap_or_default();
        // An adapter keeps to itself what the node of the simulator says about frames that came to grief.
        let now = if self.stand.on_can { now.split_inclusive('\n').filter(|l| !super::story::of_the_node(l)).collect() } else { now };
        Ok(format!("{}{now}", self.heard))
    }

    /// What the computer has said about the port since statistics began.
    fn look_for_port(&mut self) -> Result<bool, Diag> {
        if let Some(t) = self.stand.terminal.filter(|_| self.stand.usb) {
            let path = &self.stand.design.parts[t].path;
            let log = self.s.report()?.pop().map_or(Vec::new(), |n| n.log);
            for line in log.iter().filter(|line| line.part == *path) {
                self.found = !line.text.starts_with(PORT_GONE) && (self.found || line.text.starts_with(PORT_FOUND));
            }
        }
        Ok(self.found)
    }

    /// Opens the serial port that the board has over USB, once it has had the time to appear. Says why not if it does not.
    fn open(&mut self) -> Result<Option<Reading>, Diag> {
        if let Some(t) = self.stand.terminal.filter(|_| self.stand.usb && !self.opened) {
            self.go(self.room.opens)?;
            let start = self.s.now();
            while !self.look_for_port()? {
                if self.s.now() - start >= APPEARS {
                    return Ok(Some(Reading::Refused("no serial port of the board has appeared".into())));
                }
                self.go(POLL)?;
            }
            self.s.stimulus(None, t, "open", 1.0, 0.0)?;
            self.opened = true;
        }
        Ok(None)
    }

    fn expect(&mut self, wanted: &str, within: f64, never: &[String]) -> Result<Reading, Diag> {
        if let Some(none) = self.open()? {
            return Ok(none);
        }
        let start = self.s.now();
        // When the text was there for the first time.
        let mut came = None;
        loop {
            let all = self.listen()?;
            if let Some(bad) = never.iter().find(|n| all.contains(n.as_str())) {
                return Ok(Reading::Wrong(format!("it says `{}`", short(line_with(&all, bad)))));
            }
            let fresh = all.get(self.read..).unwrap_or("");
            if let Some(found) = text::find(wanted, fresh) {
                let came = *came.get_or_insert(self.s.now());
                if never.is_empty() || fresh[found.end..].contains('\n') || self.s.now() - came >= REST {
                    self.read += found.end;
                    return Ok(Reading::Text { numbers: found.numbers, line: found.line, after: came - start });
                }
                self.go(POLL)?;
                continue;
            }
            if self.s.now() - start >= within {
                return Ok(Reading::Wrong(format!("{} in {}", instead(wanted, fresh), seconds_text(within))));
            }
            self.go(POLL.min(within - (self.s.now() - start)).max(1e-6))?;
        }
    }

    fn send(&mut self, text: &str, then: &[(f64, String)]) -> Result<Reading, Diag> {
        let Some(t) = self.stand.terminal.filter(|_| self.stand.talks) else {
            return Ok(Reading::Refused("the jig cannot talk to the board".into()));
        };
        if let Some(none) = self.open()? {
            return Ok(none);
        }
        self.read = self.listen()?.len();
        let start = self.s.now();
        self.s.send(None, t, format!("{text}\n").as_bytes())?;
        for (at, text) in then {
            self.s.run_until(start + at)?;
            self.s.send(None, t, format!("{text}\n").as_bytes())?;
        }
        Ok(Reading::Done)
    }

    /// An operator who has done something waits for what comes of it, and answers
    /// as soon as all of it is so: the windows of `sees` are tried earlier than the
    /// source has them, too.
    fn operate(&mut self, acts: &[(f64, Action)], sees: &[Expectation]) -> Result<Reading, Diag> {
        if !acts.is_empty() {
            self.go(REACTION)?;
        }
        self.heard = self.listen()?;
        if !acts.is_empty() {
            self.read = self.heard.len();
        }
        let tries: Vec<Vec<Expectation>> = if acts.is_empty() || !sees.iter().any(demands) {
            vec![sees.to_vec()]
        } else {
            let latest = sees.iter().filter_map(Expectation::window).map(|w| w.0).fold(0.0, f64::max);
            let count = (latest / GLIMPSE + 1e-9) as usize;
            (0..=count).rev().map(|k| sees.iter().map(|e| earlier(e, k as f64 * GLIMPSE)).collect()).collect()
        };
        let checks = tries.iter().flatten();
        let story = Scenario {
            name: "operator".into(),
            duration: span(acts, sees),
            ambient_c: self.room.celsius,
            nodes: 1,
            chain: None,
            judge: false,
            seldom: None,
            air: Vec::new(),
            steps: acts.iter().map(|(at, action)| Step { at: *at, node: None, action: action.clone() }).collect(),
            cuts: Vec::new(),
            expects: checks.map(|c| Expect { node: None, check: c.clone(), text: String::new(), origin: None }).collect(),
            origin: None,
        };
        let start = self.s.now();
        self.complaints()?;
        self.s.begin(&self.stand.design, &story, &RunOptions::default())?;
        for (k, wanted) in tries.iter().enumerate() {
            let last = k + 1 == tries.len();
            let end = if last { story.duration } else { span(acts, wanted) };
            self.s.run_until(start + end)?;
            let checks = self.s.finish()?.checks;
            let seen: Vec<(bool, String)> =
                checks.into_iter().skip(k * sees.len()).take(sees.len()).map(|c| (c.passed, c.measured)).collect();
            if last || seen.iter().all(|s| s.0) {
                return Ok(Reading::Seen(seen));
            }
        }
        Ok(Reading::Seen(Vec::new()))
    }
}

/// What moves by less than this in [`RESTS`] seconds stands still, V: in the minute that nobody waits it would come 1e-5 of the
/// way.
const STILL: f64 = 1e-6 * station::OHMS_VOLTS;
const RESTS: f64 = 5.0;

/// Seconds between two tries of an operator who waits for something.
const GLIMPSE: f64 = 0.1;

/// Not everything passes.
fn demands(e: &Expectation) -> bool {
    e.range().is_none_or(|r| r.min.is_finite() || r.max.is_finite())
}

fn earlier(e: &Expectation, by: f64) -> Expectation {
    let mut e = e.clone();
    if let Some((from, to)) = e.window_mut() {
        let by = by.min(*from);
        (*from, *to) = (*from - by, *to - by);
    }
    e
}

/// Nobody does something sooner after the step before, nor goes on sooner once he has, s.
const REACTION: f64 = 0.2;

/// How long a simulated operator takes: until the last thing there is to see, and until
/// his hands are free again.
pub fn span(acts: &[(f64, Action)], sees: &[Expectation]) -> f64 {
    let done = acts.iter().map(|(at, action)| {
        let lasts = match action {
            Action::Set { over, .. } | Action::Ambient { over, .. } => *over,
            Action::Pulse { hold, .. } => *hold,
            Action::Send { .. } | Action::Hang { .. } => 0.0,
        };
        at + lasts + REACTION
    });
    let seen = sees.iter().filter_map(|e| match e {
        Expectation::Received { by, .. } => Some(*by),
        Expectation::Lit { by, .. } => Some(by.unwrap_or(station::GAZE)),
        other => other.window().map(|w| w.1),
    });
    done.chain(seen).fold(POLL, f64::max)
}

/// How a net took up charge from the source for resistances.
struct Charging {
    curve: Vec<(f64, f64)>,
    ohms: f64,
}

impl Charging {
    /// Capacitance from the time to 63 %.
    fn farads(&self) -> f64 {
        let last = self.curve.last().map_or(0.0, |p| p.1);
        let goal = last * (1.0 - (-1.0f64).exp_());
        let Some(after) = self.curve.iter().position(|p| p.1 >= goal) else { return 0.0 };
        let (t1, v1) = self.curve[after];
        let (t0, v0) = if after == 0 { (0.0, 0.0) } else { self.curve[after - 1] };
        // Between two looks the net follows an exponential.
        let left = |v: f64| (1.0 - v / last).max(1e-12).ln_();
        let share = if v1 > v0 { (left(goal) - left(v0)) / (left(v1) - left(v0)) } else { 1.0 };
        let parallel = station::OHMS_SOURCE * self.ohms / (station::OHMS_SOURCE + self.ohms);
        if parallel > 0.0 { (t0 + share * (t1 - t0)) / parallel } else { 0.0 }
    }
}

/// What the voltage at the end of the source says about the board.
fn ohms(v: f64) -> f64 {
    let drop = station::OHMS_VOLTS - v;
    if drop <= 0.0 { f64::INFINITY } else { station::OHMS_SOURCE * v / drop }
}

/// The same on a meter, which does not tell high resistances from none.
fn shown(v: f64) -> f64 {
    let ohms = ohms(v);
    if ohms >= station::OPEN { OPEN_OHMS } else { ohms.max(0.0) }
}

fn line_with<'t>(all: &'t str, part: &str) -> &'t str {
    all.lines().find(|l| l.contains(part)).unwrap_or(all).trim()
}

/// What came in place of a text: every line once, those that are most like it first, and
/// of those the last.
fn instead(wanted: &str, heard: &str) -> String {
    const MOST: usize = 3;
    let mut lines: Vec<&str> = Vec::new();
    for line in heard.lines().rev().map(str::trim).filter(|l| !l.is_empty()) {
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return "nothing".into();
    }
    let words: Vec<&str> = wanted.split_whitespace().collect();
    lines.sort_by_key(|l| std::cmp::Reverse(words.iter().filter(|w| l.split_whitespace().any(|x| x == **w)).count()));
    let shown: Vec<String> = lines.iter().take(MOST).map(|l| format!("`{}`", short(l))).collect();
    let more = lines.len() - shown.len();
    let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
    format!("only {}{rest}", shown.join(", "))
}

/// As much of a line as somebody needs to know it again: a board that starts over and
/// over never ends its line.
fn short(line: &str) -> String {
    match line.char_indices().nth(60) {
        Some((end, _)) => format!("{}..", &line[..end]),
        None => line.into(),
    }
}

pub fn volts_text(v: f64) -> String {
    if v.abs() < 1e-4 { "0 V".into() } else { format_si(v, Unit::Volt) }
}

fn seconds_text(s: f64) -> String {
    format_si(s, Unit::Second)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line that nearly was the answer tells more than the one that happened to be last.
    #[test]
    fn what_came_in_place_of_a_text() {
        let heard = "ready\nTEST ok, strip off\nON 80.1lx\nON 80.1lx\nON 80.3lx\n";
        assert_eq!(instead("TEST ok, strip on", heard), "only `TEST ok, strip off`, `ON 80.3lx`, `ON 80.1lx` and 1 more");
        assert_eq!(instead("x", " \n"), "nothing");
        assert_eq!(instead("T={}", "boot\n"), "only `boot`");
    }

    /// A package may start with something else than there is where boards are tested.
    #[test]
    fn begins_with_what_there_is() {
        let start = |value: f64, bench: Option<Range>| {
            let default = Quantity::new(value, Unit::One);
            let mut s = StimulusDef {
                name: "lux".into(),
                default,
                range: None,
                bench,
                passing: false,
                differs: false,
                instrument: false,
                aside: false,
                brief: String::new(),
                ask: None,
                hand: None,
            };
            on_the_bench(&mut s);
            s.default.value
        };
        let lamp = Some(Range::new(100.0, 1000.0));
        assert_eq!([start(0.0, lamp), start(300.0, lamp), start(0.0, None)], [550.0, 300.0, 0.0]);
    }
}
