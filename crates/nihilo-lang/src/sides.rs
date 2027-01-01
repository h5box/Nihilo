//! A device with a second ground: which of them each signal counts from, and whether anything holds the grounds against each other.

use nihilo_ir::*;
use std::collections::{BTreeMap, VecDeque};

/// A net, or a node inside of a part.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    Net(NetId),
    Inside(PartId, String),
}

/// Every element as the nodes that it joins. What only turns with a shaft joins nothing, and no current flows into what an amplifier compares.
fn joints(d: &Design) -> Vec<(PartId, ElementKind, Vec<At>)> {
    let node = |part: PartId, n: &Node| match n {
        Node::Pin(pin) => d.parts[part].pins[*pin].filter(|net| !d.is_shaft(*net)).map(At::Net),
        Node::Internal(name) => Some(At::Inside(part, name.clone())),
    };
    let listens = |e: &Element| if matches!(e.kind, ElementKind::Opamp | ElementKind::Sense) { 2 } else { 0 };
    let of_part = |(part, p): (PartId, &Part)| {
        let joined = |e: &Element| (part, e.kind, e.nodes[listens(e)..].iter().filter_map(|n| node(part, n)).collect());
        p.elements.iter().map(joined).collect::<Vec<_>>()
    };
    d.parts.iter().enumerate().flat_map(of_part).collect()
}

/// Fills in [`Net::over`] and [`Net::apart`]. With one ground there is nothing to find.
pub fn find(d: &mut Design) {
    let grounds: Vec<NetId> = (0..d.nets.len()).filter(|n| d.nets[*n].kind == NetKind::Ground).collect();
    if grounds.len() < 2 {
        return;
    }
    for &g in grounds.iter().filter(|g| **g != d.ground) {
        d.nets[g].over = Some(g);
    }
    let all = joints(d);
    signals(d, &all);
    for g in apart(d, &grounds, &all) {
        d.nets[g].apart = true;
    }
}

/// A signal counts from the ground of the first part on it that has one. Where only resistors and the like are, the nearest net behind them
/// tells. Who was told by the source keeps that.
fn signals(d: &mut Design, all: &[(PartId, ElementKind, Vec<At>)]) {
    let mut of: BTreeMap<At, NetId> = BTreeMap::new();
    for (n, net) in d.nets.iter().enumerate() {
        let own = || net.pins.iter().find_map(|r| d.parts[r.part].pins[d.ground_pin(*r)?]);
        let told = match net.kind {
            NetKind::Ground => Some(n),
            NetKind::Power => Some(d.ground_of(n)),
            NetKind::Signal => net.over.or_else(own),
        };
        if let Some(ground) = told {
            of.insert(At::Net(n), d.ground_of(ground));
        }
    }
    let mut beside: BTreeMap<&At, Vec<&At>> = BTreeMap::new();
    for (_, _, nodes) in all {
        for a in nodes {
            beside.entry(a).or_default().extend(nodes.iter().filter(|b| *b != a));
        }
    }
    let mut open: VecDeque<At> = of.keys().cloned().collect();
    while let Some(at) = open.pop_front() {
        let ground = of[&at];
        for &next in beside.get(&at).into_iter().flatten() {
            if !of.contains_key(next) {
                of.insert(next.clone(), ground);
                open.push_back(next.clone());
            }
        }
    }
    for (n, net) in d.nets.iter_mut().enumerate().filter(|(_, net)| net.kind == NetKind::Signal) {
        net.over = of.get(&At::Net(n)).copied().filter(|ground| *ground != d.ground);
    }
}

/// A resistor or a capacitor with nothing but grounds at its ends.
fn over_the_gap(d: &Design, kind: &ElementKind, nodes: &[At]) -> bool {
    matches!(kind, ElementKind::Resistor | ElementKind::Capacitor)
        && nodes.iter().all(|n| matches!(n, At::Net(n) if d.nets[*n].kind == NetKind::Ground))
}

/// The first part that has one element at nets of two sides, if it is as plain as that.
pub fn bridge(d: &Design) -> Option<PartId> {
    let sides = |nodes: &[At]| {
        let mut own = nodes.iter().filter_map(|n| if let At::Net(n) = n { Some(d.ground_of(*n)) } else { None });
        own.next().is_some_and(|first| own.any(|other| other != first))
    };
    joints(d).into_iter().find(|(_, kind, nodes)| sides(nodes) && !over_the_gap(d, kind, nodes)).map(|(part, ..)| part)
}

/// The grounds that something holds against one before them. What lies between two grounds as a resistor or a capacitor, such as the
/// leak of a converter or the capacitor over the gap, does not: nothing drives a current through it.
fn apart(d: &Design, grounds: &[NetId], all: &[(PartId, ElementKind, Vec<At>)]) -> Vec<NetId> {
    let mut number: BTreeMap<&At, usize> = BTreeMap::new();
    let mut of: Vec<usize> = Vec::new();
    for (_, kind, nodes) in all {
        let mut ids = Vec::new();
        for at in nodes {
            ids.push(*number.entry(at).or_insert_with(|| {
                of.push(of.len());
                of.len() - 1
            }));
        }
        if over_the_gap(d, kind, nodes) {
            continue;
        }
        for pair in ids.windows(2) {
            let (a, b) = (of[pair[0]], of[pair[1]]);
            of.iter_mut().filter(|x| **x == a.max(b)).for_each(|x| *x = a.min(b));
        }
    }
    let island = |net: NetId| number.get(&At::Net(net)).map(|i| of[*i]);
    let mut seen = vec![island(d.ground)];
    let mut found = Vec::new();
    for &g in grounds.iter().filter(|g| **g != d.ground) {
        let own = island(g);
        if own.is_some() && seen.contains(&own) {
            found.push(g);
        }
        seen.push(own);
    }
    found
}
