//! What the jig can be connected to on this board.

use super::bench::{Bench, Leads, Line, Reading, Room, Stand};
use super::draft::{ToolLines, Wires};
use super::faults;
use super::probes::{self, Places};
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::{Firmware, RunOptions, Session, SessionOptions, build_with, run_scenario};

/// Enough for any board of this kind, A. Shows what a good one takes; the plan
/// gets a limit that fits.
const PLENTY: f64 = 3.0;

/// A supply has its voltage from this share of it on: what is written in the source may
/// leave out what a diode takes.
const LIVE: f64 = 0.7;
/// The same for one whose voltage is written nowhere, V.
const LIVE_VOLTS: f64 = 1.0;
/// So long a regulator or a firmware may take to switch it on, s.
const SETTLES: f64 = 1.0;

/// All connections but the supplies, for which see [`feed`].
pub fn wires(d: &Design, l: &Layout, f: &[Firmware], notes: &mut Vec<Diag>) -> Wires {
    let mut said = Vec::new();
    let mut all = joined(d, l, f, None, &mut said);
    if let Some(cable) = all.usb.as_ref().and_then(|usb| socket(d, usb.computer)) {
        // The cable of the computer stays in there, so no other plug goes in.
        said.clear();
        all = joined(d, l, f, Some(cable), &mut said);
    }
    notes.append(&mut said);
    all
}

/// The same, without a plug for the socket `cable`.
fn joined(d: &Design, l: &Layout, f: &[Firmware], cable: Option<PartId>, notes: &mut Vec<Diag>) -> Wires {
    let mut plugs = plugs(d, l);
    plugs.retain(|plug| Some(plug.part) != cable);
    let in_a_socket: Vec<NetId> = plugs.iter().flat_map(|plug| &plug.wires).map(|w| w.1).collect();
    let mut places = Places::of(d, l);
    let (mut wanted, _) = probes::reachable(d, &places);
    wanted.retain(|n| !in_a_socket.contains(n));
    // Without ground there is no test, without power no firmware, and nothing says more
    // about a board than what it sends.
    let supplies = wanted.iter().copied().filter(|n| d.nets[*n].kind != NetKind::Signal);
    let speaks = terminal(d).map(|part| lines(d, part)).unwrap_or_default();
    let first: Vec<NetId> = supplies.chain(programs(d, f)).chain(speaks.iter().map(|line| line.0)).collect();
    places.settle(d, l, &wanted, &first);
    let (mut wanted, mut closed) = probes::reachable(d, &places);
    wanted.retain(|n| !in_a_socket.contains(n));
    closed.retain(|c| !in_a_socket.contains(&c.0));
    let mut nets: Vec<NetId> = probes::probes(&places, &wanted, &first).into_iter().map(|p| p.net).collect();
    for net in wanted.iter().filter(|n| !nets.contains(n)) {
        let text = format!("no room for a contact on {}: it would stand less than 2.4 mm from another", d.nets[*net].name);
        notes.push(Diag::note("Q008", text).help("move its test point"));
    }
    for (net, what, help) in closed {
        notes.push(Diag::note("Q008", format!("no contact gets to {}: {what}", d.nets[net].name)).help(help));
    }
    nets.extend(&in_a_socket);
    nets.sort_by_key(|n| (d.nets[*n].kind as usize, *n));
    if nets.first() != Some(&d.ground) {
        let help = "add a test point on the solder side: `GND -- tp: TestPoint` and `place tp bottom`";
        notes.push(Diag::warning("Q001", "no contact reaches ground: the jig can measure nothing and feed nothing").help(help));
        nets.clear();
    }
    let (serial, usb) = serial(d, &nets, notes);
    // The computer hangs on these, and what it has there no document of the board says.
    let taken = usb.as_ref().map(|usb| data_lines(d, usb.computer)).unwrap_or_default();
    nets.retain(|n| !taken.contains(n));
    let program = program(d, f, &nets, notes);
    let others = (0..d.nets.len()).filter(|n| !nets.contains(n) && !taken.contains(n) && connects(d, *n)).collect();
    let pairs = pairs(d, l);
    Wires { nets, plugs, others, pairs, feeds: Vec::new(), limit: PLENTY, serial, usb, program, first, places }
}

