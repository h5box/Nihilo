//! Writes other values into a copy of the source. A variant is what the front end
//! makes of that copy, because a value decides more than a number: which parts are
//! added, how fast a bus may be, what the firmware is told.

use nihilo_ir::{Diag, Diags, Quantity, Span, Unit};
use nihilo_lang::Project;
use nihilo_lang::parser::{Elem, Instance, Node, Stmt, StmtKind, Value, parse};

/// Text that takes the place of what a span covers.
type Edit = (Span, String);

/// The project with these principal values, by path of the part. Those of parts that
/// the device does not declare itself, but a module or inference, get a `value`
/// statement, as they would from a person.
pub fn written(p: &Project, values: &[(&str, Quantity)]) -> Result<Project, Diag> {
    let file = p.manifest.device.hardware.clone();
    let text = p.source(&file)?;
    let stmts = parse(&file, &text, &mut Diags::default());
    let device = stmts.iter().find_map(|s| Some((node(s, "device")?, &s.span)));
    let (device, span) = device.ok_or_else(|| Diag::error("E022", format!("{file} has no `device {{ .. }}` block")))?;
    let block = device.block.as_deref().unwrap_or_default();
    let mut edits = Vec::new();
    let mut more = String::new();
    for (path, value) in values {
        let given = block.iter().filter_map(|s| node(s, "value")).find(|n| names(n, path));
        if let Some(i) = instances(block).find(|i| i.name.text == *path) {
            if instances(block).any(|other| other.name.text != *path && other.name.span == i.name.span) {
                return Err(repeated(path, &i.name.span));
            }
            edits.push(argument(i, &text, principal(&definition(p, &file, &i.ty.text)?), *value));
        } else if let Some((said, old)) = given.and_then(|n| Some((n, n.args.get(1)?))) {
            if block.iter().filter_map(|s| node(s, "value")).any(|n| !names(n, path) && n.head.span == said.head.span) {
                return Err(repeated(path, &said.head.span));
            }
            edits.push((old.span.clone(), exact(*value)));
        } else {
            more += &format!("\nvalue {path} {}", exact(*value));
        }
    }
    // In front of the brace that closes the device.
    let end = span.end_col - 1;
    edits.push((Span { line: span.end_line, col: end, end_col: end, ..span.clone() }, more + "\n"));
    let mut out = p.clone();
    out.overlay.insert(file, edited(&text, &edits));
    Ok(out)
}

/// Whether a statement is about this part.
fn names(n: &Node, path: &str) -> bool {
    n.args.first().is_some_and(|a| matches!(&a.value, Value::Path(p) if p.dotted().as_deref() == Some(path)))
}

/// The statement that defines a type for this file.
fn definition(p: &Project, file: &str, name: &str) -> Result<Stmt, Diag> {
    let own = p.source(file)?;
    let mut homes = vec![file.to_string()];
    for n in parse(file, &own, &mut Diags::default()).iter().filter_map(|s| node(s, "use")) {
        homes.extend(n.package_paths(|_| {}).into_iter().map(|(path, _)| path + PACKAGE));
    }
    homes.push(format!("passive{PACKAGE}"));
    for home in homes {
        let text = if home == file { own.clone() } else { package(p, &home)? };
        let is_it = |s: &Stmt| node(s, "part").and_then(|n| n.args.first()?.word()) == Some(name);
        if let Some(found) = parse(&home, &text, &mut Diags::default()).into_iter().find(is_it) {
            return Ok(found);
        }
    }
    Err(Diag::error("E030", format!("{file} knows no part `{name}`")))
}

fn package(p: &Project, file: &str) -> Result<String, Diag> {
    let package = file.strip_suffix(PACKAGE).and_then(|path| p.registry.get(path));
    let text = package.and_then(|p| p.text("package.nhl"));
    text.map(String::from).ok_or_else(|| Diag::error("E010", format!("there is no `{file}`")))
}

/// Spans call the file of a package by its path and this.
const PACKAGE: &str = "/package.nhl";

/// The statement, if it begins with this word.
fn node<'a>(s: &'a Stmt, word: &str) -> Option<&'a Node> {
    match &s.kind {
        StmtKind::Node(n) if n.head.text == word => Some(n),
        _ => None,
    }
}

fn instances(block: &[Stmt]) -> impl Iterator<Item = &Instance> {
    block.iter().flat_map(|s| {
        let elems = if let StmtKind::Chain(elems) = &s.kind { elems.as_slice() } else { &[] };
        let single = if let StmtKind::Instance(i) = &s.kind { Some(i) } else { None };
        single.into_iter().chain(elems.iter().filter_map(|e| if let Elem::Instance(i) = e { Some(i) } else { None }))
    })
}

