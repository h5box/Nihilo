//! Writes other values into a copy of the source. A variant is what the front end
//! makes of that copy, because a value decides more than a number: which parts are
//! added, how fast a bus may be, what the firmware is told.

use nihilo_ir::{Diag, Diags, Quantity, Span, Unit};
use nihilo_lang::Project;
use nihilo_lang::parser::{Elem, Instance, Node, Stmt, StmtKind, parse};
use std::collections::BTreeMap;

/// Text that takes the place of what a span covers.
type Edit = (Span, String);

/// Where values belong: names from the present block down.
type Wanted<'a> = Vec<(Vec<&'a str>, Quantity)>;

/// The project with these principal values, by path of the part. Parts that
/// inference adds are not in the source and cannot be named.
pub fn written(p: &Project, values: &[(&str, Quantity)]) -> Result<Project, Diag> {
    let file = p.manifest.device.hardware.clone();
    let text = p.source(&file)?;
    let stmts = parse(&file, &text, &mut Diags::default());
    let device = stmts.iter().find_map(|s| node(s, "device")).and_then(|n| n.block.as_deref()).unwrap_or_default();
    let wanted = values.iter().map(|(path, v)| (path.split('.').collect(), *v)).collect();
    let mut w = Writer { p: p.clone(), added: BTreeMap::new(), copies: 0 };
    let edits = w.block(&file, &text, device, wanted)?;
    let text = edited(&text, &edits) + &w.added.remove(&file).unwrap_or_default();
    w.p.overlay.insert(file, text);
    for (file, more) in std::mem::take(&mut w.added) {
        w.extend_package(&file, &more)?;
    }
    Ok(w.p)
}

struct Writer {
    p: Project,
    /// Modules to put at the end of each file.
    added: BTreeMap<String, String>,
    copies: usize,
}

impl Writer {
    /// Edits in a file that bring the values to the parts of this block of it.
    fn block(&mut self, file: &str, text: &str, block: &[Stmt], wanted: Wanted) -> Result<Vec<Edit>, Diag> {
        let mut by_name: BTreeMap<&str, Wanted> = BTreeMap::new();
        for (path, value) in wanted {
            by_name.entry(path[0]).or_default().push((path[1..].to_vec(), value));
        }
        let mut edits = Vec::new();
        for (name, inner) in by_name {
            let i = instances(block).find(|i| i.name.text == name);
            let i = i.ok_or_else(|| Diag::error("E040", format!("{file} has no `{name}` whose value could be changed")))?;
            match inner[..] {
                [(ref rest, value)] if rest.is_empty() => {
                    let (.., part) = self.definition(file, "part", &i.ty.text)?;
                    edits.push(argument(i, text, principal(&part), value));
                }
                _ => edits.push((i.ty.span.clone(), self.copy(file, i, inner)?)),
            }
        }
        Ok(edits)
    }

    /// Other instances of a module keep their values, so this one gets a module of
    /// its own. Returns its name.
    fn copy(&mut self, file: &str, i: &Instance, inner: Wanted) -> Result<String, Diag> {
        let (home, text, module) = self.definition(file, "module", &i.ty.text)?;
        self.copies += 1;
        let name = format!("{}-{}", i.ty.text, self.copies);
        let block = node(&module, "module").and_then(|n| n.block.as_deref()).unwrap_or_default();
        let mut edits = self.block(&home, &text, block, inner)?;
        edits.extend(node(&module, "module").and_then(|n| n.args.first()).map(|a| (a.span.clone(), name.clone())));
        let (start, end) = extent(&text, &module.span);
        let after = edited(&text, &edits);
        // The edits lie within the module, so what follows it is as long as before.
        let body = &after[start..after.len() - (text.len() - end)];
        *self.added.entry(home).or_default() += &format!("\n{body}\n");
        Ok(name)
    }

    /// The file in which `file` finds a type, its text, and the statement there.
    fn definition(&self, file: &str, word: &str, name: &str) -> Result<(String, String, Stmt), Diag> {
        let own = self.text(file)?;
        let mut homes = vec![file.to_string()];
        for n in parse(file, &own, &mut Diags::default()).iter().filter_map(|s| node(s, "use")) {
            homes.extend(n.package_paths(|_| {}).into_iter().map(|(path, _)| path + PACKAGE));
        }
        homes.push(format!("passive{PACKAGE}"));
        for home in homes {
            let text = self.text(&home)?;
            let is_it = |s: &Stmt| node(s, word).and_then(|n| n.args.first()?.word()) == Some(name);
            if let Some(found) = parse(&home, &text, &mut Diags::default()).into_iter().find(is_it) {
                return Ok((home, text, found));
            }
        }
        Err(Diag::error("E030", format!("{file} knows no {word} `{name}`")))
    }

    fn text(&self, file: &str) -> Result<String, Diag> {
        if file == self.p.manifest.device.hardware {
            return self.p.source(file);
        }
        let package = file.strip_suffix(PACKAGE).and_then(|path| self.p.registry.get(path));
        let text = package.and_then(|p| p.text("package.nhl"));
        text.map(String::from).ok_or_else(|| Diag::error("E010", format!("there is no `{file}`")))
    }

    fn extend_package(&mut self, file: &str, more: &str) -> Result<(), Diag> {
        let text = self.text(file)? + more;
        if let Some(mut package) = file.strip_suffix(PACKAGE).and_then(|path| self.p.registry.get(path)).cloned() {
            package.files.insert("package.nhl".into(), text.into_bytes().into());
            self.p.registry.insert(package);
        }
        Ok(())
    }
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
        let after = values(&written(&project(), &new).unwrap());
        let mut expected = before.clone();
        for (path, q) in new {
            assert_ne!(expected.insert(path.into(), q.to_string()).unwrap(), q.to_string());
        }
        assert_eq!(after, expected);
        assert_eq!((before["one.x"].as_str(), before["two.x"].as_str()), ("4.7kΩ", "1kΩ"));
    }

    /// Module and part from packages, and the package itself as it was.
    #[test]
    fn packages_are_copied() {
        let mut p = Project::detached();
        p.manifest.device.name = "t".into();
        let device = "use power/usb-c-3v3\ndevice T { net V 3.3V; net GND ground; usb: UsbPower; usb.v3v3 -- V; usb.gnd -- GND }\n";
        p.overlay.insert("hw/main.nhl".into(), device.into());
        let changed = written(&p, &[("usb.cout", Quantity::new(22e-6, Unit::Farad))]).unwrap();
        let (before, after) = (values(&p), values(&changed));
        assert_eq!((before["usb.cout"].as_str(), after["usb.cout"].as_str()), ("10uF", "22uF"));
        assert_eq!(before.len(), after.len());
    }

    #[test]
    fn a_part_nobody_wrote() {
        assert_eq!(written(&project(), &[("two.y", Quantity::new(1.0, Unit::Ohm))]).unwrap_err().code, "E040");
    }

    #[test]
    fn numbers_survive() {
        for v in [4700.0, 4.7e-6, 1e-7, 0.1 + 0.2, 49.9, 1234567.0, 1.0 / 3.0] {
            let q = Quantity::new(v, Unit::Farad);
            assert_eq!(Quantity::parse(&exact(q)).unwrap(), q);
        }
    }
}
