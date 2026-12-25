//! From parts on pads to nets that have a name and a purpose.

use crate::board::Board;
use crate::library::Library;
use crate::parts::{Found, own::pin_name};
use nihilo_ir::{Diag, Diags, Interface, PartClass, PinKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Ground,
    /// With its voltage, if anything tells.
    Supply(Option<f64>),
    Signal,
}

#[derive(Clone, Debug)]
pub struct Net {
    /// None for a wire between two pins that needs no name.
    pub name: Option<String>,
    pub kind: Kind,
    /// Part and pin.
    pub pins: Vec<(usize, usize)>,
    /// What had to be assumed about it.
    pub assumed: Option<String>,
}

pub struct Wiring {
    pub nets: Vec<Net>,
    /// Net of every pin of every part; None if nothing else is on it.
    pub of: Vec<Vec<Option<usize>>>,
    pub ground: Option<usize>,
}

/// Copper nets that the pins of parts join.
struct Groups {
    parent: Vec<usize>,
}

impl Groups {
    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }
}

pub fn wire(board: &Board, found: &Found, library: &Library, notes: &mut Diags) -> Wiring {
    let mut groups = Groups { parent: (0..board.nets.count).collect() };
    let mut pins: Vec<Vec<Vec<usize>>> = Vec::new();
    for part in &found.parts {
        let t = &library.types[part.ty];
        let f = t.footprint(part.footprint);
        let on_pin = |pads: &[String]| {
            let own = f.pads.iter().zip(&part.fit.lands).filter(|(p, _)| p.kind.is_land() && pads.contains(&p.num));
            let mut nets: Vec<usize> = own.filter_map(|(_, l)| board.lands.pads[(*l)?].net).collect();
            nets.sort_unstable();
            nets.dedup();
            nets
        };
        let of_part: Vec<Vec<usize>> = t.def.pins.iter().map(|p| on_pin(&p.pads)).collect();
        for nets in &of_part {
            for n in nets {
                groups.join(nets[0], *n);
            }
        }
        pins.push(of_part);
    }
    let names = names_in_files(board, &mut groups, notes);
    let mut nets: Vec<Net> = Vec::new();
    let mut number: BTreeMap<usize, usize> = BTreeMap::new();
    let mut of: Vec<Vec<Option<usize>>> = Vec::new();
    let mut said: Vec<Option<String>> = Vec::new();
    for (p, of_part) in pins.iter().enumerate() {
        let mut own = Vec::new();
        for (pin, copper) in of_part.iter().enumerate() {
            let net = copper.first().map(|c| {
                let root = groups.root(*c);
                *number.entry(root).or_insert_with(|| {
                    nets.push(Net { name: None, kind: Kind::Signal, pins: Vec::new(), assumed: None });
                    said.push(names.get(&root).cloned());
                    nets.len() - 1
                })
            });
            if let Some(n) = net {
                nets[n].pins.push((p, pin));
            }
            own.push(net);
        }
        of.push(own);
    }
    let mut w = Wiring { nets, of, ground: None };
    w.supplies(library, found, &said, notes);
    w.names(library, found, &said);
    // A wire needs two ends.
    for own in &mut w.of {
        for net in own.iter_mut() {
            if net.is_some_and(|n| w.nets[n].pins.len() < 2 && w.nets[n].kind == Kind::Signal) {
                *net = None;
            }
        }
    }
    w
}

/// Names that the files give to copper. Where they disagree with it, the copper
/// counts and the reader hears of it.
fn names_in_files(board: &Board, groups: &mut Groups, notes: &mut Diags) -> BTreeMap<usize, String> {
    let mut on: BTreeMap<usize, BTreeMap<&str, usize>> = BTreeMap::new();
    let mut spread: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for l in &board.lands.pads {
        let (Some(net), Some(name)) = (l.net, l.label.net.as_deref()) else { continue };
        if name.is_empty() || name == "N/C" {
            continue;
        }
        let root = groups.root(net);
        *on.entry(root).or_default().entry(name).or_default() += 1;
        spread.entry(name).or_default().insert(root);
    }
    for names in on.values().filter(|n| n.len() > 1) {
        let list: Vec<&str> = names.keys().copied().collect();
        let text = format!("the copper joins the nets {}, which the files keep apart by name", list.join(" and "));
        notes
            .push(Diag::warning("D009", text).about(list[0]).help("a short in the files; the source has one net where the copper has one"));
    }
    for (name, roots) in spread.iter().filter(|(_, r)| r.len() > 1) {
        let text = format!("the copper of the net {name} falls into {} pieces that nothing joins", roots.len());
        notes.push(
            Diag::warning("D009", text)
                .about(*name)
                .help("a track or a pour is missing in the files; the source has as many nets as the copper"),
        );
    }
    let most = |names: BTreeMap<&str, usize>| names.into_iter().rev().max_by_key(|(_, n)| *n).map(|(n, _)| n.to_string());
    let mut out: BTreeMap<usize, String> = on.into_iter().filter_map(|(root, names)| Some((root, most(names)?))).collect();
    // Pieces of one net cannot share its name.
    for (name, roots) in &spread {
        for r in roots.iter().skip(1).filter(|_| roots.len() > 1) {
            if out.get(r).is_some_and(|n| n == name) {
                out.remove(r);
            }
        }
    }
    out
}

