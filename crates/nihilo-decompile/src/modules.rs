//! Modules of the registry on a board: exactly their parts, and between them exactly
//! their wires.

use crate::geometry::distance;
use crate::library::{Library, Module, Type};
use crate::parts::{Found, Part};
use crate::wiring::Wiring;
use nihilo_ir::{NetKind, Sourcing};
use nihilo_lang::{Project, compile};
use std::collections::{BTreeMap, BTreeSet};

/// A module on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Index in [`Library::modules`].
    pub module: usize,
    /// The part with the most pins, which stands for the module.
    pub key: usize,
    /// Parts of the board and what the module calls them.
    pub parts: Vec<(usize, String)>,
    /// Ports and the nets on them.
    pub ports: Vec<(String, usize)>,
}

/// What a module consists of, as the compiler sees it.
struct Pattern {
    parts: Vec<Piece>,
    ports: Vec<(String, usize)>,
    /// How many pins are on each net.
    pins_on: Vec<usize>,
}

struct Piece {
    name: String,
    ty: usize,
    source: Sourcing,
    footprint: String,
    pins: Vec<Option<usize>>,
}

/// Finds modules, large ones first. A part belongs to one at most.
pub fn find(project: &Project, library: &Library, found: &Found, wiring: &Wiring) -> Vec<Placed> {
    let mut on_board: BTreeMap<&str, usize> = BTreeMap::new();
    for p in found.parts.iter().filter(|p| known(library, p)) {
        *on_board.entry(library.types[p.ty].def.name.as_str()).or_default() += 1;
    }
    let there = |m: &Module| {
        let mut wanted: BTreeMap<&str, usize> = BTreeMap::new();
        types(library, m).into_iter().for_each(|ty| *wanted.entry(ty).or_default() += 1);
        !wanted.is_empty() && wanted.iter().all(|(ty, n)| on_board.get(ty).is_some_and(|have| have >= n))
    };
    let mut modules: Vec<usize> = (0..library.modules.len()).filter(|m| there(&library.modules[*m])).collect();
    modules.sort_by_key(|m| std::cmp::Reverse(types(library, &library.modules[*m]).len()));
    let mut out: Vec<Placed> = Vec::new();
    let mut used: BTreeSet<usize> = BTreeSet::new();
    for module in modules {
        let Some(pattern) = pattern(project, &library.modules[module], library) else { continue };
        let order = order(&pattern);
        for key in 0..found.parts.len() {
            let mut search = Search {
                library,
                found,
                wiring,
                pattern: &pattern,
                order: &order,
                used: &used,
                parts: Vec::new(),
                there: BTreeMap::new(),
                back: BTreeMap::new(),
            };
            if !search.take(key) || !search.rest() {
                continue;
            }
            let parts: Vec<(usize, String)> =
                order.iter().zip(&search.parts).map(|(piece, p)| (*p, pattern.parts[*piece].name.clone())).collect();
            let ports = pattern.ports.iter().filter_map(|(name, net)| Some((name.clone(), *search.there.get(net)?))).collect();
            out.push(Placed { module, key, ports, parts: parts.clone() });
            used.extend(parts.iter().map(|p| p.0));
        }
    }
    out
}

/// The types of all parts of a module, those of the modules in it included.
fn types<'a>(library: &'a Library, module: &'a Module) -> Vec<&'a str> {
    let of = |ty: &'a String| match library.modules.iter().find(|m| m.info.name == *ty) {
        Some(inner) => types(library, inner),
        None => vec![ty.as_str()],
    };
    module.info.parts.iter().flat_map(|(_, ty)| of(ty)).collect()
}

/// Whether there is no doubt about a part.
fn known(library: &Library, p: &Part) -> bool {
    let t = &library.types[p.ty];
    t.own.is_none() && (t.rows.is_empty() || !p.rows.is_empty()) && !p.turnable && !p.side_assumed && !p.by_pads
}

