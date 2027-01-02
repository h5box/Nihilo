//! A package on one page: what is in it, what it needs, how to wire it.

use nihilo_fab::{FEEDER_USD, needs_feeder};
use nihilo_ir::*;
use nihilo_lang::{ModuleInfo, PackageInfo, ParamInfo, PartInfo, Registry};
use std::fmt::Write as _;

pub fn package(info: &PackageInfo, registry: &Registry) -> String {
    let mut s = format!("{} {} - {}\n\n    use {}\n", info.path, info.version, info.brief, info.path);
    for m in &info.modules {
        module(&mut s, m);
    }
    for p in &info.parts {
        part(&mut s, p);
    }
    // A package that names no driver has all its files for firmware, if it has nothing else.
    let bare = info.parts.is_empty() && info.modules.is_empty() && info.drivers.is_empty();
    let own: Vec<_> = info.files.iter().filter(|f| bare && f.ends_with(".h")).collect();
    if !info.drivers.is_empty() || !own.is_empty() {
        s.push_str("\nFor firmware, without a part: after this `use` it may include the headers below.\n");
    }
    for h in info.headers().chain(own) {
        if let Some(text) = registry.file(&info.path, h).and_then(|(p, name)| p.text(name)) {
            let _ = write!(s, "\n---- {h}\n{text}");
        }
    }
    s
}

fn module(s: &mut String, m: &ModuleInfo) {
    let _ = writeln!(s, "\n{} (module) - {}", m.name, m.brief);
    params(s, &m.params);
    for p in &m.ports {
        let what = match (&p.interface, p.net) {
            (Some(i), _) => format!("{i}: {}", p.roles.join(", ")),
            (None, Some(NetKind::Ground)) => "ground".into(),
            (None, Some(NetKind::Power)) => format_si(p.volts.unwrap_or(0.0), Unit::Volt),
            _ => "signal".into(),
        };
        let _ = writeln!(s, "  port {:10} {what}", p.name);
    }
    let parts: Vec<String> = m.parts.iter().map(|(n, t)| format!("{n}: {t}")).collect();
    let _ = writeln!(s, "  made of {}", parts.join(", "));
    for p in &m.places {
        let _ = writeln!(s, "  layout {p}");
    }
}

/// What the part needs of the board and of the enclosure.
fn room(s: &mut String, d: &PartDef) {
    let mm = |v: f64| (v * 100.0).round() / 100.0;
    let alike = d.footprints.iter().all(|fp| fp.body.as_ref().is_none_or(|b| b.openings == d.body.openings));
    for fp in &d.footprints {
        let (mut yard, body) = (fp.courtyard, fp.body.as_ref().unwrap_or(&d.body));
        let (at, (w, h, z)) = (body.offset_mm, body.size_mm);
        // How far the body goes over the edge; what lies out there takes nothing of the board.
        let over = fp.edge.map(|e| {
            let end = match e.faces {
                Side::Left => w / 2.0 - at.0,
                Side::Right => w / 2.0 + at.0,
                Side::Bottom => h / 2.0 - at.1,
                Side::Top => h / 2.0 + at.1,
            };
            match e.faces {
                Side::Left => yard.x0 = yard.x0.max(-e.offset_mm),
                Side::Right => yard.x1 = yard.x1.min(e.offset_mm),
                Side::Bottom => yard.y0 = yard.y0.max(-e.offset_mm),
                Side::Top => yard.y1 = yard.y1.min(e.offset_mm),
            }
            mm(end - e.offset_mm)
        });
        let _ = write!(s, "  takes {} x {} mm of the board ({})", mm(yard.x1 - yard.x0), mm(yard.y1 - yard.y0), fp.name);
        // A bare contact has none.
        let _ = if z > 0.0 { writeln!(s, ", body {w} x {h} x {z} mm") } else { writeln!(s) };
        if let Some(over) = over {
            let _ = writeln!(s, "  sits at an edge of the board and reaches {over} mm over it: `place x edge bottom`");
        }
        if !alike {
            opens(s, &body.openings);
        }
    }
    if alike {
        opens(s, &d.body.openings);
    }
}