impl Wiring {
    fn kinds<'a>(&'a self, n: usize, library: &'a Library, found: &'a Found) -> impl Iterator<Item = (&'a nihilo_ir::PinDef, usize)> + 'a {
        self.nets[n].pins.iter().map(move |(p, pin)| (&library.types[found.parts[*p].ty].def.pins[*pin], *p))
    }

    /// Finds the ground and what is fed from where.
    fn supplies(&mut self, library: &Library, found: &Found, said: &[Option<String>], notes: &mut Diags) {
        let grounds = |w: &Wiring, n: usize| w.kinds(n, library, found).filter(|(p, _)| p.kind == PinKind::Ground).count();
        let named = |n: usize| said[n].as_deref().is_some_and(is_ground);
        let own_names =
            |w: &Wiring, n: usize| w.kinds(n, library, found).filter(|(p, _)| p.kind != PinKind::Ground && is_ground(&p.name)).count();
        let score = |w: &Wiring, n: usize| (named(n), grounds(w, n), own_names(w, n), w.nets[n].pins.len());
        let Some(ground) = (0..self.nets.len()).rev().max_by_key(|n| score(self, *n)) else { return };
        let (by_name, pins, own, _) = score(self, ground);
        self.ground = Some(ground);
        self.nets[ground].kind = Kind::Ground;
        if !by_name && pins == 0 && own == 0 {
            self.nets[ground].assumed = Some("nothing in the files names the ground; this net has the most pins".into());
            notes.push(
                Diag::warning("D016", "nothing in the files names the ground; the net with the most pins was taken for it")
                    .help("correct the net marked with `ground` in the source"),
            );
        }
        for n in 0..self.nets.len() {
            let away: Vec<&str> = self
                .kinds(n, library, found)
                .filter(|(p, _)| n != ground && p.kind == PinKind::Ground)
                .map(|(_, p)| found.parts[p].designator.as_str())
                .collect();
            if !away.is_empty() {
                let text = format!("the ground pin of {} is not connected with the other grounds", crate::parts::some(&away));
                notes.push(Diag::warning("D009", text).about(away[0]).help("a track or a pour may be missing in the files"));
            }
        }
        for n in (0..self.nets.len()).filter(|n| *n != ground) {
            let (mut output, mut input, mut usb) = (None, false, false);
            for (pin, p) in self.kinds(n, library, found) {
                let def = &library.types[found.parts[p].ty].def;
                match pin.kind {
                    PinKind::PowerOut => output = pin.operating.and_then(|r| nominal(r.min, r.max)).or(output),
                    PinKind::PowerIn => input = true,
                    _ => {}
                }
                let own = def.pins.iter().position(|q| q.name == pin.name);
                usb |= def
                    .ports
                    .iter()
                    .any(|port| port.interface == Interface::Usb && port.roles.iter().any(|(role, x)| role == "vbus" && Some(*x) == own));
            }
            let volts = output.or(usb.then_some(5.0)).or(said[n].as_deref().and_then(volts));
            let called = said[n].as_deref().is_some_and(is_supply);
            if volts.is_none() && !input && !called {
                continue;
            }
            self.nets[n].kind = Kind::Supply(volts);
            if volts.is_none() {
                let (volts, why) = self.allowed(n, library, found);
                self.nets[n].kind = Kind::Supply(volts);
                self.nets[n].assumed = Some(why);
            }
        }
    }

    /// The voltage of a supply that nothing names, if the parts on it bear only one
    /// of the usual ones; and what they bear.
    fn allowed(&self, n: usize, library: &Library, found: &Found) -> (Option<f64>, String) {
        const USUAL: [f64; 9] = [1.2, 1.8, 2.5, 3.0, 3.3, 5.0, 9.0, 12.0, 24.0];
        let ranges = self.kinds(n, library, found).filter(|(p, _)| p.kind == PinKind::PowerIn).filter_map(|(p, _)| p.operating);
        let (lo, hi) = ranges.fold((f64::NEG_INFINITY, f64::INFINITY), |(lo, hi), r| (r.min.max(lo), r.max.min(hi)));
        if !lo.is_finite() || !hi.is_finite() {
            return (None, "which voltage is it?".into());
        }
        if lo > hi {
            return (None, "no voltage suits all parts on it; which one is it?".into());
        }
        let work = format!("the parts on it work from {lo}V to {hi}V");
        let mut usual = USUAL.into_iter().filter(|v| (lo - 1e-9..=hi + 1e-9).contains(v));
        match (usual.next(), usual.next()) {
            (Some(one), None) => (Some(one), work),
            _ => (None, format!("{work}; which voltage is it?")),
        }
    }

    fn names(&mut self, library: &Library, found: &Found, said: &[Option<String>]) {
        let mut taken: BTreeSet<String> = BTreeSet::new();
        let mut give = |wanted: String| {
            let mut name = wanted.clone();
            for k in 2.. {
                if taken.insert(name.clone()) {
                    break;
                }
                name = format!("{wanted}_{k}");
            }
            name
        };
        // Supplies first, so that no signal takes their names.
        let order = |n: &usize| match self.nets[*n].kind {
            Kind::Ground => 0,
            Kind::Supply(_) => 1,
            Kind::Signal => 2,
        };
        let mut nets: Vec<usize> = (0..self.nets.len()).collect();
        nets.sort_by_key(|n| (order(n), *n));
        for n in nets {
            let own = said[n].as_deref().map(net_name).filter(|s| !s.is_empty());
            let name = match self.nets[n].kind {
                Kind::Ground => Some(own.unwrap_or_else(|| "GND".into())),
                Kind::Supply(v) => Some(own.unwrap_or_else(|| self.supply_name(n, v, library, found))),
                Kind::Signal if self.nets[n].pins.len() < 2 => None,
                Kind::Signal if own.is_some() => own,
                Kind::Signal if self.nets[n].pins.len() > 2 => Some(self.signal_name(n, library, found)),
                Kind::Signal => None,
            };
            self.nets[n].name = name.map(&mut give);
        }
    }

    fn supply_name(&self, n: usize, volts: Option<f64>, library: &Library, found: &Found) -> String {
        let from_usb = self.kinds(n, library, found).any(|(p, _)| p.name == "VBUS");
        match volts {
            _ if from_usb => "VBUS".into(),
            Some(v) => format!("V{}", format!("{}", (v * 100.0).round() / 100.0).replacen('.', "V", 1)).replace("V-", "VN"),
            None => {
                let mut pins = self.kinds(n, library, found).filter(|(p, _)| p.kind == PinKind::PowerIn);
                pins.next().map(|(p, _)| pin_name(&p.name.to_ascii_uppercase())).filter(|s| !s.is_empty()).unwrap_or_else(|| "VCC".into())
            }
        }
    }

    /// The name that most pins on a net have, if it says something.
    fn signal_name(&self, n: usize, library: &Library, found: &Found) -> String {
        let mut votes: BTreeMap<String, usize> = BTreeMap::new();
        for (pin, _) in self.kinds(n, library, found) {
            if telling(&pin.name) {
                *votes.entry(pin.name.to_ascii_uppercase()).or_default() += 1;
            }
        }
        if let Some((name, _)) = votes.into_iter().rev().max_by_key(|(_, k)| *k) {
            let name = pin_name(&name);
            if !name.is_empty() {
                return name;
            }
        }
        // Else after the pin of the microcontroller, or of the part with the most pins.
        let is_mcu = |p: usize| library.types[found.parts[p].ty].def.class == PartClass::Mcu;
        if (0..found.parts.len()).filter(|p| is_mcu(*p)).count() == 1
            && let Some((p, pin)) = self.nets[n].pins.iter().find(|(p, _)| is_mcu(*p))
        {
            let name = pin_name(&library.types[found.parts[*p].ty].def.pins[*pin].name);
            if !name.is_empty() {
                return name;
            }
        }
        let of = |(p, pin): &(usize, usize)| {
            let part = &found.parts[*p];
            let def = &library.types[part.ty].def;
            (def.pins.len(), format!("{}_{}", if part.designator.is_empty() { "N" } else { &part.designator }, def.pins[*pin].name))
        };
        let best = self.nets[n].pins.iter().map(of).rev().max_by_key(|(k, _)| *k);
        best.map_or("N".into(), |(_, name)| pin_name(&name))
    }
}