/// A device of the module alone, and the net on each of its ports.
fn alone(module: &Module) -> (String, Vec<(&str, String)>) {
    let mut nets = String::from("    net GND ground\n");
    let mut ports = Vec::new();
    for p in &module.info.ports {
        let volts = p.volts.map_or(String::new(), |v| format!(" {v}V"));
        let name = match p.net {
            Some(NetKind::Ground) => "GND".to_string(),
            Some(NetKind::Power) => format!("SUPPLY_{}", p.name.to_ascii_uppercase()),
            Some(NetKind::Signal) => format!("SIGNAL_{}", p.name.to_ascii_uppercase()),
            None => continue,
        };
        if p.net != Some(NetKind::Ground) {
            nets += &format!("    net {name}{volts}\n");
        }
        ports.push((p.name.as_str(), name));
    }
    let wires: String = ports.iter().map(|(port, net)| format!("    m.{port} -- {net}\n")).collect();
    let head = format!("use {}\ndevice Probe {{\n", module.package);
    let source = format!("{head}{nets}    m: {}\n{wires}    board {{\n        test-points none\n    }}\n}}\n", module.info.name);
    (source, ports)
}

/// What the compiler makes of the module alone.
fn pattern(project: &Project, module: &Module, library: &Library) -> Option<Pattern> {
    if module.info.params.iter().any(|p| p.default.is_none()) {
        return None;
    }
    let (source, ports) = alone(module);
    let mut project = project.clone();
    project.overlay.insert(crate::recover::MAIN.into(), source);
    let design = compile(&project).design?;
    let mut parts = Vec::new();
    let mut pins_on = vec![0; design.nets.len()];
    for p in design.parts.iter().filter(|p| p.inferred.is_none()) {
        let def = &design.defs[p.def];
        for net in p.pins.iter().flatten() {
            pins_on[*net] += 1;
        }
        parts.push(Piece {
            name: p.path.strip_prefix("m.")?.to_string(),
            ty: library.types.iter().position(|t| t.own.is_none() && t.def.name == def.name)?,
            source: p.source.clone(),
            footprint: def.footprints[p.footprint].name.clone(),
            pins: p.pins.clone(),
        });
    }
    let net = |name: &str| design.nets.iter().position(|n| n.name == name);
    let ports = ports.iter().filter_map(|(port, name)| Some((port.to_string(), net(name)?))).collect();
    Some(Pattern { parts, ports, pins_on })
}

/// The pieces so that each hangs on one before it, the largest first.
fn order(pattern: &Pattern) -> Vec<usize> {
    let mut left: Vec<usize> = (0..pattern.parts.len()).collect();
    left.sort_by_key(|p| std::cmp::Reverse(pattern.parts[*p].pins.len()));
    let mut out = vec![left.remove(0)];
    while !left.is_empty() {
        let near = |p: &usize| {
            let nets: BTreeSet<usize> = pattern.parts[*p].pins.iter().flatten().copied().collect();
            out.iter().any(|o| pattern.parts[*o].pins.iter().flatten().any(|n| nets.contains(n)))
        };
        let next = left.iter().position(near).unwrap_or(0);
        out.push(left.remove(next));
    }
    out
}

struct Search<'a> {
    library: &'a Library,
    found: &'a Found,
    wiring: &'a Wiring,
    pattern: &'a Pattern,
    order: &'a [usize],
    used: &'a BTreeSet<usize>,
    /// Parts of the board for the first pieces of `order`.
    parts: Vec<usize>,
    /// Nets of the pattern to those of the board, and back.
    there: BTreeMap<usize, usize>,
    back: BTreeMap<usize, usize>,
}

