//! The circuit of one design as C: tables and a solver for every cluster. The
//! equations and rules are in `rt/analog.md`.

mod follow;
mod plan;
mod solver;
mod tables;

pub(crate) use follow::followers;
pub(crate) use tables::{DRIVE_OHMS, PULL_OHMS};

use nihilo_ir::{Design, Diags, Element, ElementKind, NetId, NetKind, Node, Part, PartClass, PartId, PinKind};
use std::collections::BTreeSet;

/// Files of the runtime that do not depend on the design.
pub const FILES: &[(&str, &str)] = &[
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("circuit_tables.h", include_str!("../rt/circuit_tables.h")),
    ("circuit.c", include_str!("../rt/circuit.c")),
];

/// One C file. The same text for designs that differ in values only.
pub fn source(d: &Design) -> Result<String, Diags> {
    Ok(tables::source(&plan::Plan::of(d)))
}

/// Where the current of a part with a model enters it: at the supply that starts and stops the model,
/// or at the only one it has if it is there without a supply too, as a motor is.
pub fn fed_at(d: &Design, part: PartId) -> Option<usize> {
    let def = d.def(part);
    def.behavior.as_ref()?.supply.or_else(|| {
        let mut fed = (0..def.pins.len()).filter(|&i| def.pins[i].kind == PinKind::PowerIn);
        fed.next().filter(|_| fed.next().is_none())
    })
}

/// Parts of the harness with sources that feed the device: from their outputs a current reaches a supply of the board,
/// through switches, cables and meters around it and through what stands in series at its inlet. A neighbour on a bus
/// has a supply of its own, and a voltage that is put to an input is a signal; what those give the device does not
/// draw. Batteries count where no other source does: beside one they may be charged. If nothing reaches a supply, all
/// sources count.
pub fn feeders(d: &Design) -> BTreeSet<PartId> {
    use ElementKind::*;
    let on_board: Vec<bool> = d.nets.iter().map(|n| n.pins.iter().any(|p| d.def(p.part).on_board())).collect();
    let passes = |id: PartId, p: &Part, e: &Element| match e.kind {
        Inductor | Diode | Switch | Nmos | Pmos => p.pins.len() == 2 || !d.def(id).on_board() || matches!(e.kind, Nmos | Pmos),
        Resistor => !d.def(id).on_board() || d.def(id).class == PartClass::Fuse || e.params["ohms"] <= IN_SERIES,
        _ => false,
    };
    // Between nodes of the whole design: a net, or one inside a part.
    let node = |id: PartId, p: &Part, n: &Node| -> Option<Result<NetId, (PartId, String)>> {
        match n {
            Node::Pin(i) => p.pins[*i].filter(|net| *net != d.ground).map(Ok),
            Node::Internal(name) => Some(Err((id, name.clone()))),
        }
    };
    let feeds = |id: PartId| {
        let sources = d.parts[id].elements.iter().filter(|e| matches!(e.kind, Supply | Battery));
        let mut open: Vec<_> = sources.flat_map(|e| &e.nodes).filter_map(|n| node(id, &d.parts[id], n)).collect();
        let mut seen: BTreeSet<_> = open.iter().cloned().collect();
        while let Some(at) = open.pop() {
            if let Ok(net) = at
                && on_board[net]
                && d.nets[net].kind == NetKind::Power
            {
                return true;
            }
            let around: Vec<PartId> = match &at {
                Ok(net) => d.nets[*net].pins.iter().map(|p| p.part).collect(),
                Err((part, _)) => vec![*part],
            };
            for part in around {
                let p = &d.parts[part];
                for e in p.elements.iter().filter(|e| passes(part, p, e)) {
                    let ends = [&e.nodes[0], &e.nodes[if matches!(e.kind, Nmos | Pmos) { 2 } else { 1 }]].map(|n| node(part, p, n));
                    if ends.contains(&Some(at.clone())) {
                        open.extend(ends.into_iter().flatten().filter(|n| seen.insert(n.clone())));
                    }
                }
            }
        }
        false
    };
    let with = |kind| -> BTreeSet<PartId> {
        (0..d.parts.len()).filter(|&i| !d.def(i).on_board() && d.parts[i].elements.iter().any(|e| e.kind == kind)).collect()
    };
    let that_feed = |sources: &BTreeSet<PartId>| sources.iter().copied().filter(|&i| feeds(i)).collect::<BTreeSet<_>>();
    let sources = with(Supply);
    let found = [that_feed(&sources), that_feed(&with(Battery))];
    found.into_iter().find(|f| !f.is_empty()).unwrap_or(sources)
}

/// Ohms up to which a resistor of the board counts as one in the line of a supply: a fuse, a shunt, a damper.
const IN_SERIES: f64 = 10.0;
