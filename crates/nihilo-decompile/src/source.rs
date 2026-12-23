//! Writes the source a person would have written.

use crate::board::Board;
use crate::geometry::distance;
use crate::library::Library;
use crate::parts::{Found, Part, own::pin_name};
use crate::wiring::{Kind, Wiring};
use nihilo_geom::Point;
use nihilo_ir::{Interface, Layer, Need, PadKind, PartClass, PinKind};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write;

/// Everything the text says, in the order of the board's parts.
pub struct Sheet<'a> {
    pub board: &'a Board,
    pub found: &'a Found,
    pub library: &'a Library,
    pub wiring: &'a Wiring,
    /// Name of the device, as a type.
    pub title: String,
    pub names: Vec<String>,
    pub holes: Vec<ScrewHole>,
    pub texts: Vec<Text>,
    pub look: Look,
    /// Files name an image for the microcontroller.
    pub firmware: bool,
    /// Parts for which the compiler took another product than the list names.
    pub insist: BTreeSet<usize>,
}

/// Properties of the bare board, where the files tell them.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub thickness: Option<f64>,
    pub color: Option<&'static str>,
    pub finish: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScrewHole {
    pub size: &'static str,
    pub at: Point,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub text: String,
    pub at: Point,
    pub rot: f64,
    /// Read without a doubt.
    pub sure: bool,
}

/// Millimetres with at most three decimals.
pub fn mm(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    format!("{}mm", v + 0.0)
}

fn deg(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    format!("{}deg", v.rem_euclid(360.0) + 0.0)
}

/// A name for every part: what it does where there is only one of its kind, else
/// its designator.
pub fn names(found: &Found, library: &Library) -> Vec<String> {
    let role = |p: &Part| {
        let t = &library.types[p.ty];
        if t.own.is_some() {
            return None;
        }
        let word = t.def.package.rsplit('/').next().and_then(|s| s.split('-').next()).filter(|w| w.chars().all(|c| c.is_ascii_lowercase()));
        match t.def.class {
            PartClass::Mcu => Some("mcu".to_string()),
            PartClass::Display => Some(word.unwrap_or("display").to_string()),
            PartClass::Sensor => Some("sensor".into()),
            PartClass::Regulator => Some("ldo".into()),
            PartClass::Sounder => Some("buzzer".into()),
            PartClass::Connector if t.def.ports.iter().any(|p| p.interface == Interface::Usb) => Some("usb".into()),
            _ => None,
        }
    };
    let roles: Vec<Option<String>> = found.parts.iter().map(role).collect();
    let only = |r: &String| roles.iter().flatten().filter(|o| *o == r).count() == 1;
    let mut taken: BTreeSet<String> = found.parts.iter().map(|p| pin_name(&p.designator).to_ascii_lowercase()).collect();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for (p, role) in found.parts.iter().zip(&roles) {
        let own = pin_name(&p.designator).to_ascii_lowercase();
        let mut name = match role {
            Some(r) if only(r) && !taken.contains(r) => r.clone(),
            _ if !own.is_empty() && own.starts_with(|c: char| c.is_ascii_alphabetic()) => own,
            _ => {
                let letter = library.types[p.ty].def.class.prefix().to_ascii_lowercase();
                (1..).map(|k| format!("{letter}{k}")).find(|n| !taken.contains(n)).unwrap_or(letter)
            }
        };
        let base = name.clone();
        for k in 2.. {
            if used.insert(name.clone()) {
                break;
            }
            name = format!("{base}_{k}");
        }
        taken.insert(name.clone());
        out.push(name);
    }
    out
}