fn opens(s: &mut String, openings: &[Opening]) {
    for o in openings {
        let (what, wall) = match o.kind {
            OpeningKind::Plug => ("a plug", "wall, centre"),
            OpeningKind::Window => ("the view", "lid, over"),
            OpeningKind::Button => ("a finger", "lid, over"),
            OpeningKind::Shaft => ("a shaft", "lid, through which it ends"),
            OpeningKind::Light => ("light", "lid, over"),
            OpeningKind::Vent => ("air", "lid, over"),
            OpeningKind::Sound => ("sound", "lid, over"),
        };
        let (w, h) = o.size_mm;
        let (x, y, z) = o.at_mm;
        // From the middle of the footprint, as the part stands without being turned.
        let _ = writeln!(s, "  the enclosure opens for {what}: {w} x {h} mm in the {wall} {z} mm above the board, middle at {x} {y} mm");
        if let Some(out) = o.plugged_mm {
            let _ = writeln!(s, "  a plug that is in stands {out} mm out of there");
        }
    }
}

fn part(s: &mut String, p: &PartInfo) {
    let d = &p.def;
    let _ = writeln!(s, "\n{} - {}", d.name, d.brief);
    if let Some(what) = p.unsimulated {
        let _ = writeln!(s, "  {what}: a scenario does not show whether it works");
    }
    if let Some(b) = &d.behavior {
        let _ = writeln!(
            s,
            "  its model is `{}`{}",
            b.file,
            match d.drivers.join("`, `") {
                files if files.is_empty() => String::new(),
                files => format!(", for firmware there is `{files}`"),
            }
        );
    }
    params(s, &p.params);
    if !p.values.is_empty() {
        // Nobody buys a part of the harness.
        let what = if d.is_virtual() { "one of" } else { "on stock" };
        let _ = writeln!(s, "  {what}: {}", p.values.join(" "));
    }
    if !p.products.is_empty() {
        let _ = writeln!(s, "  a family; what follows is told of the first of these:");
        p.products.iter().for_each(|x| {
            let _ = writeln!(s, "    {x}");
        });
    }
    let name = d.pins.iter().map(|x| x.name.len()).max().unwrap_or(0);
    for x in &d.pins {
        let _ = writeln!(s, "  pin {:4} {:name$}  {}", x.pads.join(","), x.name, pin(x));
    }
    if let Some(plug) = &d.plug {
        let at: Vec<String> =
            d.plug_pins.iter().enumerate().map(|(n, i)| format!("{} {}", n + 1, i.map_or("empty", |i| &d.pins[i].name))).collect();
        let order = if at.is_empty() { String::new() } else { format!(", contacts counted as those of its socket: {}", at.join(", ")) };
        let varies = d.plug_varies.as_ref().map(|why| format!("; measure first: {why}")).unwrap_or_default();
        let _ =
            writeln!(s, "  {} {plug}{order}{varies}", if d.class == PartClass::Connector { "takes the plug" } else { "ends in the plug" });
    }
    for port in &d.ports {
        let roles: Vec<String> = port.roles.iter().map(|(r, i)| format!("{r} {}", d.pins[*i].name)).collect();
        let _ = write!(s, "  port {} {}: {}", port.name, port.interface.name(), roles.join(", "));
        if let Some(a) = port.address {
            let _ = write!(s, ", address 0x{a:02x}");
        }
        if let Some(f) = port.max_hertz {
            let _ = write!(s, ", up to {}", format_si(f, Unit::Hertz));
        }
        if let Some(r) = port.pullup_ohms {
            let _ = write!(s, ", brings its own {} pull-ups", format_si(r, Unit::Ohm));
        }
        s.push('\n');
    }
    for f in &d.functions {
        let kind = f.interface.name();
        // The same pins may be reached through several remappings.
        let mut ways: Vec<String> = Vec::new();
        for m in &f.maps {
            let way = m.show_pins(d, "/");
            if !ways.contains(&way) {
                ways.push(way);
            }
        }
        let _ = writeln!(s, "  function {kind}({}): {}", f.roles.join(", "), ways.join(" "));
    }
    if let Some((a, b)) = d.through {
        let _ = writeln!(s, "  in a chain: {} -- x: {} -- {}", d.pins[a].name, d.name, d.pins[b].name);
    }
    for n in &d.needs {
        let _ = writeln!(s, "  needs {}", need(d, n));
    }
    // As a package writes them.
    for x in &d.stimuli {
        let range = x.range.map(|r| format!(" {}", r.show(x.default.unit))).unwrap_or_default();
        let bench = x.bench.map(|r| format!(" bench {}", r.show(x.default.unit))).unwrap_or_default();
        let within = |v: f64| Quantity::new(v, x.default.unit);
        let ask = x.ask.as_ref().map(|a| format!(" ask \"{}\" \"{}\" within {}", a.what, a.what_zh, within(a.within))).unwrap_or_default();
        let _ = writeln!(s, "  stimulus {} {}{range}{bench} \"{}\"{ask}", x.name, x.default, x.brief);
    }
    if d.on_board() {
        room(s, d);
    } else if d.off_board {
        let (x, y, z) = d.body.size_mm;
        let _ = writeln!(s, "  not on the board: wired to it by a connector, body {x} x {y} x {z} mm");
    }
    if let Some(g) = d.mass_g {
        let _ = writeln!(s, "  weighs {g} g");
    }
    if let Some(what) = &d.forgets {
        let _ = writeln!(s, "  forgets without its supply: {what}");
    }
    for c in p.elements.iter().flatten().filter(|_| !d.is_virtual()) {
        if let Some((pin, farads, ohms)) = stores(d, c) {
            let ohms = if ohms < 5e-3 { "next to no resistance".to_string() } else { format_si(ohms, Unit::Ohm) };
            let _ = writeln!(
                s,
                "  has {} at {pin} inside, with {ohms}: this takes a surge when the supply comes",
                format_si(farads, Unit::Farad)
            );
        }
    }
    let r = &d.ratings;
    let limits = [(r.volts, Unit::Volt), (r.amps, Unit::Ampere), (r.watts, Unit::Watt)];
    let mut limits: Vec<String> = limits.iter().filter_map(|(v, unit)| Some(format_si((*v)?, *unit))).collect();
    limits.extend(r.ambient_c.map(|a| format!("ambient {}", a.show(Unit::Celsius))));
    limits.extend(r.charge_ambient_c.map(|a| format!("may be charged at {}", a.show(Unit::Celsius))));
    if !limits.is_empty() {
        let _ = writeln!(s, "  survives {}", limits.join(", "));
    }
    if let Some(times) = r.hot {
        let _ = writeln!(s, "  conducts with {times} times its resistance at 125°C");
    }
    if let Some(w) = r.wires_m2 {
        let end = |v: f64| if v.is_finite() { ((v * 1e9).round() / 1e3).to_string() } else { String::new() };
        let _ = writeln!(s, "  holds wires of {}..{} mm2", end(w.min), end(w.max));
    }
    if let Some(each) = r.twin_m2 {
        let _ = writeln!(s, "  holds two wires in one contact, each of {} mm2 at most", (each * 1e9).round() / 1e3);
    }
    if !p.source.mpn.is_empty() {
        let _ = writeln!(s, "  {}{}", product(&p.source), on_the_line(d, &p.source));
        if let Some(aged) = crate::parts::aged(&p.source) {
            let _ = writeln!(s, "  {aged}");
        }
        let line =
            [(p.source.by_hand, "soldered by hand, not by the assembly line"), (p.source.standard_only, "needs the dearer assembly line")];
        for (_, what) in line.iter().filter(|(is, _)| *is) {
            let _ = writeln!(s, "  {what}");
        }
        if let Some(u) = &p.source.datasheet {
            let _ = writeln!(s, "  {u}");
        }
        angle(s, &p.source);
    }
    const FEW: usize = 24;
    let sold: Vec<&Sourcing> = p.rows.iter().map(|(_, x)| x).filter(|x| !x.mpn.is_empty()).collect();
    if sold.len() <= FEW {
        for x in sold {
            let _ = writeln!(s, "  to buy: {}{}", product(x), on_the_line(d, x));
            angle(s, x);
        }
    } else {
        let prices = sold.iter().filter_map(|x| x.unit_price(100));
        let (low, high) = prices.fold((f64::INFINITY, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
        let _ = writeln!(s, "  to buy: {} products, {low:.4} to {high:.4} USD each from 100", sold.len());
        let dear = sold.iter().filter(|x| needs_feeder(d, x)).count();
        if dear > 0 {
            let all = sold.len();
            let _ = writeln!(s, "  {dear} of the {all} need a feeder, {FEEDER_USD} USD an order: `nihilo parts` tells which");
        }
    }
    for a in &d.accessories {
        let _ = writeln!(s, "  bought along: {} x {}, {}", a.count, a.brief, product(&a.source));
    }
    for m in &d.mates {
        let of = if m.each { "each wire of a cable" } else { "the end of a cable" };
        let _ = writeln!(s, "  for {of}: {}, {}", m.brief, product(&m.source));
    }
}

/// What a part number costs beside its pieces, with a small device more than those.
fn on_the_line(d: &PartDef, s: &Sourcing) -> String {
    if needs_feeder(d, s) { format!("; a feeder, {FEEDER_USD} USD an order") } else { String::new() }
}

/// A capacitor of the model at a pin of the supply: the pin, how much, and the resistance before it. A smaller one than 100 nF
/// changes nothing beside those that the board has there.
fn stores<'a>(d: &'a PartDef, e: &Element) -> Option<(&'a str, f64, f64)> {
    let farads = e.params.get("farads").copied().filter(|f| e.kind == ElementKind::Capacitor && *f >= 100e-9)?;
    let pins = || e.nodes.iter().filter_map(|n| if let Node::Pin(i) = n { Some(&d.pins[*i]) } else { None });
    let pin = |of: &[PinKind]| pins().find(|p| of.contains(&p.kind));
    pin(&[PinKind::Ground])?;
    Some((&pin(&[PinKind::PowerIn, PinKind::PowerOut])?.name, farads, e.params.get("esr").copied().unwrap_or(0.0)))
}

/// How the assembler's drawing lies on the footprint, in the words of `source`.
fn angle(s: &mut String, x: &Sourcing) {
    let Some(c) = &x.cpl else { return };
    let proof = match c.proof {
        CplProof::Guessed => "that of most parts in such a case, and nobody has looked at its drawing",
        CplProof::Compared => "compared with its drawing, never seen in its preview",
        CplProof::Alike => "a part drawn alike lay right in its preview",
        CplProof::Seen => "seen in its preview",
    };
    let at = if (c.x_mm, c.y_mm) == (0.0, 0.0) { String::new() } else { format!(" at {} {} mm", c.x_mm, c.y_mm) };
    let _ = writeln!(s, "  the assembler turns it by {} deg{at}: {proof}", c.rot_deg);
}

/// `Sensirion SHT40-AD1B-R2, LCSC C2909890: 1.650 USD each, 1.170 USD from 100 (2026-12-23)`
fn product(s: &Sourcing) -> String {
    let price = |n| s.unit_price(n).map_or("?".into(), |v| format!("{v:.3}"));
    let lcsc = s.lcsc.as_deref().map(|l| format!(", LCSC {l}")).unwrap_or_default();
    let lcsc = lcsc + &s.supplier.as_deref().map(|l| format!(", from {l}")).unwrap_or_default();
    let least = match s.buy(1) {
        1 => String::new(),
        n => format!(", at least {n}"),
    };
    let as_of = s.as_of.as_deref().unwrap_or("undated");
    format!("{} {}{lcsc}: {} USD each{least}, {} USD from 100 ({as_of})", s.maker, s.mpn, price(1), price(100))
}

fn params(s: &mut String, list: &[ParamInfo]) {
    for p in list {
        let default = p.default.as_ref().map_or("required".to_string(), |d| format!("default {d}"));
        let brief = if p.brief.is_empty() { String::new() } else { format!("; {}", p.brief) };
        let _ = writeln!(s, "  argument {}: {}{}, {default}{brief}", p.name, p.kind, if p.at_least { ", at least" } else { "" });
    }
}

fn pin(x: &PinDef) -> String {
    let mut s = kind(x.kind).to_string();
    let mut add = |t: String| {
        s.push_str(", ");
        s.push_str(&t);
    };
    if let Some(r) = x.operating {
        add(r.show(Unit::Volt));
    }
    if let Some(r) = x.absolute {
        add(format!("survives {}", r.show(Unit::Volt)));
    }
    if let (Some(v), Some(supply)) = (x.absolute_over_supply, &x.supply) {
        add(format!("survives {supply} + {}", format_si(v, Unit::Volt)));
    }
    if let Some(i) = x.max_amps {
        add(format!("up to {}", format_si(i, Unit::Ampere)));
    }
    if let Some(i) = x.draws_amps {
        add(format!("takes up to {}", format_si(i, Unit::Ampere)));
    }
    if x.required {
        add("must be wired".into());
    }
    if x.optional {
        add("may stay open".into());
    }
    if x.inside {
        add("out of reach of a plug".into());
    }
    if let Some(without) = &x.thermistor {
        add(format!("for the thermistor of the cell; without one: {without}"));
    }
    s
}

pub fn kind(k: PinKind) -> &'static str {
    match k {
        PinKind::PowerIn => "power-in",
        PinKind::PowerOut => "power-out",
        PinKind::Ground => "ground",
        PinKind::Input => "input",
        PinKind::Output => "output",
        PinKind::Bidir => "bidir",
        PinKind::OpenDrain => "open-drain",
        PinKind::Analog => "analog",
        PinKind::Passive => "passive",
        PinKind::NoConnect => "leave open",
    }
}

