//! What the jig can be connected to on this board.

use super::draft::{Feed, Wires};
use super::probes;
use nihilo_ir::*;
use nihilo_lang::Project;
use nihilo_native::{Firmware, RunOptions, Session, SessionOptions, build_with, run_scenario};
use std::collections::BTreeSet;

/// Enough for any board of this kind, A. Shows what a good one takes; the plan
/// gets a limit that fits.
const PLENTY: f64 = 3.0;

pub fn wires(d: &Design, l: &Layout, f: Option<&Firmware>, notes: &mut Vec<Diag>) -> Wires {
    let (wanted, closed) = probes::reachable(d, l);
    // Without ground there is no test, without power no firmware, and nothing says more
    // about a board than what it sends.
    let supplies = wanted.iter().copied().filter(|n| d.nets[*n].kind != NetKind::Signal);
    let speaks = terminal(d).map(|part| lines(d, part)).unwrap_or_default();
    let first: Vec<NetId> = supplies.chain(f.and_then(|_| program_net(d))).chain(speaks.iter().map(|line| line.0)).collect();
    let mut nets: Vec<NetId> = probes::probes(d, l, &wanted, &first).into_iter().map(|p| p.net).collect();
    for net in wanted.iter().filter(|n| !nets.contains(n)) {
        let text = format!("no room for a contact on {}: it would stand less than 2.4 mm from another", d.nets[*net].name);
        notes.push(Diag::note("Q008", text).help("move its test point"));
    }
    for (net, what, help) in closed {
        notes.push(Diag::note("Q008", format!("no contact gets to {}: {what}", d.nets[net].name)).help(help));
    }
    if nets.first() != Some(&d.ground) {
        let help = "add a test point on the solder side: `GND -- tp: TestPoint` and `place tp bottom`";
        notes.push(Diag::warning("Q001", "no contact reaches ground: the jig can measure nothing and feed nothing").help(help));
        nets.clear();
    }
    let feeds = feeds(d, &nets, notes);
    let serial = serial(d, &nets, notes);
    let program = f.and_then(|_| program(d, &nets, notes));
    Wires { nets, feeds, limit: PLENTY, serial, program, first }
}

/// Supplies that get what comes from outside through a resistor or a coil.
fn filtered(d: &Design) -> BTreeSet<NetId> {
    let outside = |net: NetId| d.pins_on(net).any(|(r, pin)| pin.kind == PinKind::PowerOut && d.def(r.part).is_virtual());
    let power = |net: &NetId| d.nets[*net].kind == NetKind::Power;
    let series = d.real_parts().filter(|(id, _)| matches!(d.def(*id).class, PartClass::Resistor | PartClass::Inductor));
    let links: Vec<[NetId; 2]> = series
        .filter_map(|(_, p)| <[NetId; 2]>::try_from(p.pins.iter().flatten().copied().filter(power).collect::<Vec<_>>()).ok())
        .filter(|[a, b]| d.nets[*a].volts == d.nets[*b].volts)
        .collect();
    let mut fed: BTreeSet<NetId> = (0..d.nets.len()).filter(|n| power(n) && outside(*n)).collect();
    loop {
        let more: Vec<NetId> =
            links.iter().flat_map(|[a, b]| [(a, b), (b, a)]).filter(|(a, b)| fed.contains(a) && !fed.contains(b)).map(|x| *x.1).collect();
        if more.is_empty() {
            break;
        }
        fed.extend(more);
    }
    fed.retain(|n| !outside(*n));
    fed
}

