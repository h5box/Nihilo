//! What flows back through ground: by the runs, or by what the source states of the nets beside it, whichever is more. The runs of a board
//! alone leave off what its machine drives.

use super::demands::{Most, Shown, contact_mm2, takes};
use nihilo_geom::classes;
use nihilo_ir::*;
use std::collections::BTreeSet;

/// Who says how much flows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Told {
    Runs,
    /// The source, of the nets from which it comes.
    Nets,
}

/// Currents of ground that are looked at one after the other: what each part puts into it, negative where it takes that out again.
#[derive(Clone, Debug)]
pub struct Back {
    pub told: Told,
    pub ways: Vec<Vec<(PartId, f64)>>,
}

impl Back {
    /// All that flows in the largest way.
    pub fn amps(&self) -> f64 {
        self.ways.iter().map(|w| into(w)).fold(0.0, f64::max)
    }

    /// The most that goes through this part.
    pub fn at(&self, part: PartId) -> f64 {
        self.ways.iter().flatten().filter(|x| x.0 == part).map(|x| x.1.abs()).fold(0.0, f64::max)
    }
}

fn into(way: &[(PartId, f64)]) -> f64 {
    way.iter().map(|x| x.1.max(0.0)).sum()
}

/// What a layout is held to beside what its nets state themselves.
#[derive(Clone, Debug, Default)]
pub struct Flows {
    /// What runs have shown to go through parts, but for ground.
    pub most: Vec<Most>,
    pub ground: Option<Back>,
}

impl Flows {
    /// `d` is the design as its source has it: what the runs have shown of the other nets already counts in what they have shown of ground.
    pub fn of(d: &Design, shown: &Shown) -> Flows {
        Flows { most: shown.most.clone(), ground: back(d, &shown.ground) }
    }
}

/// None where neither tells of more than any track carries, or where the source states more of ground itself: then that counts, as for every
/// other net.
fn back(d: &Design, most: &[Most]) -> Option<Back> {
    let measured: Vec<(PartId, f64)> = most.iter().filter(|m| m.net == d.ground).map(|m| (m.part, m.amps)).collect();
    let measured = Back { told: Told::Runs, ways: vec![measured] };
    let seen = measured.amps();
    let larger = match d.nets[d.ground].class.amps {
        Some(own) if own > seen => return None,
        Some(_) => measured,
        None => stated(d).filter(|s| s.amps() > seen).unwrap_or(measured),
    };
    (larger.amps() > 0.0).then_some(larger)
}

/// What the nets with `amps` hand on to ground through each part, where that is more than a track carries, and by which net most comes.
pub fn handed_on(d: &Design) -> Vec<(PartId, NetId, f64)> {
    let much = |amps: f64| classes::is_solid(&d.board, &NetClass { amps: Some(amps), ..NetClass::default() });
    let one = |part: PartId| {
        // What clamps a surge or a coil passes nothing for good.
        let is_clamp = d.def(part).class == PartClass::Diode;
        if is_capacitor(d, part) || is_clamp || contact_mm2(d, part, d.ground).is_none() {
            return None;
        }
        let nets: BTreeSet<NetId> = d.parts[part].pins.iter().flatten().copied().filter(|n| *n != d.ground).collect();
        let bears = takes(d, &[], d.ground, part);
        let comes = nets.into_iter().filter(|n| contact_mm2(d, part, *n).is_some() || drives(d, part, *n));
        let ways: Vec<(NetId, f64)> =
            comes.filter_map(|n| Some((n, d.nets[n].class.amps?.min(takes(d, &[], n, part)).min(bears)))).collect();
        let (net, amps) = ways.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a })?;
        // Through a chip the same current comes in by one net and leaves by another. Each supply in a plug brings its own.
        let is_supply = |n: &NetId| d.nets[*n].kind == NetKind::Power;
        let supplies = ways.iter().filter(|w| is_supply(&w.0)).map(|w| w.1).sum::<f64>();
        let amps = if comes_from_outside(d, part) { supplies.min(bears).max(amps) } else { amps };
        much(amps).then_some((part, net, amps))
    };
    (0..d.parts.len()).filter_map(one).collect()
}

/// The output of a bridge or of a switch: its pads are small, and its package may say nothing of its current, but the source says what the net
/// carries. A supply is another matter, for many only take a little from it.
fn drives(d: &Design, part: PartId, net: NetId) -> bool {
    let pins = || d.def(part).pins.iter().zip(&d.parts[part].pins);
    let is_chip = pins().any(|(pin, n)| pin.kind == PinKind::Ground && *n == Some(d.ground));
    let is_output = pins().any(|(pin, n)| *n == Some(net) && matches!(pin.kind, PinKind::Passive | PinKind::PowerOut));
    is_chip && is_output && d.def(part).on_board() && d.nets[net].kind != NetKind::Power
}

fn comes_from_outside(d: &Design, part: PartId) -> bool {
    matches!(d.def(part).class, PartClass::Connector | PartClass::Battery)
}

pub fn is_capacitor(d: &Design, part: PartId) -> bool {
    d.def(part).class == PartClass::Capacitor || d.parts[part].elements.first().is_some_and(|e| e.kind == ElementKind::Capacitor)
}

/// Each part by itself to each plug, as much as both bear, and all of them at once: where two motors run the way to the plug carries both. No
/// current goes from one part on the board to another, unless there is no plug.
fn stated(d: &Design) -> Option<Back> {
    let all: Vec<(PartId, f64)> = handed_on(d).into_iter().map(|(part, _, amps)| (part, amps)).collect();
    let (plugs, own): (Vec<_>, Vec<_>) = all.iter().copied().partition(|x| comes_from_outside(d, x.0));
    let mut ways: Vec<Vec<(PartId, f64)>> = Vec::new();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            if plugs.is_empty() || plugs.contains(a) || plugs.contains(b) {
                let amps = a.1.min(b.1);
                ways.push(vec![(a.0, amps), (b.0, -amps)]);
            }
        }
    }
    if !plugs.is_empty() && !own.is_empty() && all.len() > 2 {
        let sum = |some: &[(PartId, f64)]| some.iter().map(|x| x.1).sum::<f64>();
        let (comes, goes) = (sum(&own), sum(&plugs));
        let amps = comes.min(goes);
        let share = |some: &[(PartId, f64)], by: f64| some.iter().map(|x| (x.0, x.1 * by)).collect::<Vec<_>>();
        ways.push([share(&own, amps / comes), share(&plugs, -amps / goes)].concat());
    }
    // The largest first; many small ones beside it tell nothing new.
    ways.sort_by(|a, b| into(b).total_cmp(&into(a)));
    ways.truncate(MOST_WAYS);
    (!ways.is_empty()).then_some(Back { told: Told::Nets, ways })
}

/// Each is solved on the finished copper, and that takes a while.
const MOST_WAYS: usize = 16;
