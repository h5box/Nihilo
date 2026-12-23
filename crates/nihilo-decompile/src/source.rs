//! Writes the source a person would have written.

use crate::board::Board;
use crate::geometry::distance;
use crate::library::Library;
use crate::modules::Placed;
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
    pub modules: Vec<Placed>,
    /// Name of the device, as a type.
    pub title: String,
    pub names: Names,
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
    /// Height of the letters on the silkscreen, unless it is the usual one.
    pub letters: Option<f64>,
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
    pub height: f64,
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

/// What the source calls parts and modules.
pub struct Names {
    /// `r1`, or `usb.ldo` for a part of a module.
    pub parts: Vec<String>,
    pub modules: Vec<String>,
}

/// A name for every part: what it does where there is only one of its kind, else
/// its designator.
pub fn names(found: &Found, library: &Library, modules: &[Placed]) -> Names {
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
    let mut names = Names { parts: vec![String::new(); found.parts.len()], modules: Vec::new() };
    let designators = found.parts.iter().map(|p| pin_name(&p.designator).to_ascii_lowercase());
    let mut taken: BTreeSet<String> = designators.filter(|d| !d.is_empty()).collect();
    // The first word of `UsbPower`.
    for m in modules {
        let name = &library.modules[m.module].info.name;
        let word: String = name.chars().enumerate().take_while(|(i, c)| *i == 0 || !c.is_ascii_uppercase()).map(|(_, c)| c).collect();
        let name = unused(&word.to_ascii_lowercase(), &taken);
        for (p, inner) in &m.parts {
            names.parts[*p] = format!("{name}.{inner}");
        }
        taken.insert(name.clone());
        names.modules.push(name);
    }
    let alone = |p: &usize| names.parts[*p].is_empty();
    let own: Vec<usize> = (0..found.parts.len()).filter(alone).collect();
    let roles: Vec<Option<String>> = own.iter().map(|p| role(&found.parts[*p])).collect();
    let only = |r: &String| roles.iter().flatten().filter(|o| *o == r).count() == 1;
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (p, role) in own.iter().zip(&roles) {
        let part = &found.parts[*p];
        let own = pin_name(&part.designator).to_ascii_lowercase();
        let name = match role {
            Some(r) if only(r) && !taken.contains(r) => r.clone(),
            _ if own.starts_with(|c: char| c.is_ascii_alphabetic()) => own,
            _ => {
                let letter = library.types[part.ty].def.class.prefix().to_ascii_lowercase();
                (1..).map(|k| format!("{letter}{k}")).find(|n| !taken.contains(n)).unwrap_or(letter)
            }
        };
        // Two parts may have the same designator.
        let name = unused(&name, &used);
        used.insert(name.clone());
        taken.insert(name.clone());
        names.parts[*p] = name;
    }
    names
}

/// The name itself, or with a number that makes it new.
fn unused(name: &str, taken: &BTreeSet<String>) -> String {
    let numbered = (2..).map(|k| format!("{name}_{k}"));
    std::iter::once(name.to_string()).chain(numbered).find(|n| !taken.contains(n)).unwrap_or_default()
}