/// Whether this net joins anything on the board. Another one ends at a contact of a connector.
pub fn connects(d: &Design, net: NetId) -> bool {
    d.pins_on(net).filter(|(r, _)| d.def(r.part).on_board()).count() > 1
}

/// Two nets each, neither of them ground, with a part of two pins between them or pads that solder can join.
fn pairs(d: &Design, l: &Layout) -> Vec<(NetId, NetId)> {
    let parts = d.real_parts().filter_map(|(_, p)| if let [Some(a), Some(b)] = p.pins[..] { Some((a, b)) } else { None });
    let at = |r: PinRef| d.parts[r.part].pins[r.pin];
    let pads = faults::neighbours(d, l).into_iter().filter_map(|(a, b)| at(a).zip(at(b)));
    let known = |(a, b): &(NetId, NetId)| a != b && *a != d.ground && *b != d.ground;
    let mut all: Vec<(NetId, NetId)> = parts.chain(pads).map(|(a, b)| (a.min(b), a.max(b))).filter(known).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// A plug for every connector that one goes into, each with the nets that no plug before it has. Ground has a
/// contact of its own: what hangs on the board through a plug alone tells nothing about its ground.
fn plugs(d: &Design, l: &Layout) -> Vec<JigPlug> {
    let mut known = vec![d.ground];
    let mut all = Vec::new();
    for (part, _) in d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Connector && l.placement(*id).is_some()) {
        // Wires go onto the pins of a header one by one.
        if !d.body(part).openings.iter().any(|o| matches!(o.kind, OpeningKind::Plug | OpeningKind::Window)) {
            continue;
        }
        let mut wires = Vec::new();
        for (pin, net) in d.parts[part].pins.iter().enumerate() {
            if let Some(net) = net.filter(|net| !known.contains(net) && connects(d, *net)) {
                known.push(net);
                wires.push((pin, net));
            }
        }
        all.push(JigPlug { part, wires });
    }
    all
}

impl Wires {
    pub fn leads(&self) -> Leads {
        let line = self.usb.as_ref().map_or(self.serial.into(), |usb| Line::Usb(usb.computer));
        Leads { line, plugs: self.plugs.clone() }
    }

    /// Whether a plug touches this net.
    pub fn in_a_socket(&self, net: NetId) -> bool {
        self.plugs.iter().any(|plug| plug.wires.iter().any(|w| w.1 == net))
    }
}

/// Finds out what the jig has to feed. `good` is a board with nominal values.
///
/// What feeds the board in `harness` comes from the jig. Of any other supply nobody says
/// where it comes from: it may lie behind a diode, or behind a switch. One that has its
/// voltage by itself is the work of the board, and a jig that fed it would hide that a part
/// of that is missing. One that stays without would leave all behind it untested.
pub fn feed(d: &Design, good: &Stand, wires: &mut Wires, notes: &mut Vec<Diag>) -> Result<(), Diag> {
    let source = |net: NetId, from_outside: bool| {
        d.pins_on(net).any(|(r, pin)| pin.kind == PinKind::PowerOut && d.def(r.part).on_board() != from_outside)
    };
    let mut told = Vec::new();
    let sources: Vec<NetId> = (0..d.nets.len()).filter(|n| *n != d.ground && source(*n, true) && !source(*n, false)).collect();
    let supplies = (0..d.nets.len()).filter(|n| d.nets[*n].kind == NetKind::Power && !source(*n, false));
    let (fed, others): (Vec<NetId>, Vec<NetId>) = supplies.partition(|n| sources.contains(n));
    for net in fed.into_iter().chain(others) {
        let n = &d.nets[net];
        if !sources.contains(&net) && !wires.feeds.is_empty() && lives(d, good, wires, net)? {
            continue;
        }
        let reached = wires.nets.contains(&net);
        let Some(volts) = n.volts.filter(|_| reached) else {
            let why = if reached { "the source gives it no voltage" } else { "no contact reaches it" };
            let text = format!("the jig cannot feed {}: {why}. The board is only measured while it is off", n.name);
            notes.push(Diag::warning("Q002", text).help("without power neither the regulator nor the firmware is tested"));
            wires.feeds.clear();
            return Ok(());
        };
        if !sources.contains(&net) && !sources.is_empty() {
            let names = |all: &[NetId]| all.iter().map(|n| d.nets[*n].name.as_str()).collect::<Vec<_>>().join(" and ");
            let on: Vec<NetId> = wires.feeds.iter().map(|f| f.0).collect();
            let unnamed: Vec<NetId> = sources.iter().copied().filter(|n| d.nets[*n].kind != NetKind::Power).collect();
            let why = if on.is_empty() {
                format!("the source gives {} no voltage", names(&unnamed))
            } else {
                format!("{} has no voltage while {} {} on", n.name, names(&on), if on.len() == 1 { "is" } else { "are" })
            };
            let text = format!("the jig feeds {} itself: {why}. What it gets its voltage through is not tested under power", n.name);
            told.push(Diag::note("Q002", text));
        }
        wires.feeds.push((net, volts));
    }
    notes.extend(told);
    Ok(())
}

