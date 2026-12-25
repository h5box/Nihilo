//! Writes the source a person would have written.

mod analog;
mod chains;
mod names;
mod plane;
mod runs;

pub use names::{Names, names};
pub use plane::{Look, ScrewHole, Text, mm};

use crate::board::Board;
use crate::geometry::distance;
use crate::library::Library;
use crate::modules::Placed;
use crate::packages::plain;
use crate::parts::Found;
use crate::wiring::{Kind, Wiring};
use chains::Written;
use nihilo_ir::{Cutout, Interface, PartClass};
use std::collections::{BTreeSet, VecDeque};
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
    /// Holes and slots of the drill files that are none for screws.
    pub cutouts: Vec<Cutout>,
    pub texts: Vec<Text>,
    pub look: Look,
    /// Files name an image for the microcontroller.
    pub firmware: bool,
    /// Parts for which the compiler took another product than the list names.
    pub insist: BTreeSet<usize>,
}

impl Sheet<'_> {
    fn def(&self, p: usize) -> &nihilo_ir::PartDef {
        &self.library.types[self.found.parts[p].ty].def
    }

    /// The module that a part belongs to.
    fn module_of(&self, p: usize) -> Option<usize> {
        self.modules.iter().position(|m| m.parts.iter().any(|(q, _)| *q == p))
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
                let known = group.iter().all(|p| self.library.types[self.found.parts[*p].ty].own.is_none());
                let what = if known { "Bare pads for test needles." } else { "Pads that no list explains: for needles, wires or screws." };
                let _ = writeln!(out, "    // {what}");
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
            if let Some(volts) = self.measured(pin.0, pin.1) {
                let volts = (volts * 100.0).round() / 100.0;
                lines.push(format!("// ASSUMED: this pin measures a voltage; {volts}V may be too little for a digital high."));
            }
            self.wire(pin, net, &own, state, &mut lines);
        }
        for p in &own {
            if !state.parts.contains(p) && self.passes(*p).is_some() {
                lines.push(self.chain(*p, &own, state).text());
            }
        }
        lines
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
            let told = part.listed.map(|i| self.found.list[i].told()).filter(|t| !t.is_empty());
            out.push(match told {
                Some(what) => format!("ASSUMED from its pads alone: the list says {}.", plain(&what)),
                None => "ASSUMED from its pads alone: it is on no list.".to_string(),
            });
        }
        out
    }
}

fn first_of(texts: &[&str]) -> String {
    texts.iter().find(|t| !t.is_empty()).map_or(String::new(), |t| t.to_string())
}

/// A pin name behind `.` in a path: bare when the lexer reads it as one word, else in quotes.
pub(super) fn path_pin(name: &str) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut chars = name.chars().peekable();
    let first = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_' || c.is_ascii_digit());
    let mut ok = first;
    while ok && let Some(c) = chars.next() {
        ok = is_word(c) || (c == '-' && chars.peek().copied().is_some_and(is_word));
    }
    if ok { name.to_string() } else { crate::packages::quoted(name) }
}

#[cfg(test)]
mod tests {
    use super::path_pin;

    #[test]
    fn path_pin_quotes_punctuation() {
        for (raw, want) in [
            ("Vdd_IO", "Vdd_IO"),
            ("PD7", "PD7"),
            ("3V3", "3V3"),
            ("1B", "1B"),
            ("RESV-NC", "RESV-NC"),
            ("SDO/SA0", "\"SDO/SA0\""),
            ("SDx/AH1/Qvar1", "\"SDx/AH1/Qvar1\""),
            ("C1+", "\"C1+\""),
            ("C1-", "\"C1-\""),
            ("Q7#", "\"Q7#\""),
            ("A/U", "\"A/U\""),
            ("VREF/ILIM", "\"VREF/ILIM\""),
            ("D--", "\"D--\""),
            ("", "\"\""),
        ] {
            assert_eq!(path_pin(raw), want, "{raw}");
        }
    }
}
