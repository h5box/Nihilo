//! Circuits that repeat: the lamps of a panel, each with its resistor; the lights
//! of a chain, each with its capacitor. People expect to see them in rows, one
//! like the other.

use super::model::{Freedom, Item};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Units with the same parts in the same roles.
#[derive(Clone, Debug, PartialEq)]
pub struct Alike {
    /// Items by unit and role. The first role is what the unit is about.
    pub units: Vec<Vec<usize>>,
    pub order: Order,
}

/// What the order of the units means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Every unit hands something on to the next.
    Chain,
    /// People count them.
    Reading,
    Any,
}

/// Fewer than this make no pattern.
const FEWEST: usize = 3;
/// Larger units are circuits of their own.
const MOST_ROLES: usize = 8;

/// What a pin is connected to, as far as that is the same for all units.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tail {
    Open,
    /// A net that all units share.
    Shared(NetId),
    /// The unit before or after.
    Chain,
    /// Pins of parts that belong to this unit alone: definition and pin.
    Own(Vec<(usize, usize)>),
}

struct Finder<'a> {
    d: &'a Design,
    /// Item of every part that may stand anywhere.
    free: BTreeMap<PartId, usize>,
}

/// All groups, each part in one of them at most.
pub fn alike(d: &Design, items: &[Item]) -> Vec<Alike> {
    let free = items.iter().enumerate().filter(|(_, i)| matches!(i.freedom, Freedom::Free)).filter_map(|(k, i)| Some((i.part?, k)));
    // Test points stand where the track is.
    let f = Finder { d, free: free.filter(|(p, _)| d.def(*p).class != PartClass::TestPoint).collect() };
    let mut kinds: BTreeMap<(usize, usize, usize), Vec<PartId>> = BTreeMap::new();
    for (part, item) in &f.free {
        if f.unbound(*part) {
            let p = &d.parts[*part];
            kinds.entry((p.def, p.footprint, items[*item].layer.index())).or_default().push(*part);
        }
    }
    let mut found: Vec<Vec<Vec<PartId>>> = kinds.values().flat_map(|k| f.groups(k)).collect();
    // What explains most parts comes first, seen from its largest part.
    let size = |p: PartId| {
        let c = &d.footprint(p).courtyard;
        c.width() * c.height()
    };
    found.sort_by(|a, b| {
        let parts = |g: &Vec<Vec<PartId>>| g.len() * g[0].len();
        parts(b).cmp(&parts(a)).then(size(b[0][0]).total_cmp(&size(a[0][0]))).then(a[0][0].cmp(&b[0][0]))
    });
    let mut used = BTreeSet::new();
    found.retain(|g| {
        let new = g.iter().flatten().all(|p| !used.contains(p));
        if new {
            used.extend(g.iter().flatten().copied());
        }
        new
    });
    found.into_iter().map(|g| f.in_order(g)).collect()
}