/// Name of the parameter that comes first in the definition of a part.
fn principal(part: &Stmt) -> Option<&str> {
    let block = node(part, "part")?.block.as_deref()?;
    block.iter().find_map(|s| node(s, "param"))?.args.first()?.word()
}

fn repeated(path: &str, at: &Span) -> Diag {
    let text = format!("`{path}` is made by `repeat`, and gets no value of its own");
    Diag::error("L014", text).at(at).help("write it out, or leave it out of `evolve`")
}

/// Gives an instance another principal value.
fn argument(i: &Instance, text: &str, principal: Option<&str>, value: Quantity) -> Edit {
    let value = exact(value);
    let by_name = i.args.iter().find(|a| a.name.is_some() && a.name.as_ref().map(|n| n.text.as_str()) == principal);
    if let Some(a) = by_name {
        return (a.span.clone(), format!("{}: {value}", principal.unwrap_or_default()));
    }
    // Arguments without a name count from the left.
    if let Some(a) = i.args.first().filter(|a| a.name.is_none()) {
        return (a.span.clone(), value);
    }
    if let Some(a) = i.args.last() {
        return (behind(&a.span), format!(", {}: {value}", principal.unwrap_or_default()));
    }
    let (_, end) = extent(text, &i.ty.span);
    match text[end..].starts_with("()") {
        true => (Span { end_col: i.ty.span.end_col + 2, ..behind(&i.ty.span) }, format!("({value})")),
        false => (behind(&i.ty.span), format!("({value})")),
    }
}

/// The empty place after a span.
fn behind(s: &Span) -> Span {
    Span { line: s.end_line, col: s.end_col, ..s.clone() }
}

/// Text that reads as the very same number.
fn exact(q: Quantity) -> String {
    let short = q.to_string();
    match Quantity::parse(&short) {
        Ok(back) if back == q => short,
        _ if q.unit == Unit::Percent => format!("{:e}", q.value),
        _ => format!("{:e}{}", q.value, q.unit.symbol()),
    }
}

/// First and last byte that a span covers.
fn extent(text: &str, s: &Span) -> (usize, usize) {
    let at = |line: u32, col: u32| {
        let start: usize = text.split_inclusive('\n').take(line as usize - 1).map(str::len).sum();
        let within = text[start..].char_indices().nth(col as usize - 1).map_or(text.len() - start, |(i, _)| i);
        start + within
    };
    (at(s.line, s.col), at(s.end_line, s.end_col))
}