impl Sheet<'_> {
    fn def(&self, p: usize) -> &nihilo_ir::PartDef {
        &self.library.types[self.found.parts[p].ty].def
    }

    fn pin(&self, p: usize, pin: usize) -> String {
        format!("{}.{}", self.names[p], self.def(p).pins[pin].name)
    }

    /// `r1: Res(10k)`
    fn instance(&self, p: usize) -> String {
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
        let main = t.params.first().map(|p| p.name.as_str());
        let args: Vec<String> = args.iter().map(|(n, v)| if Some(n.as_str()) == main { v.clone() } else { format!("{n}: {v}") }).collect();
        let args = if args.is_empty() { String::new() } else { format!("({})", args.join(", ")) };
        let near: Vec<String> =
            self.served(p).into_iter().map(|(q, pin, within)| format!("near {} within {}", self.pin(q, pin), mm(within))).collect();
        let near = if near.is_empty() { String::new() } else { format!(" {{ {} }}", near.join("; ")) };
        format!("{}: {}{args}{near}", self.names[p], t.def.name)
    }

    /// Supply pins that a capacitor is there for.
    fn served(&self, cap: usize) -> Vec<(usize, usize, f64)> {
        self.decoupling().into_iter().filter(|(c, ..)| *c == cap).map(|(_, q, pin, within)| (q, pin, within)).collect()
    }

    /// The capacitor next to every pin that needs one: capacitor, part, pin and the
    /// distance that is wanted.
    pub fn decoupling(&self) -> Vec<(usize, usize, usize, f64)> {
        let mut out = Vec::new();
        for (q, part) in self.found.parts.iter().enumerate() {
            for need in &self.library.types[part.ty].def.needs {
                let Need::Decoupling { pin, farads, within_mm } = *need else { continue };
                let Some(net) = self.wiring.of[q][pin] else { continue };
                let serves = |c: &usize| {
                    let p = &self.found.parts[*c];
                    let def = self.def(*c);
                    let ends = &self.wiring.of[*c];
                    let value = p.rows.first().and_then(|r| crate::values::loose(self.library.types[p.ty].rows[*r].get("value")));
                    def.class == PartClass::Capacitor
                        && ends.len() == 2
                        && ends.contains(&Some(net))
                        && ends.contains(&self.wiring.ground)
                        && value.is_some_and(|v| v >= 0.5 * farads)
                };
                let at = self.pin_at(q, pin);
                let caps = (0..self.found.parts.len()).filter(serves);
                if let Some(c) =
                    caps.min_by(|a, b| distance(self.found.parts[*a].fit.at, at).total_cmp(&distance(self.found.parts[*b].fit.at, at)))
                {
                    out.push((c, q, pin, within_mm));
                }
            }
        }
        out
    }

    /// Middle of the first pad of a pin.
    fn pin_at(&self, p: usize, pin: usize) -> Point {
        let part = &self.found.parts[p];
        let f = self.library.types[part.ty].footprint(part.footprint);
        let pads = &self.def(p).pins[pin].pads;
        let pad = f.pads.iter().find(|x| x.kind != PadKind::Npth && pads.contains(&x.num));
        pad.map_or(part.fit.at, |x| crate::search::placed(part.fit.at, part.fit.rot, part.fit.layer, (x.x, x.y)))
    }

    /// Two pins, one way through.
    fn passes(&self, p: usize) -> Option<(usize, usize)> {
        let def = self.def(p);
        def.through.filter(|_| def.pins.len() == 2)
    }

    /// The chip that each part belongs to: the nearest along wires that are no
    /// supply, then the nearest on the board. None for parts that only have each
    /// other.
    fn owners(&self) -> Vec<Option<usize>> {
        let n = self.found.parts.len();
        let chip = |p: &usize| self.passes(*p).is_none();
        let mut owner: Vec<Option<usize>> = vec![None; n];
        let mut queue: VecDeque<usize> = VecDeque::new();
        let mut chips: Vec<usize> = (0..n).filter(chip).collect();
        // Connectors only take what no chip wants.
        let small = |p: &usize| {
            matches!(self.def(*p).class, PartClass::Connector | PartClass::Switch | PartClass::TestPoint | PartClass::Transistor)
        };
        chips.sort_by_key(|p| (small(p), *p));
        for p in chips {
            owner[p] = Some(p);
            queue.push_back(p);
        }
        while let Some(p) = queue.pop_front() {
            for q in self.neighbours(p) {
                if owner[q].is_none() {
                    owner[q] = owner[p];
                    queue.push_back(q);
                }
            }
        }
        // Capacitors at a supply belong to the pin they serve, the rest to what is
        // next to them.
        for (c, q, ..) in self.decoupling().into_iter().rev() {
            owner[c] = Some(q);
        }
        for p in 0..n {
            if owner[p].is_some() || !self.neighbours(p).is_empty() {
                continue;
            }
            let nets: Vec<usize> = self.wiring.of[p].iter().flatten().copied().filter(|n| Some(*n) != self.wiring.ground).collect();
            let shares = |q: &usize| self.wiring.of[*q].iter().flatten().any(|n| nets.contains(n));
            let far = |q: &usize| distance(self.found.parts[*q].fit.at, self.found.parts[p].fit.at);
            owner[p] = (0..n).filter(chip).filter(shares).min_by(|a, b| far(a).total_cmp(&far(b)));
        }
        owner
    }

    /// Parts on the same wires, supplies aside.
    fn neighbours(&self, p: usize) -> Vec<usize> {
        let signals = self.wiring.of[p].iter().flatten().filter(|n| self.wiring.nets[**n].kind == Kind::Signal);
        let mut out: Vec<usize> = signals.flat_map(|n| self.wiring.nets[*n].pins.iter().map(|(q, _)| *q)).filter(|q| *q != p).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Chips in the order of the text: where the power comes from, what turns it
    /// into other voltages, the microcontroller, the rest by designator.
    fn order(&self) -> Vec<usize> {
        let rank = |p: usize| {
            let def = self.def(p);
            let usb = def.ports.iter().any(|x| x.interface == Interface::Usb);
            match def.class {
                PartClass::Connector if usb => 0,
                PartClass::Regulator => 1,
                PartClass::Mcu => 2,
                PartClass::TestPoint => 5,
                PartClass::Connector => 4,
                _ => 3,
            }
        };
        let mut chips: Vec<usize> = (0..self.found.parts.len()).filter(|p| self.passes(*p).is_none()).collect();
        chips.sort_by_key(|p| (rank(*p), nihilo_ir::natural(&self.found.parts[*p].designator), *p));
        chips
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        self.header(&mut out);
        self.uses(&mut out);
        let _ = writeln!(out, "device {} {{\n    brief \"Read back from factory files\"\n", self.title);
        self.nets(&mut out);
        let written = self.blocks(&mut out);
        self.harness(&mut out);
        self.layout(&mut out, &written);
        out.push_str("}\n");
        self.scenario(&mut out);
        out
    }

    fn header(&self, out: &mut String) {
        let _ = writeln!(
            out,
            "// {} as its factory files describe it, read back by `nihilo decompile`.\n//\n\
             // Parts, wires and places are those of the board. What the files do not say is\n\
             // marked ASSUMED or QUESTION: look at these lines before you rely on them.",
            self.title
        );
        let renamed =
            self.found.parts.iter().zip(&self.names).any(|(p, n)| !p.designator.eq_ignore_ascii_case(n) && !p.designator.is_empty());
        if renamed {
            out.push_str(
                "// Parts are named after what they do or after their old designator; a new board\n// counts its designators afresh.\n",
            );
        }
        out.push('\n');
    }

    fn uses(&self, out: &mut String) {
        let mut packages: BTreeSet<&str> = self.found.parts.iter().map(|p| self.library.types[p.ty].def.package.as_str()).collect();
        if self.usb().is_some() {
            packages.insert("world/usb-host");
        }
        let own = |p: &&&str| self.library.types.iter().any(|t| t.own.is_some() && t.def.package == **p);
        for p in packages.iter().filter(|p| !own(p)) {
            let _ = writeln!(out, "use {p}");
        }
        let mine: Vec<&&str> = packages.iter().filter(own).collect();
        if !mine.is_empty() {
            out.push_str("// Parts that the registry does not know: see packages/\n");
            for p in mine {
                let _ = writeln!(out, "use {p}");
            }
        }
        out.push('\n');
    }

    fn nets(&self, out: &mut String) {
        let mut lines: Vec<(u8, String, String)> = Vec::new();
        for n in &self.wiring.nets {
            let Some(name) = &n.name else { continue };
            let (rank, line) = match n.kind {
                Kind::Ground => (1, format!("net {name} ground")),
                Kind::Supply(Some(v)) => (0, format!("net {name} {v}V")),
                Kind::Supply(None) => (0, format!("net {name}")),
                Kind::Signal => (2, format!("net {name}")),
            };
            lines.push((rank, line, n.assumed.clone().unwrap_or_default()));
        }
        lines.sort_by(|a, b| (a.0, nihilo_ir::natural(&a.1)).cmp(&(b.0, nihilo_ir::natural(&b.1))));
        let mut before = 0;
        for (rank, line, assumed) in lines {
            if rank == 2 && before < 2 {
                out.push('\n');
            }
            before = rank;
            let mark = if assumed.ends_with('?') { "QUESTION" } else { "ASSUMED" };
            let note = if assumed.is_empty() { String::new() } else { format!("    // {mark}: {assumed}") };
            let _ = writeln!(out, "    {line}{note}");
        }
        out.push('\n');
    }

    /// The parts and their wires, a block for every chip. Returns the order in which
    /// parts were written.
    fn blocks(&self, out: &mut String) -> Vec<usize> {
        let owners = self.owners();
        let mut state = Written { parts: BTreeSet::new(), nets: BTreeSet::new(), order: Vec::new() };
        for chip in self.order() {
            let mut lines: Vec<String> = Vec::new();
            state.parts.insert(chip);
            state.order.push(chip);
            let own: Vec<usize> = (0..self.found.parts.len()).filter(|p| owners[*p] == Some(chip) && *p != chip).collect();
            for (pin, net) in self.wiring.of[chip].iter().enumerate() {
                if let Some(net) = net {
                    self.wire((chip, pin), *net, &own, &mut state, &mut lines);
                }
            }
            for p in own {
                if !state.parts.contains(&p) && self.passes(p).is_some() {
                    lines.push(self.chain(p, &mut state).text());
                }
            }
            let _ = writeln!(out, "    // {}", self.describe(chip));
            for doubt in self.doubts(chip) {
                let _ = writeln!(out, "    // {doubt}");
            }
            let _ = writeln!(out, "    {}", self.instance(chip));
            for l in lines {
                let _ = writeln!(out, "    {l}");
            }
            out.push('\n');
        }
        if state.parts.len() < self.found.parts.len() {
            out.push_str("    // Between supplies, without a chip.\n");
            for p in 0..self.found.parts.len() {
                let mut queue = VecDeque::from([p]);
                while let Some(p) = queue.pop_front() {
                    if !state.parts.contains(&p) {
                        let _ = writeln!(out, "    {}", self.chain(p, &mut state).text());
                        queue.extend(self.neighbours(p));
                    }
                }
            }
            out.push('\n');
        }
        state.order
    }

    /// `U2, CH32V003F4P6: 32-bit microcontroller`
    fn describe(&self, p: usize) -> String {
        let part = &self.found.parts[p];
        let t = &self.library.types[part.ty];
        let old = if part.designator.is_empty() { "Not on the lists".to_string() } else { part.designator.clone() };
        let listed = part.listed.map(|i| &self.found.list[i]);
        let what = match &t.own {
            Some(own) if !own.fitted => {
                format!("not fitted on the old board: {}", first_of(&[&own.listed.value, &own.listed.mpn, "no value given"]))
            }
            Some(_) => listed.map_or(String::new(), |l| first_of(&[&l.value, &l.mpn, &l.lcsc, &l.footprint])),
            None => t.def.brief.clone(),
        };
        if what.is_empty() { old } else { format!("{old}: {what}") }
    }

    fn doubts(&self, p: usize) -> Vec<String> {
        let part = &self.found.parts[p];
        let mut out = Vec::new();
        if part.turnable {
            out.push("QUESTION: does it stand this way round? Its pads look the same after a turn.".to_string());
        }
        if part.side_assumed {
            out.push("QUESTION: does it stand on the component side? Its holes look the same from both.".to_string());
        }
        if part.by_pads && self.def(p).class != PartClass::TestPoint {
            out.push("ASSUMED from its pads alone: it is on no list.".to_string());
        }
        out
    }

    /// Everything that hangs on one pin of a chip. `own` are the parts that belong
    /// to the chip.
    fn wire(&self, at: (usize, usize), net: usize, own: &[usize], state: &mut Written, lines: &mut Vec<String>) {
        let n = &self.wiring.nets[net];
        let pin = self.pin(at.0, at.1);
        let next = |q: &usize| self.passes(*q).is_some() && !state.parts.contains(q);
        if let Some(name) = &n.name {
            let hanging = own.iter().copied().filter(next).find(|q| n.kind == Kind::Signal && self.wiring.of[*q].contains(&Some(net)));
            let Some(q) = hanging else { return lines.push(format!("{pin} -- {name}")) };
            let mut chain = self.chain(q, state);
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
            lines.push(self.chain(q, state).text());
        } else {
            lines.push(format!("{pin} -- {}", self.pin(q, other)));
        }
    }

    /// A row of parts from one named net or pin to the next.
    fn chain(&self, p: usize, state: &mut Written) -> Chain {
        let mut items: VecDeque<String> = VecDeque::from([self.instance(p)]);
        state.parts.insert(p);
        let mut own = VecDeque::from([p]);
        for forward in [false, true] {
            let mut at = p;
            loop {
                let (first, last) = self.passes(at).expect("a chain holds parts with two pins");
                let pin = if forward { last } else { first };
                let Some(net) = self.wiring.of[at][pin] else { break };
                let mut put = |s: String| if forward { items.push_back(s) } else { items.push_front(s) };
                if let Some(name) = &self.wiring.nets[net].name {
                    put(name.clone());
                    break;
                }
                if !state.nets.insert(net) {
                    break;
                }
                let Some((q, other)) = self.wiring.nets[net].pins.iter().copied().find(|x| *x != (at, pin)) else { break };
                let entered = self.passes(q).map(|(a, b)| if forward { a } else { b });
                if entered == Some(other) && !state.parts.contains(&q) {
                    put(self.instance(q));
                    state.parts.insert(q);
                    if forward {
                        own.push_back(q)
                    } else {
                        own.push_front(q)
                    }
                    at = q;
                } else {
                    put(self.pin(q, other));
                    break;
                }
            }
        }
        state.order.extend(own.iter().copied());
        Chain { items, notes: own.iter().filter_map(|p| self.remark(*p)).collect() }
    }

    /// What has to be said about a part in a chain.
    fn remark(&self, p: usize) -> Option<String> {
        let part = &self.found.parts[p];
        let t = &self.library.types[part.ty];
        let name = if part.designator.is_empty() { &self.names[p] } else { &part.designator };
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
            return Some(format!("ASSUMED: {name} is on no list"));
        }
        None
    }

    fn usb(&self) -> Option<(usize, String)> {
        let port = |p: &usize| self.def(*p).ports.iter().find(|x| x.interface == Interface::Usb).map(|x| x.name.clone());
        (0..self.found.parts.len()).find_map(|p| Some((p, port(&p)?)))
    }

    fn harness(&self, out: &mut String) {
        let Some((p, port)) = self.usb() else { return };
        let _ = writeln!(
            out,
            "    // ASSUMED: a USB host feeds the device.\n    harness {{\n        host: UsbHost\n        host.cable -- {}.{port}\n    }}\n",
            self.names[p]
        );
    }

    fn scenario(&self, out: &mut String) {
        let Some(supply) = self.expected() else { return };
        let what = if self.firmware {
            "Runs the image that came with the files."
        } else {
            "Only the supplies: there was no firmware with the files."
        };
        let _ = write!(out, "\n// ASSUMED: {what} What the device should do is for you to add.\nscenario runs for 2s {{\n{supply}}}\n");
    }

    /// What must hold when the device runs: a regulator holds its voltage.
    fn expected(&self) -> Option<String> {
        self.usb()?;
        let mut out = String::new();
        for (n, net) in self.wiring.nets.iter().enumerate() {
            let regulated =
                net.pins.iter().find(|(p, pin)| self.def(*p).pins[*pin].kind == PinKind::PowerOut && self.wiring.of[*p][*pin] == Some(n));
            let Some((p, pin)) = regulated else { continue };
            let (Some(name), Some(r)) = (&net.name, self.def(*p).pins[*pin].operating) else { continue };
            // Loads pull a little.
            let _ = writeln!(out, "    expect volts {name} {:.2}V..{:.2}V from 1s", r.min * 0.97, r.max * 1.03);
        }
        Some(out)
    }

    fn layout(&self, out: &mut String, order: &[usize]) {
        let b = &self.board.outline;
        let _ = writeln!(out, "    board {{\n        size {} x {}", mm(b.width), mm(b.height));
        let _ = writeln!(out, "        corner {}", mm(b.corner));
        self.look(out);
        self.screws(out);
        out.push_str("        // The board has the test points it had.\n        test-points none\n\n");
        let width = self.names.iter().map(String::len).max().unwrap_or(0);
        for p in order {
            let part = &self.found.parts[*p];
            let (x, y) = (part.fit.at.0 - b.min.0, part.fit.at.1 - b.min.1);
            let rot = if (part.fit.rot).rem_euclid(360.0) == 0.0 { String::new() } else { format!(" rot {}", deg(part.fit.rot)) };
            let _ = writeln!(out, "        place {:width$} at {} {}{rot}", self.names[*p], mm(x), mm(y));
        }
        let below: Vec<&usize> = order.iter().filter(|p| self.found.parts[**p].fit.layer == Layer::Bottom).collect();
        if !below.is_empty() {
            out.push_str("\n        // On the solder side.\n");
            for p in below {
                let _ = writeln!(out, "        place {} bottom", self.names[*p]);
            }
        }
        if !self.texts.is_empty() {
            out.push('\n');
        }
        for t in &self.texts {
            let rot = if t.rot == 0.0 { String::new() } else { format!(" rot {}", deg(t.rot)) };
            let text = t.text.replace('\\', "\\\\").replace('"', "\\\"");
            let doubt = if t.sure { "" } else { "    // ASSUMED: read from the drawing of its letters" };
            let _ = writeln!(out, "        text \"{text}\" at {} {}{rot}{doubt}", mm(t.at.0 - b.min.0), mm(t.at.1 - b.min.1));
        }
        out.push_str("    }\n");
    }

    fn look(&self, out: &mut String) {
        if let Some(t) = self.look.thickness {
            let _ = writeln!(out, "        thickness {}", mm(t));
        }
        if let Some(c) = self.look.color {
            let _ = writeln!(out, "        color {c}");
        }
        if let Some(f) = self.look.finish {
            let _ = writeln!(out, "        finish {f}");
        }
    }

    /// One statement for a hole in every corner, else each by itself.
    fn screws(&self, out: &mut String) {
        let b = &self.board.outline;
        let mut left: Vec<&ScrewHole> = self.holes.iter().collect();
        let corner = |h: &ScrewHole| {
            let (x, y) = (h.at.0 - b.min.0, h.at.1 - b.min.1);
            (x.min(b.width - x), y.min(b.height - y), x < b.width / 2.0, y < b.height / 2.0)
        };
        let mut groups: BTreeMap<(&str, i64), Vec<usize>> = BTreeMap::new();
        for (i, h) in left.iter().enumerate() {
            let (dx, dy, ..) = corner(h);
            if (dx - dy).abs() < 0.01 {
                groups.entry((h.size, (dx * 100.0).round() as i64)).or_default().push(i);
            }
        }
        for ((size, _), four) in groups {
            let sides: BTreeSet<(bool, bool)> = four.iter().map(|i| (corner(left[*i]).2, corner(left[*i]).3)).collect();
            if four.len() == 4 && sides.len() == 4 {
                let inset = corner(left[four[0]]).0;
                let _ = writeln!(out, "        screws \"{size}\" inset {}", mm(inset));
                left = left.iter().enumerate().filter(|(i, _)| !four.contains(i)).map(|(_, h)| *h).collect();
                break;
            }
        }
        for h in left {
            let _ = writeln!(out, "        hole \"{}\" at {} {}", h.size, mm(h.at.0 - b.min.0), mm(h.at.1 - b.min.1));
        }
    }
}

/// Parts, pins and nets in a row, and what has to be said about them.
struct Chain {
    items: VecDeque<String>,
    notes: Vec<String>,
}

impl Chain {
    fn text(self) -> String {
        let text = Vec::from(self.items).join(" -- ");
        if self.notes.is_empty() { text } else { format!("{text}    // {}", self.notes.join("; ")) }
    }
}

/// What the text has said already.
struct Written {
    parts: BTreeSet<usize>,
    /// Wires without a name.
    nets: BTreeSet<usize>,
    order: Vec<usize>,
}

fn first_of(texts: &[&str]) -> String {
    texts.iter().find(|t| !t.is_empty()).map_or(String::new(), |t| t.to_string())
}