/// Whether a supply has its voltage as soon as the jig feeds the others, or once the
/// firmware runs.
fn lives(d: &Design, good: &Stand, wires: &Wires, net: NetId) -> Result<bool, Diag> {
    let mut b = Bench::new(good, &good.design, Room::USUAL)?;
    for (net, volts) in &wires.feeds {
        if b.step(&TestAction::Power { net: *net, volts: *volts, limit_amps: wires.limit }) != Reading::Done {
            return Ok(false);
        }
    }
    let enough = |b: &mut Bench| -> Result<bool, Diag> {
        b.idle(SETTLES);
        Ok(d.nets[net].volts.map_or(LIVE_VOLTS, |v| v * LIVE) <= b.volts(net)?)
    };
    if enough(&mut b)? {
        return Ok(true);
    }
    let mut write = |(_, lines): &(PartId, ToolLines)| b.step(&lines.write(String::new(), String::new())) == Reading::Done;
    let written = !wires.program.is_empty() && wires.program.iter().all(&mut write);
    if written { enough(&mut b) } else { Ok(false) }
}

/// How many texts the scenarios expect from a terminal, and how many they send to it.
fn talk(d: &Design, terminal: PartId) -> (usize, usize) {
    let checks = d.scenarios.iter().flat_map(|s| &s.expects);
    let steps = d.scenarios.iter().flat_map(|s| &s.steps);
    (
        checks.filter(|e| matches!(&e.check, Expectation::Received { part, .. } if *part == terminal)).count(),
        steps.filter(|s| matches!(&s.action, Action::Send { part, .. } if *part == terminal)).count(),
    )
}

/// Whoever answers on a serial line: a terminal, or a node of `world/serial-node`.
fn on_a_line(d: &Design, part: PartId) -> bool {
    let def = d.def(part);
    def.package == "world/terminal" || is_can(d, part) || (def.package == NODES && (is_pair(d, part) || def.pin("RX").is_some()))
}

/// Parts that pass on whole characters.
pub const NODES: &str = "world/serial-node";

/// Whether this is a node at the two wires of RS-485.
pub fn is_pair(d: &Design, part: PartId) -> bool {
    d.def(part).package == NODES && d.def(part).pin("A").is_some()
}

/// Whether this is a node at the two wires of a CAN bus. It passes on whole frames.
pub fn is_can(d: &Design, part: PartId) -> bool {
    d.def(part).package == "world/can-node" && d.def(part).pin("H").is_some()
}

/// Whether the bytes of this terminal are written as numbers.
pub fn is_hex(d: &Design, terminal: PartId) -> bool {
    d.def(terminal).package == NODES && d.parts[terminal].params.get("hex").is_some_and(|hex| hex.value > 0.0)
}

/// The terminal that the scenarios listen to most, or at least talk to: the station
/// stands in for it. Without one it is the computer that opens the serial port which the device has
/// over USB.
pub fn terminal(d: &Design) -> Option<PartId> {
    let most = |fits: fn(&Design, PartId) -> bool| {
        let all = (0..d.parts.len()).filter(|p| fits(d, *p) && talk(d, *p) != (0, 0));
        all.max_by_key(|p| (talk(d, *p), std::cmp::Reverse(*p)))
    };
    most(on_a_line).or_else(|| most(is_computer))
}

fn is_computer(d: &Design, part: PartId) -> bool {
    d.def(part).package == "world/computer"
}

/// The socket in which the cable of this computer ends.
fn socket(d: &Design, computer: PartId) -> Option<PartId> {
    let pin = PinRef { part: computer, pin: d.def(computer).pin("DP")? };
    let on_net = d.parts[computer].pins[pin.pin].into_iter().flat_map(|net| d.pins_on(net)).map(|(r, _)| r);
    d.plugged(pin).chain(on_net).map(|r| r.part).find(|part| d.def(*part).class == PartClass::Connector)
}