/// `SDA` and `RESET` say something, `P3`, `A`, `PC4` and `NC` do not.
fn telling(name: &str) -> bool {
    let letters = name.chars().filter(char::is_ascii_alphabetic).count();
    let port = name.len() <= 4 && name.starts_with('P') && name.ends_with(|c: char| c.is_ascii_digit());
    letters >= 2 && !port && !name.starts_with("NC")
}

/// The voltage in the middle of a narrow range.
fn nominal(lo: f64, hi: f64) -> Option<f64> {
    let middle = (lo + hi) / 2.0;
    (middle.is_finite() && hi - lo < 0.12 * middle).then_some((middle * 100.0).round() / 100.0)
}

pub fn is_ground(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name).to_ascii_uppercase();
    matches!(last.as_str(), "GND" | "VSS" | "0V" | "0" | "DGND" | "GNDD" | "GROUND" | "MASSE" | "AGND" | "GNDA" | "PGND" | "GNDREF")
}

/// Names of supplies that do not tell the voltage.
fn is_supply(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name).to_ascii_uppercase();
    let known = ["VCC", "VDD", "VDDA", "VDDIO", "VCCIO", "VCCINT", "VBAT", "VBUS", "VIN", "VSYS", "VPWR", "V+"];
    known.contains(&last.trim_start_matches('+'))
}