fn edited(text: &str, edits: &[Edit]) -> String {
    let mut places: Vec<((usize, usize), &str)> = edits.iter().map(|(s, new)| (extent(text, s), new.as_str())).collect();
    places.sort();
    let mut out = text.to_string();
    for ((start, end), new) in places.into_iter().rev() {
        out.replace_range(start..end, new);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::compile;
    use std::collections::BTreeMap;

    const DEVICE: &str = "module Pair {
    param top resistance 1k
    port a
    port b
    a -- x: Res(top) -- mid: Res(2.2k, tolerance: 1%) -- b
    inner: Inner
    inner.p -- a
    inner.q -- b
}
module Inner { port p; port q; p -- c: Cap(value: 100nF, volts: 16V) -- q }

device T {
    net V 5V; net GND ground
    j: Header4
    j.P1 -- V; j.P2 -- GND; j.P3 -- GND; j.P4 -- GND   // µ before a value: Res(1k)
    one: Pair(top: 4.7k)
    two: Pair
    one.a -- V; two.a -- V; one.b -- GND; two.b -- GND
    V -- r: Res(1k) { bottom } -- GND
}
";

    fn project() -> Project {
        let mut p = Project::detached();
        p.manifest.device.name = "t".into();
        p.overlay.insert("hw/main.nhl".into(), format!("use connector/header\n{DEVICE}"));
        p
    }

    fn values(p: &Project) -> BTreeMap<String, String> {
        let c = compile(p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        d.parts.iter().filter_map(|x| Some((x.path.clone(), x.value?.to_string()))).collect()
    }

    /// Only what was asked for changes: not the other instance of the module, not a
    /// neighbour in the same line.
    #[test]
    fn values_reach_their_parts() {
        let before = values(&project());
        let ohms = |v| Quantity::new(v, Unit::Ohm);
        let new = [("r", ohms(2200.0)), ("one.x", ohms(220.0)), ("two.mid", ohms(10e3)), ("one.inner.c", Quantity::new(1e-6, Unit::Farad))];
        let once = written(&project(), &new).unwrap();
        let mut expected = before.clone();
        for (path, q) in new {
            assert_ne!(expected.insert(path.into(), q.to_string()).unwrap(), q.to_string());
        }
        assert_eq!(values(&once), expected);
        assert_eq!((before["one.x"].as_str(), before["two.x"].as_str()), ("4.7kΩ", "1kΩ"));
        // Statements that are there already are changed, not repeated.
        let back =
            [("r", ohms(1000.0)), ("one.x", ohms(4700.0)), ("two.mid", ohms(2200.0)), ("one.inner.c", Quantity::new(1e-7, Unit::Farad))];
        assert_eq!(values(&written(&once, &back).unwrap()), before);
    }

    /// The registry stocks two digits, a project's own catalog may have more.
    #[test]
    fn values_with_many_digits() {
        let mut p = project();
        let mut passive = p.registry.get("passive").unwrap().clone();
        let stock = passive.text("resistors.csv").unwrap();
        let line = |ohms: &str| stock.lines().find(|l| l.starts_with("100,")).unwrap().replacen("100", ohms, 1);
        let more = format!("{}\n{}\n{}\n", stock.trim_end(), line("49.9"), line("10200"));
        passive.files.insert("resistors.csv".into(), more.into_bytes().into());
        p.registry.insert(passive);
        // In brackets, and in a statement of its own.
        for path in ["r", "two.x"] {
            for ohms in [49.9, 10.2e3] {
                let new = [(path, Quantity::new(ohms, Unit::Ohm))];
                assert_eq!(values(&written(&p, &new).unwrap())[path], new[0].1.to_string());
            }
        }
    }

    /// Module and part from a package, and a part that inference adds.
    #[test]
    fn parts_that_the_device_does_not_declare() {
        let mut p = Project::detached();
        p.manifest.device.name = "t".into();
        let device = "use power/usb-c-3v3 sensor/sht40\ndevice T { net V 3.3V; net GND ground; usb: UsbPower; usb.v3v3 -- V; usb.gnd -- GND\n\
                      s: Sht40; s.VDD -- V; s.VSS -- GND }\n";
        p.overlay.insert("hw/main.nhl".into(), device.into());
        let farads = |v| Quantity::new(v, Unit::Farad);
        let changed = written(&p, &[("usb.cout", farads(22e-6)), ("s.c_vdd", farads(1e-6))]).unwrap();
        let (before, after) = (values(&p), values(&changed));
        assert_eq!((before["usb.cout"].as_str(), after["usb.cout"].as_str()), ("10uF", "22uF"));
        assert_eq!((before["s.c_vdd"].as_str(), after["s.c_vdd"].as_str()), ("100nF", "1uF"));
        assert_eq!(before.len(), after.len());
    }

    /// One line that stands for many has no place for the value of one of them.
    #[test]
    fn a_part_that_was_repeated() {
        for (many, one) in [
            ("repeat n 1..2 { V -- x$n: Res(1k) -- GND }", "x1"),
            ("V -- x1: Res(1k) -- GND\nV -- x2: Res(1k) -- GND\nrepeat n 1..2 { value m.x$n 2k }", "m.x1"),
        ] {
            let mut p = Project::detached();
            p.overlay.insert("hw/main.nhl".into(), format!("device T {{ net V 3.3V; net GND ground\n{many}\nV -- y: Res(1k) -- GND }}\n"));
            let wrong = written(&p, &[(one, Quantity::new(2200.0, Unit::Ohm))]).err().unwrap();
            assert_eq!(wrong.code, "L014", "{many}");
            let right = written(&p, &[("y", Quantity::new(2200.0, Unit::Ohm))]).unwrap();
            assert!(
                right.source("hw/main.nhl").unwrap().contains("y: Res(2.2k")
                    && right.source("hw/main.nhl").unwrap().contains("repeat n 1..2")
            );
        }
    }

    #[test]
    fn a_part_nobody_wrote() {
        let c = compile(&written(&project(), &[("two.y", Quantity::new(1.0, Unit::Ohm))]).unwrap());
        assert_eq!(c.diags.0.iter().find(|d| d.is_error()).unwrap().code, "E040");
    }

    #[test]
    fn numbers_survive() {
        for v in [4700.0, 4.7e-6, 1e-7, 0.1 + 0.2, 49.9, 1234567.0, 1.0 / 3.0] {
            let q = Quantity::new(v, Unit::Farad);
            assert_eq!(Quantity::parse(&exact(q)).unwrap(), q);
        }
    }
}