/// The two lines of USB from the socket to the chip.
fn data_lines(d: &Design, computer: PartId) -> Vec<NetId> {
    let mut lines: Vec<NetId> = ["DP", "DM"].iter().filter_map(|pin| d.net_of(computer, pin)).collect();
    let of_chips = d.functions.iter().filter(|f| f.interface == Interface::Usbfs);
    lines.extend(of_chips.flat_map(|f| ["dp", "dm"].map(|role| wire(d, f, role))).flatten());
    // What lies between is a resistor of some ohms.
    let beside = |net: &NetId| {
        let resistors = d.pins_on(*net).map(|(r, _)| r.part).filter(|p| d.def(*p).class == PartClass::Resistor);
        resistors.flat_map(|p| d.parts[p].pins.iter().flatten().copied()).collect::<Vec<_>>()
    };
    let more: Vec<NetId> = lines.iter().flat_map(beside).filter(|n| d.nets[*n].kind == NetKind::Signal).collect();
    lines.extend(more);
    lines
}

fn wire(d: &Design, f: &PinFunction, role: &str) -> Option<NetId> {
    d.parts[f.part].pins[f.pins.iter().find(|(r, _)| r == role)?.1]
}

/// The serial port that a terminal hears, be it through resistors: of several the one it is
/// wired to.
pub fn line_behind(d: &Design, terminal: PartId) -> Option<&PinFunction> {
    let all: Vec<&PinFunction> = d.functions.iter().filter(|f| f.interface == Interface::Uart).collect();
    let mut near: Vec<NetId> = d.net_of(terminal, "RX").into_iter().collect();
    let mut next = 0;
    while next < near.len() {
        if let Some(f) = all.iter().find(|f| wire(d, f, "tx") == Some(near[next])) {
            return Some(f);
        }
        let resistors = d.pins_on(near[next]).map(|(r, _)| r.part).filter(|p| d.def(*p).class == PartClass::Resistor);
        let behind = resistors.flat_map(|p| d.parts[p].pins.iter().flatten().copied());
        let new: Vec<NetId> = behind.filter(|n| d.nets[*n].kind == NetKind::Signal && !near.contains(n)).collect();
        near.extend(new);
        next += 1;
    }
    all.first().copied()
}

/// Where the board sends and, if it does, listens: at the terminal, and at the pins of
/// the chip behind it.
fn lines(d: &Design, terminal: PartId) -> Vec<(NetId, Option<NetId>)> {
    if is_computer(d, terminal) {
        return Vec::new();
    }
    if is_pair(d, terminal) || is_can(d, terminal) {
        let [a, b] = if is_can(d, terminal) { ["H", "L"] } else { ["A", "B"] };
        let wires = d.net_of(terminal, a).zip(d.net_of(terminal, b));
        return wires.map(|(a, b)| (a, Some(b))).into_iter().collect();
    }
    let role = |name: &str| wire(d, line_behind(d, terminal)?, name);
    let ends = [(d.net_of(terminal, "RX"), d.net_of(terminal, "TX")), (role("tx"), role("rx"))];
    ends.into_iter().filter_map(|(tx, rx)| Some((tx?, rx))).collect()
}

/// The resistor at each end of a CAN bus, ISO 11898-2.
pub const END_OHMS: f64 = 120.0;

/// Whether the board has a resistor between the two wires, in one piece or in two, be it behind a switch: then the one of
/// an adapter would hide that it is missing.
fn ends_the_bus(d: &Design, h: NetId, l: NetId) -> bool {
    // More is there to measure something.
    const MOST: f64 = 2.0 * END_OHMS;
    let mut open = vec![(h, 0.0, Vec::new())];
    while let Some((net, ohms, by)) = open.pop() {
        for (r, _) in d.pins_on(net).filter(|(r, _)| d.def(r.part).on_board() && !by.contains(&r.part) && by.len() < 3) {
            for e in &d.parts[r.part].elements {
                let more = match e.kind {
                    ElementKind::Resistor if d.def(r.part).class == PartClass::Resistor => e.params["ohms"],
                    ElementKind::Switch if d.def(r.part).class == PartClass::Switch => 0.0,
                    _ => continue,
                };
                let ends: Vec<usize> = e.nodes.iter().filter_map(|n| if let Node::Pin(pin) = n { Some(*pin) } else { None }).collect();
                let others = ends.iter().filter(|pin| ends.contains(&r.pin) && **pin != r.pin);
                for to in others.filter_map(|pin| d.parts[r.part].pins[*pin]) {
                    if ohms + more > MOST || d.nets[to].kind != NetKind::Signal {
                        continue;
                    }
                    if to == l {
                        return true;
                    }
                    open.push((to, ohms + more, [&by[..], &[r.part]].concat()));
                }
            }
        }
    }
    false
}