impl Finder<'_> {
    /// No wish ties it to a place or to another part.
    fn unbound(&self, part: PartId) -> bool {
        self.d.parts[part].hints.iter().all(|h| matches!(h, PlacementHint::Bottom))
    }

    fn net(&self, part: PartId, pin: usize) -> Option<&Net> {
        self.d.parts[part].pins[pin].map(|n| &self.d.nets[n])
    }

    /// Pins on the net of a pin, without itself.
    fn partners(&self, part: PartId, pin: usize) -> impl Iterator<Item = PinRef> + '_ {
        let pins = self.net(part, pin).into_iter().flat_map(|n| &n.pins);
        pins.copied().filter(move |r| (r.part, r.pin) != (part, pin) && !self.d.def(r.part).is_virtual())
    }

    /// Units around parts of one kind.
    fn groups(&self, kind: &[PartId]) -> Vec<Vec<Vec<PartId>>> {
        if kind.len() < FEWEST {
            return Vec::new();
        }
        let mut by_tails: BTreeMap<Vec<Tail>, Vec<PartId>> = BTreeMap::new();
        for part in kind {
            by_tails.entry(self.tails(kind, *part)).or_default().push(*part);
        }
        let units = by_tails.into_values().filter(|g| g.len() >= FEWEST).map(|g| self.grown(g));
        units.filter(|g| self.speaks(&g[0])).collect()
    }

    /// Whether anybody would notice the pattern: not for single resistors.
    fn speaks(&self, unit: &[PartId]) -> bool {
        let plain = |p: &PartId| matches!(self.d.def(*p).class, PartClass::Resistor | PartClass::Capacitor | PartClass::Inductor);
        unit.len() >= FEWEST || !unit.iter().all(plain)
    }

    fn tails(&self, kind: &[PartId], part: PartId) -> Vec<Tail> {
        let tail = |pin: usize| {
            if self.d.parts[part].pins[pin].is_none() && !self.is_chain(kind, pin) {
                return Tail::Open;
            }
            if self.is_chain(kind, pin) {
                return Tail::Chain;
            }
            if self.partners(part, pin).any(|r| r.part != part && r.pin == pin && kind.contains(&r.part)) {
                return Tail::Shared(self.d.parts[part].pins[pin].expect("it has partners"));
            }
            // A chip that serves several units says nothing about one of them.
            let own = self.partners(part, pin).filter(|r| !self.is_hub(kind, r.part));
            let mut own: Vec<(usize, usize)> = own.map(|r| (self.d.parts[r.part].def, r.pin)).collect();
            own.sort_unstable();
            Tail::Own(own)
        };
        (0..self.d.def(part).pins.len()).map(tail).collect()
    }

    /// Whether most parts of a kind are connected to another one of them, and to
    /// nothing else, by this pin.
    fn is_chain(&self, kind: &[PartId], pin: usize) -> bool {
        let next = |part: &&PartId| {
            let mut all = self.partners(**part, pin);
            all.next().is_some_and(|r| r.part != **part && r.pin != pin && kind.contains(&r.part)) && all.next().is_none()
        };
        kind.iter().filter(next).count() * 2 > kind.len()
    }

    fn is_hub(&self, kind: &[PartId], other: PartId) -> bool {
        let class = self.d.def(other).class;
        let on = |part: &&PartId| (0..self.d.def(**part).pins.len()).any(|pin| self.partners(**part, pin).any(|r| r.part == other));
        class == PartClass::Mcu || kind.iter().filter(on).count() > 1
    }

    /// Adds to every unit what is connected to it alone, as long as it is the
    /// same for all.
    fn grown(&self, kind: Vec<PartId>) -> Vec<Vec<PartId>> {
        let mut units: Vec<Vec<PartId>> = kind.into_iter().map(|p| vec![p]).collect();
        let mut role = 0;
        while role < units[0].len() {
            let first = units[0][role];
            let wires = (0..self.d.def(first).pins.len())
                .flat_map(|pin| self.partners(first, pin).map(move |r| (Bond::Wire { from: pin, to: r.pin }, self.d.parts[r.part].def)));
            let mut bonds: Vec<(Bond, usize)> = wires.collect();
            bonds.extend(self.wishes(first).map(|(p, pin)| (Bond::Wish { to: pin }, self.d.parts[p].def)));
            for (bond, def) in bonds {
                let new: Vec<Option<PartId>> = units.iter().map(|u| self.bonded(u[role], bond, def, u)).collect();
                self.add(&mut units, new);
            }
            role += 1;
        }
        units
    }

    /// The parts become a new role if every unit has one, and none is shared.
    fn add(&self, units: &mut [Vec<PartId>], new: Vec<Option<PartId>>) {
        let Some(new) = new.into_iter().collect::<Option<Vec<PartId>>>() else { return };
        let distinct: BTreeSet<PartId> = new.iter().copied().collect();
        let taken = units.iter().flatten().any(|p| distinct.contains(p));
        let alike = new.iter().all(|p| self.d.parts[*p].footprint == self.d.parts[new[0]].footprint);
        if distinct.len() == units.len() && !taken && alike && units[0].len() < MOST_ROLES {
            for (u, p) in units.iter_mut().zip(new) {
                u.push(p);
            }
        }
    }

    /// The one part of this definition that is tied to `part` like that, if it
    /// may go where the unit goes.
    fn bonded(&self, part: PartId, bond: Bond, def: usize, unit: &[PartId]) -> Option<PartId> {
        let mut all: Vec<PartId> = match bond {
            Bond::Wire { from, to } => self.partners(part, from).filter(|r| r.pin == to).map(|r| r.part).collect(),
            Bond::Wish { to } => self.wishes(part).filter(|(_, pin)| *pin == to).map(|(p, _)| p).collect(),
        };
        all.retain(|p| self.d.parts[*p].def == def && !unit.contains(p));
        let goes = |h: &PlacementHint| match h {
            PlacementHint::Bottom => true,
            PlacementHint::Near { part, .. } => unit.contains(part),
            _ => false,
        };
        let [one] = all[..] else { return None };
        (self.free.contains_key(&one) && self.d.parts[one].hints.iter().all(goes)).then_some(one)
    }

    /// Parts that want to be near this one, and near which pin.
    fn wishes(&self, part: PartId) -> impl Iterator<Item = (PartId, Option<usize>)> + '_ {
        self.free.keys().flat_map(move |p| {
            self.d.parts[*p].hints.iter().filter_map(move |h| match h {
                PlacementHint::Near { part: to, pin, .. } if *to == part => Some((*p, *pin)),
                _ => None,
            })
        })
    }

    /// Whether somebody looks at it, presses it or plugs something in.
    fn is_for_people(&self, part: PartId) -> bool {
        matches!(self.d.def(part).class, PartClass::Led | PartClass::Switch | PartClass::Connector | PartClass::Display)
    }

    /// Units in the order of their chain, or else of their designators.
    fn in_order(&self, mut units: Vec<Vec<PartId>>) -> Alike {
        let number = |p: PartId| {
            let digits = self.d.parts[p].refdes.trim_start_matches(|c: char| !c.is_ascii_digit());
            digits.parse::<u32>().unwrap_or(u32::MAX)
        };
        units.sort_by_key(|u| (number(u[0]), u[0]));
        let mains: Vec<PartId> = units.iter().map(|u| u[0]).collect();
        let chained = (0..self.d.def(mains[0]).pins.len()).find(|pin| self.is_chain(&mains, *pin));
        let next = |k: usize| {
            let r = self.partners(mains[k], chained?).next()?;
            mains.iter().position(|m| *m == r.part)
        };
        let followed: BTreeSet<usize> = (0..mains.len()).filter_map(next).collect();
        let first = (0..mains.len()).find(|k| !followed.contains(k));
        let path: Vec<usize> = std::iter::successors(first, |k| next(*k)).take(mains.len()).collect();
        let whole = path.iter().collect::<BTreeSet<_>>().len() == mains.len() && chained.is_some();
        if whole {
            units = path.iter().map(|k| units[*k].clone()).collect();
        }
        let items = |u: &Vec<PartId>| u.iter().map(|p| self.free[p]).collect();
        let order = match whole {
            true => Order::Chain,
            false if units[0].iter().any(|p| self.is_for_people(*p)) => Order::Reading,
            false => Order::Any,
        };
        Alike { units: units.iter().map(items).collect(), order }
    }
}

/// How a part is tied to another.
#[derive(Clone, Copy, Debug)]
enum Bond {
    /// Between two pins.
    Wire { from: usize, to: usize },
    /// It wants to be near this pin.
    Wish { to: Option<usize> },
}
