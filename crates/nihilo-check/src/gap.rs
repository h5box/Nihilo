//! A device with two grounds has a gap between its sides, and only what is made for it may reach over: an isolator, an optocoupler, a relay, a
//! converter with two windings. Each of them is two circuits in its own model that nothing joins.

use crate::facts::Facts;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// From here on a resistor over the gap lets static charge away and joins nothing. An estimate: 24 V drive 24 uA through it.
const LEAKS_OHMS: f64 = 1e6;

pub fn check(f: &Facts, out: &mut Diags) {
    if f.d.further_grounds().next().is_none() {
        return;
    }
    for (id, p) in f.d.real_parts() {
        let mut first: BTreeMap<usize, (usize, NetId)> = BTreeMap::new();
        let mut told = BTreeMap::new();
        for (pin, circuit) in circuits(f.d, id).into_iter().enumerate() {
            let Some(net) = p.pins[pin].filter(|n| !f.d.is_shaft(*n)) else { continue };
            let (one, at) = *first.entry(circuit).or_insert((pin, net));
            if f.d.ground_of(at) != f.d.ground_of(net) {
                told.entry(circuit).or_insert([(one, at), (pin, net)]);
            }
        }
        for ends in told.into_values() {
            let side = |(pin, net): (usize, NetId)| {
                let (name, ground) = (&f.d.nets[net].name, &f.d.nets[f.d.ground_of(net)].name);
                let counts = if name == ground { String::new() } else { format!(", which counts from {ground}") };
                format!("its {} is at {name}{counts}", f.d.def(id).pins[pin].name)
            };
            let text = format!("{} joins two sides that have a ground each: {}, and {}", f.path(id), side(ends[0]), side(ends[1]));
            let help = "let an isolator, an optocoupler, a relay or a converter with two windings carry it over the gap, or wire the part to one \
                        side; `over` behind a net says from which ground it counts. Sides that may be joined need one ground only";
            out.push(f.about(Diag::error("C086", text), id).help(help));
        }
    }
}

/// For each pin of a part the circuit inside of it that the pin belongs to: what its elements join, and a pin that no element leads to a ground
/// from with the one that it counts from. What an amplifier compares stays apart from what it drives, and so does what only a leak or a capacitor joins.
fn circuits(d: &Design, id: PartId) -> Vec<usize> {
    let (p, def) = (&d.parts[id], d.def(id));
    let mut of: Vec<usize> = (0..def.pins.len()).collect();
    let mut inside: BTreeMap<&str, usize> = BTreeMap::new();
    let join = |of: &mut Vec<usize>, a: usize, b: usize| {
        let (low, high) = (of[a].min(of[b]), of[a].max(of[b]));
        of.iter_mut().filter(|x| **x == high).for_each(|x| *x = low);
    };
    for e in &p.elements {
        let leaks = match e.kind {
            ElementKind::Capacitor => true,
            ElementKind::Resistor => e.params["ohms"] >= LEAKS_OHMS,
            _ => false,
        };
        if leaks {
            continue;
        }
        let listens = if matches!(e.kind, ElementKind::Opamp | ElementKind::Sense) { 2 } else { 0 };
        let mut before = None;
        for n in &e.nodes[listens..] {
            let at = match n {
                Node::Pin(pin) => *pin,
                Node::Internal(name) => *inside.entry(name).or_insert_with(|| {
                    of.push(of.len());
                    of.len() - 1
                }),
            };
            if let Some(before) = before.replace(at) {
                join(&mut of, before, at);
            }
        }
    }
    let grounds: Vec<usize> = (0..def.pins.len()).filter(|pin| def.pins[*pin].kind == PinKind::Ground).collect();
    let apart: Vec<usize> = def.pins.iter().filter_map(|pin| def.pin(pin.against.as_deref()?)).collect();
    let mut own = grounds.iter().filter(|g| !apart.contains(g));
    if let Some(first) = own.next() {
        own.for_each(|g| join(&mut of, *first, *g));
    }
    for (pin, q) in def.pins.iter().enumerate() {
        let silent = matches!(q.kind, PinKind::Ground | PinKind::Passive | PinKind::Analog);
        let lies = q.against.is_some() || apart.is_empty() || grounds.iter().all(|g| of[*g] != of[pin]);
        if let Some(ground) = d.ground_pin(PinRef { part: id, pin }).filter(|_| !silent && lies) {
            join(&mut of, pin, ground);
        }
    }
    of.truncate(def.pins.len());
    of
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Every part of the registry that its maker sells for reaching over a gap has two circuits of
    /// several pins that nothing joins.
    #[test]
    fn what_is_made_for_the_gap_keeps_its_sides_apart() {
        let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
        let list = |kind: &str| std::fs::read_dir(registry.join(kind)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
        let mut packages: Vec<String> = ["isolator", "relay"].into_iter().flat_map(|k| list(k).map(move |n| format!("{k}/{n}"))).collect();
        let more = ["power/b0505s", "power/b1212s-1wr3", "power/b2405s-1wr3", "power/f0505s-1wr3", "monitor/acs712", "monitor/acs758"];
        packages.extend(more.map(String::from));
        let mut judged = 0;
        for package in packages {
            let text = std::fs::read_to_string(registry.join(&package).join("package.nhl")).unwrap();
            for name in text.lines().filter_map(|l| l.strip_prefix("part ")?.strip_suffix(" {")) {
                let compiled = |one: &str| {
                    let mut project = nihilo_lang::Project::detached();
                    project.registry.add_dir(&registry);
                    project.overlay.insert("hw/main.nhl".into(), format!("use {package}\ndevice T {{ net GND ground\n u: {name}{one} }}"));
                    nihilo_lang::compile(&project)
                };
                let mut c = compiled("");
                // A family wants one of its members, which stand in the table beside it.
                let table = registry.join(&package).join(format!("{}.csv", name.to_lowercase()));
                if let Ok(rows) = std::fs::read_to_string(table) {
                    c = compiled(&format!("(mpn: \"{}\")", rows.lines().nth(1).unwrap().split(',').next().unwrap()));
                }
                let d = c.design.unwrap_or_else(|| panic!("{name}: {}", c.diags.render(&c.sources)));
                let found = circuits(&d, d.parts.iter().position(|p| p.path == "u").unwrap());
                let whole = (0..found.len()).filter(|c| found.iter().filter(|x| *x == c).count() > 1).count();
                assert!(whole > 1, "{package} {name}: {found:?}");
                judged += 1;
            }
        }
        assert!(judged > 40, "{judged}");
    }
}
