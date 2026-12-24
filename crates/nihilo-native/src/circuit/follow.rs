//! What pins that read finely see of a supply that moves: a net hears of that in steps, and those
//! may be larger than what the pin tells apart.

use super::plan::{NodeId, Plan};
use nihilo_ir::{Design, ElementKind, NetId, PinRef};
use std::collections::{BTreeMap, BTreeSet};

/// `LEAST_BAND` in `rt/circuit.c`, V.
const LEAST_BAND: f64 = 50e-6;

/// A pin whose voltage, or whose difference to the closest of its neighbours, is known less well than
/// the pin tells apart while a supply moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Follower {
    pub pin: PinRef,
    pub rail: NetId,
    /// What it tells apart, and by how much it may be off, V.
    pub resolution: f64,
    pub volts: f64,
}

/// The part of the pin with the resolution may measure against ground or against each other pin that
/// reads finely. A pair of which both follow the supply alike does not notice it.
pub fn followers(d: &Design) -> Vec<Follower> {
    let plan = Plan::of(d);
    let mut known: BTreeMap<(usize, NodeId), Option<BTreeMap<NodeId, f64>>> = BTreeMap::new();
    let mut out = Vec::new();
    for (part, p) in d.parts.iter().enumerate() {
        let def = d.def(part);
        let fine = |pin: usize| def.pins[pin].resolution.zip(p.pins[pin]);
        let all: Vec<_> = (0..p.pins.len()).filter_map(|pin| fine(pin).map(|(resolution, net)| (pin, resolution, net))).collect();
        for &(pin, resolution, net) in &all {
            let home = |net: NetId| plan.home(net).map(|(k, _)| k);
            // A net alone is put right whenever somebody reads it, `follow_supplies` in `rt/circuit.c`.
            let steps = |k: &usize| *k >= plan.supplies && !(plan.clusters[*k].simple && plan.clusters[*k].nodes.len() == 1);
            let Some(k) = home(net).filter(steps) else { continue };
            for &rail in &plan.clusters[k].rails {
                let mut share = |net: NetId| match home(net) {
                    Some(k) if k < plan.supplies => None,
                    Some(k) if plan.clusters[k].rails.contains(&rail) => {
                        known.entry((k, rail)).or_insert_with(|| shares(&plan, k, rail)).as_ref().and_then(|s| s.get(&net).copied())
                    }
                    _ => Some(0.0),
                };
                let Some(own) = share(net) else { continue };
                let others = all.iter().filter(|(other, _, at)| *other != pin && *at != net);
                let least = others.filter_map(|(_, _, at)| share(*at)).fold(own.abs(), |least, s| least.min((own - s).abs()));
                let volts = least * LEAST_BAND.max(resolution);
                if volts > resolution && rail < d.nets.len() {
                    out.push(Follower { pin: PinRef { part, pin }, rail, resolution, volts });
                }
            }
        }
    }
    out
}

/// By how much each net of a cluster goes along with one of its supplies when everything has settled.
/// `None` if something else than resistors decides that.
fn shares(plan: &Plan, k: usize, rail: NodeId) -> Option<BTreeMap<NodeId, f64>> {
    let c = &plan.clusters[k];
    let at: BTreeMap<NodeId, usize> = c.nodes.iter().enumerate().map(|(i, n)| (*n, i)).collect();
    let n = c.nodes.len();
    let mut m = vec![vec![0.0; n + 1]; n];
    for e in &plan.elements[c.elements.clone()] {
        let def = plan.definition(e);
        let siemens = match e.kind {
            ElementKind::Capacitor => continue,
            ElementKind::Resistor => 1.0 / def.params["ohms"].max(1e-3),
            ElementKind::Switch => 1.0 / def.params[if def.params["closed"] > 0.5 { "ron" } else { "roff" }].max(1e-3),
            _ => return None,
        };
        for (a, b) in [(e.nodes[0], e.nodes[1]), (e.nodes[1], e.nodes[0])] {
            let Some(&i) = at.get(&a) else { continue };
            m[i][i] += siemens;
            match at.get(&b) {
                Some(&j) => m[i][j] -= siemens,
                None if b == rail => m[i][n] += siemens,
                None => (),
            }
        }
    }
    // With pivots on the diagonal, which dominates. A net that hangs on nothing follows nothing.
    let mut loose = BTreeSet::new();
    for p in 0..n {
        if m[p][p] <= 1e-15 {
            loose.insert(p);
            continue;
        }
        let row = m[p].clone();
        for (i, other) in m.iter_mut().enumerate().filter(|(i, _)| *i != p) {
            let f = other[p] / row[p];
            if f != 0.0 && i != p {
                other.iter_mut().zip(&row).for_each(|(x, y)| *x -= f * y);
            }
        }
    }
    let share = |i: usize| if loose.contains(&i) { 0.0 } else { m[i][n] / m[i][i] };
    Some(at.iter().map(|(node, i)| (*node, share(*i))).collect())
}