/// The lines that the jig listens on and talks on, or the socket that has them.
fn serial(d: &Design, nets: &[NetId], notes: &mut Vec<Diag>) -> (Option<SerialPort>, Option<UsbPort>) {
    let part = terminal(d);
    if part.is_none_or(|p| talk(d, p).0 == 0) {
        let (text, help) = if d.firmware.is_empty() {
            ("there is no firmware: the test knows the board by voltages, currents and what a person sees", "")
        } else {
            (
                "no scenario says what the firmware sends to a terminal: the test sees of the firmware only what a person sees",
                "connect a `Terminal` in `harness` and `expect` a line of text from it",
            )
        };
        let note = Diag::note("Q003", text);
        notes.push(if help.is_empty() { note } else { note.help(help) });
    }
    let Some(part) = part else { return (None, None) };
    if is_computer(d, part) {
        let usb = socket(d, part).map(|plug| UsbPort { computer: part, plug: d.parts[plug].refdes.clone() });
        if usb.is_none() {
            let text =
                "no connector leads to the serial port that the board has over USB: the test sees of the firmware only what a person sees";
            notes.push(Diag::warning("Q003", text).help("wire the computer of the harness to the contacts of the socket"));
        }
        return (None, usb);
    }
    let reached = |net: &NetId| nets.contains(net);
    let lines = lines(d, part);
    let whole = lines.iter().find(|(tx, rx)| reached(tx) && rx.iter().all(reached));
    let can = is_can(d, part);
    let pair = can || is_pair(d, part);
    // One wire of a bus alone says nothing.
    let Some((tx, rx)) = whole.or_else(|| lines.iter().find(|(tx, _)| reached(tx) && !pair)) else {
        let text = "no contact reaches the line on which the board sends: the test sees of the firmware only what a person sees";
        notes.push(Diag::warning("Q003", text).help("add test points to both lines, or a connector with round holes"));
        return (None, None);
    };
    if whole.is_none() {
        let text = "no contact reaches the line on which the board listens: the jig hears it and cannot talk to it";
        notes.push(Diag::note("Q003", text).help("add a test point to it, or move the one it has"));
    }
    let rate = |name: &str, usual: f64| d.parts[part].params.get(name).map_or(usual, |b| b.value) as u32;
    let baud = if can { rate("rate", 1e6) } else { rate("baud", 115200.0) };
    let can = can.then(|| CanLine { fast: rate("fast", 0.0), resistor: !rx.is_some_and(|rx| ends_the_bus(d, *tx, rx)) });
    (Some(SerialPort { tx: *tx, rx: rx.filter(reached), baud, pair, hex: is_hex(d, part), can }), None)
}

/// The nets through which a chip gets its firmware: SWDIO and SWCLK, or the only one.
pub fn tool_pins(d: &Design, chip: PartId) -> (Option<NetId>, Option<Option<NetId>>) {
    let def = d.def(chip);
    let net = |pin: usize| d.parts[chip].pins[pin];
    let of = |interface| def.ports.iter().find(|p| p.interface == interface);
    let role = |port: &PortDef, name: &str| port.roles.iter().find(|r| r.0 == name).and_then(|r| net(r.1));
    if let Some(swd) = of(Interface::Swd) {
        return (role(swd, "swdio"), Some(role(swd, "swclk")));
    }
    let port = of(Interface::Swio).and_then(|p| p.roles.first()).map(|r| r.1);
    let access = def.needs.iter().find_map(|n| if let Need::Access { pin } = n { Some(*pin) } else { None });
    (port.or(access).and_then(net), None)
}