/// Supplies that no part of the board makes, and their voltage.
fn feeds(d: &Design, nets: &[NetId], notes: &mut Vec<Diag>) -> Vec<Feed> {
    let mut feeds = Vec::new();
    let filtered = filtered(d);
    for (net, n) in d.nets.iter().enumerate() {
        let made = filtered.contains(&net) || d.pins_on(net).any(|(r, pin)| pin.kind == PinKind::PowerOut && !d.def(r.part).is_virtual());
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

/// How many texts the scenarios expect from a terminal, and how many they send to it.
fn talk(d: &Design, terminal: PartId) -> (usize, usize) {
    let checks = d.scenarios.iter().flat_map(|s| &s.expects);
    let steps = d.scenarios.iter().flat_map(|s| &s.steps);
    (
        checks.filter(|e| matches!(&e.check, Expectation::Received { part, .. } if *part == terminal)).count(),
        steps.filter(|s| matches!(&s.action, Action::Send { part, .. } if *part == terminal)).count(),
    )
}

/// The terminal that the scenarios listen to most, or at least talk to: the station
/// stands in for it.
pub fn terminal(d: &Design) -> Option<PartId> {
    let terminals = (0..d.parts.len()).filter(|p| d.def(*p).package == "world/terminal" && talk(d, *p) != (0, 0));
    terminals.max_by_key(|p| (talk(d, *p), std::cmp::Reverse(*p)))
}

/// Where the board sends and, if it does, listens: at the terminal, and at the pins of
/// the chip behind it.
fn lines(d: &Design, terminal: PartId) -> Vec<(NetId, Option<NetId>)> {
    let role = |name: &str| {
        let uart = d.functions.iter().find(|f| f.interface == Interface::Uart)?;
        let pin = uart.pins.iter().find(|(role, _)| role == name)?.1;
        d.parts[uart.part].pins[pin]
    };
    let ends = [(d.net_of(terminal, "RX"), d.net_of(terminal, "TX")), (role("tx"), role("rx"))];
    ends.into_iter().filter_map(|(tx, rx)| Some((tx?, rx))).collect()
}

/// The lines that the jig listens on and talks on.
fn serial(d: &Design, nets: &[NetId], notes: &mut Vec<Diag>) -> Option<SerialPort> {
    let part = terminal(d);
    if part.is_none_or(|p| talk(d, p).0 == 0) {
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
    }
    let part = part?;
    let reached = |net: &NetId| nets.contains(net);
    let lines = lines(d, part);
    let whole = lines.iter().find(|(tx, rx)| reached(tx) && rx.iter().all(reached));
    let Some((tx, rx)) = whole.or_else(|| lines.iter().find(|(tx, _)| reached(tx))) else {
        let text = "no contact reaches the line on which the board sends: the test sees of the firmware only what a person sees";
        notes.push(Diag::warning("Q003", text).help("add test points to both lines, or a connector with round holes"));
        return None;
    };
    if whole.is_none() {
        let text = "no contact reaches the line on which the board listens: the jig hears it and cannot talk to it";
        notes.push(Diag::note("Q003", text).help("add a test point to it, or move the one it has"));
    }
    let baud = d.parts[part].params.get("baud").map_or(115200.0, |b| b.value) as u32;
    Some(SerialPort { tx: *tx, rx: rx.filter(reached), baud })
}

/// The net through which the chip gets its firmware.
fn program_net(d: &Design) -> Option<NetId> {
    let mcu = d.mcu()?;
    let def = d.def(mcu);
    let port = def.ports.iter().find(|p| p.interface == Interface::Swio).and_then(|p| p.roles.first()).map(|r| r.1);
    let access = def.needs.iter().find_map(|n| if let Need::Access { pin } = n { Some(*pin) } else { None });
    port.or(access).and_then(|pin| d.parts[mcu].pins[pin])
}

/// The same if a contact reaches it.
fn program(d: &Design, nets: &[NetId], notes: &mut Vec<Diag>) -> Option<NetId> {
    d.mcu()?;
    let net = program_net(d).filter(|n| nets.contains(n));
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
    let (Some((sc, terminal)), Some(_), Some(f)) = (chained, serial.and_then(|s| s.rx), f) else { return Ok(None) };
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
        let at = |part: PartId, (x_mm, y_mm), layer| Placement { part, x_mm, y_mm, rot_deg: 90.0, layer };
        let mut l = Layout::default();
        l.placements.push(at(d.part_by_path("plug").unwrap(), (20.0, 5.0), Layer::Top));
        l.placements.extend(on("SERIAL_TX").map(|id| at(id, tx, Layer::Bottom)));
        l.placements.extend(on("SERIAL_RX").map(|id| at(id, rx, Layer::Bottom)));
        let mut notes = Vec::new();
        let serial = wires(&d, &l, None, &mut notes).serial;
        (d, serial, notes)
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
            Some(SerialPort { tx: d.net_by_name("SERIAL_TX").unwrap(), rx, baud: 115200 })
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