impl Search<'_> {
    /// Finds parts for the pieces that are left.
    fn rest(&mut self) -> bool {
        if self.parts.len() == self.order.len() {
            return self.closed();
        }
        let piece = &self.pattern.parts[self.order[self.parts.len()]];
        let (ty, at) = (piece.ty, self.anchor(piece));
        let mut next: Vec<usize> = (0..self.found.parts.len()).filter(|p| self.found.parts[*p].ty == ty).collect();
        // Of two capacitors between the same supplies the nearer one is meant.
        next.sort_by(|a, b| distance(self.found.parts[*a].fit.at, at).total_cmp(&distance(self.found.parts[*b].fit.at, at)));
        for p in next {
            let before = (self.parts.clone(), self.there.clone(), self.back.clone());
            if self.take(p) && self.rest() {
                return true;
            }
            (self.parts, self.there, self.back) = before;
        }
        false
    }

    /// Where the part is that a piece has most to do with: wires with few ends count
    /// most.
    fn anchor(&self, piece: &Piece) -> nihilo_geom::Point {
        let shared = |k: usize| -> f64 {
            let other = &self.pattern.parts[self.order[k]].pins;
            let both = piece.pins.iter().flatten().flat_map(|n| other.iter().flatten().filter(move |o| *o == n));
            both.map(|n| 1.0 / self.pattern.pins_on[*n] as f64).sum()
        };
        let most = (0..self.parts.len()).max_by(|a, b| shared(*a).total_cmp(&shared(*b)).then(b.cmp(a)));
        self.found.parts[self.parts[most.unwrap_or(0)]].fit.at
    }

    /// Takes a part of the board for the next piece, if it can be that.
    fn take(&mut self, p: usize) -> bool {
        let piece = &self.pattern.parts[self.order[self.parts.len()]];
        let part = &self.found.parts[p];
        let t = &self.library.types[part.ty];
        let fits = part.ty == piece.ty
            && known(self.library, part)
            && !self.used.contains(&p)
            && !self.parts.contains(&p)
            && t.footprint(part.footprint).name == piece.footprint
            && same_product(t, part, &piece.source);
        if !fits {
            return false;
        }
        for (own, net) in piece.pins.iter().zip(&self.wiring.of[p]) {
            let agrees = match (own, net) {
                (None, None) => true,
                (None, Some(_)) => false,
                // A port that nobody uses.
                (Some(own), None) => self.pattern.pins_on[*own] == 1,
                (Some(own), Some(net)) => *self.there.entry(*own).or_insert(*net) == *net && *self.back.entry(*net).or_insert(*own) == *own,
            };
            if !agrees {
                return false;
            }
        }
        self.parts.push(p);
        true
    }

    /// Whether nothing else hangs on the wires inside.
    fn closed(&self) -> bool {
        let is_port = |net: &usize| self.pattern.ports.iter().any(|(_, n)| n == net);
        self.there.iter().filter(|(own, _)| !is_port(own)).all(|(own, net)| self.wiring.nets[*net].pins.len() == self.pattern.pins_on[*own])
    }
}

/// Whether the list allows the product that the module uses.
fn same_product(t: &Type, part: &Part, wanted: &Sourcing) -> bool {
    t.rows.is_empty()
        || part.rows.iter().map(|r| &t.rows[*r]).any(|r| match &wanted.lcsc {
            Some(lcsc) => r.get("lcsc") == lcsc,
            None => r.get("mpn") == wanted.mpn,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::Diags;

    /// Parts of a module, with those of the modules in it.
    fn pieces(library: &Library, name: &str) -> usize {
        match library.modules.iter().find(|m| m.info.name == name) {
            Some(m) => m.info.parts.iter().map(|(_, ty)| pieces(library, ty)).sum(),
            None => 1,
        }
    }

    #[test]
    fn modules_of_the_registry_are_patterns() {
        let project = Project::detached();
        let library = Library::new(&project, &mut Diags::default());
        let mut shapes = Vec::new();
        for m in &library.modules {
            let Some(p) = pattern(&project, m, &library) else {
                let mut project = project.clone();
                project.overlay.insert(crate::recover::MAIN.into(), alone(m).0);
                let compiled = compile(&project);
                panic!("{} is no pattern:\n{}{}", m.info.name, alone(m).0, compiled.diags.render(&compiled.sources));
            };
            assert_eq!(p.parts.len(), pieces(&library, &m.info.name), "{}", m.info.name);
            assert_eq!(order(&p).len(), p.parts.len());
            shapes.push((m.info.name.as_str(), p.parts.len(), p.ports.len()));
        }
        // Every module has to be a pattern, as above; how many there are is the registry's business.
        for known in [("UsbPower", 9, 3), ("Buzzer", 6, 3)] {
            assert!(shapes.contains(&known), "{known:?} in {shapes:?}");
        }
    }
}