/// Those of all chips that get any.
fn programs(d: &Design, all: &[Firmware]) -> impl Iterator<Item = NetId> {
    all.iter().map(|f| tool_pins(d, f.chip)).flat_map(|(data, clock)| data.into_iter().chain(clock.flatten()))
}

/// The same for each firmware as far as contacts reach them.
fn program(d: &Design, all: &[Firmware], nets: &[NetId], notes: &mut Vec<Diag>) -> Vec<(PartId, ToolLines)> {
    let mut found = Vec::new();
    let reached = |net: Option<NetId>| net.filter(|n| nets.contains(n));
    for f in all {
        let (data, clock) = tool_pins(d, f.chip);
        let two = clock.is_some();
        if let (Some(data), Some(clock)) = (reached(data), clock.map_or(Some(None), |c| reached(c).map(Some))) {
            found.push((f.chip, ToolLines { data, clock }));
            continue;
        }
        let whose = if all.len() > 1 { format!(" of {}", d.parts[f.chip].path) } else { String::new() };
        let what = if two { "both programming pins, SWDIO and SWCLK" } else { "the programming pin" };
        let text = format!("no contact reaches {what}{whose}: the jig cannot write the firmware, and nothing that needs it is tested");
        let help = format!("add a test point to {}, or order chips that are programmed already", if two { "each" } else { "it" });
        notes.push(Diag::warning("Q004", text).help(help));
    }
    found
}