/// `+3V3`, `5V`, `VCC_3.3V`, `-12V` as volts.
pub fn volts(name: &str) -> Option<f64> {
    let last = name.rsplit('/').next()?.to_ascii_uppercase();
    last.split('_').find_map(|word| {
        let negative = word.starts_with('-');
        let word = word.trim_start_matches(['+', '-']);
        let word = word.strip_prefix('V').unwrap_or(word);
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let value = match word.split_once(['V', '.']) {
            Some((whole, part)) if digits(whole) && word.contains('.') => {
                let part = part.strip_suffix('V').filter(|p| digits(p))?;
                format!("{whole}.{part}")
            }
            Some((whole, part)) if digits(whole) && digits(part) => format!("{whole}.{part}"),
            Some((whole, "")) if digits(whole) => whole.to_string(),
            _ => return None,
        };
        value.parse::<f64>().ok().filter(|v| *v <= 1000.0).map(|v| if negative { -v } else { v })
    })
}

/// A name for the source, or nothing if a program made it up.
fn net_name(text: &str) -> String {
    let made_up = ["Net-(", "UNCONNECTED-(", "N$", "NET", "$", "NO_NET"]
        .iter()
        .any(|p| text.to_ascii_uppercase().starts_with(&p.to_ascii_uppercase()));
    let last = text.rsplit('/').next().unwrap_or(text);
    // `mcu.PD7`: the pin itself says it better.
    if made_up || last.contains('.') && volts(last).is_none() || last.is_empty() {
        return String::new();
    }
    if let Some(v) = volts(last).filter(|_| last.starts_with(|c: char| !c.is_ascii_alphabetic())) {
        let number = format!("{}", v.abs()).replacen('.', "V", 1);
        let rest = last.trim_start_matches(['+', '-']).trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == 'V' || c == 'v');
        let rest = if number.contains('V') || rest.starts_with('_') { pin_name(rest) } else { rest.to_string() };
        return format!(
            "{}{number}{}",
            if v < 0.0 { "VN" } else { "V" },
            if rest.is_empty() { String::new() } else { format!("_{}", pin_name(&rest)) }
        );
    }
    let name = pin_name(last);
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) { name } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voltages_in_names() {
        for (name, v) in [
            ("+3V3", Some(3.3)),
            ("+5V", Some(5.0)),
            ("/power/+3.3V", Some(3.3)),
            ("VCC_1V8", Some(1.8)),
            ("V3V3", Some(3.3)),
            ("-12V", Some(-12.0)),
            ("VBUS", None),
            ("SDA", None),
            ("V", None),
            ("VCC", None),
            ("Net-(U1-V3)", None),
            ("A5", None),
        ] {
            assert_eq!(volts(name), v, "{name}");
        }
    }

    #[test]
    fn supplies_without_a_voltage() {
        assert!(["VCC", "/power/VDD", "+VBAT", "vin"].into_iter().all(is_supply));
        assert!(!["VCC_OK", "VPP", "VIN_SENSE", "SDA", "V", ""].into_iter().any(is_supply));
    }

    #[test]
    fn names_for_the_source() {
        for (text, name) in [
            ("+3V3", "V3V3"),
            ("+5V", "V5"),
            ("-12V", "VN12"),
            ("/io/SDA", "SDA"),
            ("GND", "GND"),
            ("Net-(D1-Pad1)", ""),
            ("unconnected-(U1-PadB4)", ""),
            ("N$12", ""),
            ("NetR1_1", ""),
            ("mcu.PD7", ""),
            ("/~{RESET}", "nRESET"),
            ("BUS_SCL", "BUS_SCL"),
            ("VPP/MCLR", "MCLR"),
        ] {
            assert_eq!(net_name(text), name, "{text}");
        }
    }
}
