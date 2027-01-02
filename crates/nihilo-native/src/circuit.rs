//! The circuit of one design as C: tables and a solver for every cluster. The
//! equations and rules are in `rt/analog.md`.

mod follow;
mod plan;
mod solver;
mod tables;

pub(crate) use follow::followers;
pub(crate) use plan::{DIODE_VOLTS, ends_itself, has_cell, is_clamped};
pub(crate) use tables::{DRIVE_OHMS, PULL_OHMS};

use nihilo_ir::{Design, Diags, Element, ElementKind, Fidelity, NetId, NetKind, Node, Part, PartClass, PartId, PinKind};
use std::collections::BTreeSet;

/// Files of the runtime that do not depend on the design.
pub const FILES: &[(&str, &str)] = &[
    ("nh_math.h", include_str!("../rt/nh_math.h")),
    ("nh_math.c", include_str!("../rt/nh_math.c")),
    ("circuit_tables.h", include_str!("../rt/circuit_tables.h")),
    ("nh_cards.h", include_str!("../rt/nh_cards.h")),
    ("nh_bridges.h", include_str!("../rt/nh_bridges.h")),
    ("circuit.c", include_str!("../rt/circuit.c")),
];

/// The same circuit as the small form of a board has it, see [`crate::small`].
pub const SMALL: &[(&str, &str)] = &[FILES[0], FILES[1], FILES[2], FILES[3], FILES[4], ("small.c", include_str!("../rt/small.c"))];

/// The fidelity for the final word on this circuit: `Exact`, unless it has a bridge with a coil or a motor
/// behind it. Such a converter makes half a million pulses in a second, and a second of it would take
/// a quarter of an hour. It depends on the circuit alone, so every machine judges in the same way.
pub fn final_word(d: &Design) -> Fidelity {
    if fastest_mean(d).is_some() { Fidelity::Fine } else { Fidelity::Exact }
}

/// Pulses in a second of two transistors whose gates a part drives: its firmware decides, and motors want so many.
const PAIR_HERTZ: f64 = 20e3;

/// Pulses in a second of the fastest bridge that goes by its mean in `Fast` and `Fine`, if there is one.
pub(crate) fn fastest_mean(d: &Design) -> Option<f64> {
    let plan = plan::Plan::of(d);
    let averaged = plan.elements.iter().filter(|e| e.kind == ElementKind::Bridge && e.choke.is_some());
    let hertz = averaged.map(|e| match e.pair {
        Some(_) => PAIR_HERTZ,
        None => plan.definition(e).params.get("hertz").copied().filter(|h| *h > 0.0).unwrap_or(PAIR_HERTZ),
    });
    hertz.max_by(f64::total_cmp)
}

/// Parts with a bridge without a coil or a motor behind it, whose pulses therefore have no mean.
pub(crate) fn lone_bridges(d: &Design) -> BTreeSet<PartId> {
    let plan = plan::Plan::of(d);
    plan.elements.iter().filter(|e| e.kind == ElementKind::Bridge && e.pair.is_none() && e.choke.is_none()).map(|e| e.part).collect()
}

/// One C file. The same text for designs that differ in values only.
pub fn source(d: &Design) -> Result<String, Diags> {
    Ok(tables::source(&plan::Plan::of(d)))
}

/// The same for `rt/small.c`, if `parted` with its supplies apart: whoever solves the bridge in every period of its control need not solve with it
/// what else hangs on the same volts.
pub(crate) fn source_small(d: &Design, parted: bool) -> Result<String, Diags> {
    Ok(tables::source(&plan::Plan::small(d, parted)))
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

/// Whether what a part takes at this pin counts as its current: at the pin above, and at every other supply pin that hangs on the same net. A
/// sensor may have one for its lamp and one for the rest.
pub fn takes_at(d: &Design, part: PartId, pin: usize) -> bool {
    let pins = &d.parts[part].pins;
    let beside = |fed: usize| d.def(part).pins[pin].kind == PinKind::PowerIn && pins[pin].is_some() && pins[pin] == pins[fed];
    fed_at(d, part).is_some_and(|fed| fed == pin || beside(fed))
}

/// Of a step-down converter whose sheet says how much it gives: the element between its switches and its coil, through which
/// all of that flows. What it takes is less, as much as its output is below its input. One that steps up gives less than
/// flows there, so of that nothing is said.
pub(crate) fn way_to_coil(d: &Design, part: PartId) -> Option<usize> {
    let (def, elements) = (d.def(part), &d.parts[part].elements);
    let says = def.ratings.amps.or(def.ratings.peak_amps).is_some();
    let mut bridges = elements.iter().filter(|e| e.kind == ElementKind::Bridge);
    let (Some(bridge), None) = (bridges.next(), bridges.next()) else { return None };
    let [top, middle] = [&bridge.nodes[0], &bridge.nodes[1]];
    // Some have one supply for the chip and one for its switches.
    let fed = |n: &Node| matches!(n, Node::Pin(i) if Some(*i) == fed_at(d, part) || def.pins[*i].kind == PinKind::PowerIn);
    let from_above = fed(top) || elements.iter().any(|e| e.nodes.iter().any(fed) && e.nodes.contains(top));
    let leads = |e: &Element| e.kind == ElementKind::Resistor && e.nodes.contains(middle) && e.params["ohms"] <= WAY_OHMS;
    (def.class == PartClass::Regulator && says && from_above).then(|| elements.iter().position(leads)).flatten()
}

/// What only measures the voltage there has much more.
const WAY_OHMS: f64 = 1.0;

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
            Node::Pin(i) => p.pins[*i].filter(|net| !d.is_zero(*net)).map(Ok),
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
pub(crate) const IN_SERIES: f64 = 10.0;