/// A line that one device sends to the next in a scenario with several of them,
/// and what the next makes of it. On the jig the terminal is the device before.
pub fn relay(p: &Project, d: &Design, f: &[Firmware], serial: Option<SerialPort>) -> Result<Option<(String, String)>, Diags> {
    let chained = d.scenarios.iter().find_map(|s| Some((s, s.chain?)).filter(|(s, _)| s.nodes > 1));
    let (Some((sc, terminal)), Some(_), false) = (chained, serial.and_then(|s| s.rx), f.is_empty()) else { return Ok(None) };
    let image = build_with(p, d, f)?;
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
    let r = run_scenario(&mut Session::start(&image, d, &options)?, d, sc, &RunOptions::default())?;
    let path = &d.parts[terminal].path;
    let said = |node: usize| r.nodes.get(node).and_then(|n| n.consoles.get(path)).map(String::as_str).unwrap_or("");
    let own: Vec<&str> = said(0).lines().map(str::trim).filter(|l| l.len() > 2).collect();
    let passed_on = |line: &&str| said(1).lines().map(str::trim).find(|a| a.contains(*line) && a != line && !own.contains(a));
    // The last one: by then all devices have started.
    Ok(own.iter().rev().find_map(|line| Some((line.to_string(), passed_on(line)?.to_string()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::compile;

    /// The sensor node with a test point for the line it sends on and one for the line it
    /// listens on, here: what the jig can do with them, and the notes about it. The holes
    /// of the plug are at 16.19 (ground), 18.73, 21.27 and 23.81 mm, all at 5 mm.
    fn node(tx: (f64, f64), rx: (f64, f64), change: (&str, &str)) -> (Design, Option<SerialPort>, Vec<Diag>) {
        let mut p = Project::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plan/node")).unwrap();
        let file = p.manifest.device.hardware.clone();
        let text = std::fs::read_to_string(p.root.join(&file)).unwrap();
        assert!(text.contains(change.0));
        p.overlay.insert(file, text.replace(change.0, change.1));
        let d = compile(&p).design.unwrap();
        let on = |net: &str| {
            let point = |id: &PartId| d.def(*id).class == PartClass::TestPoint && d.net_of(*id, "P").is_some_and(|n| d.nets[n].name == net);
            (0..d.parts.len()).find(point)
        };
        let at = |part: PartId, (x_mm, y_mm), layer| Placement { part, x_mm, y_mm, rot_deg: 90.0, face: layer };
        let mut l = Layout::default();
        l.placements.push(at(d.part_by_path("plug").unwrap(), (20.0, 5.0), Face::Top));
        l.placements.extend(on("SERIAL_TX").map(|id| at(id, tx, Face::Bottom)));
        l.placements.extend(on("SERIAL_RX").map(|id| at(id, rx, Face::Bottom)));
        let mut notes = Vec::new();
        let serial = wires(&d, &l, &[], &mut notes).serial;
        (d, serial, notes)
    }

    /// The adapter ends the bus where the board does not: with one resistor, with two and their middle, behind a switch.
    #[test]
    fn who_ends_the_bus() {
        let ends = |parts: &str| {
            let mut p = Project::detached();
            let source = format!(
                "use world/can-node\nuse passive\nuse switch/sk12d07\ndevice X {{\n net V 3.3V\n net GND ground\n net H\n net L\n net M\n \
                 {parts}\n harness {{ hub: CanNode; hub.H -- H; hub.L -- L; hub.GND -- GND }}\n}}\n"
            );
            p.overlay.insert(p.manifest.device.hardware.clone(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            let net = |name: &str| d.net_by_name(name).unwrap();
            ends_the_bus(&d, net("H"), net("L"))
        };
        let bias = "H -- b1: Res(1k) -- V\n L -- b2: Res(1k) -- GND\n ";
        assert!(!ends(bias));
        assert!(ends(&format!("{bias}H -- r: Res(120) -- L")));
        assert!(ends("H -- r1: Res(51) -- M\n L -- r2: Res(51) -- M\n M -- c: Cap(4.7nF) -- GND"));
        assert!(ends("s: SlideSwitchBig\n s.COM -- H\n s.ONE -- r: Res(120) -- L"));
        // For a measurement, and to a middle that is ground.
        assert!(!ends("H -- r: Res(10k) -- L"));
        assert!(!ends("H -- r1: Res(51) -- GND\n L -- r2: Res(51) -- GND"));
    }

    /// Of all terminals of the harness the one that the scenarios have most to do with.
    #[test]
    fn who_is_heard_is_the_terminal() {
        let of = |scenario: &str| {
            let mut p = Project::detached();
            let source = format!(
                "use world/terminal\nuse passive\ndevice X {{\n net V 3.3V\n net GND ground\n net A\n net B\n A -- r: Res(1k) -- GND\n \
                 B -- s: Res(1k) -- V\n harness {{ log: Terminal; term: Terminal; log.GND -- GND; term.GND -- GND; A -- log.RX; A -- term.RX; \
                 B -- log.TX }}\n}}\nscenario s for 1s {{\n{scenario}\n}}\n"
            );
            p.overlay.insert(p.manifest.device.hardware.clone(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            terminal(&d).map(|part| d.parts[part].path.clone())
        };
        assert_eq!(of("expect volts A ..1V"), None);
        assert_eq!(of("expect term \"a\""), Some("term".into()));
        assert_eq!(of("expect log \"a\"\nexpect term \"b\""), Some("log".into()));
        // A device that only takes commands can be told something on the jig as well.
        assert_eq!(of("at 1ms send term \"on\""), Some("term".into()));
        assert_eq!(of("at 1ms send log \"on\"\nat 2ms send log \"off\"\nexpect term \"a\""), Some("term".into()));
    }

    #[test]
    fn who_cannot_talk_still_listens() {
        let port = |d: &Design, rx: bool| {
            let rx = d.net_by_name("SERIAL_RX").filter(|_| rx);
            Some(SerialPort { tx: d.net_by_name("SERIAL_TX").unwrap(), rx, baud: 115200, pair: false, hex: false, can: None })
        };
        let codes = |notes: &[Diag]| notes.iter().map(|n| (n.code.clone(), n.severity)).collect::<Vec<_>>();
        let (d, serial, notes) = node((5.0, 5.0), (8.0, 5.0), ("", ""));
        assert_eq!((serial, codes(&notes)), (port(&d, true), vec![]));
        // No room for two contacts.
        let (d, serial, notes) = node((5.0, 5.0), (7.0, 5.0), ("", ""));
        let two = [("Q008".into(), Severity::Note), ("Q003".into(), Severity::Note)];
        assert_eq!((serial, codes(&notes)), (port(&d, false), two.to_vec()));
        // A board that never listens lacks nothing.
        let (d, serial, notes) = node((5.0, 5.0), (8.0, 5.0), ("        mcu.uart(serial).rx -- term.TX\n", ""));
        assert_eq!((serial, codes(&notes)), (port(&d, false), vec![]));
        // Ground has one hole, and it keeps that.
        let (_, serial, notes) = node((16.19, 6.5), (5.0, 5.0), ("", ""));
        let two = [("Q008".into(), Severity::Note), ("Q003".into(), Severity::Warning)];
        assert_eq!((serial, codes(&notes)), (None, two.to_vec()));
    }
}
