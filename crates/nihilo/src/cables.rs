//! What to make the cables of a machine from: those that are alike counted together, and what is bought for them.

use nihilo_fab::Bought;
use nihilo_ir::machine::{Cable, CableEnd, Machine, UnitId};
use nihilo_ir::{PartDef, PartId, Sourcing};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Cables that nobody can tell apart once they lie on the bench.
struct Kind<'a> {
    like: &'a Cable,
    cables: Vec<&'a Cable>,
}

/// The sockets at both ends, the wires by their contacts and their copper, the length in micrometres, what it is bought as.
type Key = ([String; 2], Vec<(String, String, String)>, u64, Option<String>);

fn def(m: &Machine, (unit, part): (UnitId, PartId)) -> &PartDef {
    m.design(unit).def(part)
}

/// Whether all of an end is soldered into holes.
pub fn is_soldered(m: &Machine, end: &CableEnd) -> bool {
    end.parts.iter().all(|p| def(m, (end.unit, *p)).takes_wires())
}

/// Of all parts of an end.
fn of_end(end: &CableEnd, one: impl Fn((UnitId, PartId)) -> String) -> String {
    end.parts.iter().map(|p| one((end.unit, *p))).collect::<Vec<_>>().join(" + ")
}

fn socket(m: &Machine, (unit, part): (UnitId, PartId)) -> String {
    let s = &m.design(unit).parts[part].source;
    if s.mpn.is_empty() { def(m, (unit, part)).name.clone() } else { format!("{} {}", s.maker, s.mpn).trim().to_string() }
}

/// A plug that is bought together with its socket is in the price of the board.
fn comes_along(def: &PartDef) -> bool {
    def.plug.as_ref().is_some_and(|p| def.accessories.iter().any(|a| a.brief.contains(p.as_str()) || a.source.mpn.contains(p.as_str())))
}

/// `0.25`, of square millimetres and of metres.
fn short(v: f64) -> String {
    ((v * 1e3).round() / 1e3 + 0.0).to_string()
}

fn key(m: &Machine, c: &Cable) -> Key {
    let mut wires: Vec<_> = c.wires.iter().map(|w| (m.contact(&c.from, w.from), m.contact(&c.to, w.to), short(w.section_mm2))).collect();
    let mut back: Vec<_> = wires.iter().map(|(a, b, s)| (b.clone(), a.clone(), s.clone())).collect();
    wires.sort();
    back.sort();
    let ends = [&c.from, &c.to].map(|end| of_end(end, |p| socket(m, p)));
    let turned = [ends[1].clone(), ends[0].clone()];
    let (ends, wires) = if (&turned, &back) < (&ends, &wires) { (turned, back) } else { (ends, wires) };
    (ends, wires, (c.length_mm * 1e3).round() as u64, c.bought.as_ref().map(|b| b.what.clone()))
}

fn kinds(m: &Machine) -> Vec<Kind<'_>> {
    let of = |all: Vec<usize>| Kind { like: &m.cables[all[0]], cables: all.iter().map(|c| &m.cables[*c]).collect() };
    kinds_of(m).into_iter().map(of).collect()
}

/// Of each cable the number of its kind, counted from 0.
pub fn kind_of(m: &Machine) -> Vec<usize> {
    let mut known: Vec<Key> = Vec::new();
    let kind = |c: &Cable| {
        let key = key(m, c);
        known.iter().position(|k| *k == key).unwrap_or_else(|| {
            known.push(key);
            known.len() - 1
        })
    };
    m.cables.iter().map(kind).collect()
}

/// The cables of each kind, as the source has them.
pub fn kinds_of(m: &Machine) -> Vec<Vec<usize>> {
    let of = kind_of(m);
    let mut out = vec![Vec::new(); of.iter().max().map_or(0, |k| k + 1)];
    of.iter().enumerate().for_each(|(c, k)| out[*k].push(c));
    out
}

/// A line of the table: number, pieces for all machines, length, all of it, wires, sockets, plugs, bought as, names.
struct Line {
    pieces: usize,
    length_mm: f64,
    all_m: f64,
    wires: String,
    sockets: [String; 2],
    plugs: [String; 2],
    bought: String,
    names: Vec<String>,
}

