//! A package on one page: what is in it, what it needs, how to wire it.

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
    let pkg = registry.get(&info.path);
    let headers = info.parts.iter().flat_map(|p| &p.def.drivers).filter(|f| f.ends_with(".h"));
    for h in headers {
        if let Some(text) = pkg.and_then(|p| p.text(h)) {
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
}

fn part(s: &mut String, p: &PartInfo) {
    let d = &p.def;
    let _ = writeln!(s, "\n{} - {}", d.name, d.brief);
    params(s, &p.params);
    if !p.values.is_empty() {
        let _ = writeln!(s, "  on stock: {}", p.values.join(" "));
    }
    let name = d.pins.iter().map(|x| x.name.len()).max().unwrap_or(0);
    for x in &d.pins {
        let _ = writeln!(s, "  pin {:4} {:name$}  {}", x.pads.join(","), x.name, pin(x));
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
            let pins: Vec<&str> = m.pins.iter().map(|&i| d.pins[i].name.as_str()).collect();
            let way = pins.join("/");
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
        let _ = writeln!(s, "  stimulus {} {}{range}{bench} \"{}\"", x.name, x.default, x.brief);
    }
    if !d.is_virtual() && d.class != PartClass::TestPoint {
        let (w, h, z) = d.body.size_mm;
        let _ = writeln!(s, "  body {w} x {h} x {z} mm");
    }
    if !p.source.mpn.is_empty() {
        let _ = writeln!(s, "  {}", product(&p.source));
        let line =
            [(p.source.by_hand, "soldered by hand, not by the assembly line"), (p.source.standard_only, "needs the dearer assembly line")];
        for (_, what) in line.iter().filter(|(is, _)| *is) {
            let _ = writeln!(s, "  {what}");
        }
        if let Some(u) = &p.source.datasheet {
            let _ = writeln!(s, "  {u}");
        }
    }
    for a in &d.accessories {
        let _ = writeln!(s, "  bought along: {} x {}, {}", a.count, a.brief, product(&a.source));
    }
}

/// `Sensirion SHT40-AD1B-R2, LCSC C2909890: 1.650 USD each, 1.170 USD from 100 (2026-12-23)`
fn product(s: &Sourcing) -> String {
    let price = |n| s.unit_price(n).map_or("?".into(), |v| format!("{v:.3}"));
    let lcsc = s.lcsc.as_deref().map(|l| format!(", LCSC {l}")).unwrap_or_default();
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
        let _ = writeln!(s, "  argument {}: {}{}, {default}", p.name, p.kind, if p.at_least { ", at least" } else { "" });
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
    if x.required {
        add("must be wired".into());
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
        Need::Decoupling { pin, farads, within_mm } => {
            format!("{} from {} to ground within {within_mm} mm, added when missing", format_si(farads, Unit::Farad), d.pins[pin].name)
        }
        Need::PullUp { pin, ohms } => format!("a {} pull-up at {}, added when missing", format_si(ohms, Unit::Ohm), d.pins[pin].name),
        Need::PullDown { pin, ohms } => format!("a {} pull-down at {}, added when missing", format_si(ohms, Unit::Ohm), d.pins[pin].name),
        Need::Access { pin } => format!("a test point at {}, added when missing", d.pins[pin].name),
    }
}