fn need(d: &PartDef, n: &Need) -> String {
    match *n {
        Need::Decoupling { pin, to, farads, within_mm, at_most, esr, volts } => {
            let end = to.map_or("ground", |to| d.pins[to].name.as_str());
            let most = at_most.map_or(String::new(), |m| format!(", {} at most", format_si(m, Unit::Farad)));
            let esr = esr.map_or(String::new(), |r| format!(", series resistance {}", r.show(Unit::Ohm)));
            let volts = volts.map_or(String::new(), |v| format!(" for {}", format_si(v, Unit::Volt)));
            let farads = format_si(farads, Unit::Farad);
            format!("{farads}{volts} from {} to {end} within {within_mm} mm{most}{esr}, added when missing", d.pins[pin].name)
        }
        Need::PullUp { pin, ohms } => format!("a {} pull-up at {}, added when missing", format_si(ohms, Unit::Ohm), d.pins[pin].name),
        Need::PullDown { pin, ohms } => format!("a {} pull-down at {}, added when missing", format_si(ohms, Unit::Ohm), d.pins[pin].name),
        Need::Load { pins: (a, b), farads } => {
            format!(
                "{} between {} and {}, made of a capacitor to ground at each",
                format_si(farads, Unit::Farad),
                d.pins[a].name,
                d.pins[b].name
            )
        }
        Need::Crystal { pins: (a, b), param } => {
            format!("a crystal between {} and {} as soon as `{}` says its frequency", d.pins[a].name, d.pins[b].name, d.params[param])
        }
        Need::Polarity { pins: (a, b), reverse } if reverse > 0.0 => {
            format!("{} no more than {} below {}", d.pins[a].name, format_si(reverse, Unit::Volt), d.pins[b].name)
        }
        Need::Polarity { pins: (a, b), .. } => format!("{} never below {}", d.pins[a].name, d.pins[b].name),
        Need::Tie { pin, to } => format!("{} on the net of {}, straight or through a resistor", d.pins[pin].name, d.pins[to].name),
        Need::Series { pin, ohms: None } => format!("nothing between {} and the plug, no resistor either", d.pins[pin].name),
        Need::Series { pin, ohms: Some(r) } => {
            let (least, most) = (format_si(r.min, Unit::Ohm), format_si(r.max, Unit::Ohm));
            format!("{least} to {most} in the line from {} to the plug", d.pins[pin].name)
        }
        Need::Idle { pins: (a, b), volts } => {
            format!("{} at least {} above {} while nobody sends", d.pins[a].name, format_si(volts, Unit::Volt), d.pins[b].name)
        }
        Need::Limit { pins: (a, b), by, volts } => {
            let (a, b, by) = (&d.pins[a].name, &d.pins[b].name, &d.pins[by].name);
            // The volts of the package are a factor; nothing stands over the resistor.
            let volts = if volts.min == volts.max { format!("{}", volts.min) } else { format!("{} to {}", volts.min, volts.max) };
            format!("a resistor at {by}, which limits what goes from {a} to {b}: {volts} V divided by its ohms are the amperes")
        }
        Need::Diode { anode, cathode, under } => {
            let to = cathode.map_or("the output", |k| &d.pins[k].name);
            let bears = under.map_or(String::new(), |v| format!(", that bears what {} gets", d.pins[v].name));
            format!("a diode outside from {} to {to}{bears}", d.pins[anode].name)
        }
        Need::LeastLoad { pin, amps } => {
            format!("a load of {} at {}, or its voltage climbs", format_si(amps, Unit::Ampere), d.pins[pin].name)
        }
        Need::MostLoad { pin, farads, .. } => format!(
            "no more than {} at {} as a follower, more with gain, or a resistor in between",
            format_si(farads, Unit::Farad),
            d.pins[pin].name
        ),
        Need::Access { pin } => format!("a test point at {}, added when missing", d.pins[pin].name),
        Need::Magnet(felt) => {
            let place = match felt.circle_mm {
                Some(r) => format!("upright on a circle of {r} mm around its middle"),
                None => "in its plane".into(),
            };
            format!("a magnet above it that gives {} to {} mT {place}, {} mm below its top", felt.field.min, felt.field.max, felt.deep_mm)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, describe};

    fn card(path: &str) -> String {
        let project = Project::detached();
        package(&describe(&project, path).unwrap(), &project.registry)
    }

    #[test]
    fn a_card_tells_what_board_and_enclosure_have_to_give() {
        let usb = card("connector/usb-c");
        for line in [
            "  takes 10.6 x 7.99 mm of the board (USB-C-31-M-12), body 8.94 x 7.35 x 3.26 mm",
            "  sits at an edge of the board and reaches 0.49 mm over it: `place x edge bottom`",
            "  the enclosure opens for a plug: 13 x 7.2 mm in the wall, centre 1.67 mm above the board, middle at 0 -3.675 mm",
            "  survives 20V, 5A, ambient -30C..80C",
        ] {
            assert!(usb.lines().any(|l| l == line), "{line}\n{usb}");
        }
        assert!(usb.contains("3.6 V"), "{usb}");
        let button = card("switch/ts1187a");
        assert!(
            button.contains("  the enclosure opens for a finger: 4 x 4 mm in the lid, over 1.5 mm above the board, middle at 0 0 mm\n"),
            "{button}"
        );
        // Each memory has its price, and what the assembler draws at another angle says so.
        let flash = card("memory/spi-flash");
        assert!(flash.contains("  to buy: Winbond W25Q") && flash.contains(" USD from 100 ("), "{flash}");
        assert!(button.contains("  the assembler turns it by "), "{button}");
        // A larger housing has another body.
        let cap = card("passive");
        assert!(cap.contains(" of the board (0603), body ") && cap.contains(" of the board (0805), body "), "{cap}");
        let terminal = card("connector/screw-terminal");
        assert!(terminal.contains("  holds wires of 0.32..2.1 mm2\n"), "{terminal}");
        let host = card("world/usb-host");
        assert!(!host.contains("of the board") && host.contains("  one of: 500mA 1.5A 3A\n"), "{host}");
    }

    #[test]
    fn a_card_tells_what_a_supply_meets_and_what_a_feeder_costs() {
        let servo = card("servo/sts3215");
        assert!(servo.contains("  has 10uF at VCC inside, with next to no resistance: "), "{servo}");
        let brick = card("power/k7805");
        assert!(brick.contains("  has 22uF at VOUT inside, with 5mΩ: "), "{brick}");
        // The node of a converter is no store.
        assert!(!card("power/ap63205").contains(" inside, with "));
        let fuse = card("power/tps259474");
        assert!(fuse.contains("from IN to OUT: 2967 to 3634 V divided by its ohms are the amperes\n"), "{fuse}");
        assert!(fuse.contains("); a feeder, 3.07 USD an order\n"), "{fuse}");
        // One that stands on the line, one with leads only.
        for path in ["diode/1n4148w", "relay/grk"] {
            assert!(!card(path).contains("a feeder"), "{path}");
        }
    }

    #[test]
    fn a_card_tells_what_a_module_asks_of_the_layout() {
        let supply = card("power/usb-c-3v3");
        assert!(
            supply.contains("  layout rcc1 near j.CC1 within 6mm\n") && supply.contains("  layout ldo near j within 15mm\n"),
            "{supply}"
        );
    }
}