fn lines(m: &Machine) -> Vec<Line> {
    let one = |k: &Kind| {
        let c = k.like;
        let pieces = k.cables.len() * m.limits.quantity as usize;
        let mut sections: Vec<String> = c.wires.iter().map(|w| short(w.section_mm2)).collect();
        sections.dedup();
        let alike = sections.len() == 1;
        let wire = |w: &nihilo_ir::machine::Wire| {
            let own = if alike { String::new() } else { format!(" {} mm2", short(w.section_mm2)) };
            format!("{} to {}{own}", m.contact(&c.from, w.from), m.contact(&c.to, w.to))
        };
        let mut wires = c.wires.iter().map(wire).collect::<Vec<_>>().join(", ");
        if alike {
            let _ = write!(wires, ", {} mm2", sections[0]);
        }
        let plug = |at| match def(m, at) {
            d if d.takes_wires() => "soldered".into(),
            d => d.plug.clone().unwrap_or_else(|| "its package names none".into()),
        };
        Line {
            pieces,
            length_mm: c.length_mm,
            all_m: pieces as f64 * c.length_mm * 1e-3,
            wires,
            sockets: [&c.from, &c.to].map(|end| of_end(end, |p| socket(m, p))),
            plugs: [&c.from, &c.to].map(|end| if is_soldered(m, end) { "soldered".into() } else { of_end(end, plug) }),
            bought: c.bought.as_ref().map(|b| b.what.clone()).unwrap_or_default(),
            names: k.cables.iter().map(|c| c.name.clone()).collect(),
        }
    };
    kinds(m).iter().map(one).collect()
}

/// For whoever makes them, in Markdown.
pub fn table(m: &Machine) -> String {
    let mut s =
        "| Kind | Pieces | Length | In all | Wires | Plug at one end | Plug at the other |\n|---|---|---|---|---|---|---|\n".to_string();
    for (i, l) in lines(m).iter().enumerate() {
        let [a, b] = &l.plugs;
        let as_ = if l.bought.is_empty() { String::new() } else { format!(", of {}", l.bought) };
        let _ =
            writeln!(s, "| {} | {} | {} mm | {} m | {}{as_} | {a} | {b} |", i + 1, l.pieces, short(l.length_mm), short(l.all_m), l.wires);
    }
    s
}

/// The same as rows for spreadsheets, with the names of all that are of a kind.
pub fn rows(m: &Machine) -> Vec<Vec<String>> {
    let head = [
        "Kind",
        "Pieces",
        "Length mm",
        "All m",
        "Wires",
        "Connector at one end",
        "Plug there",
        "Connector at the other",
        "Plug there",
        "Of",
        "Cables",
    ];
    let row = |(i, l): (usize, Line)| {
        let ([a, b], [p, q]) = (l.sockets, l.plugs);
        let names = l.names.join(" ");
        vec![(i + 1).to_string(), l.pieces.to_string(), short(l.length_mm), short(l.all_m), l.wires, a, p, b, q, l.bought, names]
    };
    std::iter::once(head.map(String::from).to_vec()).chain(lines(m).into_iter().enumerate().map(row)).collect()
}

/// Every socket that a cable is plugged into, with the contacts that get a wire. Two cables may share a plug.
fn sockets(m: &Machine) -> Vec<((UnitId, PartId), BTreeSet<usize>)> {
    let mut out: Vec<((UnitId, PartId), BTreeSet<usize>)> = Vec::new();
    for c in &m.cables {
        for (end, side) in [(&c.from, 0), (&c.to, 1)] {
            for at in end.parts.iter().map(|p| (end.unit, *p)).filter(|at| !def(m, *at).takes_wires()) {
                let pins = c.wires.iter().map(|w| [w.from, w.to][side]).filter(|p| p.part == at.1).map(|p| p.pin);
                match out.iter_mut().find(|(e, _)| *e == at) {
                    Some((_, all)) => all.extend(pins),
                    None => out.push((at, pins.collect())),
                }
            }
        }
    }
    out
}

/// What is bought for the cables of one machine, besides what the boards bring along.
pub fn bought(m: &Machine) -> Vec<Bought> {
    let mut out: Vec<Bought> = Vec::new();
    let mut add = |description: String, source: Sourcing, count: f64| match out
        .iter_mut()
        .find(|b| b.description == description && b.source == source)
    {
        Some(b) => b.count += count,
        None => out.push(Bought { description, source, count }),
    };
    for (end, pins) in sockets(m) {
        let def = def(m, end);
        for x in &def.mates {
            add(x.brief.clone(), x.source.clone(), if x.each { pins.len() as f64 } else { 1.0 });
        }
        if let Some(plug) = def.plug.as_ref().filter(|_| def.mates.is_empty() && !comes_along(def)) {
            add(format!("plug {plug} with its contacts"), Sourcing { mpn: plug.clone(), ..Sourcing::default() }, 1.0);
        }
    }
    for c in &m.cables {
        let metres = c.length_mm * 1e-3;
        match &c.bought {
            Some(b) => {
                let price_usd = b.usd_per_metre.map(|usd| (1, usd)).into_iter().collect();
                add(format!("{}, by the metre", b.what), Sourcing { price_usd, ..Sourcing::default() }, metres);
            }
            None => {
                for w in &c.wires {
                    add(format!("wire of {} mm2, by the metre", short(w.section_mm2)), Sourcing::default(), metres);
                }
            }
        }
    }
    out
}

/// Sockets of which no package says what plugs into them.
pub fn unknown(m: &Machine) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (end, _) in sockets(m) {
        let def = def(m, end);
        let name = socket(m, end);
        if def.plug.is_none() && def.mates.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}
