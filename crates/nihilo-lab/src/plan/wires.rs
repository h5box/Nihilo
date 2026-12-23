//! What the jig can be connected to on this board.

use super::draft::{Feed, Wires};
use super::probes;
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::{Firmware, RunOptions, Session, SessionOptions, build_with, run_scenario};

/// Enough for any board of this kind, A. Shows what a good one takes; the plan
/// gets a limit that fits.
const PLENTY: f64 = 3.0;

pub fn wires(d: &Design, l: &Layout, f: Option<&Firmware>, notes: &mut Vec<Diag>) -> Wires {
    let (wanted, closed) = probes::reachable(d, l);
    let mut nets: Vec<NetId> = probes::probes(d, l, &wanted).into_iter().map(|p| p.net).collect();
    for net in wanted.iter().filter(|n| !nets.contains(n)) {
        let text = format!("no room for a contact on {}: it would stand less than 2.4 mm from another", d.nets[*net].name);
        notes.push(Diag::note("Q008", text).help("move its test point"));
    }
    for (net, what, help) in closed {
        notes.push(Diag::note("Q008", format!("no contact gets to {}: {what}", d.nets[net].name)).help(help));
    }
    if nets.first() != Some(&d.ground) {
        let help = "add a test point: `tp: TestPoint` on the solder side and `tp.P -- GND`";
        notes.push(Diag::warning("Q001", "no contact reaches ground: the jig can measure nothing and feed nothing").help(help));
        nets.clear();
    }
    let feeds = feeds(d, &nets, notes);
    let serial = serial(d, &nets, notes);
    let program = f.and_then(|_| program(d, &nets, notes));
    Wires { nets, feeds, limit: PLENTY, serial, program }
}

/// Supplies that no part of the board makes, and their voltage.
fn feeds(d: &Design, nets: &[NetId], notes: &mut Vec<Diag>) -> Vec<Feed> {
    let mut feeds = Vec::new();
    for (net, n) in d.nets.iter().enumerate() {
        let made = d.pins_on(net).any(|(r, pin)| pin.kind == PinKind::PowerOut && !d.def(r.part).is_virtual());
        if n.kind != NetKind::Power || made {
            continue;
        }
        let reached = nets.contains(&net);
        match n.volts {
            Some(volts) if reached => feeds.push((net, volts)),
            _ => {
                let why = if reached { "the source gives it no voltage" } else { "no contact reaches it" };
                let text = format!("the jig cannot feed {}: {why}. The board is only measured while it is off", n.name);
                notes.push(Diag::warning("Q002", text).help("without power neither the regulator nor the firmware is tested"));
                return Vec::new();
            }
        }
    }
    feeds
}

/// Where the terminal of the source is connected, or the pins of the chip
/// behind it.
fn serial(d: &Design, nets: &[NetId], notes: &mut Vec<Diag>) -> Option<SerialPort> {
    let heard = |part: PartId| {
        let checks = d.scenarios.iter().flat_map(|s| &s.expects);
        checks.filter(|e| matches!(&e.check, Expectation::Received { part: p, .. } if *p == part)).count()
    };
    let terminals = (0..d.parts.len()).filter(|p| d.def(*p).package == "world/terminal" && heard(*p) > 0);
    let Some(part) = terminals.max_by_key(|p| (heard(*p), std::cmp::Reverse(*p))) else {
        let (text, help) = if d.firmware.sources.is_empty() {
            ("there is no firmware: the test knows the board by voltages, currents and what a person sees", "")
        } else {
            (
                "no scenario says what the firmware sends to a terminal: the test sees of the firmware only what a person sees",
                "connect a `Terminal` in `harness` and `expect` a line of text from it",
            )
        };
        let note = Diag::note("Q003", text);
        notes.push(if help.is_empty() { note } else { note.help(help) });
        return None;
    };
    let baud = d.parts[part].params.get("baud").map_or(115200.0, |b| b.value) as u32;
    let port = |tx: Option<NetId>, rx: Option<NetId>| {
        let (tx, rx) = (tx?, rx?);
        (nets.contains(&tx) && nets.contains(&rx)).then_some(SerialPort { tx, rx, baud })
    };
    let role = |name: &str| {
        let uart = d.functions.iter().find(|f| f.interface == Interface::Uart)?;
        let pin = uart.pins.iter().find(|(role, _)| role == name)?.1;
        d.parts[uart.part].pins[pin]
    };
    let found = port(d.net_of(part, "RX"), d.net_of(part, "TX")).or_else(|| port(role("tx"), role("rx")));
    if found.is_none() {
        let text = "no contacts reach the serial line: the test sees of the firmware only what a person sees";
        notes.push(Diag::warning("Q003", text).help("add test points to both lines, or a connector with round holes"));
    }
    found
}

/// The net through which the chip gets its firmware.
fn program(d: &Design, nets: &[NetId], notes: &mut Vec<Diag>) -> Option<NetId> {
    let mcu = d.mcu()?;
    let def = d.def(mcu);
    let port = def.ports.iter().find(|p| p.interface == Interface::Swio).and_then(|p| p.roles.first()).map(|r| r.1);
    let access = def.needs.iter().find_map(|n| if let Need::Access { pin } = n { Some(*pin) } else { None });
    let net = port.or(access).and_then(|pin| d.parts[mcu].pins[pin]).filter(|n| nets.contains(n));
    if net.is_none() {
        let text = "no contact reaches the programming pin: the jig cannot write the firmware, and nothing that needs it is tested";
        notes.push(Diag::warning("Q004", text).help("add a test point to it, or order chips that are programmed already"));
    }
    net
}

/// A line that one device sends to the next in a scenario with several of them,
/// and what the next makes of it. On the jig the terminal is the device before.
pub fn relay(p: &Project, d: &Design, f: Option<&Firmware>, serial: Option<SerialPort>) -> Result<Option<(String, String)>, Diags> {
    let chained = d.scenarios.iter().find_map(|s| Some((s, s.chain?)).filter(|(s, _)| s.nodes > 1));
    let (Some((sc, terminal)), Some(_), Some(f)) = (chained, serial, f) else { return Ok(None) };
    let image = build_with(p, d, Some(f))?;
    let options = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
    let r = run_scenario(&mut Session::start(&image, d, &options)?, d, sc, &RunOptions::default())?;
    let path = &d.parts[terminal].path;
    let said = |node: usize| r.nodes.get(node).and_then(|n| n.consoles.get(path)).map(String::as_str).unwrap_or("");
    let own: Vec<&str> = said(0).lines().map(str::trim).filter(|l| l.len() > 2).collect();
    let passed_on = |line: &&str| said(1).lines().map(str::trim).find(|a| a.contains(*line) && a != line && !own.contains(a));
    // The last one: by then all devices have started.
    Ok(own.iter().rev().find_map(|line| Some((line.to_string(), passed_on(line)?.to_string()))))
}
