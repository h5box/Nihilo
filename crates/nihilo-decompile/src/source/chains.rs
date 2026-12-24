//! Parts and their wires in rows, as one draws them.

use super::{Sheet, mm};
use crate::geometry::distance;
use crate::packages::quoted;
use crate::wiring::Kind;
use nihilo_geom::Point;
use nihilo_ir::{Need, PartClass};
use std::collections::{BTreeSet, VecDeque};

/// Parts, pins and nets in a row, and what has to be said about them.
pub(super) struct Chain {
    items: VecDeque<String>,
    parts: VecDeque<usize>,
    notes: Vec<String>,
}

impl Chain {
    fn put(&mut self, item: String, forward: bool) {
        if forward { self.items.push_back(item) } else { self.items.push_front(item) }
    }

    pub fn text(self) -> String {
        let text = Vec::from(self.items).join(" -- ");
        if self.notes.is_empty() { text } else { format!("{text}    // {}", self.notes.join("; ")) }
    }
}

/// What the text has said already.
pub(super) struct Written {
    pub parts: BTreeSet<usize>,
    /// Wires without a name.
    pub nets: BTreeSet<usize>,
    pub order: Vec<usize>,
}

/// Files of placements round to so many mm.
const NEARLY: f64 = 0.01;

impl Sheet<'_> {
    /// `mcu.PD7`, or the port of a module that the pin hangs on.
    pub(super) fn pin(&self, p: usize, pin: usize) -> String {
        if let Some(m) = self.module_of(p)
            && let Some((port, _)) = self.modules[m].ports.iter().find(|(_, net)| self.wiring.of[p][pin] == Some(*net))
        {
            return format!("{}.{port}", self.names.modules[m]);
        }
        format!("{}.{}", self.names.parts[p], self.def(p).pins[pin].name)
    }

    /// `r1: Res(10k)`
    pub(super) fn instance(&self, p: usize) -> String {
        let part = &self.found.parts[p];
        let t = &self.library.types[part.ty];
        let mut args = t.arguments(&part.rows);
        if self.insist.contains(&p)
            && let Some(row) = part.rows.first().map(|r| &t.rows[*r])
        {
            let column = if row.get("lcsc").is_empty() { "mpn" } else { "lcsc" };
            args.retain(|(n, _)| t.params.first().is_some_and(|m| m.name == *n));
            args.push((column.into(), format!("\"{}\"", row.get(column))));
        }
        // What is more than one word or number stands in quotes.
        let plain = |v: &str| v.starts_with('"') || v.chars().all(|c| c.is_alphanumeric() || "._-+%/".contains(c));
        for (_, v) in args.iter_mut().filter(|(_, v)| !plain(v)) {
            *v = quoted(v);
        }
        let main = t.params.first().map(|p| p.name.as_str());
        let args: Vec<String> = args.iter().map(|(n, v)| if Some(n.as_str()) == main { v.clone() } else { format!("{n}: {v}") }).collect();
        let args = if args.is_empty() { String::new() } else { format!("({})", args.join(", ")) };
        let near: Vec<String> =
            self.served(p).into_iter().map(|(q, pin, within)| format!("near {} within {}", self.pin(q, pin), mm(within))).collect();
        let near = if near.is_empty() { String::new() } else { format!(" {{ {} }}", near.join("; ")) };
        format!("{}: {}{args}{near}", self.names.parts[p], t.def.name)
    }

    /// Supply pins that a capacitor is there for, and how near the data sheet wants it.
    fn served(&self, cap: usize) -> Vec<(usize, usize, f64)> {
        let own = self.decoupling().into_iter().filter(|(c, ..)| *c == cap);
        own.map(|(_, q, pin, within)| (q, pin, within)).collect()
    }

    /// Capacitors that stand farther from their pin than its data sheet wants, which `fab` does not make: the names of
    /// both, the distance in mm and the one that is wanted.
    pub fn too_far(&self) -> Vec<(&str, String, f64, f64)> {
        let all = self.decoupling().into_iter().map(|(c, q, pin, most)| (c, q, pin, self.gap(c, q, pin), most));
        all.filter(|(.., is, most)| *is > most + NEARLY)
            .map(|(c, q, pin, is, most)| (self.names.parts[c].as_str(), self.pin(q, pin), is, most))
            .collect()
    }

    /// Between the centres of the closest two pads of one net, as the language counts `near`.
    fn gap(&self, cap: usize, q: usize, pin: usize) -> f64 {
        let net = self.wiring.of[q][pin];
        let own = (0..self.def(cap).pins.len()).filter(|i| net.is_some() && self.wiring.of[cap][*i] == net);
        let own: Vec<Point> = own.flat_map(|i| self.pads_of(cap, i)).collect();
        let there: Vec<Point> = self.pads_of(q, pin).collect();
        own.iter().flat_map(|a| there.iter().map(|b| distance(*a, *b))).reduce(f64::min).unwrap_or(0.0)
    }

    /// The capacitor for every pin that needs one: capacitor, part, pin and the
    /// distance that is wanted. Each serves one pin if there are enough of them.
    pub fn decoupling(&self) -> Vec<(usize, usize, usize, f64)> {
        let mut out: Vec<(usize, usize, usize, f64)> = Vec::new();
        // Modules bring their own.
        let alone = |p: &usize| self.module_of(*p).is_none();
        for (q, part) in self.found.parts.iter().enumerate().filter(|(q, _)| alone(q)) {
            for need in &self.library.types[part.ty].def.needs {
                let Need::Decoupling { pin, to, farads, within_mm, .. } = *need else { continue };
                let Some(net) = self.wiring.of[q][pin] else { continue };
                let other = to.map_or(self.wiring.ground, |to| self.wiring.of[q][to]);
                let value = |c: usize| self.value(c).unwrap_or(0.0);
                let serves = |c: &usize| {
                    let ends = &self.wiring.of[*c];
                    self.def(*c).class == PartClass::Capacitor
                        && ends.len() == 2
                        && ends.contains(&Some(net))
                        && other.is_some()
                        && ends.contains(&other)
                        && value(*c) >= 0.5 * farads
                };
                let at = self.pin_at(q, pin);
                // Another value than the data sheet names is there for something else.
                let cost = |c: &usize| {
                    let other = if value(*c) > 3.0 * farads { within_mm } else { 0.0 };
                    let taken = out.iter().any(|(o, ..)| o == c);
                    let far = self.gap(*c, q, pin) > within_mm + NEARLY;
                    ((far, taken), distance(self.found.parts[*c].fit.at, at) + other)
                };
                let caps = (0..self.found.parts.len()).filter(alone).filter(serves);
                let best = caps.min_by(|a, b| cost(a).0.cmp(&cost(b).0).then(cost(a).1.total_cmp(&cost(b).1)));
                if let Some(c) = best {
                    out.push((c, q, pin, within_mm));
                }
            }
        }
        out
    }

    /// In ohms or farads, if the registry knows the product.
    pub(super) fn value(&self, p: usize) -> Option<f64> {
        let part = &self.found.parts[p];
        crate::values::loose(self.library.types[part.ty].rows[*part.rows.first()?].get("value"))
    }

    /// Middle of the first pad of a pin.
    fn pin_at(&self, p: usize, pin: usize) -> Point {
        self.pads_of(p, pin).next().unwrap_or(self.found.parts[p].fit.at)
    }

    fn pads_of(&self, p: usize, pin: usize) -> impl Iterator<Item = Point> {
        let part = &self.found.parts[p];
        let f = self.library.types[part.ty].footprint(part.footprint);
        let pads = &self.def(p).pins[pin].pads;
        let of_pin = f.pads.iter().filter(|x| x.kind.is_land() && pads.contains(&x.num));
        of_pin.map(|x| crate::search::placed(part.fit.at, part.fit.rot, part.fit.layer, (x.x, x.y)))
    }

    /// Two pins, one way through.
    pub(super) fn passes(&self, p: usize) -> Option<(usize, usize)> {
        let def = self.def(p);
        def.through.filter(|_| def.pins.len() == 2 && self.module_of(p).is_none())
    }

    /// Everything that hangs on one pin of a chip. `own` are the parts that belong
    /// to the chip.
    pub(super) fn wire(&self, at: (usize, usize), net: usize, own: &[usize], state: &mut Written, lines: &mut Vec<String>) {
        let n = &self.wiring.nets[net];
        let pin = self.end(at.0, at.1);
        let next = |q: &usize| self.passes(*q).is_some() && !state.parts.contains(q);
        if let Some(name) = &n.name {
            let on_it = |q: &usize| n.kind == Kind::Signal && self.wiring.of[*q].contains(&Some(net));
            // Resistors on both sides of a net are better read in one line.
            let hanging = own.iter().copied().filter(next).filter(on_it).min_by_key(|q| self.def(*q).class != PartClass::Capacitor);
            let Some(q) = hanging else { return lines.push(format!("{pin} -- {name}")) };
            let mut chain = self.chain(q, &[], state);
            if chain.items.front() == Some(name) {
                chain.items.push_front(pin);
            } else if chain.items.back() == Some(name) {
                chain.items.push_back(pin);
            } else {
                lines.push(format!("{pin} -- {name}"));
            }
            return lines.push(chain.text());
        }
        if !state.nets.insert(net) {
            return;
        }
        let Some((q, other)) = n.pins.iter().copied().find(|x| *x != at) else { return };
        if self.passes(q).is_some() && !state.parts.contains(&q) {
            state.nets.remove(&net);
            lines.push(self.chain(q, &[], state).text());
        } else {
            lines.push(format!("{pin} -- {}", self.end(q, other)));
        }
    }

    /// A row of parts from one named net or pin to the next. Where one of `more`
    /// goes on from a signal, so does the row: a divider is one line.
    pub(super) fn chain(&self, p: usize, more: &[usize], state: &mut Written) -> Chain {
        let mut row = Chain { items: VecDeque::new(), parts: VecDeque::new(), notes: Vec::new() };
        self.add(p, &mut row, true, state);
        for forward in [false, true] {
            let mut end = Some(p);
            while let Some(at) = end {
                end = self.longer(&mut row, at, forward, more, state);
            }
        }
        row.notes = row.parts.iter().filter_map(|p| self.remark(*p)).collect();
        state.order.extend(&row.parts);
        row
    }

    /// Adds what comes after a part: its wire, and the next part if the row goes on
    /// there.
    fn longer(&self, row: &mut Chain, at: usize, forward: bool, more: &[usize], state: &mut Written) -> Option<usize> {
        let end = |p: usize, last: bool| self.passes(p).map(|(a, b)| if last { b } else { a });
        let pin = end(at, forward)?;
        let net = self.wiring.of[at][pin]?;
        let next = if let Some(name) = &self.wiring.nets[net].name {
            row.put(name.clone(), forward);
            self.beyond(at, net, forward, more, state)?
        } else {
            if !state.nets.insert(net) {
                return None;
            }
            let (q, entered) = self.wiring.nets[net].pins.iter().copied().find(|x| *x != (at, pin))?;
            if end(q, !forward) != Some(entered) || state.parts.contains(&q) {
                row.put(self.end(q, entered), forward);
                return None;
            }
            q
        };
        self.add(next, row, forward, state);
        Some(next)
    }

    fn add(&self, p: usize, row: &mut Chain, forward: bool, state: &mut Written) {
        row.put(self.instance(p), forward);
        if forward {
            row.parts.push_back(p)
        } else {
            row.parts.push_front(p)
        }
        state.parts.insert(p);
    }

    /// The part that takes a row on from a named signal.
    fn beyond(&self, p: usize, net: usize, forward: bool, more: &[usize], state: &Written) -> Option<usize> {
        let blocks = |p: usize| self.def(p).class == PartClass::Capacitor;
        if self.wiring.nets[net].kind != Kind::Signal || blocks(p) {
            return None;
        }
        let goes_on = |q: &usize| {
            let enters = self.passes(*q).map(|(a, b)| if forward { a } else { b });
            !state.parts.contains(q) && !blocks(*q) && enters.is_some_and(|pin| self.wiring.of[*q][pin] == Some(net))
        };
        more.iter().copied().find(goes_on)
    }

    /// What has to be said about a part in a chain.
    fn remark(&self, p: usize) -> Option<String> {
        let part = &self.found.parts[p];
        let t = &self.library.types[part.ty];
        let name = if part.designator.is_empty() { &self.names.parts[p] } else { &part.designator };
        if part.turnable {
            return Some(format!("QUESTION: which way round does {name} stand?"));
        }
        if part.side_assumed {
            return Some(format!("QUESTION: does {name} stand on the component side?"));
        }
        if t.own.as_ref().is_some_and(|o| !o.fitted) {
            return Some(format!("{name} is not fitted"));
        }
        if part.by_pads {
            let listed = part.listed.is_some_and(|i| !self.found.list[i].told().is_empty());
            return Some(format!("ASSUMED: {name} is {}", if listed { "another part on the list" } else { "on no list" }));
        }
        None
    }
}