impl Sheet<'_> {
    fn def(&self, p: usize) -> &nihilo_ir::PartDef {
        &self.library.types[self.found.parts[p].ty].def
    }

    /// The module that a part belongs to.
    fn module_of(&self, p: usize) -> Option<usize> {
        self.modules.iter().position(|m| m.parts.iter().any(|(q, _)| *q == p))
    }

    /// `mcu.PD7`, or the port of a module that the pin hangs on.
    fn pin(&self, p: usize, pin: usize) -> String {
        if let Some(m) = self.module_of(p)
            && let Some((port, _)) = self.modules[m].ports.iter().find(|(_, net)| self.wiring.of[p][pin] == Some(*net))
        {
            return format!("{}.{port}", self.names.modules[m]);
        }
        format!("{}.{}", self.names.parts[p], self.def(p).pins[pin].name)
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
        format!("{}: {}{args}{near}", self.names.parts[p], t.def.name)
    }

    /// Supply pins that a capacitor is there for.
    fn served(&self, cap: usize) -> Vec<(usize, usize, f64)> {
        self.decoupling().into_iter().filter(|(c, ..)| *c == cap).map(|(_, q, pin, within)| (q, pin, within)).collect()
    }

    /// The capacitor for every pin that needs one: capacitor, part, pin and the
    /// distance that is wanted. Each serves one pin if there are enough of them.
    pub fn decoupling(&self) -> Vec<(usize, usize, usize, f64)> {
        let mut out: Vec<(usize, usize, usize, f64)> = Vec::new();
        // Modules bring their own.
        let alone = |p: &usize| self.module_of(*p).is_none();
        for (q, part) in self.found.parts.iter().enumerate().filter(|(q, _)| alone(q)) {
            for need in &self.library.types[part.ty].def.needs {
                let Need::Decoupling { pin, farads, within_mm } = *need else { continue };
                let Some(net) = self.wiring.of[q][pin] else { continue };
                let value = |c: usize| {
                    let p = &self.found.parts[c];
                    p.rows.first().and_then(|r| crate::values::loose(self.library.types[p.ty].rows[*r].get("value"))).unwrap_or(0.0)
                };
                let serves = |c: &usize| {
                    let ends = &self.wiring.of[*c];
                    self.def(*c).class == PartClass::Capacitor
                        && ends.len() == 2
                        && ends.contains(&Some(net))
                        && ends.contains(&self.wiring.ground)
                        && value(*c) >= 0.5 * farads
                };
                let at = self.pin_at(q, pin);
                // Another value than the data sheet names is there for something else.
                let cost = |c: &usize| {
                    let other = if value(*c) > 3.0 * farads { within_mm } else { 0.0 };
                    let taken = out.iter().any(|(o, ..)| o == c);
                    (taken, distance(self.found.parts[*c].fit.at, at) + other)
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
        def.through.filter(|_| def.pins.len() == 2 && self.module_of(p).is_none())
    }

    /// Parts that a block is written around; of a module the one that stands for it.
    fn is_chip(&self, p: usize) -> bool {
        match self.module_of(p) {
            Some(m) => self.modules[m].key == p,
            None => self.passes(p).is_none(),
        }
    }

    /// The chip that each part belongs to: the nearest along wires that are no
    /// supply, then the nearest on the board. None for parts that only have each
    /// other.
    fn owners(&self) -> Vec<Option<usize>> {
        let n = self.found.parts.len();
        let chip = |p: &usize| self.is_chip(*p);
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
        for m in &self.modules {
            for (p, _) in &m.parts {
                owner[*p] = Some(m.key);
                queue.push_back(*p);
            }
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
        let alone: Vec<usize> = (0..n).filter(|p| owner[*p].is_none() && self.neighbours(*p).is_empty()).collect();
        for p in alone {
            let nets: Vec<usize> = self.wiring.of[p].iter().flatten().copied().filter(|n| Some(*n) != self.wiring.ground).collect();
            let shares = |q: &usize| self.ends(*q).iter().any(|(_, n)| nets.contains(n));
            let far = |q: &usize| {
                let each = self.members(*q).into_iter().map(|m| distance(self.found.parts[m].fit.at, self.found.parts[p].fit.at));
                each.fold(f64::INFINITY, f64::min)
            };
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
        let mut chips: Vec<usize> = (0..self.found.parts.len()).filter(|p| self.is_chip(*p)).collect();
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
            self.found.parts.iter().zip(&self.names.parts).any(|(p, n)| !p.designator.eq_ignore_ascii_case(n) && !p.designator.is_empty());
        if renamed {
            out.push_str(
                "// Parts are named after what they do or after their old designator; a new board\n// counts its designators afresh.\n",
            );
        }
        out.push('\n');
    }

    fn uses(&self, out: &mut String) {
        let alone = (0..self.found.parts.len()).filter(|p| self.module_of(*p).is_none());
        let mut packages: BTreeSet<&str> = alone.map(|p| self.def(p).package.as_str()).collect();
        packages.extend(self.modules.iter().map(|m| self.library.modules[m.module].package.as_str()));
        if self.usb().is_some() {
            packages.insert("world/usb-host");
        } else if !self.fed_from_outside().is_empty() {
            packages.insert("world/bench-supply");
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

    /// Whether a net is a matter of one module alone.
    fn is_hidden(&self, net: usize) -> bool {
        let owners: BTreeSet<Option<usize>> = self.wiring.nets[net].pins.iter().map(|(p, _)| self.module_of(*p)).collect();
        match owners.first() {
            Some(Some(m)) if owners.len() == 1 => !self.modules[*m].ports.iter().any(|(_, n)| *n == net),
            _ => false,
        }
    }

    fn nets(&self, out: &mut String) {
        let mut lines: Vec<(u8, String, String)> = Vec::new();
        for (i, n) in self.wiring.nets.iter().enumerate().filter(|(i, _)| !self.is_hidden(*i)) {
            let Some(name) = &n.name else { continue };
            let (rank, line) = match n.kind {
                Kind::Ground => (1, format!("net {name} ground")),
                Kind::Supply(Some(v)) => (0, format!("net {name} {v}V")),
                Kind::Supply(None) => (0, format!("net {name}")),
                Kind::Signal => (2, format!("net {name}")),
            };
            lines.push((rank, line, self.wiring.nets[i].assumed.clone().unwrap_or_default()));
        }
        lines.sort_by_key(|l| (l.0, nihilo_ir::natural(&l.1)));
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
        let needle = |p: &usize| self.def(*p).class == PartClass::TestPoint;
        for group in self.order().chunk_by(|a, b| needle(a) && needle(b)) {
            if group.len() > 1 {
                out.push_str("    // Bare pads for test needles.\n");
            }
            for chip in group {
                let lines = self.block(*chip, &owners, &mut state);
                if group.len() == 1 {
                    let _ = writeln!(out, "    // {}", self.describe(*chip));
                }
                for doubt in self.doubts(*chip) {
                    let _ = writeln!(out, "    // {doubt}");
                }
                for l in lines {
                    let _ = writeln!(out, "    {l}");
                }
            }
            out.push('\n');
        }
        if state.parts.len() < self.found.parts.len() {
            out.push_str("    // Between supplies, without a chip.\n");
            let all: Vec<usize> = (0..self.found.parts.len()).collect();
            for p in 0..self.found.parts.len() {
                let mut queue = VecDeque::from([p]);
                while let Some(p) = queue.pop_front() {
                    if !state.parts.contains(&p) {
                        let _ = writeln!(out, "    {}", self.chain(p, &all, &mut state).text());
                        queue.extend(self.neighbours(p));
                    }
                }
            }
            out.push('\n');
        }
        state.order
    }

    /// A chip or a module, its wires and what hangs on them.
    fn block(&self, chip: usize, owners: &[Option<usize>], state: &mut Written) -> Vec<String> {
        let inside = self.members(chip);
        state.parts.extend(&inside);
        state.order.extend(&inside);
        let mut lines = vec![match self.module_of(chip) {
            Some(m) => format!("{}: {}", self.names.modules[m], self.library.modules[self.modules[m].module].info.name),
            None => self.instance(chip),
        }];
        let own: Vec<usize> = (0..self.found.parts.len()).filter(|p| owners[*p] == Some(chip) && !inside.contains(p)).collect();
        let mut ends = self.ends(chip);
        if self.def(chip).class != PartClass::Connector {
            // Supplies first, as in a schematic.
            ends.sort_by_key(|(_, net)| match self.wiring.nets[*net].kind {
                Kind::Supply(_) => 0,
                Kind::Ground => 1,
                Kind::Signal => 2,
            });
        }
        for (pin, net) in ends {
            self.wire(pin, net, &own, state, &mut lines);
        }
        for p in &own {
            if !state.parts.contains(p) && self.passes(*p).is_some() {
                lines.push(self.chain(*p, &own, state).text());
            }
        }
        lines
    }

    /// The chip itself, or all parts of the module that it stands for.
    fn members(&self, chip: usize) -> Vec<usize> {
        self.module_of(chip).map_or(vec![chip], |m| self.modules[m].parts.iter().map(|(p, _)| *p).collect())
    }

    /// The wires that leave a chip or a module, each with the pin that is on it.
    fn ends(&self, chip: usize) -> Vec<((usize, usize), usize)> {
        let Some(m) = self.module_of(chip) else {
            return self.wiring.of[chip].iter().enumerate().filter_map(|(pin, net)| Some(((chip, pin), (*net)?))).collect();
        };
        let m = &self.modules[m];
        let inside = |at: &&(usize, usize)| m.parts.iter().any(|(p, _)| *p == at.0);
        m.ports.iter().filter_map(|(_, net)| Some((*self.wiring.nets[*net].pins.iter().find(inside)?, *net))).collect()
    }

    /// `U2, CH32V003F4P6: 32-bit microcontroller`
    fn describe(&self, p: usize) -> String {
        if let Some(m) = self.module_of(p) {
            let m = &self.modules[m];
            let mut old: Vec<&str> =
                m.parts.iter().map(|(p, _)| self.found.parts[*p].designator.as_str()).filter(|d| !d.is_empty()).collect();
            old.sort_by_key(|d| nihilo_ir::natural(d));
            let brief = &self.library.modules[m.module].info.brief;
            return if old.is_empty() { brief.clone() } else { format!("{}: {brief}", old.join(", ")) };
        }
        let part = &self.found.parts[p];
        let t = &self.library.types[part.ty];
        let old = part.designator.clone();
        let listed = part.listed.map(|i| &self.found.list[i]);
        let what = match &t.own {
            Some(own) if !own.fitted => {
                format!("not fitted on the old board: {}", first_of(&[&own.listed.value, &own.listed.mpn, "no value given"]))
            }
            Some(_) => listed.map_or(String::new(), |l| first_of(&[&l.value, &l.mpn, &l.lcsc, &l.footprint])),
            None => t.def.brief.clone(),
        };
        let known: Vec<&str> = [old.as_str(), &what].into_iter().filter(|t| !t.is_empty()).collect();
        if known.is_empty() { "Not on the lists".into() } else { known.join(": ") }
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
            lines.push(format!("{pin} -- {}", self.pin(q, other)));
        }
    }

    /// A row of parts from one named net or pin to the next. Where one of `more`
    /// goes on from a signal, so does the row: a divider is one line.
    fn chain(&self, p: usize, more: &[usize], state: &mut Written) -> Chain {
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
                    let Some(q) = self.beyond(at, net, forward, more, state) else { break };
                    put(self.instance(q));
                    state.parts.insert(q);
                    if forward {
                        own.push_back(q)
                    } else {
                        own.push_front(q)
                    }
                    at = q;
                    continue;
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
            return Some(format!("ASSUMED: {name} is on no list"));
        }
        None
    }

    /// The first USB socket, as the harness names it.
    fn usb(&self) -> Option<String> {
        let in_module = self.modules.iter().zip(&self.names.modules).find_map(|(m, name)| {
            let ports = &self.library.modules[m.module].info.ports;
            Some(format!("{name}.{}", ports.iter().find(|p| p.interface.as_deref() == Some("usb"))?.name))
        });
        let port = |p: usize| self.def(p).ports.iter().find(|x| x.interface == Interface::Usb);
        let alone = (0..self.found.parts.len()).filter(|p| self.module_of(*p).is_none());
        in_module.or_else(|| alone.into_iter().find_map(|p| Some(format!("{}.{}", self.names.parts[p], port(p)?.name))))
    }

    /// Supplies that nothing on the board feeds, with their voltage: what a bench has
    /// to give them. Boards with a USB socket get theirs from there.
    fn fed_from_outside(&self) -> Vec<(&str, f64)> {
        if self.usb().is_some() {
            return Vec::new();
        }
        let fed = |n: &crate::wiring::Net| n.pins.iter().any(|(p, pin)| self.def(*p).pins[*pin].kind == PinKind::PowerOut);
        let one = |n: &'_ crate::wiring::Net| match n.kind {
            Kind::Supply(Some(v)) if (0.0..=30.0).contains(&v) && !fed(n) => Some(v),
            _ => None,
        };
        self.wiring.nets.iter().filter_map(|n| Some((n.name.as_deref()?, one(n)?))).take(4).collect()
    }

    fn harness(&self, out: &mut String) {
        if let Some(socket) = self.usb() {
            let _ = writeln!(
                out,
                "    // ASSUMED: a USB host feeds the device.\n    harness {{\n        host: UsbHost\n        host.cable -- {socket}\n    }}\n"
            );
        }
        let supplies = self.fed_from_outside();
        let ground = self.wiring.ground.and_then(|g| self.wiring.nets[g].name.as_deref());
        let Some(ground) = ground.filter(|_| !supplies.is_empty()) else { return };
        out.push_str("    // ASSUMED: the device is fed from outside, here from a laboratory supply.\n    harness {\n");
        for (k, (net, _)) in supplies.iter().enumerate() {
            let name = bench(k);
            let _ = writeln!(out, "        {name}: BenchSupply\n        {name}.P -- {net}\n        {name}.N -- {ground}");
        }
        out.push_str("    }\n\n");
    }

    fn scenario(&self, out: &mut String) {
        let supplies = self.fed_from_outside();
        if self.usb().is_none() && supplies.is_empty() {
            return;
        }
        let what = if self.firmware {
            "the image that came with the files runs"
        } else {
            "supplies only, as there was no firmware with the files"
        };
        let _ = write!(out, "\n// ASSUMED: {what}.\n// What the device should do is for you to add.\nscenario runs for 2s {{\n");
        for (k, (_, volts)) in supplies.iter().enumerate() {
            let _ = writeln!(out, "    at 0s set {}.volts {volts}V", bench(k));
        }
        out.push_str(&self.expected());
        out.push_str("}\n");
    }

    /// What must hold when the device runs: a regulator holds its voltage.
    fn expected(&self) -> String {
        let mut out = String::new();
        for (n, net) in self.wiring.nets.iter().enumerate() {
            let regulated =
                net.pins.iter().find(|(p, pin)| self.def(*p).pins[*pin].kind == PinKind::PowerOut && self.wiring.of[*p][*pin] == Some(n));
            let Some((p, pin)) = regulated else { continue };
            let (Some(name), Some(r)) = (&net.name, self.def(*p).pins[*pin].operating) else { continue };
            // Loads pull a little.
            let _ = writeln!(out, "    expect volts {name} {:.2}V..{:.2}V from 1s", r.min * 0.97, r.max * 1.03);
        }
        out
    }

    fn layout(&self, out: &mut String, order: &[usize]) {
        let b = &self.board.outline;
        let _ = writeln!(out, "    board {{\n        size {} x {}", mm(b.width), mm(b.height));
        let _ = writeln!(out, "        corner {}", mm(b.corner));
        self.look(out);
        self.screws(out);
        out.push_str("        // The board has the test points it had.\n        test-points none\n\n");
        let width = self.names.parts.iter().map(String::len).max().unwrap_or(0);
        for p in order {
            let part = &self.found.parts[*p];
            let (x, y) = (part.fit.at.0 - b.min.0, part.fit.at.1 - b.min.1);
            let rot = if (part.fit.rot).rem_euclid(360.0) == 0.0 { String::new() } else { format!(" rot {}", deg(part.fit.rot)) };
            let _ = writeln!(out, "        place {:width$} at {} {}{rot}", self.names.parts[*p], mm(x), mm(y));
        }
        let below: Vec<&usize> = order.iter().filter(|p| self.found.parts[**p].fit.layer == Layer::Bottom).collect();
        if !below.is_empty() {
            out.push_str("\n        // On the solder side.\n");
            for p in below {
                let _ = writeln!(out, "        place {} bottom", self.names.parts[*p]);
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
        if let Some(h) = self.look.letters {
            let _ = writeln!(out, "        rules {{ silk-text {} }}", mm(h));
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

fn bench(k: usize) -> String {
    if k == 0 { "bench".into() } else { format!("bench{}", k + 1) }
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
